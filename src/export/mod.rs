//! Writing a block grid to the files Minecraft tools load.

mod structure;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use flate2::{Compression, write::GzEncoder};
use serde::Serialize;

use crate::blocks::{BlockDef, McVersion};
use crate::grid::BlockGrid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Litematic,
    Sponge,
    McEdit,
    Structure,
}

/// Last DataVersion that writes blocks by their pre-flattening names (1.12.2).
const LAST_LEGACY: u32 = 1343;

pub fn formats_for(v: &McVersion) -> &'static [Format] {
    use Format::*;
    if v.data_version <= LAST_LEGACY {
        &[Litematic, McEdit, Structure]
    } else {
        &[Litematic, Sponge, Structure]
    }
}

/// Writes the statue and returns the files created.
pub fn export(g: &BlockGrid, v: &McVersion, f: Format, path: &Path) -> io::Result<Vec<PathBuf>> {
    match f {
        Format::Structure => structure::export(g, v, path),
        Format::Litematic | Format::Sponge | Format::McEdit => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Este formato todavía no está disponible.",
        )),
    }
}

/// Name and properties of a block as version `v` spells them.
pub(crate) fn block_state(
    b: &'static BlockDef,
    v: &McVersion,
) -> io::Result<(&'static str, &'static [(&'static str, &'static str)])> {
    if v.data_version > LAST_LEGACY {
        return Ok((b.id, &[]));
    }
    let legacy = b.legacy.as_ref().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("El bloque {} no existe en Minecraft {}.", b.id, v.name),
        )
    })?;
    Ok((legacy.name, legacy.props))
}

/// Gzipped NBT. `root_name` names the root compound; `None` leaves it empty.
pub(crate) fn gzip_nbt<T: Serialize>(value: &T, root_name: Option<&str>) -> io::Result<Vec<u8>> {
    let mut opts = fastnbt::SerOpts::new();
    if let Some(name) = root_name {
        opts = opts.root_name(name);
    }
    let nbt = fastnbt::to_bytes_with_opts(value, opts).map_err(io::Error::other)?;
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&nbt)?;
    gz.finish()
}

fn temp_path(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "La ruta no tiene nombre de archivo.",
        )
    })?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(format!(".{}.tmp", std::process::id()));
    Ok(path.with_file_name(temp))
}

/// Replaces `path` only once the new content is fully on disk.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = temp_path(path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        // The first error is the one worth reporting.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Uncompressed NBT of a gzipped file.
#[cfg(test)]
pub(crate) fn gunzip(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    io::Read::read_to_end(&mut flate2::read::GzDecoder::new(bytes), &mut out)?;
    Ok(out)
}

/// Inverse of [`block_state`], for decoders.
#[cfg(test)]
pub(crate) fn find_block(
    name: &str,
    props: &std::collections::BTreeMap<String, String>,
    v: &McVersion,
) -> Option<&'static BlockDef> {
    crate::blocks_data::BLOCKS.iter().find(|b| {
        block_state(b, v).is_ok_and(|(n, p)| {
            n == name
                && p.len() == props.len()
                && p.iter()
                    .all(|(k, val)| props.get(*k).is_some_and(|x| x == val))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::VERSIONS;
    use crate::blocks_data::BLOCKS;

    /// Fresh directory for one test.
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("statues-mc-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn block(id: &str) -> &'static BlockDef {
        BLOCKS.iter().find(|b| b.id == id).unwrap()
    }

    fn full(side: u32) -> BlockGrid {
        BlockGrid {
            size: [side; 3],
            palette: vec![block("minecraft:cobblestone")],
            cells: vec![1; (side * side * side) as usize],
        }
    }

    fn count(dir: &Path) -> usize {
        fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn formats_per_version() {
        use Format::*;
        assert_eq!(formats_for(&VERSIONS[0]), [Litematic, McEdit, Structure]);
        for v in &VERSIONS[1..] {
            assert_eq!(formats_for(v), [Litematic, Sponge, Structure], "{}", v.name);
        }
    }

    #[test]
    fn pending_formats_are_unsupported() {
        let d = dir("pending");
        for f in [Format::Litematic, Format::Sponge, Format::McEdit] {
            let e = export(&full(1), &VERSIONS[0], f, &d.join("a")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::Unsupported);
        }
        assert_eq!(count(&d), 0);
    }

    #[test]
    fn split_over_limit() {
        let d = dir("split-old");
        let path = d.join("alex.nbt");
        let files = export(&full(33), &VERSIONS[0], Format::Structure, &path).unwrap();
        assert_eq!(files.len(), 9);
        assert_eq!(count(&d), 9);
        assert!((1..=8).all(|n| files.contains(&d.join(format!("alex_{n}.nbt")))));
        assert_eq!(files[8], d.join("alex_posiciones.txt"));
        let txt = fs::read_to_string(&files[8]).unwrap();
        assert!(txt.contains("alex_1.nbt: 0 0 0"), "{txt}");
        assert!(txt.contains("alex_2.nbt: 32 0 0"), "{txt}");
        assert!(txt.contains("alex_8.nbt: 32 32 32"), "{txt}");

        let d = dir("split-new");
        let v = VERSIONS.last().unwrap();
        let path = d.join("alex.nbt");
        let files = export(&full(48), v, Format::Structure, &path).unwrap();
        assert_eq!(files, [path]);
    }

    #[test]
    fn split_skips_empty_pieces() {
        let mut g = full(33);
        g.cells.fill(0);
        *g.cells.last_mut().unwrap() = 1;
        let d = dir("split-empty");
        let files = export(&g, &VERSIONS[0], Format::Structure, &d.join("a.nbt")).unwrap();
        assert_eq!(files, [d.join("a_1.nbt"), d.join("a_posiciones.txt")]);
        let txt = fs::read_to_string(&files[1]).unwrap();
        assert!(txt.contains("a_1.nbt: 32 32 32"), "{txt}");
    }

    #[test]
    fn export_to_missing_dir_errs() {
        let path = dir("missing").join("no/a.nbt");
        assert!(export(&full(1), &VERSIONS[0], Format::Structure, &path).is_err());
    }

    #[test]
    fn failed_export_keeps_old_file() {
        let d = dir("keep");
        let path = d.join("a.nbt");
        fs::write(&path, b"old").unwrap();

        let mut bad = full(1);
        bad.cells = vec![2];
        let e = export(&bad, &VERSIONS[0], Format::Structure, &path).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);

        // A directory where the temporary file goes makes the disk write fail.
        fs::create_dir(temp_path(&path).unwrap()).unwrap();
        assert!(export(&full(1), &VERSIONS[0], Format::Structure, &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
    }

    #[test]
    fn failed_rename_removes_the_temporary() {
        let d = dir("rename");
        let path = d.join("a.nbt");
        fs::create_dir(&path).unwrap();
        assert!(write_atomic(&path, b"x").is_err());
        assert_eq!(count(&d), 1);
    }

    #[test]
    fn root_name_is_written() {
        #[derive(Serialize)]
        struct Root {
            a: i32,
        }
        let bytes = gunzip(&gzip_nbt(&Root { a: 1 }, Some("Schematic")).unwrap()).unwrap();
        assert!(bytes.starts_with(b"\x0a\x00\x09Schematic"));
        let bytes = gunzip(&gzip_nbt(&Root { a: 1 }, None).unwrap()).unwrap();
        assert!(bytes.starts_with(b"\x0a\x00\x00\x03"));
    }
}
