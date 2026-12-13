//! Downloaded skins are kept: a statue takes many sessions, and its skin must not
//! change or vanish meanwhile.

use std::io;
use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::config::{self, Loaded};
use crate::mojang::{FetchError, validate_username};
use crate::skin::{ArmModel, Skin, decode_skin};

/// One file, so that the image and its arm model are replaced together.
#[derive(Serialize, Deserialize)]
struct Saved {
    slim: bool,
    /// The PNG as downloaded, in base64.
    png: String,
}

/// Where the skin in use came from.
#[derive(Debug)]
pub enum Source {
    Saved,
    Downloaded,
    /// Downloaded, but it could not be kept.
    NotSaved(io::Error),
    /// Downloading again failed: this is the one saved before.
    Kept(FetchError),
}

/// A downloaded skin and the PNG it came from.
pub type Fetched = (Skin, Vec<u8>);

fn path(dir: &Path, name: &str) -> Option<PathBuf> {
    // The prefix keeps names such as `con` or `nul` usable as files on Windows.
    let file = || dir.join(format!("skin-{}.json", name.to_ascii_lowercase()));
    validate_username(name).then(file)
}

/// `None` without a saved skin that can be used.
fn read(dir: &Path, name: &str) -> Option<Skin> {
    let Loaded::Ok(saved) = config::load_from::<Saved>(&path(dir, name)?) else {
        return None;
    };
    let arms = if saved.slim {
        ArmModel::Slim
    } else {
        ArmModel::Classic
    };
    decode_skin(&STANDARD.decode(saved.png).ok()?, arms).ok()
}

fn write(dir: &Path, name: &str, png: &[u8], arms: ArmModel) -> io::Result<()> {
    let Some(path) = path(dir, name) else {
        return Ok(());
    };
    let saved = Saved {
        slim: arms == ArmModel::Slim,
        png: STANDARD.encode(png),
    };
    config::save_to(&path, &saved)
}

/// The saved skin, unless there is none or `refresh` asks for the current one.
pub fn load(
    dir: Option<&Path>,
    name: &str,
    refresh: bool,
    fetch: impl FnOnce(&str) -> Result<Fetched, FetchError>,
) -> Result<(Skin, Source), FetchError> {
    let saved = || dir.and_then(|d| read(d, name));
    if !refresh && let Some(skin) = saved() {
        return Ok((skin, Source::Saved));
    }
    match fetch(name) {
        Ok((skin, png)) => {
            let written = dir.map_or(Ok(()), |d| write(d, name, &png, skin.arms));
            let source = written.map_or_else(Source::NotSaved, |()| Source::Downloaded);
            Ok((skin, source))
        }
        Err(e) => match saved() {
            Some(skin) => Ok((skin, Source::Kept(e))),
            None => Err(e),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::skin::test_skin;

    fn fetched(arms: ArmModel) -> Fetched {
        let skin = test_skin(arms);
        let mut png = Cursor::new(Vec::new());
        skin.img
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        (skin, png.into_inner())
    }

    fn offline(_: &str) -> Result<Fetched, FetchError> {
        Err(FetchError::Network)
    }

    #[test]
    fn a_downloaded_skin_is_used_offline() {
        let dir = config::test_dir("cache-offline");
        let (skin, source) =
            load(Some(&dir), "Notch", false, |_| Ok(fetched(ArmModel::Slim))).unwrap();
        assert!(matches!(source, Source::Downloaded));
        assert!(dir.join("skin-notch.json").is_file());
        let (again, source) = load(Some(&dir), "NOTCH", false, offline).unwrap();
        assert!(matches!(source, Source::Saved));
        assert_eq!(again, skin);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refresh_replaces_and_a_failed_one_keeps_the_saved() {
        let dir = config::test_dir("cache-refresh");
        load(Some(&dir), "Notch", false, |_| Ok(fetched(ArmModel::Slim))).unwrap();
        let (skin, source) = load(Some(&dir), "Notch", true, offline).unwrap();
        assert!(matches!(source, Source::Kept(FetchError::Network)));
        assert_eq!(skin.arms, ArmModel::Slim);
        let (_, source) = load(Some(&dir), "Notch", true, |_| {
            Ok(fetched(ArmModel::Classic))
        })
        .unwrap();
        assert!(matches!(source, Source::Downloaded));
        let (skin, _) = load(Some(&dir), "Notch", false, offline).unwrap();
        assert_eq!(skin.arms, ArmModel::Classic);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_corrupt_file_is_downloaded_again() {
        let dir = config::test_dir("cache-corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("skin-notch.json");
        for bytes in [
            "roto",
            r#"{"slim":false,"png":"!!!"}"#,
            r#"{"slim":false,"png":"cm90bw=="}"#,
        ] {
            std::fs::write(&file, bytes).unwrap();
            assert!(matches!(
                load(Some(&dir), "Notch", false, offline),
                Err(FetchError::Network)
            ));
            let (_, source) = load(Some(&dir), "Notch", false, |_| {
                Ok(fetched(ArmModel::Classic))
            })
            .unwrap();
            assert!(matches!(source, Source::Downloaded), "{bytes}");
            assert!(read(&dir, "Notch").is_some());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_names_never_become_paths() {
        let dir = Path::new("x");
        for name in ["", "../x", "a/b", "a.b", "abcdefghijklmnopq"] {
            assert!(path(dir, name).is_none(), "{name:?}");
        }
        assert_eq!(path(dir, "Ab_1"), Some(dir.join("skin-ab_1.json")));
    }

    #[test]
    fn a_skin_that_cannot_be_kept_still_loads() {
        let dir = config::test_dir("cache-unwritable");
        // A file where the folder should be.
        std::fs::write(&dir, "").unwrap();
        let (_, source) = load(Some(&dir), "Notch", false, |_| {
            Ok(fetched(ArmModel::Classic))
        })
        .unwrap();
        assert!(matches!(source, Source::NotSaved(_)));
        std::fs::remove_file(dir).unwrap();
    }
}
