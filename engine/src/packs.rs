//! Resource packs read into memory, from a folder or a .mcpack/.zip.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use client_ui::ui_runtime::presentation::forms::ServerUiPack;

pub struct Pack {
    pub name: String,
    /// Pack-relative path with `/` separators -> bytes.
    pub files: BTreeMap<String, Vec<u8>>,
}

const KNOWN_FOLDERS: &[&str] = &["ui/", "textures/", "font/"];
const ENCRYPTED_MAGIC: [u8; 4] = [0xFC, 0xB9, 0xCF, 0x9B];

impl Pack {
    pub fn load(path: &Path) -> Result<Self, String> {
        let named = |e: String| format!("pack {}: {e}", path.display());
        if !path.exists() {
            return Err(named("no such file or folder".into()));
        }
        let files = if path.is_dir() { from_dir(path) } else { from_zip(path) }.map_err(named)?;
        let files = rooted(files).map_err(named)?;
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        Ok(Self { name, files })
    }
}

fn from_dir(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(relative) = path.strip_prefix(root) {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                files.insert(relative.to_string_lossy().replace('\\', "/"), bytes);
            }
        }
    }
    Ok(files)
}

fn from_zip(path: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a folder or a readable zip ({e})"))?;
    let mut files = BTreeMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_file() {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", entry.name()))?;
            files.insert(entry.name().replace('\\', "/"), bytes);
        }
    }
    Ok(files)
}

/// The files relative to the pack's own root, which may be one folder down.
fn rooted(files: BTreeMap<String, Vec<u8>>) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if files.get("contents.json").is_some_and(|b| b.get(4..8) == Some(ENCRYPTED_MAGIC.as_slice())) {
        return Err("the pack is encrypted".into());
    }
    let is_root = |prefix: &str| {
        files.contains_key(&format!("{prefix}manifest.json"))
            || files
                .keys()
                .filter_map(|k| k.strip_prefix(prefix))
                .any(|k| KNOWN_FOLDERS.iter().any(|f| k.starts_with(f)))
    };
    if is_root("") {
        return Ok(files);
    }
    let folders: BTreeSet<String> = files.keys().filter_map(|k| Some(format!("{}/", k.split_once('/')?.0))).collect();
    let roots: Vec<String> = folders.into_iter().filter(|f| is_root(f)).collect();
    match roots.as_slice() {
        [root] => {
            Ok(files.into_iter().filter_map(|(k, v)| Some((k.strip_prefix(root.as_str())?.to_owned(), v))).collect())
        }
        [] => Err("no manifest.json, ui, textures or font folder in it".into()),
        many => Err(format!("holds {} packs; pass them one by one", many.len())),
    }
}

/// The packs as the engine takes them, lowest first.
pub fn server_ui_pack(packs: &[Pack]) -> ServerUiPack {
    let mut all = ServerUiPack::default();
    let mut textures = BTreeMap::new();
    let mut declared = BTreeSet::new();
    for pack in packs {
        if let Some(defs) = pack.files.get("ui/_ui_defs.json")
            && let Ok(paths) = json_ui::Catalog::declared_paths(defs)
        {
            declared.extend(paths);
        }
        let ui = |path: &str| declared.contains(path) || (path.starts_with("ui/") && path.ends_with(".json"));
        all.ui_layers.push(pack.files.iter().filter(|(p, _)| ui(p)).map(|(p, b)| (p.clone(), b.clone())).collect());
        textures.extend(pack.files.iter().map(|(p, b)| (p.clone(), b.clone())));
    }
    all.textures = textures.into_iter().collect();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> BTreeMap<String, Vec<u8>> {
        names.iter().map(|n| ((*n).to_owned(), Vec::new())).collect()
    }

    #[test]
    fn finds_the_pack_root() {
        assert!(rooted(files(&["manifest.json", "ui/a.json"])).unwrap().contains_key("ui/a.json"));
        assert!(rooted(files(&["my pack/manifest.json", "my pack/ui/a.json"])).unwrap().contains_key("ui/a.json"));
        assert!(rooted(files(&["readme.txt"])).is_err());
        assert!(rooted(files(&["a/manifest.json", "b/manifest.json"])).is_err());
    }

    #[test]
    fn refuses_encrypted_packs() {
        let mut pack = files(&["manifest.json"]);
        pack.insert("contents.json".into(), [0, 0, 0, 0, 0xFC, 0xB9, 0xCF, 0x9B].to_vec());
        assert!(rooted(pack).unwrap_err().contains("encrypted"));
    }
}
