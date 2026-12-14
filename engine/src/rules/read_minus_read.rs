//! The `read-minus-read-texture` rule: such bindings are pointed at a magenta/black checker.

use serde_json::Value;

use super::{Hit, READ_MINUS_READ};
use crate::packs::Pack;

const CHECKER: &str = "textures/ui/jsonui_render/missing";

pub fn apply(packs: &mut [Pack]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for pack in packs {
        let before = hits.len();
        for (file, bytes) in pack.files.iter_mut().filter(|(path, _)| path.ends_with(".json")) {
            if !contains(bytes, b"#texture") {
                continue;
            }
            let Ok(mut json) = pack_json::parse_jsonc::<Value>(bytes) else { continue };
            let mut found = Vec::new();
            rewrite(&mut json, &mut found);
            if !found.is_empty() {
                *bytes = json.to_string().into_bytes();
                hits.extend(found.into_iter().map(|detail| Hit {
                    rule: READ_MINUS_READ.id,
                    pack: pack.name.clone(),
                    file: file.clone(),
                    detail,
                }));
            }
        }
        if hits.len() > before {
            pack.files.insert(format!("{CHECKER}.png"), checker());
        }
    }
    hits
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

fn checker() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(16, 16, |x, y| {
        if (x < 8) == (y < 8) { image::Rgba([248, 0, 248, 255]) } else { image::Rgba([0, 0, 0, 255]) }
    });
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).expect("encode a 16x16 png");
    png.into_inner()
}

fn rewrite(json: &mut Value, found: &mut Vec<String>) {
    match json {
        Value::Object(map) => {
            if map.get("target_property_name").and_then(Value::as_str) == Some("#texture")
                && let Some(source) = map.get("source_property_name").and_then(Value::as_str)
                && let Some(read) = subtracted_read(source)
            {
                found.push(source.to_owned());
                // it still reads the same property, so the binding fires; '%.0s' adds nothing
                let checker = format!("('{CHECKER}' + ('%.0s' * #{read}))");
                map.insert("source_property_name".into(), checker.into());
            }
            map.values_mut().for_each(|v| rewrite(v, found));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| rewrite(v, found)),
        _ => {}
    }
}

/// The property `x` of `(... '%.Ns' * #x) - ('%.Ms' * #x)`: a `-` whose right side is a read, not a
/// literal.
fn subtracted_read(source: &str) -> Option<String> {
    let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    compact.match_indices(")-('%.").find_map(|(at, _)| {
        let (_, right) = compact[at..].split_once("s'*#")?;
        Some(right.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_read_minus_a_read_matches() {
        assert_eq!(subtracted_read("(('%.40s' * #form_text) - ('%.4s' * #form_text))").as_deref(), Some("form_text"));
        assert_eq!(subtracted_read("(('%.40s' * #form_text) - 'icon')"), None);
        assert_eq!(subtracted_read("#form_button_texture"), None);
    }

    #[test]
    fn rewrites_commented_files_and_leaves_text_alone() {
        let source = r##"{ // a comment
            "a": {"bindings": [{"source_property_name": "(('%.9s' * #t) - ('%.2s' * #t))", "target_property_name": "#texture"}]},
            "b": {"bindings": [{"source_property_name": "(('%.9s' * #t) - ('%.2s' * #t))", "target_property_name": "#text"}]}}"##;
        let mut packs =
            [Pack { name: "p".into(), files: [("ui/x.json".to_owned(), source.as_bytes().to_vec())].into() }];
        assert_eq!(apply(&mut packs).len(), 1);
        let text = String::from_utf8(packs[0].files["ui/x.json"].clone()).unwrap();
        assert_eq!(text.matches(CHECKER).count(), 1);
        assert!(packs[0].files.contains_key(&format!("{CHECKER}.png")));
    }
}
