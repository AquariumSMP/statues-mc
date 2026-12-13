//! What is kept between sessions: JSON files in the user's data folder. Whatever is read back is
//! untrusted, and a file that cannot be understood is never written over.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::blocks::find;
use crate::color::Adjust;
use crate::model::Options;

pub const SETTINGS: &str = "settings.json";
pub const PALETTES: &str = "palettes.json";
pub const PROGRESS: &str = "progress.json";
const MAX_FILE: u64 = 1024 * 1024;
const MAX_NAME: usize = 60;

/// The work on one statue, by `geometry_key`.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Statue {
    /// Layers built, counting from 0 at the bottom.
    pub done: BTreeSet<u32>,
    /// The layer being built.
    pub layer: u32,
    /// Painted cells, by block id.
    pub paint: BTreeMap<String, Vec<[u32; 3]>>,
    /// Larger for the statue changed more recently.
    pub used: u64,
}

pub type Progress = BTreeMap<String, Statue>;

/// Writes the progress, forgetting the statues changed longest ago until it can be read back.
/// Returns how many were forgotten; `keep` is never one of them.
pub fn save_progress(path: &Path, progress: &mut Progress, keep: &str) -> io::Result<usize> {
    // Compact, unlike the other files: pretty printing takes a line per coordinate.
    let encode = |p: &Progress| serde_json::to_vec(p).map_err(io::Error::other);
    let fits = |json: &[u8]| json.len() as u64 <= MAX_FILE;
    if let Some(statue) = progress.get(keep)
        && !fits(&encode(&[(keep.to_owned(), statue.clone())].into())?)
    {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut forgotten = 0;
    let mut json = encode(progress)?;
    while !fits(&json) {
        let oldest = progress
            .iter()
            .filter(|(key, _)| *key != keep)
            .min_by_key(|(_, statue)| statue.used)
            .map(|(key, _)| key.clone());
        let Some(oldest) = oldest else { break };
        progress.remove(&oldest);
        forgotten += 1;
        json = encode(progress)?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::export::write_atomic(path, &json)?;
    Ok(forgotten)
}

/// `None` when the system gives no folder for the user's data.
pub fn dir() -> Option<PathBuf> {
    eframe::storage_dir("statues-mc")
}

pub enum Loaded<T> {
    Missing,
    Ok(T),
    /// Why, in Spanish. The file must be left as it is.
    Corrupt(String),
}

pub fn load_from<T: DeserializeOwned>(path: &Path) -> Loaded<T> {
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut bytes));
    match read {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Loaded::Missing,
        Err(_) => Loaded::Corrupt("no se puede leer".to_owned()),
        Ok(_) if bytes.len() as u64 > MAX_FILE => Loaded::Corrupt("es demasiado grande".to_owned()),
        Ok(_) => match serde_json::from_slice(&bytes) {
            Ok(value) => Loaded::Ok(value),
            Err(_) => Loaded::Corrupt("su contenido no es válido".to_owned()),
        },
    }
}

/// Atomic: a failed save leaves the previous file.
pub fn save_to<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    crate::export::write_atomic(path, &json)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Name of the Minecraft version; an unknown one means the latest.
    pub version: String,
    pub options: Options,
    pub adjust: Adjust,
    pub real_blocks: bool,
    pub last_user: String,
    /// Name of the active palette.
    pub palette: String,
    pub textures: bool,
    /// `(from, to)` block ids, applied in order.
    pub replacements: Vec<(String, String)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: String::new(),
            options: Options::default(),
            adjust: Adjust::default(),
            real_blocks: false,
            last_user: String::new(),
            palette: String::new(),
            textures: true,
            replacements: Vec::new(),
        }
    }
}

/// A named set of allowed blocks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Palette {
    pub name: String,
    pub blocks: Vec<&'static str>,
}

/// A palette as written in a file.
#[derive(Deserialize)]
pub struct RawPalette {
    name: String,
    blocks: Vec<String>,
}

/// A usable palette name: trimmed, short and not empty.
pub fn palette_name(name: &str) -> String {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    match name.trim() {
        "" => "Paleta".to_owned(),
        name => name.to_owned(),
    }
}

impl RawPalette {
    /// The palette and how many of its ids are not blocks we know.
    pub fn resolve(self) -> (Palette, usize) {
        let mut blocks = Vec::new();
        let mut unknown = 0;
        for id in &self.blocks {
            match find(id) {
                Some(block) if blocks.contains(&block.id) => {}
                Some(block) => blocks.push(block.id),
                None => unknown += 1,
            }
        }
        let palette = Palette {
            name: palette_name(&self.name),
            blocks,
        };
        (palette, unknown)
    }
}

#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("statues-mc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let dir = test_dir("config");
        let path = dir.join("p.json");
        assert!(matches!(load_from::<Settings>(&path), Loaded::Missing));
        let palette = Palette {
            name: "Mía".to_owned(),
            blocks: vec!["minecraft:stone", "minecraft:tuff"],
        };
        save_to(&path, &palette).unwrap();
        let Loaded::Ok(raw) = load_from::<RawPalette>(&path) else {
            panic!("not loaded");
        };
        assert_eq!(raw.resolve(), (palette, 0));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unknown_ids_are_counted_and_dropped() {
        let raw: RawPalette = serde_json::from_str(
            r#"{"name":"  ","blocks":["minecraft:stone","minecraft:tnt","x","minecraft:stone"]}"#,
        )
        .unwrap();
        let (palette, unknown) = raw.resolve();
        assert_eq!(unknown, 2);
        assert_eq!(palette.name, "Paleta");
        assert_eq!(palette.blocks, ["minecraft:stone"]);
        assert_eq!(palette_name(&"é".repeat(200)).chars().count(), MAX_NAME);
    }

    #[test]
    fn progress_is_pruned_to_what_can_be_read_back() {
        let dir = test_dir("prune");
        let path = dir.join(PROGRESS);
        let statue = |used, cells: u32| Statue {
            paint: [("minecraft:stone".to_owned(), vec![[100; 3]; cells as usize])].into(),
            used,
            ..Statue::default()
        };
        let mut progress: Progress = [
            ("old".to_owned(), statue(1, 30_000)),
            ("new".to_owned(), statue(3, 30_000)),
            ("current".to_owned(), statue(0, 30_000)),
        ]
        .into();
        assert_eq!(save_progress(&path, &mut progress, "current").unwrap(), 1);
        let Loaded::Ok(read) = load_from::<Progress>(&path) else {
            panic!("not loaded");
        };
        assert_eq!(read, progress);
        assert!(read.contains_key("current") && read.contains_key("new"));
        // One that cannot fit by itself costs nobody else theirs, nor the file.
        progress.insert("current".to_owned(), statue(9, 200_000));
        assert!(save_progress(&path, &mut progress, "current").is_err());
        assert_eq!(progress.len(), 2);
        assert!(matches!(load_from::<Progress>(&path), Loaded::Ok(p) if p == read));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bad_files_are_reported_as_corrupt() {
        let dir = test_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.json");
        for bytes in [
            &b"{"[..],
            b"[1]",
            br#"{"options":{"overlay":"Nueva"}}"#,
            &vec![b' '; MAX_FILE as usize + 1],
        ] {
            std::fs::write(&path, bytes).unwrap();
            assert!(matches!(load_from::<Settings>(&path), Loaded::Corrupt(_)));
        }
        // Missing fields are fine.
        std::fs::write(&path, r#"{"options":{"scale":3}}"#).unwrap();
        let Loaded::Ok(s) = load_from::<Settings>(&path) else {
            panic!("not loaded");
        };
        assert_eq!((s.options.scale, s.textures), (3, true));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
