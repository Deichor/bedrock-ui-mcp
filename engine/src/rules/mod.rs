//! Retail rules: things the real client does that Cinnabar does not. Each is one `Rule` with its
//! evidence and can be switched off. To add one, write it here (or in a file beside this one),
//! list it in `ALL`, and ask `Rules::on` where it applies.

mod read_minus_read;

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::fonts::SmoothFont;
use crate::packs::Pack;

#[derive(Debug)]
pub struct Rule {
    pub id: &'static str,
    /// What the game does.
    pub what: &'static str,
    /// How we know.
    pub evidence: &'static str,
    /// Nobody has seen this in the game yet.
    pub assumed: bool,
    /// Part of `all`. A rule that is not has to be named.
    pub in_all: bool,
}

pub const READ_MINUS_READ: Rule = Rule {
    id: "read-minus-read-texture",
    what: "A #texture binding that subtracts one ('%.Ns' * #x) read from another draws the missing texture. \
           Subtracting a literal is fine.",
    evidence: "One in-game case (December 2026): every icon built this way was magenta and black, and drew once the \
               expression was changed. Text bindings of the same shape drew normally.",
    assumed: false,
    in_all: true,
};

pub const SMOOTH_FONT_SIZE: Rule = Rule {
    id: "smooth-font-size",
    what: "A pack's smooth font cell is 10.65 GUI px at scale 1 and its glyphs sit 0.6 GUI px left of the pen. \
           Without the rule: 10.2 and 0.",
    evidence: "Fitted to a 4K screenshot of a custom form (December 2026): text widths came within 1 %.",
    assumed: false,
    in_all: true,
};

pub const SMOOTH_LINE_PITCH: Rule = Rule {
    id: "smooth-line-pitch",
    what: "Smooth labels put their lines 13.3 GUI px x scale apart, with the first baseline 9.0 x scale down. \
           Cinnabar uses 12.0 and its own font's baseline.",
    evidence: "Measured in the same 4K screenshot: line positions matched within 1 px.",
    assumed: false,
    in_all: true,
};

pub const ANSWER_ON_PRESS: Rule = Rule {
    id: "answer-on-press",
    what: "A form button answers when the mouse button goes down. Cinnabar answers when it comes up.",
    evidence: "Seen in the game (December 2026): the form left while the mouse button was still held, for plain \
               buttons and for toggles mapped to the form's button press.",
    assumed: false,
    in_all: true,
};

pub const TOUCH_ANSWERS_ON_PRESS: Rule = Rule {
    id: "touch-answers-on-press",
    what: "A finger answers a form button when it lands. Without the rule it answers when it lifts, so that a drag \
           scrolls.",
    evidence: "Assumed: the mouse does it. Not tried on a phone, so it is left out of all.",
    assumed: true,
    in_all: false,
};

pub const EXIT_HOLD: Rule = Rule {
    id: "exit-hold",
    what: "An answered or closed form stays drawn until an animation started by screen.exit_pop ends with \
           screen.exit_end, and goes at once when there is none. Cinnabar keeps it for a fixed 250 ms.",
    evidence: "Seen in the game (December 2026): a form with such an animation stayed on screen long enough to show \
               its press, one without it went at once. The lengths were not timed frame by frame.",
    assumed: false,
    in_all: true,
};

pub const EXIT_BLOCKS_INPUT: Rule = Rule {
    id: "exit-blocks-input",
    what: "A form takes no input while it leaves, so its buttons stay as the answer left them.",
    evidence: "Assumed from published notes on how the engine closes a screen. Not tried in the game.",
    assumed: true,
    in_all: true,
};

pub const PRESSED_FACE_STAYS: Rule = Rule {
    id: "pressed-face-stays",
    what: "The pressed look of a plain button stays while the form leaves. Toggles keep their look either way.",
    evidence: "Assumed. The client may clear the press when the form starts to leave.",
    assumed: true,
    in_all: true,
};

pub const NEXT_FORM_WAITS: Rule = Rule {
    id: "next-form-waits",
    what: "A form the server sends while the last one is leaving opens when that one is gone.",
    evidence: "Assumed. In the game the next form came later by about as much as the exit was longer.",
    assumed: true,
    in_all: true,
};

pub const ALL: &[&Rule] = &[
    &READ_MINUS_READ,
    &SMOOTH_FONT_SIZE,
    &SMOOTH_LINE_PITCH,
    &ANSWER_ON_PRESS,
    &TOUCH_ANSWERS_ON_PRESS,
    &EXIT_HOLD,
    &EXIT_BLOCKS_INPUT,
    &PRESSED_FACE_STAYS,
    &NEXT_FORM_WAITS,
];

/// One place in a pack a rule changed.
pub struct Hit {
    pub rule: &'static str,
    pub pack: String,
    pub file: String,
    pub detail: String,
}

/// The rules in force.
pub struct Rules(BTreeSet<&'static str>);

impl Rules {
    /// `all`, `none`, a list to switch on (`a,b`) or a list to leave out of all (`-a,-b`).
    pub fn parse(text: &str) -> Result<Self, String> {
        let find = |id: &str| {
            ALL.iter().find(|r| r.id == id).map(|r| r.id).ok_or_else(|| {
                let known: Vec<_> = ALL.iter().map(|r| r.id).collect();
                format!("unknown rule {id:?}; known: {}", known.join(", "))
            })
        };
        let names: Vec<&str> = text.split(',').map(str::trim).filter(|n| !n.is_empty()).collect();
        let mut on: BTreeSet<&'static str> = match names.first() {
            Some(first) if *first == "all" || first.starts_with('-') => {
                ALL.iter().filter(|r| r.in_all).map(|r| r.id).collect()
            }
            _ => BTreeSet::new(),
        };
        for name in names.into_iter().filter(|n| *n != "all" && *n != "none") {
            match name.strip_prefix('-') {
                Some(off) => on.remove(find(off)?),
                None => on.insert(find(name)?),
            };
        }
        Ok(Self(on))
    }

    pub fn on(&self, rule: &Rule) -> bool {
        self.0.contains(rule.id)
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.0.iter().copied().collect()
    }

    /// Rules that rewrite what a pack says.
    pub fn apply_to_packs(&self, packs: &mut [Pack]) -> Vec<Hit> {
        if self.on(&READ_MINUS_READ) { read_minus_read::apply(packs) } else { Vec::new() }
    }

    /// Rules that live in our Cinnabar patches. Call before the first frame.
    pub fn apply_to_engine(&self) {
        if self.on(&SMOOTH_LINE_PITCH) {
            let _ = ui_engine::engine::text_paint::SMOOTH_LABEL_LINES.set([13.3, 9.0]);
        }
    }

    pub fn smooth_font(&self) -> SmoothFont {
        if self.on(&SMOOTH_FONT_SIZE) {
            SmoothFont { cell_gui: 10.65, pen_shift: 0.6 }
        } else {
            SmoothFont { cell_gui: 10.2, pen_shift: 0.0 }
        }
    }
}

pub fn list() -> Value {
    let one = |r: &&Rule| json!({"id": r.id, "what": r.what, "evidence": r.evidence, "assumed": r.assumed, "in_all": r.in_all});
    json!({"rules": ALL.iter().map(one).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches() {
        assert_eq!(Rules::parse("all").unwrap().ids().len(), ALL.iter().filter(|r| r.in_all).count());
        let with_touch = Rules::parse("all,touch-answers-on-press").unwrap();
        assert!(with_touch.on(&TOUCH_ANSWERS_ON_PRESS) && with_touch.on(&EXIT_HOLD));
        assert!(!Rules::parse("-exit-hold").unwrap().on(&TOUCH_ANSWERS_ON_PRESS));
        assert!(Rules::parse("none").unwrap().ids().is_empty());
        assert_eq!(Rules::parse("smooth-font-size").unwrap().ids(), ["smooth-font-size"]);
        assert!(!Rules::parse("-smooth-font-size").unwrap().on(&SMOOTH_FONT_SIZE));
        assert!(Rules::parse("-smooth-font-size").unwrap().on(&READ_MINUS_READ));
        assert!(Rules::parse("nope").is_err());
    }
}
