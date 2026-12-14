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
}

pub const READ_MINUS_READ: Rule = Rule {
    id: "read-minus-read-texture",
    what: "A #texture binding that subtracts one ('%.Ns' * #x) read from another draws the missing texture. \
           Subtracting a literal is fine.",
    evidence: "One in-game case (December 2026): every icon built this way was magenta and black, and drew once the \
               expression was changed. Text bindings of the same shape drew normally.",
};

pub const SMOOTH_FONT_SIZE: Rule = Rule {
    id: "smooth-font-size",
    what: "A pack's smooth font cell is 10.65 GUI px at scale 1 and its glyphs sit 0.6 GUI px left of the pen. \
           Without the rule: 10.2 and 0.",
    evidence: "Fitted to a 4K screenshot of a custom form (December 2026): text widths came within 1 %.",
};

pub const SMOOTH_LINE_PITCH: Rule = Rule {
    id: "smooth-line-pitch",
    what: "Smooth labels put their lines 13.3 GUI px x scale apart, with the first baseline 9.0 x scale down. \
           Cinnabar uses 12.0 and its own font's baseline.",
    evidence: "Measured in the same 4K screenshot: line positions matched within 1 px.",
};

pub const ALL: &[&Rule] = &[&READ_MINUS_READ, &SMOOTH_FONT_SIZE, &SMOOTH_LINE_PITCH];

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
            Some(first) if *first == "all" || first.starts_with('-') => ALL.iter().map(|r| r.id).collect(),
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
    json!({"rules": ALL.iter().map(|r| json!({"id": r.id, "what": r.what, "evidence": r.evidence})).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches() {
        assert_eq!(Rules::parse("all").unwrap().ids().len(), ALL.len());
        assert!(Rules::parse("none").unwrap().ids().is_empty());
        assert_eq!(Rules::parse("smooth-font-size").unwrap().ids(), ["smooth-font-size"]);
        assert!(!Rules::parse("-smooth-font-size").unwrap().on(&SMOOTH_FONT_SIZE));
        assert!(Rules::parse("-smooth-font-size").unwrap().on(&READ_MINUS_READ));
        assert!(Rules::parse("nope").is_err());
    }
}
