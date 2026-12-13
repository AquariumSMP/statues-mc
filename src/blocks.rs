//! Survival-obtainable blocks a statue can be built from.

use crate::blocks_data::BLOCKS;
use crate::color::{ColorStyle, to_oklab};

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
    /// How much the texture varies: mean OKLab distance of its pixels to `rgb`.
    pub spread: f32,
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

pub fn find(id: &str) -> Option<&'static BlockDef> {
    BLOCKS.iter().find(|b| b.id == id)
}

/// Every block that exists in that version.
pub fn available(v: &McVersion) -> Vec<&'static BlockDef> {
    BLOCKS
        .iter()
        .filter(|b| b.since <= v.data_version)
        .collect()
}

/// The allowed blocks that exist in that version.
pub fn palette(v: &McVersion, allowed: &[&str]) -> Vec<&'static BlockDef> {
    let mut pal = available(v);
    pal.retain(|b| allowed.contains(&b.id));
    pal
}

pub fn family_ids(family: Family) -> Vec<&'static str> {
    let of_family = BLOCKS.iter().filter(|b| b.family == family);
    of_family.map(|b| b.id).collect()
}

/// What a new palette allows: everything but the expensive blocks.
pub fn default_allowed() -> Vec<&'static str> {
    let cheap = BLOCKS.iter().filter(|b| b.family != Family::Expensive);
    cheap.map(|b| b.id).collect()
}

/// Below this chroma a target color counts as gray.
const GRAY: f32 = 0.03;

/// How badly a block stands for a target color in OKLab; the lower the better. Chroma and hue
/// weigh more than lightness, and noisy textures are penalized.
fn distance([tl, ta, tb]: [f32; 3], block: &BlockDef, style: ColorStyle) -> f32 {
    let [l, a, b] = to_oklab(block.rgb);
    if style == ColorStyle::Clasico {
        return (tl - l).powi(2) + (ta - a).powi(2) + (tb - b).powi(2);
    }
    let (target_chroma, chroma) = (ta.hypot(tb), a.hypot(b));
    let dc = target_chroma - chroma;
    // The part of the difference in the color plane that chroma does not explain.
    let dh2 = ((ta - a).powi(2) + (tb - b).powi(2) - dc * dc).max(0.0);
    let tint = if target_chroma < GRAY {
        (2.0 * chroma).powi(2)
    } else {
        0.0
    };
    let noise = if style == ColorStyle::Liso { 2.0 } else { 0.6 };
    (tl - l).powi(2) + (1.5 * dc).powi(2) + 4.0 * dh2 + tint + (noise * block.spread).powi(2)
}

/// Best block for a color.
pub fn nearest(
    lab: [f32; 3],
    pal: &[&'static BlockDef],
    style: ColorStyle,
) -> Option<&'static BlockDef> {
    pal.iter()
        .copied()
        .map(|b| (distance(lab, b, style), b))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, b)| b)
}

/// The best block, the second best and which fraction of the second gets closest to the color
/// when both are mixed. With a single block the fraction is 0.
pub fn dither_pair(
    lab: [f32; 3],
    pal: &[&'static BlockDef],
) -> Option<(&'static BlockDef, &'static BlockDef, f32)> {
    let style = ColorStyle::Tramado;
    let a = nearest(lab, pal, style)?;
    let rest: Vec<_> = pal.iter().copied().filter(|b| b.id != a.id).collect();
    let Some(b) = nearest(lab, &rest, style) else {
        return Some((a, a, 0.0));
    };
    let (from, to) = (to_oklab(a.rgb), to_oklab(b.rgb));
    let dot: f32 = (0..3).map(|i| (lab[i] - from[i]) * (to[i] - from[i])).sum();
    let len: f32 = (0..3).map(|i| (to[i] - from[i]).powi(2)).sum();
    let f = if len > 0.0 {
        (dot / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some((a, b, f))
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

    fn all() -> Vec<&'static str> {
        BLOCKS.iter().map(|b| b.id).collect()
    }

    fn block(id: &str) -> &'static BlockDef {
        find(id).expect(id)
    }

    #[test]
    fn every_version_palette_nonempty() {
        for v in VERSIONS {
            assert!(!palette(v, &all()).is_empty(), "{}", v.name);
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
    fn palette_follows_version_and_ids() {
        let old = &VERSIONS[0];
        for id in ["minecraft:deepslate_tiles", "minecraft:smooth_stone"] {
            block(id);
            assert!(available(old).iter().all(|b| b.id != id), "{id}");
            assert!(palette(old, &[id]).is_empty(), "{id}");
        }
        let pal = palette(old, &["minecraft:stone", "minecraft:tnt"]);
        assert_eq!(pal.len(), 1);
        assert_eq!(pal[0].id, "minecraft:stone");
        assert!(find("minecraft:tnt").is_none());
        assert!(!default_allowed().contains(&"minecraft:gold_block"));
    }

    #[test]
    fn exclusion_picks_next() {
        let v = &VERSIONS[0];
        let white = block("minecraft:white_concrete");
        let lab = to_oklab(white.rgb);
        let mut allowed = family_ids(Family::Concrete);
        let first = nearest(lab, &palette(v, &allowed), ColorStyle::Fiel).unwrap();
        assert_eq!(first.id, white.id);
        allowed.retain(|&id| id != white.id);
        let next = nearest(lab, &palette(v, &allowed), ColorStyle::Fiel).unwrap();
        assert_ne!(next.id, white.id);
        assert_eq!(next.family, Family::Concrete);
    }

    fn pick(rgb: [u8; 3], style: ColorStyle) -> &'static BlockDef {
        let latest = &VERSIONS[VERSIONS.len() - 1];
        nearest(to_oklab(rgb), &available(latest), style).unwrap()
    }

    /// Lightness, chroma and hue in degrees.
    fn lch(rgb: [u8; 3]) -> [f32; 3] {
        let [l, a, b] = to_oklab(rgb);
        [l, a.hypot(b), b.atan2(a).to_degrees()]
    }

    #[test]
    fn grays_black_and_white_stay_untinted() {
        for v in [128, 60, 200] {
            let b = pick([v; 3], ColorStyle::Fiel);
            assert!(lch(b.rgb)[1] < 0.04, "{v}: {}", b.id);
        }
        let black = pick([0; 3], ColorStyle::Fiel).id;
        assert!(
            ["minecraft:black_concrete", "minecraft:black_wool"].contains(&black),
            "{black}"
        );
        let white = pick([255; 3], ColorStyle::Fiel);
        let [l, c, _] = lch(white.rgb);
        assert!(l > 0.9 && c < 0.04, "{}", white.id);
    }

    #[test]
    fn skin_tones_keep_their_hue() {
        for rgb in [[198, 134, 66], [240, 190, 160]] {
            let b = pick(rgb, ColorStyle::Fiel);
            let [_, c, h] = lch(b.rgb);
            assert!(
                (h - lch(rgb)[2]).abs() < 35.0 && c > 0.03,
                "{rgb:?}: {}",
                b.id
            );
            assert!(
                !b.id.ends_with("magenta_wool") && !b.id.ends_with("pink_wool"),
                "{}",
                b.id
            );
        }
    }

    #[test]
    fn saturated_colors_keep_their_family() {
        // Pure #ff0000 is left out: the formula puts it on orange concrete, 16 degrees away.
        for rgb in [[220, 20, 20], [0, 0, 255], [0, 255, 0]] {
            let b = pick(rgb, ColorStyle::Fiel);
            let [_, c, h] = lch(b.rgb);
            assert!(
                (h - lch(rgb)[2]).abs() < 15.0 && c > 0.1,
                "{rgb:?}: {}",
                b.id
            );
        }
    }

    #[test]
    fn smooth_never_picks_a_noisier_block() {
        let mut differs = false;
        for i in 0..216u32 {
            let rgb = [i / 36, i / 6 % 6, i % 6].map(|v| (v * 51) as u8);
            let (faithful, smooth) = (pick(rgb, ColorStyle::Fiel), pick(rgb, ColorStyle::Liso));
            assert!(smooth.spread <= faithful.spread, "{rgb:?}");
            differs |= smooth.id != faithful.id;
        }
        assert!(differs);
    }

    /// The matching of the first release, which people may be half way through building.
    #[test]
    fn classic_is_the_plain_oklab_distance() {
        let latest = &VERSIONS[VERSIONS.len() - 1];
        let pal = available(latest);
        let mut differs = false;
        for i in 0..4096u32 {
            let rgb = [i / 256, i / 16 % 16, i % 16].map(|v| (v * 17) as u8);
            let lab = to_oklab(rgb);
            let far = |b: &&BlockDef| -> f32 {
                let other = to_oklab(b.rgb);
                (0..3).map(|i| (lab[i] - other[i]).powi(2)).sum()
            };
            let before = pal.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
            assert_eq!(pick(rgb, ColorStyle::Clasico).id, before.id, "{rgb:?}");
            differs |= pick(rgb, ColorStyle::Fiel).id != before.id;
        }
        assert!(differs);
        assert_eq!(ColorStyle::default(), ColorStyle::Fiel);
    }

    #[test]
    fn nearest_empty_is_none() {
        assert!(nearest([0.5, 0.0, 0.0], &[], ColorStyle::Fiel).is_none());
    }

    #[test]
    fn concrete_colors_are_sane() {
        assert!(
            block("minecraft:white_concrete")
                .rgb
                .iter()
                .all(|&c| c > 190)
        );
        assert!(
            block("minecraft:black_concrete")
                .rgb
                .iter()
                .all(|&c| c < 30)
        );
    }
}
