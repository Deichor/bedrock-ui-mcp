//! What a step points at: `x,y` in GUI px, an element id from the form file, an index into the
//! form's buttons or elements, or a button's exact text.

use std::collections::BTreeSet;

use json_ui::HitKind;

use crate::client::Client;
use crate::forms::Form;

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

/// The GUI point to press for `target`.
pub fn point(client: &Client, form: &Form, target: &str) -> Result<[f64; 2], String> {
    if let Some(point) = point_text(target) {
        return Ok(point);
    }
    let index = index(form, target).ok_or_else(|| {
        format!("no target {target:?}: use an id, an index below {}, a button text or x,y", form.labels.len())
    })?;
    let frame = client.layout().ok_or("no form on screen")?;
    let hit = frame
        .hits
        .iter()
        .filter(|h| h.collection_index == Some(index) && h.rect.w > 0.0 && h.rect.h > 0.0)
        .filter(|h| matches!(h.kind, HitKind::Button | HitKind::Toggle))
        .max_by_key(|h| (h.layer, h.order))
        .ok_or_else(|| format!("{target:?} (index {index}) has no button or toggle on screen"))?;
    Ok([hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0])
}

/// Indices of the elements whose toggle is on.
pub fn checked(client: &Client) -> BTreeSet<usize> {
    let Some(frame) = client.layout() else { return BTreeSet::new() };
    frame.hits.iter().filter(|h| h.checked == Some(true)).filter_map(|h| h.collection_index).collect()
}
