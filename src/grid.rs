//! Voxels turned into blocks of a palette.

use std::collections::HashMap;

use crate::blocks::{BlockDef, McVersion, filler, find, nearest};
use crate::color::{Adjust, adjust, to_oklab};
use crate::model::{Cell, Voxels};

pub struct BlockGrid {
    pub size: [u32; 3],
    /// Only the blocks in use.
    pub palette: Vec<&'static BlockDef>,
    /// Same order as `Voxels::cells`; 0 is air, k is `palette[k - 1]`.
    pub cells: Vec<u16>,
}

#[derive(Debug)]
pub struct EmptyPalette;

pub fn quantize(
    v: &Voxels,
    adj: &Adjust,
    pal: &[&'static BlockDef],
) -> Result<BlockGrid, EmptyPalette> {
    if pal.is_empty() {
        return Err(EmptyPalette);
    }
    let mut used: Vec<&'static BlockDef> = Vec::new();
    let mut index = |block: &'static BlockDef| {
        let i = used
            .iter()
            .position(|b| b.id == block.id)
            .unwrap_or_else(|| {
                used.push(block);
                used.len() - 1
            });
        i as u16 + 1
    };
    let mut matched: HashMap<[u8; 3], u16> = HashMap::new();
    let mut fill = None;
    let mut cells = Vec::with_capacity(v.cells.len());
    for cell in &v.cells {
        cells.push(match *cell {
            Cell::Air => 0,
            Cell::Fill => *fill.get_or_insert_with(|| index(filler())),
            Cell::Skin(rgb) => match matched.get(&rgb) {
                Some(&k) => k,
                None => {
                    let lab = to_oklab(adjust(rgb, adj));
                    let k = index(nearest(lab, pal).ok_or(EmptyPalette)?);
                    matched.insert(rgb, k);
                    k
                }
            },
        });
    }
    Ok(BlockGrid {
        size: v.size,
        palette: used,
        cells,
    })
}

/// The user's changes on top of the quantized statue.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Edits {
    /// `(from, to)` over the whole statue, applied in order.
    pub replace: Vec<(&'static str, &'static str)>,
    /// Single blocks, one entry per cell. They win over the replacements.
    pub paint: Vec<([u32; 3], &'static str)>,
}

impl Edits {
    pub fn replace(&mut self, from: &'static str, to: &'static str) {
        if from == to {
            return;
        }
        self.replace.push((from, to));
        // "Change X into Y" includes the X painted by hand.
        for (_, id) in &mut self.paint {
            if *id == from {
                *id = to;
            }
        }
    }

    pub fn paint(&mut self, cell: [u32; 3], id: &'static str) {
        match self.paint.iter_mut().find(|(c, _)| *c == cell) {
            Some((_, old)) => *old = id,
            None => self.paint.push((cell, id)),
        }
    }

    /// Drops what would bring in a block that `v` does not have; returns how much was dropped.
    pub fn prune(&mut self, v: &McVersion) -> usize {
        let exists = |id: &str| find(id).is_some_and(|b| b.since <= v.data_version);
        let before = self.replace.len() + self.paint.len();
        self.replace.retain(|(_, to)| exists(to));
        self.paint.retain(|(_, id)| exists(id));
        before - self.replace.len() - self.paint.len()
    }
}

/// The final statue: replacements, then paint. The palette keeps only the blocks in use, each
/// once, in order of first appearance. Painting air does nothing.
pub fn apply(grid: BlockGrid, edits: &Edits) -> BlockGrid {
    if edits.replace.is_empty() && edits.paint.is_empty() {
        return grid;
    }
    let mut slots = grid.palette.clone();
    for (from, to) in &edits.replace {
        let Some(to) = find(to) else { continue };
        for slot in slots.iter_mut().filter(|b| b.id == *from) {
            *slot = to;
        }
    }
    let [sx, sy, sz] = grid.size;
    let painted: HashMap<usize, &'static BlockDef> = edits
        .paint
        .iter()
        .filter(|([x, y, z], _)| *x < sx && *y < sy && *z < sz)
        .filter_map(|&([x, y, z], id)| {
            let i = (y as usize * sz as usize + z as usize) * sx as usize + x as usize;
            Some((i, find(id)?))
        })
        .collect();
    let mut palette: Vec<&'static BlockDef> = Vec::new();
    let cells = grid
        .cells
        .iter()
        .enumerate()
        .map(|(i, &k)| {
            let Some(&slot) = usize::from(k).checked_sub(1).and_then(|k| slots.get(k)) else {
                return 0;
            };
            let block = painted.get(&i).copied().unwrap_or(slot);
            let at = palette.iter().position(|b| b.id == block.id);
            let at = at.unwrap_or_else(|| {
                palette.push(block);
                palette.len() - 1
            });
            at as u16 + 1
        })
        .collect();
    BlockGrid {
        size: grid.size,
        palette,
        cells,
    }
}

/// FNV-1a 64 of what is built: the same statue gets the same key in every session.
pub fn grid_key(g: &BlockGrid) -> String {
    let size = g.size.iter().flat_map(|n| n.to_le_bytes());
    let cells = g.cells.iter().flat_map(|k| k.to_le_bytes());
    // The separator keeps "ab","c" apart from "a","bc".
    let ids = g.palette.iter().flat_map(|b| b.id.bytes().chain([0]));
    let hash = size
        .chain(cells)
        .chain(ids)
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, byte| {
            (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::{Family, VERSIONS, family_ids, palette};

    fn voxels(cells: Vec<Cell>) -> Voxels {
        Voxels {
            size: [cells.len() as u32, 1, 1],
            cells,
        }
    }

    fn statue() -> BlockGrid {
        BlockGrid {
            size: [4, 1, 1],
            palette: ["stone", "tuff"]
                .map(|n| find(&format!("minecraft:{n}")).unwrap())
                .to_vec(),
            cells: vec![1, 2, 0, 1],
        }
    }

    fn ids(g: &BlockGrid) -> Vec<&str> {
        g.palette.iter().map(|b| b.id).collect()
    }

    const STONE: &str = "minecraft:stone";
    const TUFF: &str = "minecraft:tuff";
    const DIRT: &str = "minecraft:cobblestone";

    #[test]
    fn key_is_stable_and_follows_the_statue() {
        let key = grid_key(&statue());
        assert_eq!(key, grid_key(&statue()));
        let mut other = statue();
        other.cells[0] = 2;
        assert_ne!(key, grid_key(&other));
        let mut edits = Edits::default();
        edits.replace(TUFF, DIRT);
        assert_ne!(key, grid_key(&apply(statue(), &edits)));
        // Painting a block as it already was changes nothing.
        let mut edits = Edits::default();
        edits.paint([0, 0, 0], STONE);
        assert_eq!(key, grid_key(&apply(statue(), &edits)));
    }

    #[test]
    fn replacement_merges_and_materials_add_up() {
        let mut edits = Edits::default();
        edits.replace(TUFF, STONE);
        let g = apply(statue(), &edits);
        assert_eq!(ids(&g), [STONE]);
        assert_eq!(g.cells, [1, 1, 0, 1]);
        assert_eq!(crate::materials::materials(&g)[0].count, 3);
        // In order: what became stone follows stone.
        edits.replace(STONE, DIRT);
        assert_eq!(ids(&apply(statue(), &edits)), [DIRT]);
    }

    #[test]
    fn paint_wins_and_air_stays() {
        let mut edits = Edits::default();
        edits.replace(STONE, TUFF);
        edits.paint([0, 0, 0], STONE);
        edits.paint([0, 0, 0], DIRT);
        edits.paint([2, 0, 0], DIRT);
        edits.paint([9, 9, 9], DIRT);
        let g = apply(statue(), &edits);
        assert_eq!(ids(&g), [DIRT, TUFF]);
        assert_eq!(g.cells, [1, 2, 0, 2]);
        // Replacing later includes what was painted.
        edits.replace(DIRT, STONE);
        assert_eq!(ids(&apply(statue(), &edits)), [STONE, TUFF]);
    }

    #[test]
    fn older_version_drops_unavailable_targets() {
        let mut edits = Edits::default();
        edits.replace(STONE, TUFF);
        edits.replace(TUFF, DIRT);
        edits.paint([0, 0, 0], TUFF);
        edits.paint([1, 0, 0], STONE);
        assert_eq!(edits.prune(&VERSIONS[VERSIONS.len() - 1]), 0);
        // Tuff does not exist in 1.12.2.
        assert_eq!(edits.prune(&VERSIONS[0]), 2);
        assert_eq!(edits.replace, [(TUFF, DIRT)]);
        assert_eq!(edits.paint, [([1, 0, 0], STONE)]);
    }

    #[test]
    fn quantize_empty_palette_errs() {
        let v = voxels(vec![Cell::Fill]);
        assert!(quantize(&v, &Adjust::default(), &[]).is_err());
    }

    #[test]
    fn fill_uses_cobblestone() {
        let pal = palette(&VERSIONS[0], &family_ids(Family::Wool));
        let v = voxels(vec![Cell::Air, Cell::Fill]);
        let g = quantize(&v, &Adjust::default(), &pal).unwrap();
        assert_eq!(g.size, v.size);
        assert_eq!(g.cells, [0, 1]);
        assert_eq!(g.palette.len(), 1);
        assert_eq!(g.palette[0].id, "minecraft:cobblestone");
    }

    #[test]
    fn adjust_applies_before_matching() {
        let pal = palette(&VERSIONS[0], &family_ids(Family::Concrete));
        let dark = Adjust {
            brightness: -1.0,
            ..Adjust::default()
        };
        let v = voxels(vec![Cell::Skin([255; 3]), Cell::Skin([255; 3])]);
        let g = quantize(&v, &dark, &pal).unwrap();
        assert_eq!(g.cells, [1, 1]);
        assert_eq!(g.palette[0].id, "minecraft:black_concrete");
    }
}
