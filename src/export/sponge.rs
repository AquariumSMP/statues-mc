//! Sponge schematic v2, `.schem`.

use std::collections::BTreeMap;
use std::io;

use fastnbt::{ByteArray, IntArray};
use serde::{Deserialize, Serialize};

use crate::blocks::McVersion;
use crate::export::{block_state, gzip_nbt, schematic_size};
use crate::grid::BlockGrid;

// `i16` is TAG_Short, `i32` TAG_Int and `ByteArray` TAG_Byte_Array, as WorldEdit reads them.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Schematic {
    version: i32,
    data_version: i32,
    width: i16,
    height: i16,
    length: i16,
    // WorldEdit 7.0.0 rejects a file without `Metadata` or `Offset`.
    metadata: BTreeMap<String, i32>,
    offset: IntArray,
    palette_max: i32,
    palette: BTreeMap<String, i32>,
    block_data: ByteArray,
}

fn push_varint(out: &mut Vec<u8>, mut n: u16) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

pub fn encode(g: &BlockGrid, v: &McVersion) -> io::Result<Vec<u8>> {
    let [width, height, length] = schematic_size(g)?;
    // Index 0 is air, so a cell value is already its palette index.
    let mut palette = BTreeMap::from([("minecraft:air".to_string(), 0)]);
    for (i, b) in (1..).zip(&g.palette) {
        let (name, props) = block_state(b, v)?;
        let mut key = name.to_string();
        if !props.is_empty() {
            let props: Vec<_> = props.iter().map(|(k, val)| format!("{k}={val}")).collect();
            key = format!("{key}[{}]", props.join(","));
        }
        palette.insert(key, i);
    }
    let mut data = Vec::with_capacity(g.cells.len());
    for &k in &g.cells {
        push_varint(&mut data, k);
    }
    let schematic = Schematic {
        version: 2,
        data_version: v.data_version as i32,
        width,
        height,
        length,
        metadata: BTreeMap::new(),
        offset: IntArray::new(vec![0; 3]),
        palette_max: g.palette.len() as i32 + 1,
        palette,
        block_data: ByteArray::new(data.into_iter().map(|b| b as i8).collect()),
    };
    gzip_nbt(&schematic, Some("Schematic"))
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8]) -> io::Result<BlockGrid> {
    let s: Schematic =
        fastnbt::from_bytes(&crate::export::gunzip(bytes)?).map_err(io::Error::other)?;
    let v = crate::blocks::VERSIONS
        .iter()
        .find(|v| v.data_version as i32 == s.data_version)
        .ok_or_else(|| io::Error::other("unknown DataVersion"))?;
    let mut entries: Vec<_> = s.palette.into_iter().collect();
    entries.sort_by_key(|e| e.1);
    // The first entry is air.
    let palette = entries
        .iter()
        .skip(1)
        .map(|(key, _)| {
            let (name, props) = key.split_once('[').unwrap_or((key, ""));
            let props = props
                .trim_end_matches(']')
                .split(',')
                .filter_map(|p| p.split_once('='))
                .map(|(k, val)| (k.to_string(), val.to_string()))
                .collect();
            crate::export::find_block(name, &props, v)
                .ok_or_else(|| io::Error::other(format!("unknown block {key}")))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let mut cells = Vec::new();
    let (mut n, mut shift) = (0u16, 0);
    for &b in s.block_data.iter() {
        n |= u16::from(b as u8 & 0x7f) << shift;
        if b < 0 {
            shift += 7;
        } else {
            cells.push(n);
            (n, shift) = (0, 0);
        }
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

    use fastnbt::Value;

    use super::*;
    use crate::blocks::VERSIONS;
    use crate::blocks_data::BLOCKS;
    use crate::export::gunzip;

    fn block(id: &str) -> &'static crate::blocks::BlockDef {
        BLOCKS.iter().find(|b| b.id == id).unwrap()
    }

    fn root(g: &BlockGrid, v: &McVersion) -> HashMap<String, Value> {
        let nbt = gunzip(&encode(g, v).unwrap()).unwrap();
        assert!(nbt.starts_with(b"\x0a\x00\x09Schematic"));
        match fastnbt::from_bytes(&nbt).unwrap() {
            Value::Compound(c) => c,
            other => panic!("root is {other:?}"),
        }
    }

    #[test]
    fn roundtrip_sponge() {
        let v = VERSIONS.last().unwrap();
        let g = BlockGrid {
            size: [2, 3, 4],
            palette: vec![
                block("minecraft:white_wool"),
                block("minecraft:deepslate_tiles"),
            ],
            cells: (0..24).map(|i| i % 3).collect(),
        };
        let back = decode(&encode(&g, v).unwrap()).unwrap();
        assert_eq!(back.size, g.size);
        assert_eq!(back.cells, g.cells);
        let ids = |g: &BlockGrid| g.palette.iter().map(|b| b.id).collect::<Vec<_>>();
        assert_eq!(ids(&back), ids(&g));

        let root = root(&g, v);
        assert_eq!(root["Version"], Value::Int(2));
        assert_eq!(root["DataVersion"], Value::Int(5136));
        assert_eq!(root["Width"], Value::Short(2));
        assert_eq!(root["Height"], Value::Short(3));
        assert_eq!(root["Length"], Value::Short(4));
        assert_eq!(root["PaletteMax"], Value::Int(3));
        assert_eq!(root["Metadata"], Value::Compound(HashMap::new()));
        let offset = fastnbt::IntArray::new(vec![0; 3]);
        assert_eq!(root["Offset"], Value::IntArray(offset));
        let palette = [
            ("minecraft:air", 0),
            ("minecraft:white_wool", 1),
            ("minecraft:deepslate_tiles", 2),
        ]
        .map(|(name, i)| (name.to_string(), Value::Int(i)));
        assert_eq!(root["Palette"], Value::Compound(palette.into()));
        let data = g.cells.iter().map(|&k| k as i8).collect();
        assert_eq!(
            root["BlockData"],
            Value::ByteArray(fastnbt::ByteArray::new(data))
        );
    }

    #[test]
    fn varint_over_127() {
        let mut out = Vec::new();
        for n in [127, 128, 200] {
            push_varint(&mut out, n);
        }
        assert_eq!(out, [0x7f, 0x80, 0x01, 0xc8, 0x01]);

        // Repeated blocks collapse in `Palette`; only the bytes of `BlockData` matter here.
        let g = BlockGrid {
            size: [1; 3],
            palette: vec![block("minecraft:cobblestone"); 200],
            cells: vec![200],
        };
        let data = fastnbt::ByteArray::new(vec![0xc8u8 as i8, 1]);
        assert_eq!(
            root(&g, VERSIONS.last().unwrap())["BlockData"],
            Value::ByteArray(data)
        );
    }
}
