//! Survival-obtainable blocks a statue can be built from.

use crate::blocks_data::BLOCKS;
use crate::color::to_oklab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Wool,
    Concrete,
    Terracotta,
    Planks,
    Stone,
    Masonry,
    Other,
    Expensive,
}

/// How a block is written for 1.12.2.
#[derive(Debug)]
pub struct Legacy {
    pub name: &'static str,
    pub props: &'static [(&'static str, &'static str)],
    pub id: u8,
    pub data: u8,
}

#[derive(Debug)]
pub struct BlockDef {
    pub id: &'static str,
    /// DataVersion of the first offered release that has the block.
    pub since: u32,
    pub legacy: Option<Legacy>,
    pub rgb: [u8; 3],
    pub family: Family,
}

#[derive(Debug)]
pub struct McVersion {
    pub name: &'static str,
    pub data_version: u32,
    pub height: u32,
}

const fn version(name: &'static str, data_version: u32, height: u32) -> McVersion {
    McVersion {
        name,
        data_version,
        height,
    }
}

pub const VERSIONS: &[McVersion] = &[
    version("1.12.2", 1343, 256),
    version("1.13.2", 1631, 256),
    version("1.14.4", 1976, 256),
    version("1.15.2", 2230, 256),
    version("1.16.5", 2586, 256),
    version("1.17.1", 2730, 256),
    version("1.18.2", 2975, 384),
    version("1.19.4", 3337, 384),
    version("1.20.1", 3465, 384),
    version("1.20.6", 3839, 384),
    version("1.21.1", 3955, 384),
    version("1.21.4", 4189, 384),
    version("1.21.11", 4671, 384),
    version("26.1.2", 4790, 384),
    version("26.2", 4903, 384),
    version("26.3", 5023, 384),
    version("26.4", 5136, 384),
];

pub fn palette(v: &McVersion, families: &[Family], excluded: &[&str]) -> Vec<&'static BlockDef> {
    BLOCKS
        .iter()
        .filter(|b| {
            b.since <= v.data_version && families.contains(&b.family) && !excluded.contains(&b.id)
        })
        .collect()
}

/// Closest block by OKLab distance.
pub fn nearest(lab: [f32; 3], pal: &[&'static BlockDef]) -> Option<&'static BlockDef> {
    let dist = |b: &BlockDef| {
        let other = to_oklab(b.rgb);
        (0..3).map(|i| (lab[i] - other[i]).powi(2)).sum::<f32>()
    };
    pal.iter()
        .copied()
        .min_by(|a, b| dist(a).total_cmp(&dist(b)))
}

/// Block for the solid interior, regardless of families and exclusions.
pub fn filler() -> &'static BlockDef {
    BLOCKS
        .iter()
        .find(|b| b.id == "minecraft:cobblestone")
        .expect("the generated table has cobblestone")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[Family] = &[
        Family::Wool,
        Family::Concrete,
        Family::Terracotta,
        Family::Planks,
        Family::Stone,
        Family::Masonry,
        Family::Other,
        Family::Expensive,
    ];

    fn find(id: &str) -> &'static BlockDef {
        BLOCKS.iter().find(|b| b.id == id).expect(id)
    }

    #[test]
    fn every_version_palette_nonempty() {
        for v in VERSIONS {
            assert!(!palette(v, ALL, &[]).is_empty(), "{}", v.name);
        }
        assert_eq!(filler().id, "minecraft:cobblestone");
    }

    #[test]
    fn every_1_12_block_has_legacy() {
        assert!(!BLOCKS.is_empty());
        for b in BLOCKS {
            assert_eq!(b.since <= 1343, b.legacy.is_some(), "{}", b.id);
        }
    }

    #[test]
    fn no_unwaxed_copper() {
        let mut copper = BLOCKS.iter().filter(|b| b.id.contains("copper")).peekable();
        assert!(copper.peek().is_some());
        assert!(copper.all(|b| b.id.starts_with("minecraft:waxed_")));
    }

    #[test]
    fn version_filter() {
        let old = palette(&VERSIONS[0], ALL, &[]);
        for id in ["minecraft:deepslate_tiles", "minecraft:smooth_stone"] {
            assert!(old.iter().all(|b| b.id != id), "{id}");
            find(id);
        }
    }

    #[test]
    fn exclusion_picks_next() {
        let v = &VERSIONS[0];
        let white = find("minecraft:white_concrete");
        let lab = to_oklab(white.rgb);
        let first = nearest(lab, &palette(v, &[Family::Concrete], &[])).unwrap();
        assert_eq!(first.id, white.id);
        let next = nearest(lab, &palette(v, &[Family::Concrete], &[white.id])).unwrap();
        assert_ne!(next.id, white.id);
        assert_eq!(next.family, Family::Concrete);
    }

    #[test]
    fn nearest_empty_is_none() {
        assert!(nearest([0.5, 0.0, 0.0], &[]).is_none());
    }

    #[test]
    fn concrete_colors_are_sane() {
        assert!(
            find("minecraft:white_concrete")
                .rgb
                .iter()
                .all(|&c| c > 190)
        );
        assert!(find("minecraft:black_concrete").rgb.iter().all(|&c| c < 30));
    }
}
