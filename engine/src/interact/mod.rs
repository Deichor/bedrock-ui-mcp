//! Plays a script on a form the way the Bedrock client answers it, and follows the forms it opens.
//!
//! `script` is what a script can say, `target` finds what a step points at, `input` feeds Cinnabar,
//! `session` decides when forms answer, leave and open, `exit` times the leaving and `record`
//! saves the pictures.

mod exit;
mod input;
mod record;
mod script;
mod session;
mod target;

use std::path::Path;

use semantic_input::KeyboardKey;
use serde_json::{Value, json};

use crate::client::Client;
use crate::forms::Form;
use crate::rules::Rules;
use record::Recorder;
use script::Action;
pub use script::Script;
use session::{Answer, Session};

/// Longest wait for a form that an answer opened.
const FORM_WAIT_MS: u64 = 10_000;
/// How often a waiting or dragging player acts.
const MOVE_MS: u64 = 20;

/// Opens the first of `forms`, plays `script`, and writes the frames into `dir`. The other forms
/// are the ones `script.next` can open.
pub fn run(client: &mut Client, forms: &[Form], script: &Script, rules: &Rules, dir: &Path) -> Result<Value, String> {
    let actions = script.actions.iter().map(|text| Action::parse(text)).collect::<Result<Vec<_>, _>>()?;
    let first = forms.first().ok_or("no form to open")?;
    let named = |name: &str| {
        let known = || forms.iter().map(|form| form.name.as_str()).collect::<Vec<_>>().join(", ");
        forms
            .iter()
            .find(|form| form.name == name)
            .ok_or_else(|| format!("no form named {name:?}; there are: {}", known()))
    };
    for (from, rules) in &script.next {
        named(from)?;
        for next in rules {
            named(&next.open)?;
        }
    }
    // Every form's textures load before the clock starts, so none pops in on the way.
    client.presentation.set_touch_forms(script.touch);
    for form in forms {
        client.open(&form.json)?;
        client.warm()?;
    }
    let route = |answer: &Answer, form: &Form| {
        let value = answer.value();
        let next = script.next.get(&answer.form)?.iter().find(|next| next.matches(value.as_ref(), form))?;
        Some((script.server_delay_ms, named(&next.open).ok()?))
    };
    let mut player = Player {
        session: Session::open(client, rules, script.touch, first, Box::new(route))?,
        recorder: Recorder::new(dir, script.animation.as_ref()),
        next_film: None,
    };
    player.session.advance(Client::SETTLE_MS)?;
    if player.session.client.layout().is_none() {
        return Err("the form drew nothing: the engine has no template for it".into());
    }
    player.next_film = player.recorder.step_ms().map(|_| player.session.now);
    player.film()?;
    player.shoot("open")?;
    let (mut steps, mut error) = (Vec::new(), None);
    for (number, (text, action)) in (1..).zip(script.actions.iter().zip(&actions)) {
        let mut step = json!({"action": text, "at_ms": player.time()});
        let done = player.step(number, action, &script.frames);
        match done {
            Ok(did) => step["did"] = did,
            Err(reason) => {
                error = Some(format!("step {number} ({text}): {reason}"));
                step["error"] = json!(reason);
            }
        }
        steps.push(step);
        if error.is_some() {
            break;
        }
    }
    // The last answer's exit plays out, so the last frame shows where the script ended.
    while !player.session.is_open() && !player.session.is_over() {
        player.advance(player.session.now + MOVE_MS)?;
    }
    player.shoot("end")?;
    let (frames, animation) = player.recorder.finish()?;
    let session = player.session;
    let answers: Vec<Value> = session.answers.iter().cloned().map(from_first_step).collect();
    Ok(json!({
        "error": error,
        "touch": script.touch,
        "steps": steps,
        "events": session.events.iter().cloned().map(from_first_step).collect::<Vec<_>>(),
        "answers": answers,
        "final_answer": answers.last(),
        "open_at_end": session.is_open().then_some(&session.form.name),
        "frames": frames,
        "animation": animation,
    }))
}

/// `event` with its time counted from the first step, as the report counts.
fn from_first_step(mut event: Value) -> Value {
    let at = event["at_ms"].as_u64().unwrap_or_default();
    event["at_ms"] = json!(at.saturating_sub(Client::SETTLE_MS));
    event
}

struct Player<'a> {
    session: Session<'a>,
    recorder: Recorder,
    /// When the next animation picture is due.
    next_film: Option<u64>,
}

impl Player<'_> {
    /// Milliseconds since the first step.
    fn time(&self) -> u64 {
        self.session.now - Client::SETTLE_MS
    }

    fn shoot(&mut self, label: &str) -> Result<(), String> {
        let picture = self.session.picture()?;
        self.recorder.save(&picture, label, self.time())
    }

    fn film(&mut self) -> Result<(), String> {
        if let (Some(due), Some(step)) = (self.next_film, self.recorder.step_ms())
            && due <= self.session.now
        {
            let picture = self.session.picture()?;
            self.recorder.film(&picture);
            self.next_film = Some(due + step);
        }
        Ok(())
    }

    fn advance(&mut self, until: u64) -> Result<(), String> {
        while self.session.now < until {
            self.session.advance(self.next_film.map_or(until, |due| due.min(until)))?;
            self.film()?;
        }
        Ok(())
    }

    /// Saves a frame at each of `frames` after `start`, and lifts the press at `lift`.
    fn play(&mut self, start: u64, frames: &[u64], lift: Option<u64>, label: &str) -> Result<(), String> {
        let frames = frames.iter().map(|at| (start + at, false));
        // A frame due at the lift shows the moment before it.
        let mut times: Vec<(u64, bool)> = frames.chain(lift.map(|at| (start + at, true))).collect();
        times.sort_unstable();
        for (at, lifts) in times {
            self.advance(at)?;
            if lifts { self.session.release()? } else { self.shoot(label)? }
        }
        Ok(())
    }

    /// Lets an answered form leave and the next one open before input goes on.
    fn wait_for_form(&mut self) -> Result<(), String> {
        let limit = self.session.now + FORM_WAIT_MS;
        while !self.session.is_open() {
            if self.session.is_over() || self.session.now >= limit {
                return Err("no form is open; list what an answer opens under \"next\"".into());
            }
            self.advance(self.session.now + MOVE_MS)?;
        }
        Ok(())
    }

    fn aim(&self, target: &str) -> Result<target::Aim, String> {
        target::aim(self.session.client, self.session.form, target)
    }

    fn step(&mut self, number: usize, action: &Action, frames: &[u64]) -> Result<Value, String> {
        if !matches!(action, Action::Wait(_) | Action::Frame(_)) {
            self.wait_for_form()?;
        }
        let start = self.session.now;
        let label = |what: &str| format!("{number}-{what}");
        Ok(match action {
            Action::Tap { at, hold_ms } => {
                let aim = self.aim(at)?;
                let before = target::checked(self.session.client);
                self.session.press(aim.at)?;
                self.play(start, frames, Some(*hold_ms), &label("tap"))?;
                let after = target::checked(self.session.client);
                json!({"at": aim.at, "control": aim.control, "checked_before": before, "checked_after": after})
            }
            Action::Scroll { lines, at } => {
                let at = match at {
                    Some(target) => self.aim(target)?.at,
                    None => self.session.client.gui().ok_or("no form on screen")?.0.map(|side| side / 2.0),
                };
                self.session.scroll(at, *lines)?;
                self.play(start, frames, None, &label("scroll"))?;
                json!({"at": at})
            }
            Action::Drag { by, from, ms } => {
                let aim = self.aim(from)?;
                self.session.press(aim.at)?;
                let moves = (ms / MOVE_MS).max(1);
                for part in 1..=moves {
                    let share = part as f64 / moves as f64;
                    self.session.drag_to([aim.at[0] + by[0] * share, aim.at[1] + by[1] * share]);
                    self.advance(start + ms * part / moves)?;
                    if part == moves.div_ceil(2) {
                        self.shoot(&label("drag"))?;
                    }
                }
                self.session.release()?;
                self.play(self.session.now, frames, None, &label("drag"))?;
                json!({"at": aim.at, "control": aim.control})
            }
            Action::Wait(ms) => {
                self.advance(start + ms)?;
                Value::Null
            }
            Action::Type(text) => {
                for letter in text.chars() {
                    self.session.key(KeyboardKey::Unidentified, Some(letter.to_string()))?;
                }
                self.shoot(&label("type"))?;
                Value::Null
            }
            Action::Key(name) => {
                self.session.key(key(name)?, None)?;
                self.play(start, frames, None, &label(name))?;
                Value::Null
            }
            Action::Frame(name) => {
                self.shoot(name)?;
                Value::Null
            }
        })
    }
}

fn key(name: &str) -> Result<KeyboardKey, String> {
    const KEYS: [(&str, KeyboardKey); 8] = [
        ("esc", KeyboardKey::Escape),
        ("enter", KeyboardKey::Enter),
        ("tab", KeyboardKey::Tab),
        ("up", KeyboardKey::ArrowUp),
        ("down", KeyboardKey::ArrowDown),
        ("left", KeyboardKey::ArrowLeft),
        ("right", KeyboardKey::ArrowRight),
        ("backspace", KeyboardKey::Backspace),
    ];
    KEYS.iter()
        .find(|(known, _)| *known == name)
        .map(|(_, key)| *key)
        .ok_or_else(|| format!("unknown key {name:?}; known: {}", KEYS.map(|(known, _)| known).join(", ")))
}
