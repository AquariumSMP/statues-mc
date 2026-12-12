//! Voxels turned into blocks of a palette.

use std::collections::HashMap;

use crate::blocks::{BlockDef, filler, nearest};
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
