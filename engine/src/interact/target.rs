//! What a step points at: `x,y` in GUI px, an element id from the form file, an index into the
//! form's buttons or elements, a button's exact text, a control's name, or any text on screen.

use std::collections::{BTreeMap, BTreeSet};

use client_ui::ui_runtime::presentation::forms::pack_harness;
use json_ui::{HitKind, HitRegion};

use crate::client::Client;
use crate::forms::{Form, Kind};

/// The two buttons of a modal form, in wire order.
const MODAL_BUTTONS: [&str; 2] = ["popup_dialog.left_button", "popup_dialog.rightcancel_button"];

/// The GUI point to press and the name of the control there.
#[derive(Debug)]
pub struct Aim {
    pub at: [f64; 2],
    pub control: Option<String>,
}

fn point_text(target: &str) -> Option<[f64; 2]> {
    let (x, y) = target.split_once(',')?;
    Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
}

fn index(form: &Form, target: &str) -> Option<usize> {
    let by_id = form.ids.iter().position(|id| id == target);
    let by_index = || target.parse().ok().filter(|i| *i < form.labels.len());
    let by_text = || form.labels.iter().position(|label| label == target);
    by_id.or_else(by_index).or_else(by_text)
}

fn takes_presses(hit: &HitRegion) -> bool {
    let kind = matches!(
        hit.kind,
        HitKind::Button | HitKind::Toggle | HitKind::Dropdown | HitKind::EditBox | HitKind::Slider
    );
    kind && hit.rect.w > 0.0 && hit.rect.h > 0.0
}

/// Where to press for `target`. A target under another control or outside its list is an error.
pub fn aim(client: &Client, form: &Form, target: &str) -> Result<Aim, String> {
    let frame = client.layout().ok_or("no form on screen")?;
    let top = |at| json_ui::hit_test(&frame.hits, at);
    let pressable: Vec<&HitRegion> = frame.hits.iter().filter(|hit| takes_presses(hit)).collect();
    let index = index(form, target);
    let hit = match index {
        _ if point_text(target).is_some() => None,
        Some(index) if form.kind == Kind::Modal => {
            let button = MODAL_BUTTONS.get(index);
            pressable.iter().find(|hit| hit.pressed.as_deref() == button.copied())
        }
        Some(index) => pressable
            .iter()
            .filter(|hit| hit.collection_index == Some(index))
            .max_by_key(|hit| (hit.layer, hit.order)),
        None => pressable.iter().find(|hit| hit.name == target || hit.control_name.as_deref() == Some(target)),
    };
    if let Some(hit) = hit {
        let at = [hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0];
        return match top(at) {
            Some(over) if over.key == hit.key => Ok(Aim { at, control: Some(hit.name.clone()) }),
            Some(over) => Err(format!("{target:?} is under {:?}", over.name)),
            None => Err(format!("{target:?} is scrolled out of view")),
        };
    }
    let at = point_text(target).or_else(|| text(client, target)).ok_or_else(|| {
        let drawn: BTreeSet<usize> = pressable.iter().filter_map(|hit| hit.collection_index).collect();
        format!(
            "nothing to press for {target:?}; on screen are the indices {drawn:?}. Use an id, an index, a text, a \
             control's name or x,y"
        )
    })?;
    Ok(Aim { at, control: top(at).map(|hit| hit.name.clone()) })
}

/// The middle of the visible label that reads `wanted`.
fn text(client: &Client, wanted: &str) -> Option<[f64; 2]> {
    let (_, scale) = client.gui()?;
    let nodes = pack_harness::menu_nodes(&client.presentation);
    let by_id: BTreeMap<_, _> = nodes.iter().map(|node| (node.id(), node)).collect();
    nodes.iter().find_map(|node| {
        let ui::UiVisual::Text { layout, .. } = node.visual() else { return None };
        let drawn: String = layout.glyphs().iter().map(|glyph| glyph.codepoint).collect();
        if drawn.trim() != wanted.trim() {
            return None;
        }
        let bounds = node.bounds();
        let (min, max) = (bounds.min(), bounds.max());
        let mut middle = [(min.x() + max.x()) / 2.0, (min.y() + max.y()) / 2.0];
        // Bounds are relative to the parent's corner; a clipping parent hides what leaves it.
        let mut parent = node.parent().and_then(|id| by_id.get(&id));
        while let Some(node) = parent {
            let (min, max) = (node.bounds().min(), node.bounds().max());
            let inside = (0.0..max.x() - min.x()).contains(&middle[0]) && (0.0..max.y() - min.y()).contains(&middle[1]);
            if node.clips_children() && !inside {
                return None;
            }
            middle = [middle[0] + min.x(), middle[1] + min.y()];
            parent = node.parent().and_then(|id| by_id.get(&id));
        }
        Some(middle.map(|side| f64::from(side / scale)))
    })
}

/// Indices of the elements whose toggle is on.
pub fn checked(client: &Client) -> BTreeSet<usize> {
    let Some(frame) = client.layout() else { return BTreeSet::new() };
    frame.hits.iter().filter(|h| h.checked == Some(true)).filter_map(|h| h.collection_index).collect()
}
