//! What a drawn form contains, as JSON. Positions are in GUI px, `[x, y, width, height]`.

use std::collections::BTreeMap;

use client_ui::ui_runtime::presentation::forms::pack_harness;
use json_ui::HitKind;
use serde_json::{Value, json};

use crate::client::Client;
use crate::forms::Form;
use crate::rules::{Hit, Rules};
use crate::screen::Screen;

/// Two decimals are plenty and keep the report short.
fn round(v: impl Into<f64>) -> f64 {
    (v.into() * 100.0).round() / 100.0
}

pub fn form(client: &Client, form: &Form, screen: &Screen, rules: &Rules, hits: &[Hit]) -> Value {
    let gui = client.gui();
    let hits: Vec<Value> =
        hits.iter().map(|h| json!({"rule": h.rule, "pack": h.pack, "file": h.file, "detail": h.detail})).collect();
    json!({
        "form": form.name,
        "kind": form.kind.name(),
        "screen": {
            "name": screen.name,
            "pixels": screen.pixels,
            "gui_size": gui.map(|g| g.0.map(round)),
            "gui_scale": gui.map(|g| round(g.1)),
        },
        "rules": {"on": rules.ids(), "hits": hits},
        "controls": controls(client),
        "textures": textures(client),
        "texts": texts(client),
        "tappable": tappable(client, form),
    })
}

fn controls(client: &Client) -> Value {
    let Some(engine) = client.presentation.form_engine() else { return Value::Null };
    let (bound, drawn) = engine.form_node_count();
    json!({"bound": bound, "drawn": drawn})
}

fn textures(client: &Client) -> Value {
    let Some(engine) = client.presentation.form_engine() else { return Value::Null };
    let (drawn, missing) = engine.drawn_sprites();
    json!({"drawn": drawn.len(), "missing": missing})
}

/// Every drawn label: its text, its box and each line's ink top and bottom.
fn texts(client: &Client) -> Vec<Value> {
    let px = client.gui().map_or(1.0, |g| g.1);
    let mut out = Vec::new();
    for node in pack_harness::menu_nodes(&client.presentation) {
        let ui::UiVisual::Text { layout, .. } = node.visual() else { continue };
        let text: String = layout.glyphs().iter().map(|g| g.codepoint).collect();
        let (min, max) = (node.bounds().min(), node.bounds().max());
        let rect = [min.x(), min.y(), max.x() - min.x(), max.y() - min.y()];
        let mut lines: BTreeMap<u16, [f32; 2]> = BTreeMap::new();
        for g in layout.glyphs() {
            let ink = lines.entry(g.line).or_insert([f32::MAX, f32::MIN]);
            ink[0] = ink[0].min(g.bounds_64[1] as f32 / 64.0 / px);
            ink[1] = ink[1].max(g.bounds_64[3] as f32 / 64.0 / px);
        }
        out.push(json!({
            "text": text,
            "box": rect.map(|v| round(v / px)),
            "lines": layout.line_count(),
            "line_ink": lines.values().map(|ink| ink.map(round)).collect::<Vec<_>>(),
        }));
    }
    out
}

/// The controls that take the pointer. `index` is the place in the form's buttons or elements.
fn tappable(client: &Client, form: &Form) -> Vec<Value> {
    let Some(frame) = client.layout() else { return Vec::new() };
    let at = |list: &[String], index: Option<usize>| index.and_then(|i| list.get(i)).cloned();
    frame
        .hits
        .iter()
        .filter(|h| !matches!(h.kind, HitKind::Panel | HitKind::Modal) && h.rect.w > 0.0 && h.rect.h > 0.0)
        .map(|h| {
            let rect = [h.rect.x, h.rect.y, h.rect.w, h.rect.h];
            json!({
                "name": h.name,
                "kind": format!("{:?}", h.kind),
                "box": rect.map(round),
                "index": h.collection_index,
                "id": at(&form.ids, h.collection_index),
                "label": at(&form.labels, h.collection_index),
                "checked": h.checked,
                "enabled": h.enabled,
            })
        })
        .collect()
}
