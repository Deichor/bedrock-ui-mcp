//! The controls packs define: listing them, drawing one alone, and what the engine skipped in a pack.

use std::path::Path;

use json_ui::Catalog;
use serde_json::{Value, json};

use crate::packs::Pack;

fn ui_files(pack: &Pack) -> impl Iterator<Item = (&str, &[u8])> {
    pack.files.iter().filter(|(path, _)| path.ends_with(".json")).map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
}

fn vanilla() -> Result<Catalog, String> {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let ui = local.join(assets::vanilla_source().installed_pack_dir("resource_pack")).join("ui");
    Catalog::load_dir(&ui).map_err(|e| format!("vanilla UI files: {e}"))
}

/// The vanilla UI with the packs on top, as the client merges them.
pub struct Controls {
    catalog: Catalog,
    /// `namespace.name` of everything the packs define or change.
    own: Vec<String>,
    /// Pack files that were skipped or are broken.
    pub notes: Vec<String>,
}

impl Controls {
    pub fn load(packs: &[Pack]) -> Result<Self, String> {
        let mut catalog = vanilla()?;
        let mut own = Vec::new();
        let mut notes = Vec::new();
        for pack in packs {
            let before = catalog.diagnostics().len();
            catalog.apply_pack(ui_files(pack).filter(|(path, _)| path.starts_with("ui/")));
            notes.extend(catalog.diagnostics()[before..].iter().map(|note| format!("{}: {note}", pack.name)));
            own.extend(catalog.overlay_controls(ui_files(pack)).iter().map(ToString::to_string));
        }
        own.sort();
        own.dedup();
        Ok(Self { catalog, own, notes })
    }

    /// `{name, type, base}` of the packs' controls, or of every control, whose name contains `filter`.
    pub fn list(&self, filter: &str, vanilla_too: bool) -> Vec<Value> {
        let all = self.catalog.controls().map(|c| format!("{}.{}", c.owner_ns, c.name));
        let names: Vec<String> = if vanilla_too { all.collect() } else { self.own.clone() };
        names
            .iter()
            .filter(|name| name.contains(filter))
            .map(|name| json!({"name": name, "type": self.type_of(name), "base": self.raw(name).and_then(|c| c.base.clone())}))
            .collect()
    }

    fn raw(&self, name: &str) -> Option<&json_ui::RawControl> {
        let (namespace, name) = name.split_once('.')?;
        self.catalog.lookup(namespace, name)
    }

    /// The control's own type, or the one it inherits.
    fn type_of(&self, name: &str) -> Option<String> {
        let mut name = name.to_owned();
        for _ in 0..32 {
            let control = self.raw(&name)?;
            if let Some(kind) = control.props.get("type").and_then(Value::as_str) {
                return Some(kind.to_owned());
            }
            let base = control.base.as_deref()?;
            name = if base.contains('.') { base.to_owned() } else { format!("{}.{base}", control.owner_ns) };
        }
        None
    }

    /// A pack to put on top, which makes every form draw only `control`, with `props` (its size,
    /// `$variables`, ...) set on it.
    pub fn stage(&self, control: &str, props: &Value) -> Result<Pack, String> {
        if self.raw(control).is_none() {
            return Err(format!("no control {control:?}; names are namespace.control"));
        }
        let ui = json!({"namespace": "server_form", "main_screen_content": {
            "type": "panel", "size": ["100%", "100%"], "controls": [{format!("subject@{control}"): props}],
        }});
        let files = [("ui/server_form.json".to_owned(), ui.to_string().into_bytes())].into();
        Ok(Pack { name: "one control".into(), files })
    }
}
