//! The pickaxe and sword a statue can hold, as 16x16 sprites: the game's own item icons when the
//! user has them cached, drawings of ours when not.

use image::RgbaImage;

use crate::model::{Metal, ToolKind};

/// Color of a pixel and whether it is the blade rather than the handle, by row and column.
pub type Sprite = [[Option<([u8; 3], bool)>; 16]; 16];

/// Names of the item textures, by kind (pickaxe, sword) and metal (diamond, netherite).
pub const ICONS: [[&str; 2]; 2] = [
    ["diamond_pickaxe", "netherite_pickaxe"],
    ["diamond_sword", "netherite_sword"],
];
/// Where an icon matches this one it is handle.
pub const STICK: &str = "stick";

#[derive(Debug, Clone, PartialEq)]
pub struct Items {
    /// Indexed as `ICONS`.
    sprites: [[Sprite; 2]; 2],
    /// Made from the game's icons.
    pub icons: bool,
}

/// `m` handle, `h` blade, `o` edge of the blade.
const PICKAXE: [&str; 16] = [
    "................",
    ".....ooooo......",
    "....ohhhhhoo....",
    ".....ooooohhoo..",
    ".........ohhho..",
    "........mmhho...",
    ".......mm.ohho..",
    "......mm..ohho..",
    ".....mm....oho..",
    "....mm.....oho..",
    "...mm.......o...",
    "..mm............",
    ".mm.............",
    ".mm.............",
    "................",
    "................",
];
const SWORD: [&str; 16] = [
    ".............ooo",
    "............ohho",
    "...........ohhho",
    "..........ohhho.",
    ".........ohhho..",
    "........ohhho...",
    ".......ohhho....",
    "..oo..ohhho.....",
    "..ohoohhho......",
    "...ohhhho.......",
    "...ohhho........",
    "....ohho........",
    "...mmoohho......",
    "..mm...oo.......",
    ".mm.............",
    "................",
];

const HANDLE: [u8; 3] = [137, 103, 39];
/// Blade and edge, by metal.
const METALS: [[[u8; 3]; 2]; 2] = [
    [[74, 237, 217], [27, 120, 113]],
    [[90, 82, 86], [46, 40, 44]],
];

fn draw(art: [&str; 16], [blade, edge]: [[u8; 3]; 2]) -> Sprite {
    std::array::from_fn(|v| {
        std::array::from_fn(|u| match art[v].as_bytes().get(u) {
            Some(b'm') => Some((HANDLE, false)),
            Some(b'h') => Some((blade, true)),
            Some(b'o') => Some((edge, true)),
            _ => None,
        })
    })
}

impl Default for Items {
    fn default() -> Self {
        Self {
            sprites: [PICKAXE, SWORD].map(|art| METALS.map(|metal| draw(art, metal))),
            icons: false,
        }
    }
}

impl Items {
    /// Icons in the order of `ICONS`; all of them and the stick must be 16x16.
    pub fn from_icons(icons: [[RgbaImage; 2]; 2], stick: &RgbaImage) -> Self {
        let sprite = |icon: &RgbaImage| -> Sprite {
            std::array::from_fn(|v| {
                std::array::from_fn(|u| {
                    let opaque = |img: &RgbaImage| {
                        let p = img.get_pixel_checked(u as u32, v as u32)?.0;
                        (p[3] >= 128).then_some([p[0], p[1], p[2]])
                    };
                    opaque(icon).map(|rgb| (rgb, opaque(stick).is_none()))
                })
            })
        };
        Self {
            sprites: icons.map(|metals| metals.map(|icon| sprite(&icon))),
            icons: true,
        }
    }

    /// `None` for an empty hand.
    pub fn sprite(&self, kind: ToolKind, metal: Metal) -> Option<&Sprite> {
        let kind = match kind {
            ToolKind::Ninguna => return None,
            ToolKind::Pico => 0,
            ToolKind::Espada => 1,
        };
        Some(&self.sprites[kind][metal as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_have_a_handle_at_the_grip_and_a_blade() {
        let items = Items::default();
        assert!(!items.icons);
        for art in [PICKAXE, SWORD] {
            assert!(art.iter().all(|row| row.len() == 16), "{art:?}");
        }
        for kind in [ToolKind::Pico, ToolKind::Espada] {
            for metal in [Metal::Diamante, Metal::Netherita] {
                let sprite = items.sprite(kind, metal).unwrap();
                // The pixel held in the hand.
                assert!(matches!(sprite[13][2], Some((_, false))), "{kind:?}");
                assert!(
                    sprite
                        .iter()
                        .flatten()
                        .any(|p| matches!(p, Some((_, true))))
                );
            }
        }
        assert!(items.sprite(ToolKind::Ninguna, Metal::Diamante).is_none());
    }

    #[test]
    fn icon_pixels_over_the_stick_are_handle() {
        let mut icon = RgbaImage::new(16, 16);
        icon.put_pixel(2, 13, image::Rgba([1, 2, 3, 255]));
        icon.put_pixel(9, 4, image::Rgba([4, 5, 6, 255]));
        let mut stick = RgbaImage::new(16, 16);
        stick.put_pixel(2, 13, image::Rgba([9, 9, 9, 255]));
        let icons = [0, 1].map(|_| [icon.clone(), icon.clone()]);
        let items = Items::from_icons(icons, &stick);
        assert!(items.icons);
        let sprite = items.sprite(ToolKind::Pico, Metal::Netherita).unwrap();
        assert_eq!(sprite[13][2], Some(([1, 2, 3], false)));
        assert_eq!(sprite[4][9], Some(([4, 5, 6], true)));
        assert_eq!(sprite.iter().flatten().flatten().count(), 2);
    }
}
