//! One player at a form, on a clock the script moves: when a press answers, how long the answered
//! form stays drawn, and when the next one opens.

use client_ui::ui_runtime::forms::LocalFormAction;
use image::RgbaImage;
use semantic_input::KeyboardKey;
use serde_json::{Value, json};

use super::exit::{Pose, ScreenMotions};
use super::input::{Input, Sent};
use crate::client::Client;
use crate::forms::Form;
use crate::rules::{self, Rules};

/// Longest gap between two drawn frames, so chained animations start on time.
const TICK_MS: u64 = 20;

/// What the client sent for one form.
pub struct Answer {
    pub form: String,
    at_ms: u64,
    sent: Sent,
    /// How long the form stays drawn after answering.
    drawn_for_ms: u64,
}

impl Answer {
    pub fn value(&self) -> Option<Value> {
        self.sent.json.as_deref().and_then(|text| serde_json::from_str(text).ok())
    }

    fn report(&self) -> Value {
        json!({
            "form": self.form, "at_ms": self.at_ms, "answer": self.value(), "raw": self.sent.json,
            "cancel_reason": self.sent.cancel_reason, "form_stays_drawn_ms": self.drawn_for_ms,
        })
    }
}

/// The form an answer opens, and the server's delay before it.
pub type Route<'a> = Box<dyn Fn(&Answer, &Form) -> Option<(u64, &'a Form)> + 'a>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Open,
    /// Answered, and drawn until `end`. Closing without an answer reaches the engine then.
    Leaving {
        start: u64,
        end: u64,
        closing: bool,
    },
    Closed,
}

pub struct Session<'a> {
    pub client: &'a mut Client,
    rules: &'a Rules,
    touch: bool,
    pub now: u64,
    pub form: &'a Form,
    opened: u64,
    state: State,
    motions: Option<ScreenMotions>,
    pointer: Option<[f64; 2]>,
    held: bool,
    last_input: u64,
    /// When the server's request for the next form arrives, and the form.
    next: Option<(u64, &'a Form)>,
    route: Route<'a>,
    /// Sounds, answers and forms opening and leaving, in order.
    pub events: Vec<Value>,
    pub answers: Vec<Value>,
}

impl<'a> Session<'a> {
    pub fn open(
        client: &'a mut Client,
        rules: &'a Rules,
        touch: bool,
        form: &'a Form,
        route: Route<'a>,
    ) -> Result<Self, String> {
        client.open(&form.json)?;
        let mut session = Self {
            client,
            rules,
            touch,
            now: 0,
            form,
            opened: 0,
            state: State::Open,
            motions: None,
            pointer: None,
            held: false,
            last_input: 0,
            next: None,
            route,
            events: Vec::new(),
            answers: Vec::new(),
        };
        session.draw()?;
        Ok(session)
    }

    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }

    /// Whether no form is drawn and none is coming.
    pub fn is_over(&self) -> bool {
        self.state == State::Closed && self.next.is_none()
    }

    fn leaves_at(&self) -> Option<u64> {
        match self.state {
            State::Leaving { end, .. } => Some(end),
            _ => None,
        }
    }

    fn opens_at(&self) -> Option<u64> {
        let (at, _) = self.next?;
        let waits = self.rules.on(&rules::NEXT_FORM_WAITS);
        Some(self.leaves_at().filter(|_| waits).map_or(at, |end| end.max(at)))
    }

    /// Builds the frame at the current time; animations start and end on built frames.
    fn draw(&mut self) -> Result<(), String> {
        self.client.build(self.now)?;
        if self.motions.is_none()
            && let Some((catalog, context, _)) = self.client.presentation.form_engine().and_then(|e| e.bound_form())
        {
            self.motions = Some(ScreenMotions::read(catalog, context));
        }
        Ok(())
    }

    /// Moves the clock to `until`; forms leave and open at their exact times on the way.
    pub fn advance(&mut self, until: u64) -> Result<(), String> {
        while self.now < until {
            let due = [self.leaves_at(), self.opens_at()].into_iter().flatten().filter(|at| *at > self.now);
            self.now = due.chain([self.now + TICK_MS, until]).min().unwrap_or(until);
            self.change_forms()?;
            self.input(Input::default())?;
            self.draw()?;
        }
        Ok(())
    }

    fn change_forms(&mut self) -> Result<(), String> {
        if self.leaves_at().is_some_and(|end| self.now >= end) {
            self.leave()?;
        }
        if self.opens_at().is_some_and(|at| self.now >= at)
            && let Some((_, form)) = self.next.take()
        {
            self.leave()?;
            self.client.open(&form.json)?;
            self.events.push(json!({"at_ms": self.now, "opened": form.name}));
            self.form = form;
            self.opened = self.now;
            self.motions = None;
            self.state = State::Open;
        }
        Ok(())
    }

    fn leave(&mut self) -> Result<(), String> {
        let State::Leaving { closing, .. } = self.state else { return Ok(()) };
        if closing {
            self.client.respond(LocalFormAction::Dismiss, self.now)?;
        }
        self.client.drop_answered(self.now);
        self.state = State::Closed;
        self.events.push(json!({"at_ms": self.now, "left": self.form.name}));
        Ok(())
    }

    /// Sends the answer, then starts the exit the client plays before the screen goes.
    fn answer(&mut self, answer: LocalFormAction) -> Result<(), String> {
        let closing = matches!(answer, LocalFormAction::Dismiss);
        let bound = self.client.presentation.form_engine().and_then(|engine| engine.bound_form());
        let hold = match (&self.motions, bound) {
            (Some(motions), Some((_, _, form))) if self.rules.on(&rules::EXIT_HOLD) => {
                motions.exit_ms(form).unwrap_or(0)
            }
            _ => 0,
        };
        let sent = if closing {
            // Cinnabar drops a closed form at once, so it hears of it when the exit ends.
            Sent { json: None, cancel_reason: Some("UserClosed".into()) }
        } else {
            self.client.respond(answer, self.now)?
        };
        if let Some(mut animator) = self.client.presentation.form_animator() {
            animator.fire("screen.exit_pop");
        }
        if !self.rules.on(&rules::PRESSED_FACE_STAYS) {
            self.client.runtime.server_forms_mut().engine_mut().cancel_pointer_input();
        }
        let answer = Answer { form: self.form.name.clone(), at_ms: self.now, sent, drawn_for_ms: hold };
        self.next = (self.route)(&answer, self.form).map(|(delay, form)| (self.now + delay, form));
        self.events.push(json!({"at_ms": self.now, "answered": answer.form, "answer": answer.value()}));
        self.answers.push(answer.report());
        self.state = State::Leaving { start: self.now, end: self.now + hold, closing };
        if hold == 0 { self.change_forms() } else { Ok(()) }
    }

    fn input(&mut self, input: Input) -> Result<(), String> {
        let blocked = match self.state {
            State::Open => false,
            State::Leaving { .. } => self.rules.on(&rules::EXIT_BLOCKS_INPUT),
            State::Closed => true,
        };
        if blocked {
            return Ok(());
        }
        let on_press = if self.touch { &rules::TOUCH_ANSWERS_ON_PRESS } else { &rules::ANSWER_ON_PRESS };
        let (sounds, answer) = self.client.input(Input {
            pointer: self.pointer,
            held: self.held,
            touch: self.touch,
            answer_on_press: self.rules.on(on_press),
            step_ms: self.now - self.last_input,
            now_ms: self.now,
            ..input
        });
        self.last_input = self.now;
        for sound in sounds {
            let (name, volume, pitch) = (sound.name, sound.volume, sound.pitch);
            self.events.push(json!({"at_ms": self.now, "sound": name, "volume": volume, "pitch": pitch}));
        }
        match answer {
            Some(answer) if self.is_open() => self.answer(answer),
            _ => Ok(()),
        }
    }

    pub fn press(&mut self, at: [f64; 2]) -> Result<(), String> {
        self.pointer = Some(at);
        if !self.touch {
            // The mouse is over a control before it presses it.
            self.input(Input::default())?;
        }
        self.held = true;
        self.input(Input { edge: Some(true), ..Input::default() })?;
        self.draw()
    }

    /// Where the held pointer is from the next `advance` on.
    pub fn drag_to(&mut self, at: [f64; 2]) {
        self.pointer = Some(at);
    }

    pub fn release(&mut self) -> Result<(), String> {
        self.held = false;
        self.input(Input { edge: Some(false), ..Input::default() })?;
        if self.touch {
            self.pointer = None;
        }
        self.draw()
    }

    pub fn scroll(&mut self, at: [f64; 2], lines: f32) -> Result<(), String> {
        self.pointer = Some(at);
        self.input(Input { wheel: lines, ..Input::default() })?;
        self.draw()
    }

    pub fn key(&mut self, key: KeyboardKey, text: Option<String>) -> Result<(), String> {
        self.input(Input { key: Some((key, text)), ..Input::default() })?;
        self.draw()
    }

    /// The screen now: the form where its screen's own animations put it, over the empty game.
    pub fn picture(&mut self) -> Result<RgbaImage, String> {
        let form = self.client.frame(self.now)?;
        let pose = match (&self.motions, self.state) {
            (Some(motions), State::Leaving { start, .. }) => motions.exit.at(self.now - start),
            (Some(motions), State::Open) => motions.enter.at(self.now - self.opened),
            _ => Pose::REST,
        };
        if pose == Pose::REST {
            return Ok(form);
        }
        let scale = self.client.gui().map_or(1.0, |(_, scale)| scale);
        let size = [form.width() as f32, form.height() as f32];
        let shift = [0, 1].map(|i| (pose.share[i] * size[i] + pose.offset[i] * scale).round() as i64);
        Ok(blend(&self.client.empty()?, &form, pose.alpha, shift))
    }
}

/// `form` moved by `shift` pixels and faded to `alpha` over `empty`.
fn blend(empty: &RgbaImage, form: &RgbaImage, alpha: f32, shift: [i64; 2]) -> RgbaImage {
    let alpha = alpha.clamp(0.0, 1.0);
    RgbaImage::from_fn(form.width(), form.height(), |x, y| {
        let under = empty.get_pixel(x, y);
        let from = [i64::from(x) - shift[0], i64::from(y) - shift[1]].map(u32::try_from);
        let [Ok(x), Ok(y)] = from else { return *under };
        let Some(over) = form.get_pixel_checked(x, y) else { return *under };
        image::Rgba(std::array::from_fn(|i| {
            let (a, b) = (f32::from(under[i]), f32::from(over[i]));
            (a + (b - a) * alpha).round() as u8
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_form_uncovers_the_game() {
        let empty = RgbaImage::from_pixel(2, 1, image::Rgba([0, 0, 0, 255]));
        let form = RgbaImage::from_pixel(2, 1, image::Rgba([200, 100, 0, 255]));
        let out = blend(&empty, &form, 0.5, [1, 0]);
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(1, 0).0, [100, 50, 0, 255]);
    }
}
