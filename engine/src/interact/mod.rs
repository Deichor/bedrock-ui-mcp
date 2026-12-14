//! Taps and scrolls on an open form. Interface: `Action::parse` reads one script step, `run` plays a
//! script on a client whose form was just opened, writes the frames and returns what happened.
//!
//! Steps: `tap:TARGET` and `scroll:LINES@TARGET` (positive scrolls down); see target.rs for TARGET.

mod input;
mod target;

use std::path::Path;

use client_ui::ui_runtime::forms::engine_input::PointerButtons;
use serde_json::{Value, json};

use crate::client::Client;
use crate::forms::Form;

#[derive(Debug, PartialEq)]
pub enum Action {
    Tap(String),
    Scroll { lines: f32, at: String },
}

pub struct Options {
    /// Touch instead of mouse.
    pub touch: bool,
}

impl Action {
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || format!("action {text:?}: use tap:TARGET or scroll:LINES@TARGET");
        match text.split_once(':') {
            Some(("tap", target)) if !target.is_empty() => Ok(Self::Tap(target.into())),
            Some(("scroll", rest)) => {
                let (lines, at) = rest.split_once('@').ok_or_else(bad)?;
                Ok(Self::Scroll { lines: lines.parse().map_err(|_| bad())?, at: at.into() })
            }
            _ => Err(bad()),
        }
    }
}

/// Frames written so far, in order.
struct Frames<'a> {
    dir: &'a Path,
    files: Vec<Value>,
}

impl Frames<'_> {
    fn save(&mut self, client: &mut Client, label: &str, now: u64) -> Result<(), String> {
        let path = self.dir.join(format!("{:02}-{label}.png", self.files.len()));
        client.frame(now)?.save(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.files.push(json!({"at_ms": now, "label": label, "png": path}));
        Ok(())
    }
}

/// A tap is: down, held 80 ms, up; with frames during it and for 300 ms after.
pub fn run(
    client: &mut Client,
    form: &Form,
    script: &[Action],
    options: &Options,
    dir: &Path,
) -> Result<Value, String> {
    let mut frames = Frames { dir, files: Vec::new() };
    let _ = client.settled()?;
    let mut now = Client::SETTLE_MS;
    frames.save(client, "open", now)?;
    let mut steps = Vec::new();
    for (n, action) in script.iter().enumerate() {
        if !client.has_form() {
            steps.push(json!({"action": format!("{action:?}"), "skipped": "the form is closed"}));
            continue;
        }
        let n = n + 1;
        match action {
            Action::Scroll { lines, at } => {
                let point = target::point(client, form, at)?;
                client.wheel(point, *lines, now);
                for _ in 0..4 {
                    now += 50;
                    frames.save(client, &format!("{n}-scroll"), now)?;
                }
                steps.push(json!({"action": "scroll", "target": at, "lines": lines, "at": point}));
            }
            Action::Tap(at) => {
                let point = target::point(client, form, at)?;
                let before = target::checked(client);
                let down = PointerButtons { pressed: true, released: false, held: true };
                client.pointer(point, down, vec![true], options.touch, now);
                let sent_on_down = client.take_answers();
                frames.save(client, &format!("{n}-down"), now)?;
                for _ in 0..4 {
                    now += 20;
                    let held = PointerButtons { pressed: false, released: false, held: true };
                    client.pointer(point, held, Vec::new(), options.touch, now);
                    frames.save(client, &format!("{n}-held"), now)?;
                }
                let up = PointerButtons { pressed: false, released: true, held: false };
                client.pointer(point, up, vec![false], options.touch, now);
                let sent_on_up = client.take_answers();
                for after in [0, 50, 100, 150, 300] {
                    if client.has_form() {
                        frames.save(client, &format!("{n}-up"), now + after)?;
                    }
                }
                now += 300;
                steps.push(json!({
                    "action": "tap", "target": at, "at": point,
                    "sent_on_down": sent_on_down, "sent_on_up": sent_on_up,
                    "form_open_after": client.has_form(),
                    "checked_before": before, "checked_after": target::checked(client),
                }));
            }
        }
    }
    Ok(json!({"steps": steps, "frames": frames.files}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_actions() {
        assert_eq!(Action::parse("tap:2"), Ok(Action::Tap("2".into())));
        assert_eq!(Action::parse("scroll:3@10,20"), Ok(Action::Scroll { lines: 3.0, at: "10,20".into() }));
        for bad in ["tap", "tap:", "scroll:3", "scroll:x@1", "jump:1"] {
            assert!(Action::parse(bad).is_err(), "{bad}");
        }
    }
}
