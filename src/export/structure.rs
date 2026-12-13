//! Vanilla structure block `.nbt`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blocks::McVersion;
use crate::export::{block_state, commit, gzip_nbt, write_atomic, write_temp};
use crate::grid::BlockGrid;

/// First DataVersion (1.16) whose structure block takes 48 blocks per side instead of 32.
const WIDE_SINCE: u32 = 2566;

// Arrays and `Vec` of `i32` serialize as TAG_List, which is what the game reads.
#[derive(Serialize, Deserialize)]
struct Structure {
    #[serde(rename = "DataVersion")]
    data_version: i32,
    size: [i32; 3],
    palette: Vec<State>,
    blocks: Vec<Block>,
    entities: Vec<i32>,
}

#[derive(Serialize, Deserialize)]
struct State {
    #[serde(rename = "Name")]
    name: String,
    #[serde(
        rename = "Properties",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    properties: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
struct Block {
    pos: [i32; 3],
    state: i32,
}

/// The box of `g` starting at `origin`, air left out.
fn piece(g: &BlockGrid, v: &McVersion, origin: [u32; 3], size: [u32; 3]) -> io::Result<Structure> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "La cuadrícula de bloques está dañada.",
        )
    };
    let palette = g
        .palette
        .iter()
        .map(|b| {
            let (name, props) = block_state(b, v)?;
            Ok(State {
                name: name.to_string(),
                properties: props
                    .iter()
                    .map(|&(k, val)| (k.to_string(), val.to_string()))
                    .collect(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    let mut blocks = Vec::new();
    for y in 0..size[1] {
        for z in 0..size[2] {
            for x in 0..size[0] {
                let i = ((origin[1] + y) as usize * g.size[2] as usize + (origin[2] + z) as usize)
                    * g.size[0] as usize
                    + (origin[0] + x) as usize;
                let k = usize::from(*g.cells.get(i).ok_or_else(invalid)?);
                if k == 0 {
                    continue;
                }
                if k > palette.len() {
                    return Err(invalid());
                }
                blocks.push(Block {
                    pos: [x as i32, y as i32, z as i32],
                    state: k as i32 - 1,
                });
            }
        }
    }
    Ok(Structure {
        data_version: v.data_version as i32,
        size: size.map(|n| n as i32),
        palette,
        blocks,
        entities: Vec::new(),
    })
}

pub fn encode(g: &BlockGrid, v: &McVersion) -> io::Result<Vec<u8>> {
    gzip_nbt(&piece(g, v, [0; 3], g.size)?, None)
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8]) -> io::Result<BlockGrid> {
    let s: Structure =
        fastnbt::from_bytes(&crate::export::gunzip(bytes)?).map_err(io::Error::other)?;
    let v = crate::blocks::VERSIONS
        .iter()
        .find(|v| v.data_version as i32 == s.data_version)
        .ok_or_else(|| io::Error::other("unknown DataVersion"))?;
    let palette = s
        .palette
        .iter()
        .map(|p| {
            crate::export::find_block(&p.name, &p.properties, v)
                .ok_or_else(|| io::Error::other(format!("unknown block {}", p.name)))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let size = s.size.map(|n| n as u32);
    let mut cells = vec![0; size.iter().product::<u32>() as usize];
    for b in s.blocks {
        let [x, y, z] = b.pos.map(|n| n as usize);
        cells[(y * size[2] as usize + z) * size[0] as usize + x] = b.state as u16 + 1;
    }
    Ok(BlockGrid {
        size,
        palette,
        cells,
    })
}

/// Longest side a structure block of version `v` can load.
pub fn limit(v: &McVersion) -> u32 {
    if v.data_version < WIDE_SINCE { 32 } else { 48 }
}

/// Writes `path`, or numbered pieces and their positions if a structure block cannot hold it.
pub(super) fn export(g: &BlockGrid, v: &McVersion, path: &Path) -> io::Result<Vec<PathBuf>> {
    let limit = limit(v);
    if g.size.iter().all(|&n| n <= limit) {
        write_atomic(path, &encode(g, v)?)?;
        return Ok(vec![path.to_path_buf()]);
    }
    let stem = path.file_stem().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "La ruta no tiene nombre de archivo.",
        )
    })?;
    let named = |suffix: String| {
        let mut name = stem.to_os_string();
        name.push(suffix);
        path.with_file_name(name)
    };
    let starts = |axis: usize| (0..g.size[axis]).step_by(limit as usize);
    let mut files = Vec::new();
    // Nothing is replaced until every file of the set is on disk.
    let mut staged = Vec::new();
    let mut positions = format!(
        "Solo las piezas listadas aquí son de esta estatua: cualquier otro {}_N.nbt de la \
         carpeta es de una exportación anterior.\n\
         Posición de cada pieza (x y z), contando desde la esquina de la estatua:\n",
        stem.to_string_lossy()
    );
    for y in starts(1) {
        for z in starts(2) {
            for x in starts(0) {
                let origin = [x, y, z];
                let size = std::array::from_fn(|a| limit.min(g.size[a] - origin[a]));
                let piece = piece(g, v, origin, size)?;
                if piece.blocks.is_empty() {
                    continue;
                }
                let file = named(format!("_{}.nbt", files.len() + 1));
                staged.push(write_temp(&file, &gzip_nbt(&piece, None)?)?);
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                positions.push_str(&format!("{name}: {x} {y} {z}\n"));
                files.push(file);
            }
        }
    }
    let txt = named("_posiciones.txt".to_string());
    staged.push(write_temp(&txt, positions.as_bytes())?);
    commit(staged)?;
    files.push(txt);
    Ok(files)
}

#[cfg(test)]
mod tests {
    use fastnbt::Value;

    use super::*;
    use crate::blocks::VERSIONS;
    use crate::blocks_data::BLOCKS;
    use crate::export::gunzip;

    fn sample(ids: [&str; 2]) -> BlockGrid {
        BlockGrid {
            size: [2, 3, 4],
            palette: ids
                .map(|id| BLOCKS.iter().find(|b| b.id == id).unwrap())
                .to_vec(),
            cells: (0..24).map(|i| i % 3).collect(),
        }
    }

    fn assert_roundtrip(g: &BlockGrid, v: &McVersion) {
        let back = decode(&encode(g, v).unwrap()).unwrap();
        assert_eq!(back.size, g.size);
        assert_eq!(back.cells, g.cells);
        let ids = |g: &BlockGrid| g.palette.iter().map(|b| b.id).collect::<Vec<_>>();
        assert_eq!(ids(&back), ids(g));
    }

    fn root(g: &BlockGrid, v: &McVersion) -> std::collections::HashMap<String, Value> {
        match fastnbt::from_bytes(&gunzip(&encode(g, v).unwrap()).unwrap()).unwrap() {
            Value::Compound(c) => c,
            other => panic!("root is {other:?}"),
        }
    }

    fn ints(v: [i32; 3]) -> Value {
        Value::List(v.map(Value::Int).to_vec())
    }

    #[test]
    fn roundtrip_structure_modern() {
        let v = VERSIONS.last().unwrap();
        let g = sample(["minecraft:white_wool", "minecraft:deepslate_tiles"]);
        assert_roundtrip(&g, v);

        let root = root(&g, v);
        assert_eq!(root["DataVersion"], Value::Int(5136));
        assert_eq!(root["size"], ints([2, 3, 4]));
        assert_eq!(root["entities"], Value::List(vec![]));
        let Value::List(palette) = &root["palette"] else {
            panic!("palette");
        };
        let Value::Compound(wool) = &palette[0] else {
            panic!("palette entry");
        };
        assert_eq!(wool["Name"], Value::String("minecraft:white_wool".into()));
        assert!(!wool.contains_key("Properties"));
        let Value::List(blocks) = &root["blocks"] else {
            panic!("blocks");
        };
        // Air is left out; the first block is at x = 1.
        assert_eq!(blocks.len(), 16);
        let Value::Compound(first) = &blocks[0] else {
            panic!("block");
        };
        assert_eq!(first["pos"], ints([1, 0, 0]));
        assert_eq!(first["state"], Value::Int(0));
    }

    #[test]
    fn roundtrip_structure_1_12() {
        let v = &VERSIONS[0];
        let g = sample(["minecraft:white_wool", "minecraft:coarse_dirt"]);
        assert_roundtrip(&g, v);

        let root = root(&g, v);
        assert_eq!(root["DataVersion"], Value::Int(1343));
        let Value::List(palette) = &root["palette"] else {
            panic!("palette");
        };
        let Value::Compound(wool) = &palette[0] else {
            panic!("palette entry");
        };
        assert_eq!(wool["Name"], Value::String("minecraft:wool".into()));
        let Value::Compound(props) = &wool["Properties"] else {
            panic!("properties");
        };
        assert_eq!(props["color"], Value::String("white".into()));
    }

    #[test]
    fn block_newer_than_1_12_errs() {
        let g = sample(["minecraft:white_wool", "minecraft:deepslate_tiles"]);
        assert!(encode(&g, &VERSIONS[0]).is_err());
    }
}
