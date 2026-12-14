//! Pointer and wheel input into Cinnabar, and the answers the client sends back.

use client_ui::ui_runtime::flush_form_response;
use client_ui::ui_runtime::forms::engine_input::{self, EngineInput, PointerButtons};
use semantic_input::ScrollUnit;
use ui::UiPoint;

use crate::client::Client;

impl Client {
    /// One input frame with the pointer at GUI point `at`.
    pub fn pointer(&mut self, at: [f64; 2], pointer: PointerButtons, edges: Vec<bool>, touch: bool, now_ms: u64) {
        self.drive(at, pointer, edges, Vec::new(), touch, now_ms);
    }

    /// One mouse wheel step at `at`; positive scrolls down.
    pub fn wheel(&mut self, at: [f64; 2], lines: f32, now_ms: u64) {
        self.drive(at, PointerButtons::default(), Vec::new(), vec![(-lines, ScrollUnit::Line)], false, now_ms);
    }

    fn drive(
        &mut self,
        at: [f64; 2],
        pointer: PointerButtons,
        pointer_edges: Vec<bool>,
        wheel: Vec<(f32, ScrollUnit)>,
        touch: bool,
        now_ms: u64,
    ) {
        let Some(frame) = self.layout() else { return };
        let side = |i: usize| frame.origin[i] + at[i] as f32 * frame.scale;
        let input = EngineInput {
            cursor: UiPoint::new(side(0), side(1)).ok(),
            keys: &[],
            pointer,
            touch,
            pointer_edges,
            wheel,
            typed: Vec::new(),
            press_shortcuts: Vec::new(),
            menu_cancel: None,
            now: now_ms as f64 / 1000.0,
            animator: self.presentation.form_animator(),
        };
        engine_input::drive(&mut self.runtime, &frame, input);
    }

    /// Takes every answer the client queued, as the JSON text it would send.
    pub fn take_answers(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        let keep = |packet| {
            out.push(response_text(&format!("{packet:?}")));
            Ok(())
        };
        let _ = flush_form_response(&mut self.runtime, |_| false, keep);
        out
    }
}

/// The `json_response` (or cancel reason) out of a ModalFormResponse's debug text.
fn response_text(debug: &str) -> String {
    const START: &str = "json_response: Some(";
    if let Some(at) = debug.find(START) {
        let rest = &debug[at + START.len()..];
        if let Some(end) = rest.find("), form_cancel_reason") {
            return rest[..end].trim_matches('"').replace("\\n", "").replace("\\\"", "\"");
        }
    }
    if debug.contains("UserClosed") { "closed (cancel)".into() } else { debug.to_owned() }
}
