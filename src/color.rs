/// How blocks are picked for a color.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ColorStyle {
    /// Closest color.
    #[default]
    Fiel,
    /// Prefers plain textures over a closer noisy one.
    Liso,
    /// Mixes two blocks in a fixed 3D pattern.
    Tramado,
    /// Plain OKLab distance, as before `Fiel` existed, for statues already being built.
    Clasico,
}

/// Skin color tweaks applied before block matching, and how to match.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Adjust {
    /// -1..1, neutral 0.
    pub brightness: f32,
    /// 0..2, neutral 1.
    pub contrast: f32,
    /// 0..2, neutral 1.
    pub saturation: f32,
    /// A saved `adjust` without it predates the styles: keep the matching it was built with.
    #[serde(default = "legacy_style")]
    pub style: ColorStyle,
}

fn legacy_style() -> ColorStyle {
    ColorStyle::Clasico
}

impl Default for Adjust {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            style: ColorStyle::Fiel,
        }
    }
}

pub fn adjust(rgb: [u8; 3], a: &Adjust) -> [u8; 3] {
    let c = rgb.map(|v| (f32::from(v) / 255.0 - 0.5) * a.contrast + 0.5 + a.brightness);
    let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    c.map(|v| ((luma + (v - luma) * a.saturation).clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Björn Ottosson's OKLab, from 8-bit sRGB.
pub fn to_oklab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Threshold in 0..1 of a cell in the 4x4x4 ordered-dithering pattern.
pub fn bayer([x, y, z]: [u32; 3]) -> f32 {
    let v: u32 = (0..2)
        .map(|b| {
            let bit = |n: u32| (n >> b) & 1;
            (bit(x) << 2 | bit(y ^ x) << 1 | bit(z ^ y)) << (3 * (1 - b))
        })
        .sum();
    (v as f32 + 0.5) / 64.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayer_is_a_permutation() {
        let mut seen: Vec<u32> = (0..64)
            .map(|i| (bayer([i % 4, i / 16, i / 4 % 4]) * 64.0 - 0.5) as u32)
            .collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..64).collect::<Vec<_>>());
        assert_eq!(bayer([0; 3]), bayer([4, 8, 12]));
    }

    #[test]
    fn oklab_white_black() {
        assert!((to_oklab([255; 3])[0] - 1.0).abs() < 0.001);
        assert_eq!(to_oklab([0; 3])[0], 0.0);
    }

    #[test]
    fn adjust_identity() {
        let a = Adjust::default();
        for v in 0..=255u8 {
            let rgb = [v, 255 - v, v / 2];
            assert_eq!(adjust(rgb, &a), rgb);
        }
    }

    #[test]
    fn saturation_zero_is_gray() {
        let a = Adjust {
            saturation: 0.0,
            ..Adjust::default()
        };
        let [r, g, b] = adjust([200, 40, 90], &a);
        assert!(r == g && g == b);
    }

    #[test]
    fn oklab_red() {
        let lab = to_oklab([255, 0, 0]);
        for (got, want) in lab.into_iter().zip([0.6280, 0.2249, 0.1258]) {
            assert!((got - want).abs() < 0.001, "{lab:?}");
        }
    }

    #[test]
    fn brightness_and_contrast_direction() {
        let rgb = [40, 128, 210];
        let bright = Adjust {
            brightness: 0.1,
            ..Adjust::default()
        };
        assert!(adjust(rgb, &bright).iter().zip(rgb).all(|(&o, i)| o > i));
        let flat = Adjust {
            contrast: 0.5,
            ..Adjust::default()
        };
        let [r, g, b] = adjust(rgb, &flat);
        assert!(r > 40 && r < 128 && g.abs_diff(128) <= 1 && b < 210 && b > 128);
    }

    #[test]
    fn saved_adjust_without_style_keeps_classic_matching() {
        let old: Adjust = serde_json::from_str(r#"{"brightness":0.0}"#).unwrap();
        assert_eq!(old.style, ColorStyle::Clasico);
        assert_eq!(Adjust::default().style, ColorStyle::Fiel);
    }
}
