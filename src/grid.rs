//! Voxels turned into blocks of a palette.

use std::collections::HashMap;

use crate::blocks::{BlockDef, McVersion, dither_pair, filler, find, nearest};
use crate::color::{Adjust, ColorStyle, adjust, bayer, to_oklab};
use crate::model::{Cell, Hand, Metal, Options, Pose, ToolKind, Tools, Voxels};
use crate::skin::Skin;

pub struct BlockGrid {
    pub size: [u32; 3],
    /// Only the blocks in use.
    pub palette: Vec<&'static BlockDef>,
    /// Same order as `Voxels::cells`; 0 is air, k is `palette[k - 1]`.
    pub cells: Vec<u16>,
}

#[derive(Debug)]
pub struct EmptyPalette;

/// `real` is the version to take the metal's own block from for tool blades, if wanted.
pub fn quantize(
    v: &Voxels,
    adj: &Adjust,
    pal: &[&'static BlockDef],
    real: Option<&McVersion>,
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
    // Per skin color: the block, the one dithered with it and its fraction.
    let mut matched: HashMap<[u8; 3], (&'static BlockDef, &'static BlockDef, f32)> = HashMap::new();
    // Tool colors are matched as they are: no skin adjustments, and never dithered.
    let mut held: HashMap<[u8; 3], &'static BlockDef> = HashMap::new();
    let mut fill = None;
    let mut cells = Vec::with_capacity(v.cells.len());
    let [sx, _, sz] = v.size;
    for (at, cell) in (0u32..).zip(&v.cells) {
        cells.push(match *cell {
            Cell::Air => 0,
            Cell::Fill => *fill.get_or_insert_with(|| index(filler())),
            Cell::Tool { rgb, blade, metal } => {
                let own = real
                    .filter(|_| blade)
                    .and_then(|v| block_in(metal.block(), v));
                let block = match own.or_else(|| held.get(&rgb).copied()) {
                    Some(block) => block,
                    None => {
                        let block = nearest(to_oklab(rgb), pal, ColorStyle::Fiel);
                        let block = block.ok_or(EmptyPalette)?;
                        held.insert(rgb, block);
                        block
                    }
                };
                index(block)
            }
            Cell::Skin(rgb) => {
                let (a, b, f) = match matched.get(&rgb) {
                    Some(&m) => m,
                    None => {
                        let lab = to_oklab(adjust(rgb, adj));
                        let m = if adj.style == ColorStyle::Tramado {
                            dither_pair(lab, pal)
                        } else {
                            nearest(lab, pal, adj.style).map(|b| (b, b, 0.0))
                        };
                        let m = m.ok_or(EmptyPalette)?;
                        matched.insert(rgb, m);
                        m
                    }
                };
                let cell = [at % sx, at / sx / sz, at / sx % sz];
                index(if f > bayer(cell) { b } else { a })
            }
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

    /// How many changes bring in a block that `v` does not have. They are kept, not applied.
    pub fn unavailable(&self, v: &McVersion) -> usize {
        let replace = self.replace.iter().map(|&(_, to)| to);
        let paint = self.paint.iter().map(|&(_, id)| id);
        replace
            .chain(paint)
            .filter(|id| block_in(id, v).is_none())
            .count()
    }
}

fn block_in(id: &str, v: &McVersion) -> Option<&'static BlockDef> {
    find(id).filter(|b| b.since <= v.data_version)
}

/// The final statue: replacements, then paint. The palette keeps only the blocks in use, each
/// once, in order of first appearance. Painting air does nothing.
pub fn apply(grid: BlockGrid, edits: &Edits, v: &McVersion) -> BlockGrid {
    if edits.replace.is_empty() && edits.paint.is_empty() {
        return grid;
    }
    let mut slots = grid.palette.clone();
    for (from, to) in &edits.replace {
        let Some(to) = block_in(to, v) else {
            continue;
        };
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
            Some((i, block_in(id, v)?))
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

/// Identifies the shape of a statue: whose skin, what it looks like and how it is built. Not the
/// blocks, so that paint and progress outlast a change of block, palette or version.
pub fn geometry_key(user: &str, skin: &Skin, o: &Options, icons: bool) -> String {
    // FNV-1a 64.
    let hash = skin
        .img
        .as_raw()
        .iter()
        .copied()
        .chain([skin.arms as u8])
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, byte| {
            (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let mut key = format!(
        "{}-{hash:016x}-{}-{:?}-{:?}",
        user.to_ascii_lowercase(),
        o.scale,
        o.overlay,
        o.interior
    );
    // Only what differs from the default is added, so that old keys keep matching.
    if o.pose != Pose::default() {
        let angles: Vec<String> = o
            .pose
            .angles()
            .iter()
            .flatten()
            .map(i16::to_string)
            .collect();
        key = format!("{key}-p{}", angles.join("."));
    }
    let Tools { right, left } = o.tools;
    if right.kind != ToolKind::Ninguna || left.kind != ToolKind::Ninguna {
        let code = |hand: Hand| {
            let kind = match hand.kind {
                ToolKind::Ninguna => return "0",
                ToolKind::Pico => 0,
                ToolKind::Espada => 1,
            };
            let metal = match hand.metal {
                Metal::Diamante => 0,
                Metal::Netherita => 1,
            };
            [["PD", "PN"], ["ED", "EN"]][kind][metal]
        };
        // The icons and the drawings differ in shape.
        let from = if icons { 'i' } else { 'd' };
        key = format!("{key}-t{}{}{from}", code(right), code(left));
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::{Family, VERSIONS, family_ids, palette};
    use crate::model::{Interior, Overlay};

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

    fn latest() -> &'static McVersion {
        &VERSIONS[VERSIONS.len() - 1]
    }

    const STONE: &str = "minecraft:stone";
    const TUFF: &str = "minecraft:tuff";
    const DIRT: &str = "minecraft:cobblestone";

    /// Saved paint and progress are filed under this exact text.
    #[test]
    fn default_key_keeps_its_format() {
        use crate::skin::{ArmModel, test_skin};
        let skin = test_skin(ArmModel::Classic);
        assert_eq!(
            geometry_key("Notch", &skin, &Options::default(), false),
            "notch-1c1762232b05655f-1-Relief-Hollow"
        );
    }

    #[test]
    fn key_follows_the_geometry_only() {
        use crate::skin::{ArmModel, test_skin};
        let skin = test_skin(ArmModel::Classic);
        let o = Options::default();
        let key = geometry_key("Notch", &skin, &o, false);
        assert_eq!(key, geometry_key("notch", &skin, &o, false));
        assert_ne!(key, geometry_key("jeb_", &skin, &o, false));
        assert_ne!(
            key,
            geometry_key("Notch", &test_skin(ArmModel::Slim), &o, false)
        );
        let mut painted = skin.clone();
        painted.img.get_pixel_mut(8, 8).0[0] ^= 1;
        assert_ne!(key, geometry_key("Notch", &painted, &o, false));
        for other in [
            Options { scale: 2, ..o },
            Options {
                overlay: Overlay::Flat,
                ..o
            },
            Options {
                interior: Interior::Solid,
                ..o
            },
        ] {
            assert_ne!(key, geometry_key("Notch", &skin, &other, false));
        }
    }

    #[test]
    fn key_of_a_pose_adds_its_angles() {
        use crate::model::Preset;
        use crate::skin::{ArmModel, test_skin};
        let skin = test_skin(ArmModel::Classic);
        let standing = Options::default();
        let waving = Options {
            pose: Preset::Saludando.pose(),
            ..standing
        };
        assert_eq!(
            geometry_key("Notch", &skin, &waving, false),
            format!(
                "{}-p0.-10.0.0.0.150.0.0.0.0.0.0.0.0.0",
                geometry_key("Notch", &skin, &standing, false)
            )
        );
    }

    #[test]
    fn key_of_held_tools_adds_them() {
        use crate::skin::{ArmModel, test_skin};
        let skin = test_skin(ArmModel::Classic);
        let bare = Options::default();
        let armed = Options {
            tools: Tools {
                right: Hand {
                    kind: ToolKind::Pico,
                    metal: Metal::Diamante,
                },
                left: Hand {
                    kind: ToolKind::Ninguna,
                    metal: Metal::Netherita,
                },
            },
            ..bare
        };
        let key = geometry_key("Notch", &skin, &bare, true);
        assert_eq!(key, geometry_key("Notch", &skin, &bare, false));
        for (icons, from) in [(true, 'i'), (false, 'd')] {
            let got = geometry_key("Notch", &skin, &armed, icons);
            assert_eq!(got, format!("{key}-tPD0{from}"));
        }
    }

    #[test]
    fn real_blocks_are_for_blades_in_versions_that_have_them() {
        let pal = palette(latest(), &family_ids(Family::Wool));
        let tool = |blade, metal| Cell::Tool {
            rgb: [74, 237, 217],
            blade,
            metal,
        };
        let v = voxels(vec![
            tool(true, Metal::Diamante),
            tool(true, Metal::Netherita),
            tool(false, Metal::Diamante),
        ]);
        let used = |real| {
            let g = quantize(&v, &Adjust::default(), &pal, real).unwrap();
            let id = |k: &u16| g.palette[usize::from(*k) - 1].id;
            g.cells.iter().map(id).collect::<Vec<_>>()
        };
        let from_palette = used(None);
        assert!(from_palette.iter().all(|id| id.ends_with("wool")));
        let new = used(Some(latest()));
        assert_eq!(
            new[..2],
            ["minecraft:diamond_block", "minecraft:netherite_block"]
        );
        assert_eq!(new[2], from_palette[2]);
        // 1.12.2 has no netherite.
        let old = used(Some(&VERSIONS[0]));
        assert_eq!(old[..2], ["minecraft:diamond_block", from_palette[1]]);
    }

    #[test]
    fn replacement_merges_and_materials_add_up() {
        let mut edits = Edits::default();
        edits.replace(TUFF, STONE);
        let g = apply(statue(), &edits, latest());
        assert_eq!(ids(&g), [STONE]);
        assert_eq!(g.cells, [1, 1, 0, 1]);
        assert_eq!(crate::materials::materials(&g)[0].count, 3);
        // In order: what became stone follows stone.
        edits.replace(STONE, DIRT);
        assert_eq!(ids(&apply(statue(), &edits, latest())), [DIRT]);
    }

    #[test]
    fn paint_wins_and_air_stays() {
        let mut edits = Edits::default();
        edits.replace(STONE, TUFF);
        edits.paint([0, 0, 0], STONE);
        edits.paint([0, 0, 0], DIRT);
        edits.paint([2, 0, 0], DIRT);
        edits.paint([9, 9, 9], DIRT);
        let g = apply(statue(), &edits, latest());
        assert_eq!(ids(&g), [DIRT, TUFF]);
        assert_eq!(g.cells, [1, 2, 0, 2]);
        // Replacing later includes what was painted.
        edits.replace(DIRT, STONE);
        assert_eq!(ids(&apply(statue(), &edits, latest())), [STONE, TUFF]);
    }

    #[test]
    fn unavailable_targets_are_kept_but_not_applied() {
        let mut edits = Edits::default();
        edits.replace(STONE, TUFF);
        edits.paint([1, 0, 0], TUFF);
        let kept = edits.clone();
        // Tuff does not exist in 1.12.2.
        assert_eq!(edits.unavailable(&VERSIONS[0]), 2);
        assert_eq!(edits.unavailable(latest()), 0);
        let g = apply(statue(), &edits, &VERSIONS[0]);
        assert_eq!(ids(&g), ids(&statue()));
        assert_eq!(g.cells, statue().cells);
        assert_eq!(edits, kept);
    }

    #[test]
    fn quantize_empty_palette_errs() {
        let v = voxels(vec![Cell::Fill]);
        assert!(quantize(&v, &Adjust::default(), &[], None).is_err());
    }

    #[test]
    fn fill_uses_cobblestone() {
        let pal = palette(&VERSIONS[0], &family_ids(Family::Wool));
        let v = voxels(vec![Cell::Air, Cell::Fill]);
        let g = quantize(&v, &Adjust::default(), &pal, None).unwrap();
        assert_eq!(g.size, v.size);
        assert_eq!(g.cells, [0, 1]);
        assert_eq!(g.palette.len(), 1);
        assert_eq!(g.palette[0].id, "minecraft:cobblestone");
    }

    #[test]
    fn dithering_mixes_two_blocks_and_is_stable() {
        let pal = palette(&VERSIONS[0], &family_ids(Family::Concrete));
        let adj = Adjust {
            style: ColorStyle::Tramado,
            ..Adjust::default()
        };
        let v = Voxels {
            size: [4, 4, 4],
            cells: vec![Cell::Skin([180; 3]); 64],
        };
        let g = quantize(&v, &adj, &pal, None).unwrap();
        assert_eq!(g.palette.len(), 2);
        assert_eq!(quantize(&v, &adj, &pal, None).unwrap().cells, g.cells);
        let one = quantize(&v, &adj, &pal[..1], None).unwrap();
        assert!(one.cells.iter().all(|&c| c == 1));
    }

    #[test]
    fn adjust_applies_before_matching() {
        let pal = palette(&VERSIONS[0], &family_ids(Family::Concrete));
        let dark = Adjust {
            brightness: -1.0,
            ..Adjust::default()
        };
        let v = voxels(vec![Cell::Skin([255; 3]), Cell::Skin([255; 3])]);
        let g = quantize(&v, &dark, &pal, None).unwrap();
        assert_eq!(g.cells, [1, 1]);
        assert_eq!(g.palette[0].id, "minecraft:black_concrete");
    }
}
