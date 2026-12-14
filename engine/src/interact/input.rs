//! Pointer, wheel and key input into Cinnabar, and the answers the client sends back.

use std::time::{Duration, Instant};

use client_ui::ui_runtime::flush_form_response;
use client_ui::ui_runtime::forms::LocalFormAction;
use client_ui::ui_runtime::forms::engine_input::{self, EngineInput, PointerButtons};
use json_ui::ScreenEvent;
use semantic_input::{KeyboardKey, ScrollUnit};
use ui::UiPoint;

use crate::client::Client;

/// The button a pointer press is.
const SELECT: &str = "button.menu_select";

/// One input frame.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// The pointer in GUI px.
    pub pointer: Option<[f64; 2]>,
    pub held: bool,
    /// A press (true) or a release (false).
    pub edge: Option<bool>,
    pub touch: bool,
    /// Form buttons answer when pressed, not when released.
    pub answer_on_press: bool,
    /// Wheel lines, positive down.
    pub wheel: f32,
    pub key: Option<(KeyboardKey, Option<String>)>,
    /// Milliseconds since the last input frame.
    pub step_ms: u64,
    pub now_ms: u64,
}

pub struct Sound {
    pub name: String,
    pub volume: f32,
    pub pitch: f32,
}

/// One form response as the client sends it.
#[derive(Clone, Debug)]
pub struct Sent {
    /// The response text byte for byte, `None` when the form was closed.
    pub json: Option<String>,
    pub cancel_reason: Option<String>,
}

impl Client {
    /// Feeds one input frame. Returns the sounds it plays and how the form is answered, which the
    /// caller passes to `respond`.
    pub fn input(&mut self, input: Input) -> (Vec<Sound>, Option<LocalFormAction>) {
        let Some(mut frame) = self.layout() else { return Default::default() };
        let Some(model) = self.runtime.server_forms().active().map(|form| form.model.clone()) else {
            return Default::default();
        };
        let animator = self.presentation.form_animator();
        if let Some(animator) = &animator {
            frame.hits = frame.hits.iter().filter(|hit| !animator.is_destroyed(&hit.key)).cloned().collect();
        }
        let side = |i: usize, at: [f64; 2]| frame.origin[i] + at[i] as f32 * frame.scale;
        let raw = EngineInput {
            cursor: input.pointer.and_then(|at| UiPoint::new(side(0, at), side(1, at)).ok()),
            keys: &[],
            pointer: PointerButtons {
                pressed: input.edge == Some(true),
                released: input.edge == Some(false),
                held: input.held,
            },
            // A finger that answers when it lands presses like a mouse does.
            touch: input.touch && !input.answer_on_press,
            pointer_edges: input.edge.into_iter().collect(),
            wheel: if input.wheel == 0.0 { Vec::new() } else { vec![(-input.wheel, ScrollUnit::Line)] },
            typed: input.key.into_iter().map(|(key, text)| (key, text, false)).collect(),
            press_shortcuts: Vec::new(),
            menu_cancel: None,
            now: input.now_ms as f64 / 1000.0,
            animator,
        };
        let engine = self.runtime.server_forms_mut().engine_mut();
        // Scroll glides read the wall clock, so it is set back by the script's own step.
        engine.scroll_clock = Instant::now().checked_sub(Duration::from_millis(input.step_ms));
        let dispatched = engine_input::dispatch(engine, &frame, raw);
        let (mut sounds, mut answer) = (Vec::new(), None);
        for (at, event) in dispatched.events.iter().enumerate() {
            let mut handle = |event: &ScreenEvent, pressed: Option<&str>| {
                engine_input::controller(&mut self.runtime, &frame, &model, event, pressed)
            };
            let found = match event {
                ScreenEvent::Sound { name, volume, pitch } => {
                    sounds.push(Sound { name: name.clone(), volume: *volume, pitch: *pitch });
                    None
                }
                ScreenEvent::Button(button) if button.from == SELECT && input.answer_on_press => {
                    handle(event, None);
                    if button.down && button.interacted {
                        // Cinnabar answers on the release, so the press stands in for it.
                        let mut release = button.clone();
                        release.down = false;
                        handle(&ScreenEvent::Button(release), Some(&button.key))
                    } else {
                        None
                    }
                }
                _ => handle(event, dispatched.pressed_at(at)),
            };
            answer = found.or(answer);
        }
        (sounds, answer)
    }

    /// Answers the open form. A submitted form stays drawn until `drop_answered`.
    pub fn respond(&mut self, answer: LocalFormAction, now_ms: u64) -> Result<Sent, String> {
        let form = self.runtime.server_forms().active().map(|form| form.identity).ok_or("no form on screen")?;
        self.runtime
            .respond_to_server_form_at(form, answer, now_ms)
            .map_err(|e| format!("the engine refused the answer: {e:?}"))?;
        let mut sent = None;
        let keep = |packet| {
            sent = Some(response(&format!("{packet:?}")));
            Ok(())
        };
        let _ = flush_form_response(&mut self.runtime, |_| false, keep);
        sent.ok_or_else(|| "the engine sent no answer".into())
    }

    /// Takes an answered form off the screen.
    pub fn drop_answered(&mut self, now_ms: u64) {
        const PAST_ANY_WAIT_MS: u64 = 60_000;
        self.runtime.advance_form_handoff(now_ms + PAST_ANY_WAIT_MS);
    }
}

/// The response out of a ModalFormResponse's debug text; the engine has no other reader for it.
fn response(debug: &str) -> Sent {
    let field = |name: &str| debug.split_once(name).map(|(_, rest)| rest);
    let reason = |rest: &str| rest.split_once(')').map(|(reason, _)| reason.to_owned());
    Sent {
        json: field("json_response: Some(").and_then(quoted),
        cancel_reason: field("form_cancel_reason: Some(").and_then(reason),
    }
}

/// The first debug-quoted string of `text`, unescaped.
fn quoted(text: &str) -> Option<String> {
    let mut letters = text[text.find('"')? + 1..].chars();
    let mut out = String::new();
    loop {
        match letters.next()? {
            '"' => return Some(out),
            '\\' => match letters.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                'u' => {
                    let hex: String = letters.by_ref().skip(1).take_while(|c| *c != '}').collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_text_reads_back_exactly() {
        let text = "[\"a\\\"b\",\"\u{e000}\\n\",true]\n";
        let packet = format!("P {{ json_response: Some({text:?}), form_cancel_reason: None }}");
        assert_eq!(response(&packet).json.as_deref(), Some(text));
        let closed = response("P { json_response: None, form_cancel_reason: Some(UserClosed) }");
        assert_eq!((closed.json, closed.cancel_reason.as_deref()), (None, Some("UserClosed")));
    }
}
