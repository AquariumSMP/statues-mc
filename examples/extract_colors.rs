//! Development tool: regenerates `src/blocks_data.rs` from the client jar textures.
//!
//! `cargo run --example extract_colors <download-dir> && cargo fmt`
//! The download directory must be outside the repository.

use std::error::Error;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Read as _;
use std::path::Path;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RELEASE: &str = "26.4";
const V1_12: u32 = 1343;

// The same color math the program matches with.
#[allow(dead_code)]
#[path = "../src/color.rs"]
mod color;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Props = Vec<(&'static str, &'static str)>;

struct Block {
    id: String,
    texture: String,
    since: u32,
    family: &'static str,
    legacy: Option<(&'static str, Props, u8, u8)>,
}

fn block(id: impl Into<String>, since: u32, family: &'static str) -> Block {
    let id = id.into();
    Block {
        texture: id.clone(),
        id,
        since,
        family,
        legacy: None,
    }
}

impl Block {
    fn texture(mut self, name: &str) -> Self {
        self.texture = name.into();
        self
    }

    fn legacy(mut self, name: &'static str, props: Props, id: u8, data: u8) -> Self {
        self.legacy = Some((name, props, id, data));
        self
    }
}

fn blocks() -> Vec<Block> {
    let old = |id: &str, family| block(id, V1_12, family);
    let mut out = Vec::new();

    // (modern colour, 1.12 colour), in data value order.
    let colors = [
        ("white", "white"),
        ("orange", "orange"),
        ("magenta", "magenta"),
        ("light_blue", "light_blue"),
        ("yellow", "yellow"),
        ("lime", "lime"),
        ("pink", "pink"),
        ("gray", "gray"),
        ("light_gray", "silver"),
        ("cyan", "cyan"),
        ("purple", "purple"),
        ("blue", "blue"),
        ("brown", "brown"),
        ("green", "green"),
        ("red", "red"),
        ("black", "black"),
    ];
    for (suffix, family, name, id) in [
        ("wool", "Wool", "wool", 35),
        ("concrete", "Concrete", "concrete", 251),
        ("terracotta", "Terracotta", "stained_hardened_clay", 159),
    ] {
        for ((color, old_color), data) in colors.into_iter().zip(0..) {
            out.push(old(&format!("{color}_{suffix}"), family).legacy(
                name,
                vec![("color", old_color)],
                id,
                data,
            ));
        }
    }
    out.push(old("terracotta", "Terracotta").legacy("hardened_clay", vec![], 172, 0));

    for (wood, data) in ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"]
        .into_iter()
        .zip(0..)
    {
        out.push(old(&format!("{wood}_planks"), "Planks").legacy(
            "planks",
            vec![("variant", wood)],
            5,
            data,
        ));
    }

    // (modern id, 1.12 variant), in data value order.
    let stones = [
        ("stone", "stone"),
        ("granite", "granite"),
        ("polished_granite", "smooth_granite"),
        ("diorite", "diorite"),
        ("polished_diorite", "smooth_diorite"),
        ("andesite", "andesite"),
        ("polished_andesite", "smooth_andesite"),
    ];
    for ((id, variant), data) in stones.into_iter().zip(0..) {
        out.push(old(id, "Stone").legacy("stone", vec![("variant", variant)], 1, data));
    }
    for (variant, data) in ["prismarine", "prismarine_bricks", "dark_prismarine"]
        .into_iter()
        .zip(0..)
    {
        out.push(old(variant, "Masonry").legacy(
            "prismarine",
            vec![("variant", variant)],
            168,
            data,
        ));
    }
    for (variant, data) in ["dirt", "coarse_dirt"].into_iter().zip(0..) {
        let props = vec![("variant", variant), ("snowy", "false")];
        out.push(old(variant, "Other").legacy("dirt", props, 3, data));
    }

    for (variant, data) in ["mossy", "cracked", "chiseled"].into_iter().zip(1..) {
        let legacy = match variant {
            "mossy" => "mossy_stonebrick",
            "cracked" => "cracked_stonebrick",
            _ => "chiseled_stonebrick",
        };
        out.push(old(&format!("{variant}_stone_bricks"), "Stone").legacy(
            "stonebrick",
            vec![("variant", legacy)],
            98,
            data,
        ));
    }
    out.push(old("mossy_cobblestone", "Stone").legacy("mossy_cobblestone", vec![], 48, 0));

    // Blocks whose 1.12 form has data value 0.
    for (b, name, props, id) in [
        (old("cobblestone", "Stone"), "cobblestone", vec![], 4),
        (
            old("stone_bricks", "Stone"),
            "stonebrick",
            vec![("variant", "stonebrick")],
            98,
        ),
        (old("bricks", "Masonry"), "brick_block", vec![], 45),
        (
            old("sandstone", "Masonry"),
            "sandstone",
            vec![("type", "sandstone")],
            24,
        ),
        (
            old("red_sandstone", "Masonry"),
            "red_sandstone",
            vec![("type", "red_sandstone")],
            179,
        ),
        (old("netherrack", "Other"), "netherrack", vec![], 87),
        (old("end_stone", "Other"), "end_stone", vec![], 121),
        (old("nether_bricks", "Masonry"), "nether_brick", vec![], 112),
        (
            old("red_nether_bricks", "Masonry"),
            "red_nether_brick",
            vec![],
            215,
        ),
        (old("purpur_block", "Masonry"), "purpur_block", vec![], 201),
        (old("obsidian", "Other"), "obsidian", vec![], 49),
        (
            old("snow_block", "Other").texture("snow"),
            "snow",
            vec![],
            80,
        ),
        (old("clay", "Other"), "clay", vec![], 82),
        (
            old("quartz_block", "Other").texture("quartz_block_side"),
            "quartz_block",
            vec![("variant", "default")],
            155,
        ),
        (
            old("nether_wart_block", "Other"),
            "nether_wart_block",
            vec![],
            214,
        ),
        (old("packed_ice", "Other"), "packed_ice", vec![], 174),
        (old("gold_block", "Expensive"), "gold_block", vec![], 41),
        (old("iron_block", "Expensive"), "iron_block", vec![], 42),
        (
            old("diamond_block", "Expensive"),
            "diamond_block",
            vec![],
            57,
        ),
        (
            old("emerald_block", "Expensive"),
            "emerald_block",
            vec![],
            133,
        ),
        (old("lapis_block", "Expensive"), "lapis_block", vec![], 22),
    ] {
        out.push(b.legacy(name, props, id, 0));
    }

    for (since, family, ids) in [
        (1952, "Stone", &["smooth_stone"][..]),
        (2230, "Other", &["honeycomb_block"]),
        (2566, "Planks", &["crimson_planks", "warped_planks"]),
        (
            2566,
            "Stone",
            &["polished_blackstone", "polished_blackstone_bricks"],
        ),
        (2566, "Expensive", &["netherite_block"]),
        (
            2724,
            "Stone",
            &[
                "cobbled_deepslate",
                "polished_deepslate",
                "deepslate_bricks",
                "deepslate_tiles",
                "tuff",
                "calcite",
                "dripstone_block",
            ],
        ),
        (2724, "Other", &["moss_block", "amethyst_block"]),
        (3105, "Planks", &["mangrove_planks"]),
        (3105, "Masonry", &["mud_bricks"]),
        (
            2566,
            "Stone",
            &[
                "cracked_polished_blackstone_bricks",
                "chiseled_polished_blackstone",
            ],
        ),
        (
            2724,
            "Stone",
            &[
                "smooth_basalt",
                "cracked_deepslate_bricks",
                "cracked_deepslate_tiles",
                "chiseled_deepslate",
            ],
        ),
        (3953, "Stone", &["polished_tuff", "tuff_bricks"]),
        (3105, "Other", &["packed_mud"]),
        (3463, "Planks", &["cherry_planks", "bamboo_planks"]),
        (4189, "Planks", &["pale_oak_planks"]),
    ] {
        out.extend(ids.iter().map(|&id| block(id, since, family)));
    }
    // Waxed copper has no texture of its own.
    for stage in ["", "exposed_", "weathered_", "oxidized_"] {
        let texture = if stage.is_empty() {
            "copper_block".into()
        } else {
            format!("{stage}copper")
        };
        let id = if stage.is_empty() {
            "waxed_copper_block".into()
        } else {
            format!("waxed_{stage}copper")
        };
        out.push(block(id, 2724, "Expensive").texture(&texture));
    }
    out
}

fn get(url: &str) -> Result<Vec<u8>> {
    let body = ureq::get(url).call()?.into_body();
    Ok(body
        .into_with_config()
        .limit(256 * 1024 * 1024)
        .read_to_vec()?)
}

fn get_json(url: &str) -> Result<serde_json::Value> {
    Ok(serde_json::from_slice(&get(url)?)?)
}

fn client_url() -> Result<String> {
    let manifest = get_json(MANIFEST_URL)?;
    let version_url = manifest["versions"]
        .as_array()
        .and_then(|all| all.iter().find(|v| v["id"] == RELEASE))
        .and_then(|v| v["url"].as_str())
        .ok_or("release not in the version manifest")?;
    let version = get_json(version_url)?;
    let url = version["downloads"]["client"]["url"]
        .as_str()
        .ok_or("version JSON has no client download")?;
    Ok(url.into())
}

fn to_linear(v: u8) -> f64 {
    let c = f64::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f64) -> u8 {
    let v = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round() as u8
}

/// Linear-light mean of the first 16x16 frame, which must be fully opaque, and the mean OKLab
/// distance of its pixels to it.
fn measure(png: &[u8]) -> Result<([u8; 3], f32)> {
    let img = image::load_from_memory(png)?.to_rgba8();
    if img.width() != 16 || img.height() < 16 {
        return Err(format!("unexpected size {}x{}", img.width(), img.height()).into());
    }
    let mut sum = [0.0; 3];
    for y in 0..16 {
        for x in 0..16 {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            if a != 255 {
                return Err(format!("transparent pixel at {x},{y}").into());
            }
            for (total, v) in sum.iter_mut().zip([r, g, b]) {
                *total += to_linear(v);
            }
        }
    }
    let mean = sum.map(|total| to_srgb(total / 256.0));
    let target = color::to_oklab(mean);
    let mut spread = 0.0;
    for y in 0..16 {
        for x in 0..16 {
            let [r, g, b, _] = img.get_pixel(x, y).0;
            let lab = color::to_oklab([r, g, b]);
            let squares: f32 = (0..3).map(|i| (lab[i] - target[i]).powi(2)).sum();
            spread += squares.sqrt();
        }
    }
    Ok((mean, spread / 256.0))
}

fn entry(block: &Block, (rgb, spread): ([u8; 3], f32)) -> String {
    let legacy = match &block.legacy {
        None => "None".into(),
        Some((name, props, id, data)) => format!(
            "Some(Legacy {{ name: \"minecraft:{name}\", props: &{props:?}, id: {id}, data: {data} }})"
        ),
    };
    format!(
        "BlockDef {{ id: \"minecraft:{}\", since: {}, legacy: {legacy}, rgb: {rgb:?}, spread: {spread:.3}, family: Family::{} }},",
        block.id, block.since, block.family
    )
}

fn main() -> Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("usage: extract_colors <download-dir>")?;
    let jar_path = Path::new(&dir).join("client.jar");
    fs::write(&jar_path, get(&client_url()?)?)?;
    let mut jar = zip::ZipArchive::new(File::open(&jar_path)?)?;

    let mut entries = String::new();
    let mut failed = Vec::new();
    for block in blocks() {
        let path = format!("assets/minecraft/textures/block/{}.png", block.texture);
        let color = (|| -> Result<([u8; 3], f32)> {
            let mut png = Vec::new();
            jar.by_name(&path)?.take(1 << 20).read_to_end(&mut png)?;
            measure(&png)
        })();
        match color {
            Ok(measured) => writeln!(entries, "    {}", entry(&block, measured))?,
            Err(e) => failed.push(format!("minecraft:{} ({path}): {e}", block.id)),
        }
    }
    if !failed.is_empty() {
        return Err(format!("unusable textures:\n{}", failed.join("\n")).into());
    }

    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/blocks_data.rs");
    fs::write(
        &out,
        format!(
            "// Generated by examples/extract_colors.rs from the {RELEASE} client jar. Do not edit.\n\
             use crate::blocks::{{BlockDef, Family, Legacy}};\n\n\
             pub const BLOCKS: &[BlockDef] = &[\n{entries}];\n"
        ),
    )?;
    println!("wrote {}", out.display());
    Ok(())
}
