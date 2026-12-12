//! Litematica schematic, `.litematic`.

use std::collections::BTreeMap;
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use fastnbt::LongArray;
use serde::{Deserialize, Serialize};

use crate::blocks::McVersion;
use crate::export::{LAST_LEGACY, block_state, gzip_nbt, schematic_size};
use crate::grid::BlockGrid;

const REGION: &str = "statue";

// Litematica checks tag types: `i32` is TAG_Int, `i64` TAG_Long, `LongArray` TAG_Long_Array.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Litematic {
    version: i32,
    minecraft_data_version: i32,
    metadata: Metadata,
    regions: BTreeMap<String, Region>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Metadata {
    name: String,
    author: String,
    description: String,
    time_created: i64,
    time_modified: i64,
    region_count: i32,
    // Modern Litematica only reads these two as TAG_Int; 1.12.2 takes any number.
    total_volume: i32,
    total_blocks: i32,
    enclosing_size: Xyz,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct Xyz {
    x: i32,
    y: i32,
    z: i32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Region {
    position: Xyz,
    size: Xyz,
    block_state_palette: Vec<State>,
    block_states: LongArray,
    tile_entities: Vec<BTreeMap<String, i32>>,
    entities: Vec<BTreeMap<String, i32>>,
    pending_block_ticks: Vec<BTreeMap<String, i32>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct State {
    name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    properties: BTreeMap<String, String>,
}

/// Bits per entry for a palette of `len` states, air included.
fn bits_for(len: usize) -> usize {
    (usize::BITS - len.saturating_sub(1).leading_zeros()).max(2) as usize
}

/// Contiguous entries from the lowest bit; unlike vanilla, one may span two longs.
fn pack(cells: &[u16], bits: usize) -> Vec<i64> {
    let mut longs = vec![0u64; (cells.len() * bits).div_ceil(64)];
    for (i, &k) in cells.iter().enumerate() {
        let (long, shift) = (i * bits / 64, i * bits % 64);
        longs[long] |= u64::from(k) << shift;
        if shift + bits > 64 {
            longs[long + 1] |= u64::from(k) >> (64 - shift);
        }
    }
    longs.into_iter().map(|n| n as i64).collect()
}

pub fn encode(g: &BlockGrid, v: &McVersion) -> io::Result<Vec<u8>> {
    let [x, y, z] = schematic_size(g)?.map(i32::from);
    let size = Xyz { x, y, z };
    let too_big = |_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "La estatua es demasiado grande para este formato.",
        )
    };
    let total_volume = i32::try_from(g.cells.len()).map_err(too_big)?;
    // Index 0 is air, so a cell value is already its palette index.
    let mut palette = vec![State {
        name: "minecraft:air".to_string(),
        properties: BTreeMap::new(),
    }];
    for b in &g.palette {
        let (name, props) = block_state(b, v)?;
        palette.push(State {
            name: name.to_string(),
            properties: props
                .iter()
                .map(|&(k, val)| (k.to_string(), val.to_string()))
                .collect(),
        });
    }
    let block_states = LongArray::new(pack(&g.cells, bits_for(palette.len())));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let region = Region {
        position: Xyz { x: 0, y: 0, z: 0 },
        size,
        block_state_palette: palette,
        block_states,
        tile_entities: Vec::new(),
        entities: Vec::new(),
        pending_block_ticks: Vec::new(),
    };
    let litematic = Litematic {
        // Loaders reject a version above their own: 1.12.2 stops at 4.
        version: if v.data_version <= LAST_LEGACY { 4 } else { 5 },
        minecraft_data_version: v.data_version as i32,
        metadata: Metadata {
            name: REGION.to_string(),
            author: "statues-mc".to_string(),
            description: String::new(),
            time_created: now,
            time_modified: now,
            region_count: 1,
            total_volume,
            total_blocks: g.cells.iter().filter(|&&k| k != 0).count() as i32,
            enclosing_size: size,
        },
        regions: BTreeMap::from([(REGION.to_string(), region)]),
    };
    gzip_nbt(&litematic, None)
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8]) -> io::Result<BlockGrid> {
    let mut l: Litematic =
        fastnbt::from_bytes(&crate::export::gunzip(bytes)?).map_err(io::Error::other)?;
    let v = crate::blocks::VERSIONS
        .iter()
        .find(|v| v.data_version as i32 == l.minecraft_data_version)
        .ok_or_else(|| io::Error::other("unknown DataVersion"))?;
    let r = l
        .regions
        .remove(REGION)
        .ok_or_else(|| io::Error::other("missing region"))?;
    // The first entry is air.
    let palette = r
        .block_state_palette
        .iter()
        .skip(1)
        .map(|s| {
            crate::export::find_block(&s.name, &s.properties, v)
                .ok_or_else(|| io::Error::other(format!("unknown block {}", s.name)))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let bits = bits_for(r.block_state_palette.len());
    let size = [r.size.x, r.size.y, r.size.z].map(|n| n as u32);
    // As `LitematicaBitArray.getAt` reads them.
    let cells = (0..size.iter().product::<u32>() as usize)
        .map(|i| {
            let start = i * bits;
            let (first, last) = (start / 64, (start + bits - 1) / 64);
            let shift = start % 64;
            let mut n = r.block_states[first] as u64 >> shift;
            if first != last {
                n |= (r.block_states[last] as u64) << (64 - shift);
            }
            (n & ((1 << bits) - 1)) as u16
        })
        .collect();
    Ok(BlockGrid {
        size,
        palette,
        cells,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use fastnbt::Value;

    use super::*;
    use crate::blocks::{BlockDef, VERSIONS};
    use crate::blocks_data::BLOCKS;
    use crate::export::gunzip;

    fn block(id: &str) -> &'static BlockDef {
        BLOCKS.iter().find(|b| b.id == id).unwrap()
    }

    /// 2x3x4 with air and two blocks.
    fn grid(a: &str, b: &str) -> BlockGrid {
        BlockGrid {
            size: [2, 3, 4],
            palette: vec![block(a), block(b)],
            cells: (0..24).map(|i| i % 3).collect(),
        }
    }

    fn compound(v: &Value) -> &HashMap<String, Value> {
        match v {
            Value::Compound(c) => c,
            other => panic!("not a compound: {other:?}"),
        }
    }

    fn root(g: &BlockGrid, v: &McVersion) -> Value {
        let nbt = gunzip(&encode(g, v).unwrap()).unwrap();
        fastnbt::from_bytes(&nbt).unwrap()
    }

    fn assert_roundtrip(g: &BlockGrid, v: &McVersion) {
        let back = decode(&encode(g, v).unwrap()).unwrap();
        assert_eq!(back.size, g.size);
        assert_eq!(back.cells, g.cells);
        let ids = |g: &BlockGrid| g.palette.iter().map(|b| b.id).collect::<Vec<_>>();
        assert_eq!(ids(&back), ids(g));
    }

    fn xyz(x: i32, y: i32, z: i32) -> Value {
        let tags = [("x", x), ("y", y), ("z", z)];
        Value::Compound(tags.map(|(k, n)| (k.to_string(), Value::Int(n))).into())
    }

    #[test]
    fn roundtrip_litematic_modern() {
        let g = grid("minecraft:white_wool", "minecraft:deepslate_tiles");
        let v = VERSIONS.last().unwrap();
        assert_roundtrip(&g, v);

        let root = root(&g, v);
        let root = compound(&root);
        assert_eq!(root["MinecraftDataVersion"], Value::Int(5136));
        let meta = compound(&root["Metadata"]);
        for key in ["Name", "Author", "Description"] {
            assert!(matches!(meta[key], Value::String(_)), "{key}");
        }
        assert!(matches!(meta["TimeCreated"], Value::Long(n) if n > 0));
        assert!(matches!(meta["TimeModified"], Value::Long(n) if n > 0));
        assert_eq!(meta["RegionCount"], Value::Int(1));
        assert_eq!(meta["TotalVolume"], Value::Int(24));
        assert_eq!(meta["TotalBlocks"], Value::Int(16));
        assert_eq!(meta["EnclosingSize"], xyz(2, 3, 4));
        let region = compound(&compound(&root["Regions"])["statue"]);
        assert_eq!(region["Position"], xyz(0, 0, 0));
        assert_eq!(region["Size"], xyz(2, 3, 4));
        assert!(matches!(region["BlockStates"], Value::LongArray(_)));
        for key in ["TileEntities", "Entities", "PendingBlockTicks"] {
            assert_eq!(region[key], Value::List(Vec::new()), "{key}");
        }
        let Value::List(palette) = &region["BlockStatePalette"] else {
            panic!("palette is not a list");
        };
        let air = ("Name".to_string(), Value::String("minecraft:air".into()));
        assert_eq!(palette[0], Value::Compound([air].into()));
        assert_eq!(palette.len(), 3);
    }

    #[test]
    fn roundtrip_litematic_1_12() {
        let g = grid("minecraft:white_wool", "minecraft:cobblestone");
        assert_roundtrip(&g, &VERSIONS[0]);
    }

    #[test]
    fn version_field() {
        let g = grid("minecraft:white_wool", "minecraft:cobblestone");
        for (i, v) in VERSIONS.iter().enumerate() {
            let want = Value::Int(if i == 0 { 4 } else { 5 });
            assert_eq!(compound(&root(&g, v))["Version"], want, "{}", v.name);
        }
    }

    #[test]
    fn bits_min_2() {
        let got = [1, 2, 4, 5, 16, 17, 32, 33].map(bits_for);
        assert_eq!(got, [2, 2, 2, 3, 4, 5, 5, 6]);
    }

    #[test]
    fn entry_spans_two_longs() {
        let mut cells = vec![0; 13];
        cells[12] = 0b10111; // Bits 60 to 64.
        assert_eq!(pack(&cells, 5), [0b0111 << 60, 1]);
    }

    #[test]
    fn long_array_len() {
        for (volume, bits, len) in [(1, 2, 1), (32, 2, 1), (33, 2, 2), (64, 5, 5), (65, 5, 6)] {
            assert_eq!(pack(&vec![0; volume], bits).len(), len, "{volume} x {bits}");
        }
    }
}
