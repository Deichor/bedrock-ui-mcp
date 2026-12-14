//! How long an answered form stays drawn, and how its screen moves meanwhile: the client plays
//! `screen.exit_pop` and keeps the screen until the first animation chain ends with `screen.exit_end`.

use json_ui::{AnimGraph, AnimKind, Catalog, Context, ResolvedControl};
use serde::Deserialize;

const EXIT: &str = "screen.exit_pop";
const EXIT_END: &str = "screen.exit_end";
const ENTER: &str = "screen.entrance_push";
const SCREEN: &str = "server_form.third_party_server_screen";
/// More links than a real chain has, against cycles.
const MAX_LINKS: usize = 64;

/// The screen-wide alpha and offset animations of one screen event.
#[derive(Clone, Debug, Default)]
pub struct Motion {
    graphs: Vec<AnimGraph>,
    event: &'static str,
}

/// One moment of a [`Motion`]: alpha, and an offset as a share of the screen plus GUI pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub alpha: f32,
    pub share: [f32; 2],
    pub offset: [f32; 2],
}

impl Pose {
    pub const REST: Self = Self { alpha: 1.0, share: [0.0; 2], offset: [0.0; 2] };
}

fn graph(control: &ResolvedControl) -> Option<AnimGraph> {
    AnimGraph::deserialize(control.properties.get("anim_graph")?).ok()
}

fn hidden(control: &ResolvedControl) -> bool {
    control.properties.get("visible") == Some(&serde_json::Value::Bool(false))
}

/// Seconds from the exit's start to the earliest `screen.exit_end` of `graph`.
fn exit_seconds(graph: &AnimGraph) -> Option<f32> {
    let chain = |head: usize| {
        let mut node = graph.nodes.get(head)?;
        if node.play_event.as_deref() != Some(EXIT) {
            return None;
        }
        let mut seconds = 0.0;
        for _ in 0..MAX_LINKS {
            seconds += node.duration.max(0.0);
            match node.next {
                Some(next) => node = graph.nodes.get(next)?,
                None => return (node.end_event.as_deref() == Some(EXIT_END)).then_some(seconds),
            }
        }
        None
    };
    graph.heads.iter().filter_map(|head| chain(*head)).min_by(f32::total_cmp)
}

fn earliest(control: &ResolvedControl) -> Option<f32> {
    if hidden(control) {
        return None;
    }
    let own = graph(control).as_ref().and_then(exit_seconds);
    own.into_iter().chain(control.children.iter().filter_map(earliest)).min_by(f32::total_cmp)
}

/// The control that carries the screen's own animations, around every form.
fn screen_matrix(control: &ResolvedControl) -> Option<&ResolvedControl> {
    if control.name == "safezone_screen_matrix" {
        return Some(control);
    }
    control.children.iter().find_map(screen_matrix)
}

/// What the form screen itself plays when a form leaves and when one arrives.
pub struct ScreenMotions {
    pub exit: Motion,
    pub enter: Motion,
    exit_seconds: Option<f32>,
}

impl ScreenMotions {
    pub fn read(catalog: &Catalog, context: &Context) -> Self {
        let screen = json_ui::resolve(catalog, SCREEN, context).control;
        let graphs: Vec<AnimGraph> = screen.as_ref().and_then(screen_matrix).and_then(graph).into_iter().collect();
        Self {
            exit: Motion { graphs: graphs.clone(), event: EXIT },
            enter: Motion { graphs, event: ENTER },
            exit_seconds: screen.as_ref().and_then(earliest),
        }
    }

    /// Milliseconds an answered form with the bound tree `form` stays drawn, `None` for not at all.
    pub fn exit_ms(&self, form: &ResolvedControl) -> Option<u64> {
        self.exit_seconds
            .into_iter()
            .chain(earliest(form))
            .min_by(f32::total_cmp)
            .map(|seconds| (seconds * 1000.0).round() as u64)
    }
}

impl Motion {
    /// The pose `ms` after the event.
    pub fn at(&self, ms: u64) -> Pose {
        let mut pose = Pose::REST;
        let heads = self.graphs.iter().flat_map(|graph| graph.heads.iter().map(move |h| &graph.nodes[*h]));
        for node in heads.filter(|node| node.play_event.as_deref() == Some(self.event)) {
            let t = if node.duration <= 0.0 { 1.0 } else { (ms as f32 / 1000.0 / node.duration).min(1.0) };
            match node.kind {
                AnimKind::Alpha => pose.alpha = node.easing.apply(node.from[0], node.to[0], t),
                AnimKind::Offset => {
                    for axis in 0..2 {
                        let (from, to) = (length(&node.from_expr, axis), length(&node.to_expr, axis));
                        pose.share[axis] = node.easing.apply(from[0], to[0], t);
                        pose.offset[axis] = node.easing.apply(from[1], to[1], t);
                    }
                }
                _ => {}
            }
        }
        pose
    }
}

/// `[share of the screen, pixels]` of one axis of an offset such as `["25%", 0]`.
fn length(value: &serde_json::Value, axis: usize) -> [f32; 2] {
    match value.get(axis) {
        Some(serde_json::Value::Number(number)) => [0.0, number.as_f64().unwrap_or(0.0) as f32],
        Some(serde_json::Value::String(text)) => {
            let text = text.trim();
            match text.strip_suffix('%') {
                Some(percent) => [percent.trim().parse::<f32>().unwrap_or(0.0) / 100.0, 0.0],
                None => [0.0, text.trim_end_matches("px").trim().parse().unwrap_or(0.0)],
            }
        }
        _ => [0.0; 2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use json_ui::AnimNode;
    use serde_json::json;

    fn node(value: serde_json::Value, next: Option<usize>) -> AnimNode {
        let mut node = AnimNode::parse(value.as_object().unwrap()).unwrap();
        node.next = next;
        node
    }

    fn control(graph: Option<AnimGraph>, visible: bool, children: Vec<ResolvedControl>) -> ResolvedControl {
        let mut properties = vec![("visible".to_owned(), json!(visible))];
        properties.extend(graph.map(|graph| ("anim_graph".to_owned(), serde_json::to_value(graph).unwrap())));
        ResolvedControl {
            name: "c".into(),
            control_type: Some("panel".into()),
            base: None,
            unresolved_base: None,
            properties: properties.into_iter().collect(),
            children,
            factory: None,
        }
    }

    fn hold(seconds: f64) -> AnimGraph {
        let hold = json!({"anim_type": "offset", "duration": seconds, "from": [0, 0], "to": [0, 0],
            "play_event": "screen.exit_pop", "end_event": "screen.exit_end"});
        AnimGraph { nodes: vec![node(hold, None)], heads: vec![0] }
    }

    #[test]
    fn the_first_visible_chain_ends_the_exit() {
        let tree = control(
            None,
            true,
            vec![
                control(Some(hold(0.4)), true, vec![]),
                control(Some(hold(0.15)), true, vec![]),
                control(Some(hold(0.01)), false, vec![]),
            ],
        );
        assert_eq!(earliest(&tree), Some(0.15));
        assert_eq!(earliest(&control(None, true, vec![])), None);
    }

    #[test]
    fn a_chain_lasts_as_long_as_its_links() {
        let wait = json!({"anim_type": "wait", "duration": 0.1, "play_event": "screen.exit_pop"});
        let fade = json!({"anim_type": "alpha", "duration": 0.2, "from": 1, "to": 0, "end_event": "screen.exit_end"});
        let graph = AnimGraph { nodes: vec![node(wait, Some(1)), node(fade, None)], heads: vec![0] };
        assert!((exit_seconds(&graph).unwrap() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn lengths_read_percent_and_pixels() {
        assert_eq!(length(&json!(["25%", -4]), 0), [0.25, 0.0]);
        assert_eq!(length(&json!(["25%", -4]), 1), [0.0, -4.0]);
    }
}
