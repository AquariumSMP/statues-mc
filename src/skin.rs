//! Skin PNG decoding and the 64x64 UV layout.

use std::io::Cursor;

use image::codecs::png::PngDecoder;
use image::{DynamicImage, ImageDecoder, RgbaImage, imageops};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmModel {
    Classic,
    Slim,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    /// Always 64x64, alpha either 0 or 255.
    pub img: RgbaImage,
    pub arms: ArmModel,
}

#[derive(Debug, thiserror::Error)]
pub enum SkinError {
    #[error("No se pudo leer la skin: no es un PNG válido")]
    Decode(#[from] image::ImageError),
    #[error("Tamaño de skin no admitido: {0}x{1} (debe ser 64x64 o 64x32)")]
    Size(u32, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Head,
    Body,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Base,
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Top,
    Bottom,
    Right,
    Front,
    Left,
    Back,
}

impl Part {
    pub const ALL: [Part; 6] = [
        Part::Head,
        Part::Body,
        Part::RightArm,
        Part::LeftArm,
        Part::RightLeg,
        Part::LeftLeg,
    ];

    /// Width, height and depth in skin pixels.
    pub fn size(self, arms: ArmModel) -> [u32; 3] {
        match self {
            Part::Head => [8, 8, 8],
            Part::Body => [8, 12, 4],
            Part::RightArm | Part::LeftArm => match arms {
                ArmModel::Classic => [4, 12, 4],
                ArmModel::Slim => [3, 12, 4],
            },
            Part::RightLeg | Part::LeftLeg => [4, 12, 4],
        }
    }

    fn origin(self, layer: Layer) -> (u32, u32) {
        let (base, overlay) = match self {
            Part::Head => ((0, 0), (32, 0)),
            Part::Body => ((16, 16), (16, 32)),
            Part::RightArm => ((40, 16), (40, 32)),
            Part::LeftArm => ((32, 48), (48, 48)),
            Part::RightLeg => ((0, 16), (0, 32)),
            Part::LeftLeg => ((16, 48), (0, 48)),
        };
        match layer {
            Layer::Base => base,
            Layer::Overlay => overlay,
        }
    }

    /// Rectangle `[x, y, width, height]` of one face in the 64x64 texture.
    pub fn face_rect(self, layer: Layer, face: Face, arms: ArmModel) -> [u32; 4] {
        let (u, v) = self.origin(layer);
        let [w, h, d] = self.size(arms);
        match face {
            Face::Top => [u + d, v, w, d],
            Face::Bottom => [u + d + w, v, w, d],
            Face::Right => [u, v + d, d, h],
            Face::Front => [u + d, v + d, w, h],
            Face::Left => [u + d + w, v + d, d, h],
            Face::Back => [u + 2 * d + w, v + d, w, h],
        }
    }
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::Top,
        Face::Bottom,
        Face::Right,
        Face::Front,
        Face::Left,
        Face::Back,
    ];
}

/// Decodes a 64x64 or legacy 64x32 skin PNG into the normalized 64x64 form.
pub fn decode_skin(png: &[u8], arms: ArmModel) -> Result<Skin, SkinError> {
    let decoder = PngDecoder::new(Cursor::new(png))?;
    // Checked on the header, before any pixel buffer is allocated.
    // shortcut: HD skins (128x128 and up) are rejected, scale the layout if someone needs them.
    let (width, height) = decoder.dimensions();
    if width != 64 || (height != 64 && height != 32) {
        return Err(SkinError::Size(width, height));
    }
    let source = DynamicImage::from_decoder(decoder)?.into_rgba8();

    let mut img = RgbaImage::new(64, 64);
    imageops::replace(&mut img, &source, 0, 0);
    for pixel in img.pixels_mut() {
        pixel[3] = if pixel[3] >= 128 { 255 } else { 0 };
    }
    if height == 32 {
        clear_opaque_hat_area(&mut img);
        mirror_limb(&mut img, Part::RightArm, Part::LeftArm, arms);
        mirror_limb(&mut img, Part::RightLeg, Part::LeftLeg, arms);
    }
    for part in Part::ALL {
        for face in Face::ALL {
            let [x, y, w, h] = part.face_rect(Layer::Base, face, arms);
            for py in y..y + h {
                for px in x..x + w {
                    img.get_pixel_mut(px, py)[3] = 255;
                }
            }
        }
    }
    Ok(Skin { img, arms })
}

/// Old editors filled the unused hat area with a solid colour; like vanilla, treat it as no hat.
fn clear_opaque_hat_area(img: &mut RgbaImage) {
    let area = || (0..32).flat_map(|y| (32..64).map(move |x| (x, y)));
    if area().all(|(x, y)| img.get_pixel(x, y)[3] == 255) {
        for (x, y) in area() {
            img.get_pixel_mut(x, y)[3] = 0;
        }
    }
}

/// Legacy skins only draw the right limbs: the left ones are their mirror image.
fn mirror_limb(img: &mut RgbaImage, from: Part, to: Part, arms: ArmModel) {
    for face in Face::ALL {
        let mirrored = match face {
            Face::Right => Face::Left,
            Face::Left => Face::Right,
            f => f,
        };
        let [x, y, w, h] = from.face_rect(Layer::Base, face, arms);
        let [tx, ty, ..] = to.face_rect(Layer::Base, mirrored, arms);
        let flipped = imageops::flip_horizontal(&*imageops::crop_imm(img, x, y, w, h));
        imageops::replace(img, &flipped, tx.into(), ty.into());
    }
}

#[cfg(test)]
pub fn face_color(part: Part, layer: Layer, face: Face) -> [u8; 3] {
    [
        20 + 40 * part as u8,
        50 + 100 * layer as u8,
        20 + 40 * face as u8,
    ]
}

/// Every face of every part and layer in its own `face_color`.
#[cfg(test)]
pub fn test_skin(arms: ArmModel) -> Skin {
    use image::Rgba;

    let mut img = RgbaImage::new(64, 64);
    for part in Part::ALL {
        for layer in [Layer::Base, Layer::Overlay] {
            for face in Face::ALL {
                let [x, y, w, h] = part.face_rect(layer, face, arms);
                let [r, g, b] = face_color(part, layer, face);
                for py in y..y + h {
                    for px in x..x + w {
                        img.put_pixel(px, py, Rgba([r, g, b, 255]));
                    }
                }
            }
        }
    }
    Skin { img, arms }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba};

    fn png(img: &RgbaImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn decode(img: &RgbaImage) -> Skin {
        decode_skin(&png(img), ArmModel::Classic).unwrap()
    }

    /// Signature plus an IHDR claiming the given size, with no pixel data.
    fn header_only(width: u32, height: u32) -> Vec<u8> {
        let mut chunk = b"IHDR".to_vec();
        chunk.extend(width.to_be_bytes());
        chunk.extend(height.to_be_bytes());
        chunk.extend([8, 6, 0, 0, 0]);
        let mut crc = flate2::Crc::new();
        crc.update(&chunk);
        let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\x0d".to_vec();
        out.extend(chunk);
        out.extend(crc.sum().to_be_bytes());
        out.extend(*b"\0\0\0\0IDAT\x35\xaf\x06\x1e");
        out
    }

    #[test]
    fn test_skin_faces_do_not_overlap() {
        for arms in [ArmModel::Classic, ArmModel::Slim] {
            let skin = test_skin(arms);
            for part in Part::ALL {
                for layer in [Layer::Base, Layer::Overlay] {
                    for face in Face::ALL {
                        let [x, y, w, h] = part.face_rect(layer, face, arms);
                        let [r, g, b] = face_color(part, layer, face);
                        for (px, py) in [(x, y), (x + w - 1, y + h - 1)] {
                            assert_eq!(skin.img.get_pixel(px, py).0, [r, g, b, 255]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn legacy_64x32_mirrors_limbs() {
        let full = test_skin(ArmModel::Classic).img;
        let mut legacy = imageops::crop_imm(&full, 0, 0, 64, 32).to_image();
        // Markers on the first column of the right arm front and right leg outer side.
        legacy.put_pixel(44, 20, Rgba([1, 2, 3, 255]));
        legacy.put_pixel(0, 20, Rgba([4, 5, 6, 255]));
        let skin = decode(&legacy);

        assert_eq!(skin.img.dimensions(), (64, 64));
        // Arm front: last column of the left arm front.
        assert_eq!(skin.img.get_pixel(39, 52).0, [1, 2, 3, 255]);
        // Leg right side: last column of the left leg left side.
        assert_eq!(skin.img.get_pixel(27, 52).0, [4, 5, 6, 255]);
        for (left, right) in [
            (Part::LeftArm, Part::RightArm),
            (Part::LeftLeg, Part::RightLeg),
        ] {
            for face in Face::ALL {
                let source = match face {
                    Face::Right => Face::Left,
                    Face::Left => Face::Right,
                    f => f,
                };
                let [x, y, _, h] = left.face_rect(Layer::Base, face, ArmModel::Classic);
                let [r, g, b] = face_color(right, Layer::Base, source);
                assert_eq!(skin.img.get_pixel(x + 1, y + h - 1).0, [r, g, b, 255]);
            }
        }
        for part in Part::ALL {
            for face in Face::ALL {
                let [x, y, ..] = part.face_rect(Layer::Overlay, face, ArmModel::Classic);
                let expected = if part == Part::Head { 255 } else { 0 };
                assert_eq!(skin.img.get_pixel(x, y).0[3], expected, "{part:?} {face:?}");
            }
        }
    }

    #[test]
    fn legacy_opaque_hat_area_is_cleared() {
        let skin = decode(&RgbaImage::from_pixel(64, 32, Rgba([0, 0, 0, 128])));
        for face in Face::ALL {
            let [x, y, w, h] = Part::Head.face_rect(Layer::Overlay, face, ArmModel::Classic);
            assert_eq!(skin.img.get_pixel(x, y).0[3], 0);
            assert_eq!(skin.img.get_pixel(x + w - 1, y + h - 1).0[3], 0);
        }
        // The right arm lies inside the cleared region but belongs to the base layer.
        assert_eq!(skin.img.get_pixel(44, 20).0[3], 255);
    }

    #[test]
    fn legacy_hat_with_any_transparency_is_kept() {
        let mut img = RgbaImage::from_pixel(64, 32, Rgba([0, 0, 0, 255]));
        img.put_pixel(63, 31, Rgba([0, 0, 0, 127]));
        let skin = decode(&img);
        assert_eq!(skin.img.get_pixel(40, 8).0[3], 255);
    }

    #[test]
    fn rejects_wrong_size() {
        for (w, h) in [(32, 32), (128, 128), (64, 63)] {
            let result = decode_skin(&png(&RgbaImage::new(w, h)), ArmModel::Classic);
            assert!(matches!(result, Err(SkinError::Size(a, b)) if (a, b) == (w, h)));
        }
    }

    #[test]
    fn rejects_huge_dimensions_without_decoding() {
        let result = decode_skin(&header_only(100_000, 100_000), ArmModel::Classic);
        assert!(matches!(result, Err(SkinError::Size(100_000, 100_000))));
        assert!(decode_skin(&header_only(u32::MAX, u32::MAX), ArmModel::Classic).is_err());
    }

    #[test]
    fn rejects_garbage() {
        let valid = png(&test_skin(ArmModel::Classic).img);
        for bytes in [&b""[..], b"not a png", &valid[..valid.len() / 2]] {
            let result = decode_skin(bytes, ArmModel::Classic);
            assert!(matches!(result, Err(SkinError::Decode(_))));
            // Shown to the user: the decoder's English text stays out of it.
            assert_eq!(
                result.unwrap_err().to_string(),
                "No se pudo leer la skin: no es un PNG válido"
            );
        }
    }

    #[test]
    fn alpha_threshold() {
        let mut img = RgbaImage::new(64, 64);
        img.put_pixel(40, 8, Rgba([9, 9, 9, 127]));
        img.put_pixel(41, 8, Rgba([9, 9, 9, 128]));
        let skin = decode(&img);
        assert_eq!(skin.img.get_pixel(40, 8).0[3], 0);
        assert_eq!(skin.img.get_pixel(41, 8).0[3], 255);
    }

    #[test]
    fn base_layer_forced_opaque() {
        for arms in [ArmModel::Classic, ArmModel::Slim] {
            let skin = decode_skin(&png(&RgbaImage::new(64, 64)), arms).unwrap();
            assert_eq!(skin.arms, arms);
            for part in Part::ALL {
                for face in Face::ALL {
                    let [x, y, w, h] = part.face_rect(Layer::Base, face, arms);
                    assert_eq!(skin.img.get_pixel(x, y).0[3], 255);
                    assert_eq!(skin.img.get_pixel(x + w - 1, y + h - 1).0[3], 255);
                    let [x, y, ..] = part.face_rect(Layer::Overlay, face, arms);
                    assert_eq!(skin.img.get_pixel(x, y).0[3], 0);
                }
            }
        }
    }
}
