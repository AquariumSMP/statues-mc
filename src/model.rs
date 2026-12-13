//! Voxel statue of a skin: x east, y up, z south, the statue faces +Z.

use crate::skin::{ArmModel, Face, Layer, Part, Skin};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Overlay {
    #[default]
    Relief,
    Flat,
    Hidden,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Interior {
    #[default]
    Hollow,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    /// 1..=8, clamped.
    pub scale: u8,
    pub overlay: Overlay,
    pub interior: Interior,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scale: 1,
            overlay: Overlay::Relief,
            interior: Interior::Hollow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Air,
    Skin([u8; 3]),
    Fill,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voxels {
    pub size: [u32; 3],
    /// Indexed `(y * size_z + z) * size_x + x`.
    pub cells: Vec<Cell>,
}

/// Faces in the order they win a shared edge.
const PRIORITY: [Face; 6] = [
    Face::Front,
    Face::Back,
    Face::Right,
    Face::Left,
    Face::Top,
    Face::Bottom,
];

pub fn build(skin: &Skin, o: &Options) -> Voxels {
    let s = usize::from(o.scale.clamp(1, 8));
    // One spare cell on every side for the relief, trimmed away at the end.
    let size = [16 * s + 2, 32 * s + 2, 8 * s + 2];
    let index = |[x, y, z]: [usize; 3]| (y * size[2] + z) * size[0] + x;
    let mut grid: Vec<Option<[u8; 3]>> = vec![None; size.iter().product()];

    for part in Part::ALL {
        let dim = part.size(skin.arms).map(|v| v as usize * s);
        let min = part_min(part, skin.arms).map(|v| v * s + 1);
        for local in positions(dim) {
            // Voxels on no face are enclosed, so their color is never read.
            let color = PRIORITY
                .into_iter()
                .find_map(|face| {
                    let (col, row) = face_pixel(face, local, dim)?;
                    let at = [col / s, row / s];
                    (o.overlay == Overlay::Flat)
                        .then(|| texel(skin, part, Layer::Overlay, face, at))
                        .flatten()
                        .or_else(|| texel(skin, part, Layer::Base, face, at))
                })
                .unwrap_or_default();
            grid[index(std::array::from_fn(|i| min[i] + local[i]))] = Some(color);
        }
    }

    // A second pass, so that no overlay takes the place of a later part's base.
    if o.overlay == Overlay::Relief {
        for part in Part::ALL {
            let dim = part.size(skin.arms).map(|v| v as usize * s);
            let min = part_min(part, skin.arms).map(|v| v * s + 1);
            for local in positions(dim) {
                for face in PRIORITY {
                    let Some((col, row)) = face_pixel(face, local, dim) else {
                        continue;
                    };
                    let Some(color) = texel(skin, part, Layer::Overlay, face, [col / s, row / s])
                    else {
                        continue;
                    };
                    let out = normal(face);
                    let cell = &mut grid[index(std::array::from_fn(|i| {
                        (min[i] + local[i]).wrapping_add_signed(out[i])
                    }))];
                    cell.get_or_insert(color);
                }
            }
        }
    }

    let mut lo = size;
    let mut hi = [0; 3];
    for p in positions(size).filter(|&p| grid[index(p)].is_some()) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i] + 1);
        }
    }

    // Corners count too: it keeps the cells that join relief blocks to the statue face to face.
    let exposed = |p: [usize; 3]| {
        let near = |i: usize| p[i] - 1..=p[i] + 1;
        (0..3).any(|i| p[i] == 0 || p[i] + 1 == size[i])
            || near(1).any(|y| near(2).any(|z| near(0).any(|x| grid[index([x, y, z])].is_none())))
    };
    let trimmed: [usize; 3] = std::array::from_fn(|i| hi[i] - lo[i]);
    let cells = positions(trimmed)
        .map(|local| {
            let p = std::array::from_fn(|i| lo[i] + local[i]);
            match grid[index(p)] {
                None => Cell::Air,
                Some(color) if exposed(p) => Cell::Skin(color),
                Some(_) if o.interior == Interior::Solid => Cell::Fill,
                Some(_) => Cell::Air,
            }
        })
        .collect();

    Voxels {
        size: trimmed.map(|v| v as u32),
        cells,
    }
}

/// Every `[x, y, z]` of a box, in the order of `Voxels::cells`.
fn positions([sx, sy, sz]: [usize; 3]) -> impl Iterator<Item = [usize; 3]> {
    (0..sy).flat_map(move |y| (0..sz).flat_map(move |z| (0..sx).map(move |x| [x, y, z])))
}

/// Lowest corner of a part in skin pixels; the right limbs are on the low x side.
fn part_min(part: Part, arms: ArmModel) -> [usize; 3] {
    let arm = part.size(arms)[0] as usize;
    match part {
        Part::Head => [4, 24, 0],
        Part::Body => [4, 12, 2],
        Part::RightArm => [4 - arm, 12, 2],
        Part::LeftArm => [12, 12, 2],
        Part::RightLeg => [4, 0, 2],
        Part::LeftLeg => [8, 0, 2],
    }
}

/// Column and row, in voxels, of a part voxel on `face`, or `None` if it is not on that face.
fn face_pixel(face: Face, [x, y, z]: [usize; 3], [w, h, d]: [usize; 3]) -> Option<(usize, usize)> {
    let (on_face, col, row) = match face {
        Face::Front => (z + 1 == d, x, h - 1 - y),
        Face::Back => (z == 0, w - 1 - x, h - 1 - y),
        Face::Right => (x == 0, z, h - 1 - y),
        Face::Left => (x + 1 == w, d - 1 - z, h - 1 - y),
        Face::Top => (y + 1 == h, x, z),
        Face::Bottom => (y == 0, x, d - 1 - z),
    };
    on_face.then_some((col, row))
}

fn normal(face: Face) -> [isize; 3] {
    match face {
        Face::Front => [0, 0, 1],
        Face::Back => [0, 0, -1],
        Face::Right => [-1, 0, 0],
        Face::Left => [1, 0, 0],
        Face::Top => [0, 1, 0],
        Face::Bottom => [0, -1, 0],
    }
}

/// Color of one face pixel, `None` where it is transparent.
fn texel(
    skin: &Skin,
    part: Part,
    layer: Layer,
    face: Face,
    [col, row]: [usize; 2],
) -> Option<[u8; 3]> {
    let [x, y, ..] = part.face_rect(layer, face, skin.arms);
    let [r, g, b, a] = skin.img.get_pixel(x + col as u32, y + row as u32).0;
    (a != 0).then_some([r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::{face_color, test_skin};
    use image::Rgba;

    const ARMS: [ArmModel; 2] = [ArmModel::Classic, ArmModel::Slim];

    fn model(skin: &Skin, scale: u8, overlay: Overlay, interior: Interior) -> Voxels {
        build(
            skin,
            &Options {
                scale,
                overlay,
                interior,
            },
        )
    }

    fn plain(overlay: Overlay) -> Voxels {
        model(&test_skin(ArmModel::Classic), 1, overlay, Interior::Hollow)
    }

    fn at(v: &Voxels, x: u32, y: u32, z: u32) -> Cell {
        let [sx, sy, sz] = v.size;
        assert!(
            x < sx && y < sy && z < sz,
            "({x},{y},{z}) outside {:?}",
            v.size
        );
        v.cells[((y * sz + z) * sx + x) as usize]
    }

    fn color(part: Part, layer: Layer, face: Face) -> Cell {
        Cell::Skin(face_color(part, layer, face))
    }

    /// Whether all 26 cells around this one exist and are not air.
    fn enclosed(v: &Voxels, x: u32, y: u32, z: u32) -> bool {
        let near = |c: u32, axis: usize| c > 0 && c + 1 < v.size[axis];
        near(x, 0)
            && near(y, 1)
            && near(z, 2)
            && (y - 1..=y + 1).all(|ny| {
                (z - 1..=z + 1).all(|nz| (x - 1..=x + 1).all(|nx| at(v, nx, ny, nz) != Cell::Air))
            })
    }

    #[test]
    fn dims_scale1() {
        for (arms, width) in [(ArmModel::Classic, 16), (ArmModel::Slim, 14)] {
            for overlay in [Overlay::Flat, Overlay::Hidden] {
                let v = model(&test_skin(arms), 1, overlay, Interior::Hollow);
                assert_eq!(v.size, [width, 32, 8]);
                assert_eq!(v.cells.len(), (width * 32 * 8) as usize);
            }
        }
    }

    #[test]
    fn dims_scale_n() {
        for arms in ARMS {
            let width = if arms == ArmModel::Slim { 14 } else { 16 };
            for n in 1..=8u8 {
                let v = model(&test_skin(arms), n, Overlay::Hidden, Interior::Hollow);
                assert_eq!(v.size, [width, 32, 8].map(|d| d * u32::from(n)));
                let v = model(&test_skin(arms), n, Overlay::Relief, Interior::Solid);
                assert_eq!(v.size, [width, 32, 8].map(|d| d * u32::from(n) + 2));
            }
        }
    }

    #[test]
    fn scale_is_clamped() {
        let skin = test_skin(ArmModel::Classic);
        for (given, used) in [(0, 1), (255, 8)] {
            assert_eq!(
                model(&skin, given, Overlay::Hidden, Interior::Hollow),
                model(&skin, used, Overlay::Hidden, Interior::Hollow)
            );
        }
    }

    #[test]
    fn relief_adds_one_block() {
        for s in [1, 3u8] {
            let skin = test_skin(ArmModel::Classic);
            let v = model(&skin, s, Overlay::Relief, Interior::Hollow);
            let s = u32::from(s);
            assert_eq!(v.size, [16 * s + 2, 32 * s + 2, 8 * s + 2]);
            // Right arm: one block of overlay outside its base.
            let arm = (1 + 18 * s, 1 + 4 * s);
            assert_eq!(
                at(&v, 0, arm.0, arm.1),
                color(Part::RightArm, Layer::Overlay, Face::Right)
            );
            // The base under it is now enclosed.
            assert_eq!(at(&v, 1, arm.0, arm.1), Cell::Air);
        }
    }

    #[test]
    fn relief_loses_to_base() {
        let mut skin = test_skin(ArmModel::Classic);
        // Without their own front relief, the base cells by the body/left arm seam stay visible.
        for part in [Part::Body, Part::LeftArm] {
            let [x, y, w, h] = part.face_rect(Layer::Overlay, Face::Front, skin.arms);
            for py in y..y + h {
                for px in x..x + w {
                    skin.img.put_pixel(px, py, Rgba([0, 0, 0, 0]));
                }
            }
        }
        let v = model(&skin, 1, Overlay::Relief, Interior::Hollow);
        assert_eq!(
            at(&v, 12, 19, 6),
            color(Part::Body, Layer::Base, Face::Front)
        );
        assert_eq!(
            at(&v, 13, 19, 6),
            color(Part::LeftArm, Layer::Base, Face::Front)
        );
    }

    #[test]
    fn relief_follows_part_order() {
        let mut skin = test_skin(ArmModel::Classic);
        // Keep a single pixel of the hat's right side, so the contested cell stays visible.
        let [x, y, w, h] = Part::Head.face_rect(Layer::Overlay, Face::Right, skin.arms);
        for py in y..y + h {
            for px in x..x + w {
                if (px, py) != (x + 5, y + 7) {
                    skin.img.put_pixel(px, py, Rgba([0, 0, 0, 0]));
                }
            }
        }
        let v = model(&skin, 1, Overlay::Relief, Interior::Hollow);
        // Cells touched by two overlays go to the part listed first.
        assert_eq!(
            at(&v, 4, 25, 6),
            color(Part::Head, Layer::Overlay, Face::Right)
        );
        assert_eq!(
            at(&v, 4, 12, 6),
            color(Part::RightArm, Layer::Overlay, Face::Bottom)
        );
    }

    #[test]
    fn hollow_has_no_enclosed_cells() {
        for overlay in [Overlay::Relief, Overlay::Hidden] {
            let skin = test_skin(ArmModel::Slim);
            let hollow = model(&skin, 2, overlay, Interior::Hollow);
            let solid = model(&skin, 2, overlay, Interior::Solid);
            assert_eq!(hollow.size, solid.size);
            // Enclosure is judged on the solid model, where the interior is still there.
            let [sx, sy, sz] = solid.size;
            for y in 0..sy {
                for z in 0..sz {
                    for x in 0..sx {
                        let enclosed = enclosed(&solid, x, y, z);
                        let (h, s) = (at(&hollow, x, y, z), at(&solid, x, y, z));
                        match s {
                            Cell::Air => assert_eq!(h, Cell::Air),
                            Cell::Fill => assert!(enclosed && h == Cell::Air),
                            Cell::Skin(_) => assert!(!enclosed && h == s),
                        }
                    }
                }
            }
        }
    }

    /// Number of groups of non-air cells joined face to face.
    fn components(v: &Voxels) -> usize {
        let size = v.size.map(|d| d as usize);
        let index = |[x, y, z]: [usize; 3]| (y * size[2] + z) * size[0] + x;
        let mut unseen: Vec<bool> = v.cells.iter().map(|c| *c != Cell::Air).collect();
        let mut count = 0;
        for start in positions(size) {
            if !std::mem::take(&mut unseen[index(start)]) {
                continue;
            }
            count += 1;
            let mut stack = vec![start];
            while let Some(p) = stack.pop() {
                for axis in 0..3 {
                    for step in [-1, 1] {
                        let mut n = p;
                        n[axis] = n[axis].wrapping_add_signed(step);
                        if n[axis] < size[axis] && std::mem::take(&mut unseen[index(n)]) {
                            stack.push(n);
                        }
                    }
                }
            }
        }
        count
    }

    #[test]
    fn relief_is_one_face_connected_piece() {
        let full = test_skin(ArmModel::Classic);
        let mut single = full.clone();
        for part in Part::ALL {
            for face in Face::ALL {
                let [x, y, w, h] = part.face_rect(Layer::Overlay, face, single.arms);
                for py in y..y + h {
                    for px in x..x + w {
                        single.img.put_pixel(px, py, Rgba([0, 0, 0, 0]));
                    }
                }
            }
        }
        let [x, y, ..] = Part::Head.face_rect(Layer::Overlay, Face::Front, single.arms);
        single.img.put_pixel(x + 3, y + 3, Rgba([1, 2, 3, 255]));
        for (name, skin) in [("full", &full), ("single pixel", &single)] {
            for s in [1, 3] {
                let v = model(skin, s, Overlay::Relief, Interior::Hollow);
                assert_eq!(components(&v), 1, "{name} overlay, scale {s}");
            }
        }
    }

    #[test]
    fn solid_fills_interior() {
        let skin = test_skin(ArmModel::Classic);
        let hollow = model(&skin, 1, Overlay::Hidden, Interior::Hollow);
        let solid = model(&skin, 1, Overlay::Hidden, Interior::Solid);
        assert_eq!(at(&solid, 8, 28, 4), Cell::Fill);
        assert_eq!(at(&hollow, 8, 28, 4), Cell::Air);
        // Where two parts touch the cell is enclosed by the whole, so it is not skin.
        assert_eq!(at(&solid, 4, 18, 4), Cell::Fill);
        for (h, s) in hollow.cells.iter().zip(&solid.cells) {
            match s {
                Cell::Fill => assert_eq!(*h, Cell::Air),
                _ => assert_eq!(h, s),
            }
        }
        // Head 8^3, torso and arms 16x12x4, legs 8x12x4.
        let filled = solid.cells.iter().filter(|c| **c != Cell::Air).count();
        assert_eq!(filled, 512 + 768 + 384);
    }

    #[test]
    fn flat_overlay_replaces_color() {
        let mut skin = test_skin(ArmModel::Classic);
        let [x, y, ..] = Part::Head.face_rect(Layer::Overlay, Face::Front, skin.arms);
        skin.img.put_pixel(x + 2, y + 3, Rgba([0, 0, 0, 0]));
        let v = model(&skin, 1, Overlay::Flat, Interior::Hollow);
        assert_eq!(v.size, [16, 32, 8]);
        assert_eq!(
            at(&v, 7, 28, 7),
            color(Part::Head, Layer::Overlay, Face::Front)
        );
        assert_eq!(
            at(&v, 6, 28, 7),
            color(Part::Head, Layer::Base, Face::Front)
        );
        let hidden = model(&skin, 1, Overlay::Hidden, Interior::Hollow);
        assert_eq!(
            at(&hidden, 7, 28, 7),
            color(Part::Head, Layer::Base, Face::Front)
        );
    }

    #[test]
    fn transparent_overlay_adds_no_relief() {
        let mut skin = test_skin(ArmModel::Classic);
        let [x, y, ..] = Part::Head.face_rect(Layer::Overlay, Face::Front, skin.arms);
        skin.img.put_pixel(x + 2, y + 3, Rgba([0, 0, 0, 0]));
        let v = model(&skin, 2, Overlay::Relief, Interior::Hollow);
        // Head spans x 9..25 and y 49..65, its front relief is the plane z = 17.
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(at(&v, 13 + dx, 57 + dy, 17), Cell::Air);
        }
        assert_eq!(
            at(&v, 15, 57, 17),
            color(Part::Head, Layer::Overlay, Face::Front)
        );
    }

    #[test]
    fn faces_south() {
        let v = plain(Overlay::Hidden);
        assert_eq!(
            at(&v, 8, 28, 7),
            color(Part::Head, Layer::Base, Face::Front)
        );
        assert_eq!(at(&v, 8, 28, 0), color(Part::Head, Layer::Base, Face::Back));
        assert_eq!(at(&v, 8, 31, 4), color(Part::Head, Layer::Base, Face::Top));
        assert_eq!(at(&v, 8, 24, 0), color(Part::Head, Layer::Base, Face::Back));
    }

    #[test]
    fn right_arm_low_x() {
        for (arms, right, left) in [(ArmModel::Classic, 0, 15), (ArmModel::Slim, 0, 13)] {
            let v = model(&test_skin(arms), 1, Overlay::Hidden, Interior::Hollow);
            assert_eq!(
                at(&v, right, 18, 4),
                color(Part::RightArm, Layer::Base, Face::Right)
            );
            assert_eq!(
                at(&v, left, 18, 4),
                color(Part::LeftArm, Layer::Base, Face::Left)
            );
            // Legs stay below the body, arms leave nothing under them.
            assert_eq!(at(&v, right, 6, 4), Cell::Air);
            assert_eq!(
                at(&v, 5, 6, 5),
                color(Part::RightLeg, Layer::Base, Face::Front)
            );
            assert_eq!(
                at(&v, right + 9, 6, 5),
                color(Part::LeftLeg, Layer::Base, Face::Front)
            );
        }
    }

    #[test]
    fn face_columns_and_rows() {
        // Pixel (1, 1) of each head face, and the cell it must colour (head is x 4..12, y 24..32).
        for (face, [x, y, z]) in [
            (Face::Front, [5, 30, 7]),
            (Face::Back, [10, 30, 0]),
            (Face::Right, [4, 30, 1]),
            (Face::Left, [11, 30, 6]),
            (Face::Top, [5, 31, 1]),
            (Face::Bottom, [5, 24, 6]),
        ] {
            let mut skin = test_skin(ArmModel::Classic);
            let [u, v, ..] = Part::Head.face_rect(Layer::Base, face, skin.arms);
            skin.img.put_pixel(u + 1, v + 1, Rgba([1, 2, 3, 255]));
            let voxels = model(&skin, 1, Overlay::Hidden, Interior::Hollow);
            assert_eq!(at(&voxels, x, y, z), Cell::Skin([1, 2, 3]), "{face:?}");
            let marked = voxels.cells.iter().filter(|c| **c == Cell::Skin([1, 2, 3]));
            assert_eq!(marked.count(), 1, "{face:?}");
        }
    }

    #[test]
    fn edge_priority() {
        let v = plain(Overlay::Hidden);
        for (x, y, z, face) in [
            (4, 31, 7, Face::Front),
            (11, 31, 0, Face::Back),
            (4, 31, 4, Face::Right),
            (11, 31, 4, Face::Left),
        ] {
            assert_eq!(at(&v, x, y, z), color(Part::Head, Layer::Base, face));
        }
    }
}
