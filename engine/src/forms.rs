//! Form files: the JSON a server sends in a form request, or that JSON wrapped with element ids:
//! `{"form": {...}, "ids": ["play", "shop"]}`. Ids follow the order of `buttons` / `content`.

use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Action,
    Modal,
    Custom,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Modal => "modal",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug)]
pub struct Form {
    /// The file name without its extension.
    pub name: String,
    pub kind: Kind,
    /// The form request's JSON text.
    pub json: String,
    /// Optional names for the buttons or elements, in wire order.
    pub ids: Vec<String>,
    /// The buttons' or elements' texts, in wire order.
    pub labels: Vec<String>,
}

/// A form file's name, and the form or why it could not be read.
type Loaded = (String, Result<Form, String>);

impl Form {
    /// One form file, or every `*.json` of a folder in name order.
    pub fn load(path: &Path) -> Result<Vec<Loaded>, String> {
        let mut files: Vec<PathBuf> = if path.is_dir() {
            std::fs::read_dir(path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .filter_map(|e| Some(e.ok()?.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "json"))
                .collect()
        } else {
            vec![path.to_path_buf()]
        };
        files.sort();
        let read = |file: PathBuf| {
            let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let form = std::fs::read(&file).map_err(|e| e.to_string()).and_then(|text| Self::parse(&name, &text));
            (name, form.map_err(|e| format!("form {}: {e}", file.display())))
        };
        Ok(files.into_iter().map(read).collect())
    }

    pub fn parse(name: &str, text: &[u8]) -> Result<Self, String> {
        let mut root: Value = pack_json::parse_jsonc(text).map_err(|e| e.to_string())?;
        let ids: Vec<String> = match root.get("ids") {
            Some(ids) => serde_json::from_value(ids.clone()).map_err(|_| "\"ids\" must be a list of strings")?,
            None => Vec::new(),
        };
        let form = if root.get("form").is_some_and(Value::is_object) { root["form"].take() } else { root };
        let (kind, items) = match form.get("type").and_then(Value::as_str) {
            Some("form") => (Kind::Action, form.get("buttons").or(form.get("elements"))),
            Some("modal") => (Kind::Modal, None),
            Some("custom_form") => (Kind::Custom, form.get("content")),
            other => return Err(format!("\"type\" is {other:?}, want form, modal or custom_form")),
        };
        let text = |v: &Value| v.get("text").unwrap_or(v).as_str().unwrap_or_default().to_owned();
        let labels: Vec<String> = match kind {
            Kind::Modal => [&form["button1"], &form["button2"]].map(text).into(),
            _ => items.and_then(Value::as_array).into_iter().flatten().map(text).collect(),
        };
        if !ids.is_empty() && ids.len() != labels.len() {
            return Err(format!("{} ids for {} buttons or elements", ids.len(), labels.len()));
        }
        Ok(Self { name: name.to_owned(), kind, json: form.to_string(), ids, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_and_wrapped_forms() {
        let plain = Form::parse("a", br#"{"type":"form","title":"T","buttons":[{"text":"Play"}]}"#).unwrap();
        assert_eq!((plain.kind, plain.labels), (Kind::Action, vec!["Play".to_owned()]));
        let wrapped =
            br#"{"ids":["music"],"form":{"type":"custom_form","content":[{"type":"toggle","text":"Music"}]}}"#;
        let wrapped = Form::parse("b", wrapped).unwrap();
        assert_eq!((wrapped.kind, wrapped.ids), (Kind::Custom, vec!["music".to_owned()]));
        assert!(!wrapped.json.contains("ids"));
    }

    #[test]
    fn explains_bad_forms() {
        assert!(Form::parse("a", br#"{"buttons":[]}"#).unwrap_err().contains("type"));
        let extra_id = br#"{"ids":["x"],"form":{"type":"form","buttons":[]}}"#;
        assert!(Form::parse("a", extra_id).unwrap_err().contains("1 ids for 0"));
    }
}
