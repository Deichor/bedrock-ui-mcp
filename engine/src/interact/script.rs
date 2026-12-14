//! What a run does: the steps, when to save frames, and which form follows which answer.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::forms::Form;

/// How long a tap holds before it lifts.
const TAP_MS: u64 = 80;
const DRAG_MS: u64 = 200;

#[derive(Debug, PartialEq)]
pub enum Action {
    Tap {
        at: String,
        hold_ms: u64,
    },
    /// Wheel lines, positive down; the middle of the screen without a target.
    Scroll {
        lines: f32,
        at: Option<String>,
    },
    /// A press that moves by GUI px before it lifts: a slider, or a finger scrolling a list.
    Drag {
        by: [f64; 2],
        from: String,
        ms: u64,
    },
    Wait(u64),
    Type(String),
    Key(String),
    Frame(String),
}

impl Action {
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || {
            format!(
                "action {text:?}: use tap:TARGET, hold:MS@TARGET, scroll:LINES[@TARGET], drag:DX,DY@TARGET, wait:MS, \
                 type:TEXT, key:NAME, close or frame:NAME"
            )
        };
        let (verb, rest) = text.split_once(':').unwrap_or((text, ""));
        let aimed = || rest.split_once('@').filter(|(_, at)| !at.is_empty()).ok_or_else(bad);
        Ok(match verb {
            "close" if rest.is_empty() => Self::Key("esc".into()),
            _ if rest.is_empty() => return Err(bad()),
            "tap" => Self::Tap { at: rest.into(), hold_ms: TAP_MS },
            "hold" => {
                let (ms, at) = aimed()?;
                Self::Tap { at: at.into(), hold_ms: ms.parse().map_err(|_| bad())? }
            }
            "scroll" => {
                let (lines, at) = rest.split_once('@').map_or((rest, None), |(lines, at)| (lines, Some(at.to_owned())));
                Self::Scroll { lines: lines.parse().map_err(|_| bad())?, at }
            }
            "drag" => {
                let (by, from) = aimed()?;
                let (x, y) = by.split_once(',').ok_or_else(bad)?;
                let number = |text: &str| text.trim().parse().map_err(|_| bad());
                Self::Drag { by: [number(x)?, number(y)?], from: from.into(), ms: DRAG_MS }
            }
            "wait" => Self::Wait(rest.parse().map_err(|_| bad())?),
            "type" => Self::Type(rest.into()),
            "key" => Self::Key(rest.into()),
            "frame" => Self::Frame(rest.into()),
            _ => return Err(bad()),
        })
    }
}

/// A script file. Every field may be left out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Script {
    pub touch: bool,
    pub actions: Vec<String>,
    /// Milliseconds after the start of a tap, scroll, drag or key press to save a frame at.
    pub frames: Vec<u64>,
    pub animation: Option<Animation>,
    /// Form name -> what follows its answers; the first match wins.
    pub next: BTreeMap<String, Vec<Next>>,
    /// Milliseconds from an answer to the server's next form.
    pub server_delay_ms: u64,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            touch: false,
            actions: Vec::new(),
            frames: vec![0, 40, 80, 120, 160, 300],
            animation: None,
            next: BTreeMap::new(),
            server_delay_ms: 0,
        }
    }
}

impl Script {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read(path).map_err(|e| format!("script {}: {e}", path.display()))?;
        serde_json::from_slice(&text).map_err(|e| format!("script {}: {e}", path.display()))
    }
}

/// One GIF of the whole run.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Animation {
    pub fps: u32,
    /// Wider frames are scaled down to this.
    pub width: u32,
}

impl Default for Animation {
    fn default() -> Self {
        Self { fps: 25, width: 960 }
    }
}

/// What an answer opens. Every condition given must hold; with none, any answer matches.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Next {
    /// The whole answer: a button index, true or false, or a list.
    pub answer: Option<Value>,
    /// A custom form's element, by id or index, and the value it must have.
    pub element: Option<Element>,
    pub is: Option<Value>,
    /// The form was closed without an answer.
    pub closed: bool,
    /// The name of the form to open.
    pub open: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Element {
    Index(usize),
    Id(String),
}

impl Next {
    /// Whether `answer` to `form` (`None` for a closed form) opens this.
    pub fn matches(&self, answer: Option<&Value>, form: &Form) -> bool {
        let Some(answer) = answer else { return self.closed };
        if self.closed || self.answer.as_ref().is_some_and(|wanted| wanted != answer) {
            return false;
        }
        let index = match &self.element {
            None => return true,
            Some(Element::Index(index)) => Some(*index),
            Some(Element::Id(id)) => form.ids.iter().position(|known| known == id),
        };
        let value = index.and_then(|index| answer.get(index));
        value.is_some_and(|value| self.is.as_ref().is_none_or(|wanted| wanted == value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_actions() {
        let tap = |at: &str, hold_ms| Action::Tap { at: at.into(), hold_ms };
        assert_eq!(Action::parse("tap:2"), Ok(tap("2", 80)));
        assert_eq!(Action::parse("tap:10,20"), Ok(tap("10,20", 80)));
        assert_eq!(Action::parse("hold:300@trade"), Ok(tap("trade", 300)));
        assert_eq!(Action::parse("scroll:3@10,20"), Ok(Action::Scroll { lines: 3.0, at: Some("10,20".into()) }));
        assert_eq!(Action::parse("scroll:-2"), Ok(Action::Scroll { lines: -2.0, at: None }));
        assert_eq!(Action::parse("drag:0,-40@5,6"), Ok(Action::Drag { by: [0.0, -40.0], from: "5,6".into(), ms: 200 }));
        assert_eq!(Action::parse("type:a:b@c"), Ok(Action::Type("a:b@c".into())));
        assert_eq!(Action::parse("close"), Ok(Action::Key("esc".into())));
        for bad in ["tap", "tap:", "hold:2", "scroll:x@1", "drag:4@1", "wait:soon", "jump:1"] {
            assert!(Action::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_misspelled_field_is_an_error() {
        assert!(serde_json::from_value::<Script>(json!({"action": ["tap:1"]})).is_err());
    }

    #[test]
    fn answers_pick_the_next_form() {
        let form = br#"{"ids":["dark","loud"],"form":{"type":"custom_form","content":[{"text":"a"},{"text":"b"}]}}"#;
        let form = Form::parse("a", form).unwrap();
        let next = |value: Value| serde_json::from_value::<Next>(value).unwrap();
        let button = next(json!({"answer": 3, "open": "b"}));
        assert!(button.matches(Some(&json!(3)), &form) && !button.matches(Some(&json!(4)), &form));
        let element = next(json!({"element": "loud", "is": true, "open": "b"}));
        assert!(element.matches(Some(&json!([false, true])), &form));
        assert!(!element.matches(Some(&json!([true, false])), &form));
        assert!(!element.matches(None, &form));
        let closed = next(json!({"closed": true, "open": "b"}));
        assert!(closed.matches(None, &form) && !closed.matches(Some(&json!(3)), &form));
        assert!(next(json!({"open": "b"})).matches(Some(&json!([])), &form));
    }
}
