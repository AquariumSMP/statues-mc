//! Everything that decides what statue comes out, without any egui.

use std::io;
use std::path::{Path, PathBuf};

use crate::blocks::{McVersion, VERSIONS, default_allowed, palette};
use crate::color::Adjust;
use crate::export::{Format, structure_limit};
use crate::grid::{BlockGrid, Edits, EmptyPalette, apply, quantize};
use crate::items::Items;
use crate::materials::Line;
use crate::model::{Options, build};
use crate::skin::Skin;

#[derive(Clone)]
pub struct State {
    pub skin: Option<Skin>,
    pub version: &'static McVersion,
    pub options: Options,
    pub adjust: Adjust,
    /// Tool blades in the metal's own block. Changes blocks, not the shape.
    pub real_blocks: bool,
    /// The tools that can be held.
    pub items: Items,
    /// Ids of the active palette.
    pub allowed: Vec<&'static str>,
    pub edits: Edits,
}

impl Default for State {
    fn default() -> Self {
        Self {
            skin: None,
            version: &VERSIONS[VERSIONS.len() - 1],
            options: Options::default(),
            adjust: Adjust::default(),
            real_blocks: false,
            items: Items::default(),
            allowed: default_allowed(),
            edits: Edits::default(),
        }
    }
}

/// The one grid that is shown, counted and exported. `None` until there is a skin.
pub fn generate(s: &State) -> Option<Result<BlockGrid, EmptyPalette>> {
    let voxels = build(s.skin.as_ref()?, &s.options, &s.items);
    let pal = palette(s.version, &s.allowed);
    let real = s.real_blocks.then_some(s.version);
    Some(quantize(&voxels, &s.adjust, &pal, real).map(|g| apply(g, &s.edits, s.version)))
}

/// The chosen path with the extension of `f`; structure blocks also restrict the name.
pub fn export_path(chosen: &Path, f: Format) -> PathBuf {
    let name = chosen.file_name().unwrap_or_default().to_string_lossy();
    // Only another export extension is replaced: "mi.estatua" keeps its dot.
    let stem = match name.rsplit_once('.') {
        Some((stem, ext))
            if ["litematic", "schem", "schematic", "nbt"]
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known)) =>
        {
            stem
        }
        _ => &name,
    };
    let mut stem = stem.to_owned();
    if f == Format::Structure {
        stem = stem
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'a'..='z' | '0'..='9' | '_' | '.' | '-' => c,
                _ => '_',
            })
            .collect();
    }
    let stem = match stem.trim_matches('.') {
        "" => "estatua",
        stem => stem,
    };
    chosen.with_file_name(format!("{stem}.{}", f.extension()))
}

/// Whether a `.nbt` export of this size needs several files.
pub fn splits(size: [u32; 3], v: &McVersion) -> bool {
    size.iter().any(|&n| n > structure_limit(v))
}

pub fn display_name(id: &str) -> String {
    id.trim_start_matches("minecraft:").replace('_', " ")
}

/// The whole list, as copied to the clipboard.
pub fn materials_text(lines: &[Line]) -> String {
    let total: u32 = lines.iter().map(|l| l.count).sum();
    let mut text: String = lines
        .iter()
        .map(|l| {
            let name = display_name(l.block);
            format!("{name}: {} ({} stacks + {})\n", l.count, l.stacks, l.rest)
        })
        .collect();
    text.push_str(&format!(
        "Total: {total} ({} stacks + {})",
        total / 64,
        total % 64
    ));
    text
}

pub fn export_error(e: &io::Error) -> String {
    use io::ErrorKind::*;
    let detail = match e.kind() {
        PermissionDenied => "no hay permiso para escribir ahí".to_owned(),
        NotFound => "la carpeta no existe".to_owned(),
        StorageFull => "no queda espacio en el disco".to_owned(),
        ReadOnlyFilesystem => "el disco es de solo lectura".to_owned(),
        IsADirectory => "ya hay una carpeta con ese nombre".to_owned(),
        InvalidFilename => "el nombre de archivo no es válido o es demasiado largo".to_owned(),
        // A payload means the message is ours, in Spanish; the system's own text is English.
        _ if e.get_ref().is_some() => e.to_string(),
        _ => "error del sistema al escribir el archivo".to_owned(),
    };
    format!("No se pudo exportar: {detail}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{export, formats_for};
    use crate::model::{Interior, Overlay};
    use crate::skin::{ArmModel, test_skin};

    fn loaded() -> State {
        State {
            skin: Some(test_skin(ArmModel::Classic)),
            ..State::default()
        }
    }

    fn ids(s: &State) -> Vec<&'static str> {
        let grid = generate(s).unwrap().unwrap();
        grid.palette.iter().map(|b| b.id).collect()
    }

    #[test]
    fn defaults() {
        let s = State::default();
        assert!(s.skin.is_none());
        assert_eq!(s.version.name, "26.4");
        assert_eq!(s.options.scale, 1);
        assert_eq!(s.options.overlay, Overlay::Relief);
        assert_eq!(s.options.interior, Interior::Hollow);
        assert_eq!(s.adjust, Adjust::default());
        assert_eq!(s.allowed, default_allowed());
    }

    #[test]
    fn no_skin_no_grid() {
        assert!(generate(&State::default()).is_none());
    }

    #[test]
    fn nothing_allowed_is_empty_palette() {
        let s = State {
            allowed: Vec::new(),
            ..loaded()
        };
        assert!(matches!(generate(&s), Some(Err(EmptyPalette))));
    }

    #[test]
    fn changing_version_filters_blocks() {
        let new = loaded();
        let old = State {
            version: &VERSIONS[0],
            ..loaded()
        };
        let too_new = |id: &str| {
            let block = crate::blocks_data::BLOCKS.iter().find(|b| b.id == id);
            block.unwrap().since > VERSIONS[0].data_version
        };
        assert!(ids(&new).iter().any(|id| too_new(id)));
        assert!(!ids(&old).iter().any(|id| too_new(id)));
    }

    #[test]
    fn block_outside_the_palette_is_not_used() {
        let mut s = loaded();
        let first = ids(&s)[0];
        s.allowed.retain(|&id| id != first);
        assert!(!ids(&s).contains(&first));
    }

    #[test]
    fn extension_is_forced() {
        let path = |p: &str, f| export_path(Path::new(p), f);
        for (given, f, want) in [
            ("/x/a", Format::Litematic, "/x/a.litematic"),
            ("/x/a.LITEMATIC", Format::Litematic, "/x/a.litematic"),
            ("/x/a.schem", Format::McEdit, "/x/a.schematic"),
            ("/x/mi.estatua", Format::Sponge, "/x/mi.estatua.schem"),
            (
                "/x/Mi Estatua ñ.NBT",
                Format::Structure,
                "/x/mi_estatua__.nbt",
            ),
            ("/x/...", Format::Structure, "/x/estatua.nbt"),
        ] {
            assert_eq!(path(given, f), Path::new(want), "{given}");
        }
    }

    #[test]
    fn split_depends_on_version_limit() {
        assert!(splits([33, 1, 1], &VERSIONS[0]));
        assert!(!splits([32; 3], &VERSIONS[0]));
        assert!(!splits([48; 3], &VERSIONS[VERSIONS.len() - 1]));
        assert!(splits([1, 49, 1], &VERSIONS[VERSIONS.len() - 1]));
    }

    #[test]
    fn materials_text_is_complete() {
        let line = |block, count| Line {
            block,
            count,
            stacks: count / 64,
            rest: count % 64,
        };
        let lines = [
            line("minecraft:white_wool", 130),
            line("minecraft:stone", 3),
        ];
        assert_eq!(
            materials_text(&lines),
            "white wool: 130 (2 stacks + 2)\nstone: 3 (0 stacks + 3)\nTotal: 133 (2 stacks + 5)"
        );
    }

    #[test]
    fn disk_errors_are_in_spanish() {
        let e = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(
            export_error(&e),
            "No se pudo exportar: no hay permiso para escribir ahí"
        );
        let e = io::Error::other("detalle");
        assert_eq!(export_error(&e), "No se pudo exportar: detalle");

        use io::ErrorKind::*;
        for (kind, detail) in [
            (IsADirectory, "ya hay una carpeta con ese nombre"),
            (
                InvalidFilename,
                "el nombre de archivo no es válido o es demasiado largo",
            ),
            (AlreadyExists, "error del sistema al escribir el archivo"),
            // What an OS error outside every named kind looks like.
            (Other, "error del sistema al escribir el archivo"),
        ] {
            assert_eq!(
                export_error(&io::Error::from(kind)),
                format!("No se pudo exportar: {detail}")
            );
        }
    }

    #[test]
    #[ignore = "uses the real Mojang API and writes files to EXPORT_CHECK_DIR"]
    fn real_skin_exports_every_format() {
        let dir = std::env::var_os("EXPORT_CHECK_DIR").map_or_else(
            || std::env::temp_dir().join("statues-mc-export-check"),
            PathBuf::from,
        );
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = State {
            skin: Some(crate::mojang::fetch_skin("Notch").unwrap().0),
            ..State::default()
        };
        for v in [&VERSIONS[0], &VERSIONS[VERSIONS.len() - 1]] {
            s.version = v;
            let grid = generate(&s).unwrap().unwrap();
            println!("{}: size {:?}", v.name, grid.size);
            for &f in formats_for(v) {
                let path = export_path(&dir.join(format!("notch-{}", v.name)), f);
                for file in export(&grid, v, f, &path).unwrap() {
                    let bytes = std::fs::metadata(&file).unwrap().len();
                    assert!(bytes > 0);
                    println!("  {} {bytes}", file.display());
                }
            }
        }
        s.options.scale = 8;
        let start = std::time::Instant::now();
        let grid = generate(&s).unwrap().unwrap();
        let faces = crate::ui::viewer::visible_faces(&grid, None).len();
        println!("scale 8: {:?}, {faces} faces", start.elapsed());
    }
}
