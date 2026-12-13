//! Writing a block grid to the files Minecraft tools load.

mod litematic;
mod mcedit;
mod sponge;
mod structure;

pub use structure::limit as structure_limit;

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

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Litematic => "litematic",
            Format::Sponge => "schem",
            Format::McEdit => "schematic",
            Format::Structure => "nbt",
        }
    }
}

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
    if !formats_for(v).contains(&f) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Este formato no sirve para Minecraft {}.", v.name),
        ));
    }
    let bytes = match f {
        Format::Structure => return structure::export(g, v, path),
        Format::Sponge => sponge::encode(g, v)?,
        Format::McEdit => mcedit::encode(g, v)?,
        Format::Litematic => litematic::encode(g, v)?,
    };
    write_atomic(path, &bytes)?;
    Ok(vec![path.to_path_buf()])
}

/// `[Width, Height, Length]` of a `.schem`/`.schematic`, once the grid is known to be sound.
fn schematic_size(g: &BlockGrid) -> io::Result<[i16; 3]> {
    let [x, y, z] = g.size.map(i16::try_from);
    let (Ok(x), Ok(y), Ok(z)) = (x, y, z) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "La estatua es demasiado grande para este formato.",
        ));
    };
    let volume = g
        .size
        .iter()
        .try_fold(1usize, |acc, &n| acc.checked_mul(n as usize));
    if volume != Some(g.cells.len()) || g.cells.iter().any(|&k| usize::from(k) > g.palette.len()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "La cuadrícula de bloques está dañada.",
        ));
    }
    Ok([x, y, z])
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
    let nbt = fastnbt::to_bytes_with_opts(value, opts)
        .map_err(|_| io::Error::other("No se pudieron codificar los datos."))?;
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

/// New content on disk beside its destination, not yet in place. Dropping it discards it.
pub(crate) struct Staged {
    temp: PathBuf,
    dest: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        // Nothing left to remove once committed; on failure the first error is the one to report.
        let _ = fs::remove_file(&self.temp);
    }
}

pub(crate) fn write_temp(path: &Path, bytes: &[u8]) -> io::Result<Staged> {
    let temp = temp_path(path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let staged = Staged {
        temp,
        dest: path.to_path_buf(),
    };
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(staged)
}

/// Moves every staged file into place, or none if a destination cannot be replaced.
pub(crate) fn commit(files: Vec<Staged>) -> io::Result<()> {
    for f in &files {
        // Windows also refuses to rename over a read-only file.
        if fs::metadata(&f.dest)
            .is_ok_and(|m| m.is_dir() || (cfg!(windows) && m.permissions().readonly()))
        {
            return Err(io::Error::other(format!(
                "No se puede reemplazar {}.",
                f.dest.display()
            )));
        }
    }
    for f in &files {
        fs::rename(&f.temp, &f.dest)?;
    }
    Ok(())
}

/// Replaces `path` only once the new content is fully on disk.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    commit(vec![write_temp(path, bytes)?])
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
    fn format_not_of_the_version_errs() {
        let d = dir("wrong-format");
        let new = VERSIONS.last().unwrap();
        for (v, f) in [(&VERSIONS[0], Format::Sponge), (new, Format::McEdit)] {
            let e = export(&full(1), v, f, &d.join("a")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        }
        assert_eq!(count(&d), 0);
    }

    #[test]
    fn schematic_formats_are_written() {
        let d = dir("schematics");
        let new = VERSIONS.last().unwrap();
        for (v, f, name) in [
            (new, Format::Sponge, "a.schem"),
            (&VERSIONS[0], Format::McEdit, "a.schematic"),
        ] {
            let path = d.join(name);
            assert_eq!(export(&full(2), v, f, &path).unwrap(), [path.as_path()]);
            let nbt = gunzip(&fs::read(&path).unwrap()).unwrap();
            assert!(nbt.starts_with(b"\x0a\x00\x09Schematic"), "{name}");
        }
        assert_eq!(count(&d), 2);
    }

    #[test]
    fn litematic_is_written() {
        let d = dir("litematic");
        for (v, name) in [(&VERSIONS[0], "a"), (VERSIONS.last().unwrap(), "b")] {
            let path = d.join(name);
            let files = export(&full(2), v, Format::Litematic, &path).unwrap();
            assert_eq!(files, [path.as_path()]);
            let nbt = gunzip(&fs::read(&path).unwrap()).unwrap();
            assert!(nbt.starts_with(b"\x0a\x00\x00"), "{name}");
        }
        assert_eq!(count(&d), 2);
    }

    #[test]
    fn schematic_size_is_checked() {
        let mut g = full(1);
        g.size = [32768, 1, 1];
        g.cells = vec![1; 32768];
        let kind = |g: &BlockGrid| schematic_size(g).unwrap_err().kind();
        assert_eq!(kind(&g), io::ErrorKind::InvalidInput);
        g.size = [2, 1, 1];
        assert_eq!(kind(&g), io::ErrorKind::InvalidData);
        g.cells = vec![1, 2];
        assert_eq!(kind(&g), io::ErrorKind::InvalidData);
    }

    #[test]
    fn split_over_limit() {
        let d = dir("split-old");
        let path = d.join("alex.nbt");
        let mut g = full(33);
        g.palette.push(block("minecraft:white_wool"));
        g.cells[32] = 2; // x = 32, the first cell of the second piece.
        let files = export(&g, &VERSIONS[0], Format::Structure, &path).unwrap();
        let edge = structure::decode(&fs::read(d.join("alex_2.nbt")).unwrap()).unwrap();
        assert_eq!(edge.size, [1, 32, 32]);
        assert_eq!(edge.cells[0], 2);
        assert!(edge.cells[1..].iter().all(|&k| k == 1));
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
    fn failed_split_keeps_old_pieces() {
        let d = dir("split-keep");
        fs::write(d.join("a_1.nbt"), b"old").unwrap();
        fs::create_dir(d.join("a_2.nbt")).unwrap();
        let path = d.join("a.nbt");
        assert!(export(&full(33), &VERSIONS[0], Format::Structure, &path).is_err());
        assert_eq!(fs::read(d.join("a_1.nbt")).unwrap(), b"old");
        // Only what was there before: no new pieces and no temporaries.
        assert_eq!(count(&d), 2);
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
