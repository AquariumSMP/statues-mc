//! Real block textures, taken from the official client jar into the user's own cache.
//! The download is untrusted, and no texture is ever distributed with the program.

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui;
use image::{ImageFormat, ImageReader, Limits, RgbaImage};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::http::Uri;

use crate::blocks_data::BLOCKS;
use crate::items::{ICONS, Items, STICK};

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const HOSTS: [&str; 2] = ["piston-meta.mojang.com", "piston-data.mojang.com"];
const MAX_JSON: u64 = 1024 * 1024;
const MAX_JAR: u64 = 256 * 1024 * 1024;
const MAX_ENTRY: u64 = 1024 * 1024;
/// Written last, naming the textures asked for: it means the cache is complete.
const MARKER: &str = "version.txt";
/// Atlas entry that is plain white, for faces drawn in a flat color.
pub const WHITE: &str = "__white";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
// The variant is named after the four sides of a block.
#[allow(clippy::enum_variant_names)]
pub enum Side {
    Top,
    Side,
    Bottom,
}

#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("sin conexión")]
    Network,
    #[error("respuesta no válida de Mojang")]
    BadResponse,
    #[error("no se pudieron guardar en disco")]
    Disk,
}

/// File name, without `.png`, of the texture on that side of the block.
pub fn texture_name(id: &str, side: Side) -> String {
    let id = id.trim_start_matches("minecraft:");
    let pick = |top: &str, around: &str, bottom: &str| {
        match side {
            Side::Top => top,
            Side::Side => around,
            Side::Bottom => bottom,
        }
        .to_owned()
    };
    match id {
        "sandstone" => pick("sandstone_top", "sandstone", "sandstone_bottom"),
        "red_sandstone" => pick("red_sandstone_top", "red_sandstone", "red_sandstone_bottom"),
        "quartz_block" => pick(
            "quartz_block_top",
            "quartz_block_side",
            "quartz_block_bottom",
        ),
        "snow_block" => "snow".to_owned(),
        "waxed_copper_block" => "copper_block".to_owned(),
        // Waxed copper has no texture of its own.
        _ => match id.strip_prefix("waxed_") {
            Some(plain) if plain.ends_with("copper") => plain.to_owned(),
            _ => id.to_owned(),
        },
    }
}

/// Every texture the block table needs.
pub fn all_names() -> BTreeSet<String> {
    BLOCKS
        .iter()
        .flat_map(|b| [Side::Top, Side::Side, Side::Bottom].map(|s| texture_name(b.id, s)))
        .collect()
}

/// `None` when the system gives no folder for the user's data.
pub fn cache_dir() -> Option<PathBuf> {
    crate::config::dir().map(|d| d.join("textures"))
}

/// Cache name of an item icon, also how the marker lists it.
fn item_file(name: &str) -> String {
    format!("item_{name}")
}

fn item_names() -> impl Iterator<Item = &'static str> {
    ICONS.into_iter().flatten().chain([STICK])
}

/// A 16x16 item icon, transparent around the object.
fn icon(png: &[u8]) -> Option<RgbaImage> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(16);
    limits.max_image_height = Some(16);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    (img.dimensions() == (16, 16)).then_some(img)
}

/// The tools from the cached icons, or our drawings if any icon is missing or unusable.
pub fn load_items(dir: &Path) -> Items {
    let load = |name: &str| {
        let file = std::fs::File::open(dir.join(format!("{}.png", item_file(name)))).ok()?;
        icon(&read_limited(file, MAX_ENTRY)?)
    };
    let icons = ICONS.map(|metals| metals.map(load));
    match load(STICK) {
        Some(stick) if icons.iter().flatten().all(Option::is_some) => {
            let icons = icons.map(|metals| metals.map(Option::unwrap_or_default));
            Items::from_icons(icons, &stick)
        }
        _ => Items::default(),
    }
}

fn marker(dir: &Path) -> Option<String> {
    let file = std::fs::File::open(dir.join(MARKER)).ok()?;
    String::from_utf8(read_limited(file, MAX_ENTRY)?).ok()
}

/// Whether the download that made the cache looked for the item icons.
pub fn asked_items(dir: &Path) -> bool {
    marker(dir)
        .is_some_and(|m| item_names().all(|name| m.lines().any(|line| line == item_file(name))))
}

/// The first frame of a block texture; `None` unless it is 16 wide and fully opaque.
pub fn tile(png: &[u8]) -> Option<RgbaImage> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(16);
    // Animated textures stack their frames downwards.
    limits.max_image_height = Some(16 * 256);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    if w != 16 || h == 0 || h % 16 != 0 {
        return None;
    }
    let first = image::imageops::crop_imm(&img, 0, 0, 16, 16).to_image();
    first.pixels().all(|p| p.0[3] == 255).then_some(first)
}

fn read_limited(source: impl std::io::Read, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    source.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// `None` when there is no complete cache.
pub fn load_cached(dir: &Path) -> Option<HashMap<String, RgbaImage>> {
    let marker = marker(dir)?;
    let asked: BTreeSet<&str> = marker.lines().collect();
    if !all_names().iter().all(|n| asked.contains(n.as_str())) {
        return None;
    }
    let tiles: HashMap<String, RgbaImage> = all_names()
        .into_iter()
        .filter_map(|name| {
            let file = std::fs::File::open(dir.join(format!("{name}.png"))).ok()?;
            let img = tile(&read_limited(file, MAX_ENTRY)?)?;
            Some((name, img))
        })
        .collect();
    (!tiles.is_empty()).then_some(tiles)
}

/// Fills the cache from the client jar of the latest release.
pub fn download(dir: &Path) -> Result<(), TextureError> {
    // Same rules as the skin download: https only and no redirects away from the checked host.
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .https_only(true)
        .max_redirects(0)
        .user_agent("statues-mc")
        .build()
        .into();

    let manifest: Manifest = json(&get(&agent, MANIFEST_URL, MAX_JSON)?)?;
    let release = manifest.latest.release;
    let url = manifest.versions.into_iter().find(|v| v.id == release);
    let url = url.ok_or(TextureError::BadResponse)?.url;
    let version: Version = json(&get(&agent, &url, MAX_JSON)?)?;
    let jar = get(&agent, &version.downloads.client.url, MAX_JAR)?;
    store(dir, &jar, &release)
}

#[derive(Deserialize)]
struct Manifest {
    latest: Latest,
    versions: Vec<Entry>,
}

#[derive(Deserialize)]
struct Latest {
    release: String,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    url: String,
}

#[derive(Deserialize)]
struct Version {
    downloads: Downloads,
}

#[derive(Deserialize)]
struct Downloads {
    client: Client,
}

#[derive(Deserialize)]
struct Client {
    url: String,
}

fn json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, TextureError> {
    serde_json::from_slice(bytes).map_err(|_| TextureError::BadResponse)
}

/// Accepts only https URLs on Mojang's two download hosts.
fn official(url: &str) -> Result<(), TextureError> {
    let uri: Uri = url.parse().map_err(|_| TextureError::BadResponse)?;
    // The authority includes userinfo and port, so an exact match rejects both.
    let ok = uri.scheme_str() == Some("https")
        && uri.authority().is_some_and(|a| HOSTS.contains(&a.as_str()));
    ok.then_some(()).ok_or(TextureError::BadResponse)
}

fn get(agent: &Agent, url: &str, limit: u64) -> Result<Vec<u8>, TextureError> {
    official(url)?;
    let transport = |e| match e {
        ureq::Error::BodyExceedsLimit(_) | ureq::Error::StatusCode(_) => TextureError::BadResponse,
        _ => TextureError::Network,
    };
    let mut response = agent.get(url).call().map_err(transport)?;
    if response.status() != 200 {
        return Err(TextureError::BadResponse);
    }
    let body = response.body_mut().with_config().limit(limit);
    body.read_to_vec().map_err(transport)
}

/// Writes the tiles found in the jar. A texture that is missing or unusable is left out.
fn store(dir: &Path, jar: &[u8], version: &str) -> Result<(), TextureError> {
    let mut jar = zip::ZipArchive::new(Cursor::new(jar)).map_err(|_| TextureError::BadResponse)?;
    std::fs::create_dir_all(dir).map_err(|_| TextureError::Disk)?;
    // A cache left half rewritten must not pass for complete.
    match std::fs::remove_file(dir.join(MARKER)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(TextureError::Disk),
        _ => {}
    }
    // The icons are extras: without them the program draws its own.
    for name in item_names() {
        let entry = format!("assets/minecraft/textures/item/{name}.png");
        let png = jar
            .by_name(&entry)
            .ok()
            .and_then(|file| read_limited(file, MAX_ENTRY));
        let Some(img) = png.and_then(|png| icon(&png)) else {
            continue;
        };
        img.save_with_format(
            dir.join(format!("{}.png", item_file(name))),
            ImageFormat::Png,
        )
        .map_err(|_| TextureError::Disk)?;
    }
    let mut stored = 0;
    // Only names from our own table become file names, never names from the jar.
    for name in all_names() {
        let entry = format!("assets/minecraft/textures/block/{name}.png");
        let png = jar
            .by_name(&entry)
            .ok()
            .and_then(|file| read_limited(file, MAX_ENTRY));
        let Some(img) = png.and_then(|png| tile(&png)) else {
            continue;
        };
        img.save_with_format(dir.join(format!("{name}.png")), ImageFormat::Png)
            .map_err(|_| TextureError::Disk)?;
        stored += 1;
    }
    if stored == 0 {
        return Err(TextureError::BadResponse);
    }
    let mut names: Vec<String> = all_names().into_iter().collect();
    names.extend(item_names().map(item_file));
    let marker = format!("{version}\n{}", names.join("\n"));
    std::fs::write(dir.join(MARKER), marker).map_err(|_| TextureError::Disk)
}

pub struct Atlas {
    pub image: egui::ColorImage,
    /// Normalized rectangle of each texture, and of `WHITE`.
    pub uv: HashMap<String, egui::Rect>,
}

/// Each 16x16 tile gets a 1 px copy of its edge around it, so sampling never reaches a neighbor.
pub fn build_atlas(tiles: &HashMap<String, RgbaImage>) -> Atlas {
    const CELL: u32 = 18;
    const COLUMNS: u32 = 16;
    let white = RgbaImage::from_pixel(16, 16, image::Rgba([255; 4]));
    let mut names: Vec<&String> = tiles.keys().collect();
    names.sort();
    let mut all: Vec<(&str, &RgbaImage)> = vec![(WHITE, &white)];
    all.extend(names.into_iter().map(|n| (n.as_str(), &tiles[n])));

    let size = [COLUMNS * CELL, (all.len() as u32).div_ceil(COLUMNS) * CELL];
    let mut pixels = RgbaImage::new(size[0], size[1]);
    let mut uv = HashMap::new();
    for (i, (name, img)) in all.into_iter().enumerate() {
        let (x, y) = (i as u32 % COLUMNS * CELL, i as u32 / COLUMNS * CELL);
        for dy in 0..CELL {
            for dx in 0..CELL {
                let from = |d: u32, side: u32| d.saturating_sub(1).min(15).min(side - 1);
                let p = img.get_pixel(from(dx, img.width()), from(dy, img.height()));
                pixels.put_pixel(x + dx, y + dy, *p);
            }
        }
        let at = |x: u32, y: u32| egui::pos2(x as f32 / size[0] as f32, y as f32 / size[1] as f32);
        let rect = egui::Rect::from_min_max(at(x + 1, y + 1), at(x + 17, y + 17));
        uv.insert(name.to_owned(), rect);
    }
    Atlas {
        image: egui::ColorImage::from_rgba_unmultiplied(size.map(|v| v as usize), pixels.as_raw()),
        uv,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(img: &RgbaImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        img.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn solid(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        png(&RgbaImage::from_pixel(w, h, image::Rgba([9, 8, 7, alpha])))
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("statues-mc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn names() {
        let name = |id: &str, side| texture_name(&format!("minecraft:{id}"), side);
        for (id, want) in [
            (
                "sandstone",
                ["sandstone_top", "sandstone", "sandstone_bottom"],
            ),
            (
                "red_sandstone",
                ["red_sandstone_top", "red_sandstone", "red_sandstone_bottom"],
            ),
            (
                "quartz_block",
                [
                    "quartz_block_top",
                    "quartz_block_side",
                    "quartz_block_bottom",
                ],
            ),
            ("snow_block", ["snow"; 3]),
            ("waxed_copper_block", ["copper_block"; 3]),
            ("waxed_oxidized_copper", ["oxidized_copper"; 3]),
            ("stone", ["stone"; 3]),
        ] {
            let got = [Side::Top, Side::Side, Side::Bottom].map(|s| name(id, s));
            assert_eq!(got, want, "{id}");
        }
        assert!(all_names().contains("sandstone_bottom"));
    }

    #[test]
    fn tile_rules() {
        assert_eq!(tile(&solid(16, 32, 255)).unwrap().dimensions(), (16, 16));
        for bad in [
            solid(15, 16, 255),
            solid(16, 17, 255),
            solid(32, 16, 255),
            solid(16, 16, 254),
            b"not a png".to_vec(),
        ] {
            assert!(tile(&bad).is_none());
        }
    }

    #[test]
    fn atlas_tiles_are_apart_and_padded() {
        let tiles: HashMap<String, RgbaImage> = (0..20u8)
            .map(|i| {
                let img = RgbaImage::from_pixel(16, 16, image::Rgba([i, 0, 0, 255]));
                (format!("t{i:02}"), img)
            })
            .collect();
        let atlas = build_atlas(&tiles);
        assert_eq!(atlas.uv.len(), 21);
        let rects: Vec<_> = atlas.uv.values().collect();
        for (i, a) in rects.iter().enumerate() {
            assert!(a.min.x >= 0.0 && a.min.y >= 0.0 && a.max.x <= 1.0 && a.max.y <= 1.0);
            assert!(rects[i + 1..].iter().all(|b| !a.intersects(**b)));
        }
        let [w, h] = atlas.image.resolution();
        let r = atlas.uv["t19"];
        let (x, y) = (
            (r.min.x * w as f32).round() as usize,
            (r.min.y * h as f32).round() as usize,
        );
        let red = |x: usize, y: usize| atlas.image.pixels()[y * w + x].r();
        for (dx, dy) in [(0, 0), (17, 0), (0, 17), (17, 17)] {
            assert_eq!(red(x - 1 + dx, y - 1 + dy), 19);
        }
        assert_eq!(atlas.image.pixels()[w + 1], egui::Color32::WHITE);
    }

    #[test]
    fn foreign_hosts_are_rejected() {
        assert!(official(MANIFEST_URL).is_ok());
        assert!(official("https://piston-data.mojang.com/v1/a/client.jar").is_ok());
        for url in [
            "http://piston-data.mojang.com/a",
            "https://evil.example/a",
            "https://piston-data.mojang.com.evil.example/a",
            "https://piston-data.mojang.com@evil.example/a",
            "https://piston-data.mojang.com:8443/a",
            "piston-data.mojang.com",
            "",
        ] {
            assert!(official(url).is_err(), "{url:?}");
        }
    }

    #[test]
    fn jar_is_cached_and_marked_complete_only_with_textures() {
        use std::io::Write as _;
        let jar = |name: &str| {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(
                format!("assets/minecraft/textures/block/{name}.png"),
                options,
            )
            .unwrap();
            zip.write_all(&solid(16, 16, 255)).unwrap();
            zip.finish().unwrap().into_inner()
        };
        let dir = temp("jar");
        store(&dir, &jar("stone"), "1.0").unwrap();
        let tiles = load_cached(&dir).unwrap();
        assert_eq!(tiles.keys().collect::<Vec<_>>(), ["stone"]);
        // A later download that brings nothing usable unmarks the cache.
        assert!(store(&dir, &jar("unknown"), "1.1").is_err());
        assert!(load_cached(&dir).is_none());
        assert!(store(&dir, b"not a zip", "1.2").is_err());
        // A cache made when the program asked for fewer textures is stale.
        store(&dir, &jar("stone"), "1.0").unwrap();
        std::fs::write(dir.join(MARKER), "1.0\nstone").unwrap();
        assert!(load_cached(&dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn item_icons_are_optional_and_can_complete_a_cache() {
        use std::io::Write as _;
        let jar = |items: &[&str]| {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let options = zip::write::SimpleFileOptions::default();
            let blocks = ["block/stone".to_owned()];
            let items = items.iter().map(|n| format!("item/{n}"));
            for name in blocks.into_iter().chain(items) {
                let entry = format!("assets/minecraft/textures/{name}.png");
                zip.start_file(entry, options).unwrap();
                zip.write_all(&solid(16, 16, 255)).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        let dir = temp("items");
        let all: Vec<&str> = item_names().collect();
        // One icon short: the drawings are used, and the blocks still count.
        store(&dir, &jar(&all[1..]), "1.0").unwrap();
        assert!(load_cached(&dir).is_some() && asked_items(&dir));
        assert!(!load_items(&dir).icons);
        store(&dir, &jar(&all), "1.1").unwrap();
        assert!(load_items(&dir).icons);
        // A cache from before the icons were asked for is complete, but says so.
        let names: Vec<String> = all_names().into_iter().collect();
        std::fs::write(dir.join(MARKER), format!("1.0\n{}", names.join("\n"))).unwrap();
        assert!(load_cached(&dir).is_some() && !asked_items(&dir));
        std::fs::write(dir.join("item_stick.png"), solid(32, 32, 255)).unwrap();
        assert!(!load_items(&dir).icons);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "downloads the real client jar"]
    fn downloads_every_texture() {
        let dir = temp("real");
        download(&dir).unwrap();
        let tiles = load_cached(&dir).unwrap();
        let missing: Vec<String> = all_names()
            .into_iter()
            .filter(|n| !tiles.contains_key(n))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
        println!("{} textures", tiles.len());
        assert!(load_items(&dir).icons);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
