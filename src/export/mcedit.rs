//! MCEdit `.schematic`, for 1.12.2 and earlier.

use std::io;

use fastnbt::ByteArray;
use serde::{Deserialize, Serialize};

use crate::blocks::McVersion;
use crate::export::{gzip_nbt, schematic_size};
use crate::grid::BlockGrid;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Schematic {
    width: i16,
    height: i16,
    length: i16,
    materials: String,
    blocks: ByteArray,
    data: ByteArray,
    entities: Vec<i32>,
    tile_entities: Vec<i32>,
}

pub fn encode(g: &BlockGrid, v: &McVersion) -> io::Result<Vec<u8>> {
    let [width, height, length] = schematic_size(g)?;
    let palette = g
        .palette
        .iter()
        .map(|b| {
            let legacy = b.legacy.as_ref().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("El bloque {} no existe en Minecraft {}.", b.id, v.name),
                )
            })?;
            // NBT bytes are signed; ids above 127 keep their bit pattern.
            Ok((legacy.id as i8, legacy.data as i8))
        })
        .collect::<io::Result<Vec<_>>>()?;
    // `schematic_size` checked every cell against the palette; 0 is air.
    let (blocks, data): (Vec<i8>, Vec<i8>) = g
        .cells
        .iter()
        .map(|&k| match k {
            0 => (0, 0),
            k => palette[usize::from(k) - 1],
        })
        .unzip();
    let schematic = Schematic {
        width,
        height,
        length,
        materials: "Alpha".to_string(),
        blocks: ByteArray::new(blocks),
        data: ByteArray::new(data),
        entities: Vec::new(),
        tile_entities: Vec::new(),
    };
    gzip_nbt(&schematic, Some("Schematic"))
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8]) -> io::Result<BlockGrid> {
    let s: Schematic =
        fastnbt::from_bytes(&crate::export::gunzip(bytes)?).map_err(io::Error::other)?;
    let mut palette: Vec<&'static crate::blocks::BlockDef> = Vec::new();
    let mut cells = Vec::new();
    for (&id, &data) in s.blocks.iter().zip(s.data.iter()) {
        if id == 0 {
            cells.push(0);
            continue;
        }
        let block = crate::blocks_data::BLOCKS
            .iter()
            .find(|b| {
                b.legacy
                    .as_ref()
                    .is_some_and(|l| (l.id, l.data) == (id as u8, data as u8))
            })
            .ok_or_else(|| io::Error::other(format!("unknown block {}:{data}", id as u8)))?;
        let i = palette
            .iter()
            .position(|b| b.id == block.id)
            .unwrap_or_else(|| {
                palette.push(block);
                palette.len() - 1
            });
        cells.push(i as u16 + 1);
    }
    Ok(BlockGrid {
        size: [s.width, s.height, s.length].map(|n| n as u32),
        palette,
        cells,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use fastnbt::{ByteArray, Value};

    use super::*;
    use crate::blocks::VERSIONS;
    use crate::blocks_data::BLOCKS;
    use crate::export::gunzip;

    fn grid(size: [u32; 3], ids: &[&str], cells: Vec<u16>) -> BlockGrid {
        let block = |id: &&str| BLOCKS.iter().find(|b| b.id == *id).unwrap();
        BlockGrid {
            size,
            palette: ids.iter().map(block).collect(),
            cells,
        }
    }

    fn root(g: &BlockGrid) -> HashMap<String, Value> {
        let nbt = gunzip(&encode(g, &VERSIONS[0]).unwrap()).unwrap();
        assert!(nbt.starts_with(b"\x0a\x00\x09Schematic"));
        match fastnbt::from_bytes(&nbt).unwrap() {
            Value::Compound(c) => c,
            other => panic!("root is {other:?}"),
        }
    }

    fn bytes(v: &[u8]) -> Value {
        Value::ByteArray(ByteArray::new(v.iter().map(|&b| b as i8).collect()))
    }

    #[test]
    fn roundtrip_mcedit() {
        let ids = ["minecraft:white_terracotta", "minecraft:coarse_dirt"];
        let g = grid([2, 3, 4], &ids, (0..24).map(|i| i % 3).collect());
        let back = decode(&encode(&g, &VERSIONS[0]).unwrap()).unwrap();
        assert_eq!(back.size, g.size);
        assert_eq!(back.cells, g.cells);
        assert_eq!(back.palette.iter().map(|b| b.id).collect::<Vec<_>>(), ids);

        let root = root(&g);
        assert_eq!(root["Width"], Value::Short(2));
        assert_eq!(root["Height"], Value::Short(3));
        assert_eq!(root["Length"], Value::Short(4));
        assert_eq!(root["Materials"], Value::String("Alpha".into()));
        assert_eq!(root["Entities"], Value::List(vec![]));
        assert_eq!(root["TileEntities"], Value::List(vec![]));
        // 159 is over i8::MAX: it must keep its bit pattern.
        assert_eq!(root["Blocks"], bytes(&[0, 159, 3].repeat(8)));
        assert_eq!(root["Data"], bytes(&[0, 0, 1].repeat(8)));
    }

    #[test]
    fn mcedit_white_and_silver_wool() {
        let ids = ["minecraft:white_wool", "minecraft:light_gray_wool"];
        let root = root(&grid([2, 1, 1], &ids, vec![1, 2]));
        assert_eq!(root["Blocks"], bytes(&[35, 35]));
        assert_eq!(root["Data"], bytes(&[0, 8]));
    }

    #[test]
    fn block_newer_than_1_12_errs() {
        let g = grid([1; 3], &["minecraft:deepslate_tiles"], vec![1]);
        assert!(encode(&g, &VERSIONS[0]).is_err());
    }
}
