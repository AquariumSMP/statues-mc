//! Voxel statue of a skin: x east, y up, z south, the statue faces +Z.

use crate::items::{Items, Sprite};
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

/// Joint angles in degrees, `[pitch, yaw, roll]`. Positive pitch swings a limb forward and makes
/// the head look down, positive yaw turns to the statue's left, positive roll moves a limb away
/// from the body. The torso does not move.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Pose {
    pub head: [i16; 3],
    pub right_arm: [i16; 3],
    pub left_arm: [i16; 3],
    pub right_leg: [i16; 3],
    pub left_leg: [i16; 3],
}

impl Pose {
    pub fn angles(&self) -> [[i16; 3]; 5] {
        [
            self.head,
            self.right_arm,
            self.left_arm,
            self.right_leg,
            self.left_leg,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    DePie,
    Caminando,
    Saludando,
    Atacando,
    Minando,
    Sentado,
    BrazosArriba,
}

impl Preset {
    pub const ALL: [Self; 7] = [
        Self::DePie,
        Self::Caminando,
        Self::Saludando,
        Self::Atacando,
        Self::Minando,
        Self::Sentado,
        Self::BrazosArriba,
    ];

    pub fn pose(self) -> Pose {
        let mut p = Pose::default();
        match self {
            Self::DePie => {}
            Self::Caminando => {
                p.right_arm = [-30, 0, 0];
                p.left_arm = [30, 0, 0];
                p.right_leg = [30, 0, 0];
                p.left_leg = [-30, 0, 0];
            }
            Self::Saludando => {
                p.right_arm = [0, 0, 150];
                p.head = [0, -10, 0];
            }
            Self::Atacando => {
                p.right_arm = [100, 0, 0];
                p.left_arm = [-20, 0, 0];
                p.right_leg = [15, 0, 0];
                p.left_leg = [-15, 0, 0];
            }
            Self::Minando => {
                p.right_arm = [60, 0, 0];
                p.head = [20, 0, 0];
                p.left_arm = [-10, 0, 0];
            }
            Self::Sentado => {
                p.right_leg = [90, 0, 5];
                p.left_leg = [90, 0, 5];
                p.right_arm = [30, 0, 0];
                p.left_arm = [30, 0, 0];
            }
            Self::BrazosArriba => {
                p.right_arm = [0, 0, 170];
                p.left_arm = [0, 0, 170];
            }
        }
        p
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ToolKind {
    #[default]
    Ninguna,
    Pico,
    Espada,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Metal {
    #[default]
    Diamante,
    Netherita,
}

impl Metal {
    /// The block of this metal.
    pub fn block(self) -> &'static str {
        match self {
            Self::Diamante => "minecraft:diamond_block",
            Self::Netherita => "minecraft:netherite_block",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Hand {
    pub kind: ToolKind,
    pub metal: Metal,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Tools {
    pub right: Hand,
    pub left: Hand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    /// 1..=8, clamped.
    pub scale: u8,
    pub overlay: Overlay,
    pub interior: Interior,
    pub pose: Pose,
    pub tools: Tools,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scale: 1,
            overlay: Overlay::Relief,
            interior: Interior::Hollow,
            pose: Pose::default(),
            tools: Tools::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Air,
    Skin([u8; 3]),
    /// Part of a held tool; `blade` is false on the handle.
    Tool {
        rgb: [u8; 3],
        blade: bool,
        metal: Metal,
    },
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

pub fn build(skin: &Skin, o: &Options, items: &Items) -> Voxels {
    let s = usize::from(o.scale.clamp(1, 8));
    let parts = Part::ALL.map(|part| Placed::new(part, skin.arms, s, &o.pose));
    let mut low = [i64::MAX; 3];
    let mut high = [i64::MIN; 3];
    let held: Vec<Held> = [
        (Part::RightArm, o.tools.right),
        (Part::LeftArm, o.tools.left),
    ]
    .into_iter()
    .filter_map(|(part, hand)| {
        let sprite = items.sprite(hand.kind, hand.metal)?;
        let arm = Placed::new(part, skin.arms, s, &o.pose);
        Some(Held::new(arm, s, sprite, hand.metal))
    })
    .collect();
    let boxes = parts.iter().map(Placed::bounds);
    for [from, to] in boxes.chain(held.iter().map(Held::bounds)) {
        for i in 0..3 {
            low[i] = low[i].min(from[i]);
            high[i] = high[i].max(to[i]);
        }
    }
    // One spare cell on every side, trimmed away at the end.
    let size: [usize; 3] = std::array::from_fn(|i| (high[i] - low[i] + 2) as usize);
    let index = |[x, y, z]: [usize; 3]| (y * size[2] + z) * size[0] + x;
    let shift = |cell: [i64; 3]| std::array::from_fn(|i| (cell[i] - low[i] + 1) as usize);
    let mut grid: Vec<Option<Cell>> = vec![None; size.iter().product()];

    for placed in &parts {
        let (part, dim) = (placed.part, placed.dim);
        for (cell, local) in placed.voxels() {
            if (0..3).any(|i| local[i] < 0 || local[i] >= dim[i] as isize) {
                continue;
            }
            let local = local.map(|v| v as usize);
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
            grid[index(shift(cell))].get_or_insert(Cell::Skin(color));
        }
    }

    // A second pass, so that no overlay takes the place of a later part's base.
    if o.overlay == Overlay::Relief {
        for placed in &parts {
            let (part, dim) = (placed.part, placed.dim);
            for (cell, local) in placed.voxels() {
                if (0..3).any(|i| local[i] < -1 || local[i] > dim[i] as isize) {
                    continue;
                }
                // Which way the voxel sticks out; edges and corners match no face.
                let out: [isize; 3] = std::array::from_fn(|i| {
                    isize::from(local[i] >= dim[i] as isize) - isize::from(local[i] < 0)
                });
                let Some(face) = PRIORITY.into_iter().find(|&f| normal(f) == out) else {
                    continue;
                };
                let base = std::array::from_fn(|i| local[i].clamp(0, dim[i] as isize - 1) as usize);
                let color = face_pixel(face, base, dim).and_then(|(col, row)| {
                    texel(skin, part, Layer::Overlay, face, [col / s, row / s])
                });
                if let Some(color) = color {
                    grid[index(shift(cell))].get_or_insert(Cell::Skin(color));
                }
            }
        }
    }

    // Last, so that a tool never takes the place of the statue.
    for tool in &held {
        for (cell, pixel) in tool.voxels() {
            grid[index(shift(cell))].get_or_insert(pixel);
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
    let mut cells: Vec<Cell> = positions(trimmed)
        .map(|local| {
            let p = std::array::from_fn(|i| lo[i] + local[i]);
            match grid[index(p)] {
                None => Cell::Air,
                Some(cell) if exposed(p) => cell,
                Some(_) if o.interior == Interior::Solid => Cell::Fill,
                Some(_) => Cell::Air,
            }
        })
        .collect();
    bridge(&mut cells, trimmed);

    Voxels {
        size: trimmed.map(|v| v as u32),
        cells,
    }
}

/// Joins every group of blocks to the largest one with a shortest path of blocks colored like the
/// group: the statue is built block by block, so no piece may float.
fn bridge(cells: &mut [Cell], [sx, sy, sz]: [usize; 3]) {
    let near = |i: usize| {
        let (x, z, y) = (i % sx, i / sx % sz, i / sx / sz);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < sx).then(|| i + 1),
            (z > 0).then(|| i - sx),
            (z + 1 < sz).then(|| i + sx),
            (y > 0).then(|| i - sx * sz),
            (y + 1 < sy).then(|| i + sx * sz),
        ]
        .into_iter()
        .flatten()
    };

    // The group of each cell, from 1; 0 is air.
    let mut group = vec![0; cells.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for start in 0..cells.len() {
        if cells[start] == Cell::Air || group[start] != 0 {
            continue;
        }
        let id = groups.len() + 1;
        group[start] = id;
        let mut found = vec![start];
        let mut next = 0;
        while let Some(&i) = found.get(next) {
            next += 1;
            for n in near(i) {
                if cells[n] != Cell::Air && group[n] == 0 {
                    group[n] = id;
                    found.push(n);
                }
            }
        }
        groups.push(found);
    }
    let Some(main) = (0..groups.len()).max_by_key(|&g| groups[g].len()) else {
        return;
    };
    let mut joined = vec![false; groups.len() + 1];
    joined[main + 1] = true;

    const UNSEEN: usize = usize::MAX;
    let mut parent = vec![UNSEEN; cells.len()];
    for (g, found) in groups.iter().enumerate() {
        if joined[g + 1] {
            continue;
        }
        // Breadth first from the whole group, through air and blocks alike.
        let mut queue = found.clone();
        for &i in &queue {
            parent[i] = i;
        }
        let mut next = 0;
        'search: while let Some(&i) = queue.get(next) {
            next += 1;
            for n in near(i) {
                if parent[n] != UNSEEN {
                    continue;
                }
                parent[n] = i;
                queue.push(n);
                if !joined[group[n]] {
                    continue;
                }
                let mut path = vec![i];
                while let Some(&at) = path.last()
                    && parent[at] != at
                {
                    path.push(parent[at]);
                }
                let color = cells[path[path.len() - 1]];
                for at in path {
                    if cells[at] == Cell::Air {
                        cells[at] = color;
                        group[at] = g + 1;
                    }
                    joined[group[at]] = true;
                }
                break 'search;
            }
        }
        for i in queue {
            parent[i] = UNSEEN;
        }
    }
}

/// A part scaled and posed, in voxels of the standing statue.
struct Placed {
    part: Part,
    dim: [usize; 3],
    min: [f64; 3],
    pivot: [f64; 3],
    /// Pitch, yaw and roll in radians, with the sign of a right-handed turn about x, y and z.
    turn: [f64; 3],
}

impl Placed {
    fn new(part: Part, arms: ArmModel, s: usize, pose: &Pose) -> Self {
        let arm = part.size(arms)[0] as f64;
        // Pivot in skin pixels, and the direction of a positive pitch and roll.
        let (pivot, angles, pitch, roll) = match part {
            Part::Head => ([8.0, 24.0, 4.0], pose.head, 1.0, 1.0),
            Part::Body => ([8.0, 18.0, 4.0], [0; 3], 1.0, 1.0),
            Part::RightArm => ([4.0 - arm / 2.0, 22.0, 4.0], pose.right_arm, -1.0, -1.0),
            Part::LeftArm => ([12.0 + arm / 2.0, 22.0, 4.0], pose.left_arm, -1.0, 1.0),
            Part::RightLeg => ([6.0, 12.0, 4.0], pose.right_leg, -1.0, -1.0),
            Part::LeftLeg => ([10.0, 12.0, 4.0], pose.left_leg, -1.0, 1.0),
        };
        let [x, y, z] = angles.map(|a| f64::from(a).to_radians());
        Self {
            part,
            dim: part.size(arms).map(|v| v as usize * s),
            min: part_min(part, arms).map(|v| (v * s) as f64),
            pivot: pivot.map(|v| v * s as f64),
            turn: [pitch * x, y, roll * z],
        }
    }

    /// Where a point of the standing part ends up.
    fn posed(&self, at: [f64; 3]) -> [f64; 3] {
        let [pitch, yaw, roll] = self.turn;
        let v = std::array::from_fn(|i| at[i] - self.pivot[i]);
        // Roll first, then pitch, then yaw.
        let v = rotate(rotate(rotate(v, [0, 1], roll), [1, 2], pitch), [2, 0], yaw);
        std::array::from_fn(|i| v[i] + self.pivot[i])
    }

    /// The point of the standing part that ends up at `at`.
    fn standing(&self, at: [f64; 3]) -> [f64; 3] {
        let [pitch, yaw, roll] = self.turn;
        let v = std::array::from_fn(|i| at[i] - self.pivot[i]);
        let v = rotate(
            rotate(rotate(v, [2, 0], -yaw), [1, 2], -pitch),
            [0, 1],
            -roll,
        );
        std::array::from_fn(|i| v[i] + self.pivot[i])
    }

    /// Box around the turned part and its relief.
    fn bounds(&self) -> [[i64; 3]; 2] {
        around(|corner| {
            self.posed(std::array::from_fn(|i| {
                let side = if corner[i] {
                    self.dim[i] as f64 + 1.0
                } else {
                    -1.0
                };
                self.min[i] + side
            }))
        })
    }

    /// Every cell of the bounds with the voxel of the standing part found at its center. Looking
    /// backwards from the cells leaves no holes, as turning the voxels forwards would.
    fn voxels(&self) -> impl Iterator<Item = ([i64; 3], [isize; 3])> + '_ {
        cells_of(self.bounds()).map(move |cell| {
            let v = self.standing(cell.map(|c| c as f64 + 0.5));
            // The nudge settles centers that land on a voxel border after a quarter turn.
            let local = std::array::from_fn(|i| (v[i] - self.min[i] + 1e-9).floor() as isize);
            (cell, local)
        })
    }
}

/// How far a tool tips forward around the grip, from the 45 degrees its icon is drawn at.
const TIP: f64 = 35.0;
/// Sprite pixel held in the hand, column and row.
const GRIP: [i64; 2] = [2, 13];

/// A tool in the hand of an arm: a slab one skin pixel thick through the middle of the arm, the
/// icon's right to the front and its bottom down.
struct Held<'a> {
    arm: Placed,
    /// In voxels, on the hanging arm.
    grip: [f64; 3],
    /// Voxels per sprite pixel.
    s: f64,
    sprite: &'a Sprite,
    metal: Metal,
}

impl<'a> Held<'a> {
    fn new(arm: Placed, s: usize, sprite: &'a Sprite, metal: Metal) -> Self {
        let s = s as f64;
        let grip = [
            arm.min[0] + arm.dim[0] as f64 / 2.0,
            arm.min[1] + s,
            arm.min[2] + 2.0 * s,
        ];
        Self {
            arm,
            grip,
            s,
            sprite,
            metal,
        }
    }

    fn bounds(&self) -> [[i64; 3]; 2] {
        // The sprite reaches half a pixel beyond the centers of its outer rows and columns.
        let span = |from: i64, to: i64| [from as f64 - 0.5, to as f64 + 0.5];
        let spans = [
            span(0, 0),
            span(GRIP[1] - 15, GRIP[1]),
            span(-GRIP[0], 15 - GRIP[0]),
        ];
        around(|corner| {
            let d = std::array::from_fn(|i| spans[i][usize::from(corner[i])] * self.s);
            let d = rotate(d, [1, 2], TIP.to_radians());
            self.arm.posed(std::array::from_fn(|i| self.grip[i] + d[i]))
        })
    }

    /// The cells the tool fills, found backwards like the parts.
    fn voxels(&self) -> impl Iterator<Item = ([i64; 3], Cell)> + '_ {
        cells_of(self.bounds()).filter_map(move |cell| {
            let q = self.arm.standing(cell.map(|c| c as f64 + 0.5));
            let d = std::array::from_fn(|i| q[i] - self.grip[i]);
            let d = rotate(d, [1, 2], -TIP.to_radians());
            let [x, y, z] = d.map(|v| (v / self.s + 0.5 + 1e-9).floor() as i64);
            let u = usize::try_from(z + GRIP[0]).ok()?;
            let v = usize::try_from(GRIP[1] - y).ok()?;
            let (rgb, blade) = (*self.sprite.get(v)?.get(u)?)?;
            let metal = self.metal;
            (x == 0).then_some((cell, Cell::Tool { rgb, blade, metal }))
        })
    }
}

/// The voxel box around eight corners, each asked for by which end it takes on every axis.
fn around(corner: impl Fn([bool; 3]) -> [f64; 3]) -> [[i64; 3]; 2] {
    let mut low = [f64::MAX; 3];
    let mut high = [f64::MIN; 3];
    for n in 0..8 {
        let v = corner(std::array::from_fn(|i| n >> i & 1 == 1));
        for i in 0..3 {
            low[i] = low[i].min(v[i]);
            high[i] = high[i].max(v[i]);
        }
    }
    [low.map(|v| v.floor() as i64), high.map(|v| v.ceil() as i64)]
}

fn cells_of([low, high]: [[i64; 3]; 2]) -> impl Iterator<Item = [i64; 3]> {
    let size = std::array::from_fn(|i| (high[i] - low[i]) as usize);
    positions(size).map(move |p| std::array::from_fn(|i| low[i] + p[i] as i64))
}

/// Turns `v` by `angle` in the plane of axes `a` and `b`, from `a` towards `b`.
fn rotate(mut v: [f64; 3], [a, b]: [usize; 2], angle: f64) -> [f64; 3] {
    let (sin, cos) = angle.sin_cos();
    (v[a], v[b]) = (cos * v[a] - sin * v[b], sin * v[a] + cos * v[b]);
    v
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
                pose: Pose::default(),
                tools: Tools::default(),
            },
            &Items::default(),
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
                            Cell::Skin(_) | Cell::Tool { .. } => assert!(!enclosed && h == s),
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

    fn posed(pose: Pose, arms: ArmModel, scale: u8, overlay: Overlay) -> Voxels {
        let o = Options {
            scale,
            overlay,
            pose,
            ..Options::default()
        };
        build(&test_skin(arms), &o, &Items::default())
    }

    /// Mean position of the cells of one base face, as a fraction of the statue's box.
    fn center(v: &Voxels, part: Part, face: Face) -> [f32; 3] {
        let want = color(part, Layer::Base, face);
        let size = v.size.map(|d| d as usize);
        let found: Vec<[usize; 3]> = positions(size)
            .zip(&v.cells)
            .filter_map(|(p, c)| (*c == want).then_some(p))
            .collect();
        assert!(!found.is_empty());
        std::array::from_fn(|i| {
            let sum: f32 = found.iter().map(|p| p[i] as f32 + 0.5).sum();
            sum / found.len() as f32 / size[i] as f32
        })
    }

    #[test]
    fn angle_signs() {
        let hidden = |pose| posed(pose, ArmModel::Classic, 1, Overlay::Hidden);
        let turned = |part, angles| {
            let mut pose = Pose::default();
            match part {
                Part::Head => pose.head = angles,
                Part::RightArm => pose.right_arm = angles,
                Part::LeftArm => pose.left_arm = angles,
                Part::RightLeg => pose.right_leg = angles,
                _ => pose.left_leg = angles,
            }
            hidden(pose)
        };
        // Pitch: the tip of the arm ends up in front of everything.
        let v = turned(Part::RightArm, [90, 0, 0]);
        let tip = color(Part::RightArm, Layer::Base, Face::Bottom);
        let front = v.size[2] - 1;
        assert!((0..v.size[1]).any(|y| (0..v.size[0]).any(|x| at(&v, x, y, front) == tip)));
        // Roll: each limb moves away from the body.
        for (part, outwards) in [
            (Part::RightArm, -1.0),
            (Part::LeftArm, 1.0),
            (Part::RightLeg, -1.0),
            (Part::LeftLeg, 1.0),
        ] {
            let v = turned(part, [0, 0, 90]);
            let x = center(&v, part, Face::Bottom)[0];
            assert!((x - 0.5) * outwards > 0.3, "{part:?}: {x}");
        }
        // The head looks down with pitch and to the statue's left with yaw.
        let level = center(&hidden(Pose::default()), Part::Head, Face::Front);
        let down = center(&turned(Part::Head, [40, 0, 0]), Part::Head, Face::Front);
        assert!(down[1] < level[1]);
        let left = center(&turned(Part::Head, [0, 60, 0]), Part::Head, Face::Front);
        assert!(left[0] > level[0] + 0.1);
    }

    #[test]
    fn every_preset_is_one_face_connected_piece() {
        for preset in Preset::ALL {
            for s in 1..=3 {
                for overlay in [Overlay::Relief, Overlay::Hidden] {
                    for arms in ARMS {
                        let v = posed(preset.pose(), arms, s, overlay);
                        let found = components(&v);
                        assert_eq!(found, 1, "{preset:?} scale {s} {overlay:?} {arms:?}");
                    }
                }
            }
        }
    }

    /// Manual angles far from any preset, the same every run.
    fn random_poses(count: usize) -> impl Iterator<Item = Pose> {
        let mut seed = 1u64;
        let mut angle = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((seed >> 33) % 361) as i16 - 180
        };
        std::iter::repeat_with(move || {
            let mut part = || [angle(), 0, angle()];
            Pose {
                head: [part()[0], part()[0] / 2, part()[0]],
                right_arm: part(),
                left_arm: part(),
                right_leg: part(),
                left_leg: part(),
            }
        })
        .take(count)
    }

    #[test]
    fn extreme_poses_are_one_face_connected_piece() {
        let loose: Vec<(usize, Pose)> = random_poses(400)
            .enumerate()
            .filter(|&(_, pose)| {
                let v = posed(pose, ArmModel::Classic, 1, Overlay::Relief);
                components(&v) != 1
            })
            .collect();
        assert!(
            loose.is_empty(),
            "{} loose: {:?}",
            loose.len(),
            loose.iter().map(|l| l.0).collect::<Vec<_>>()
        );
    }

    #[test]
    fn bridge_is_a_shortest_path_in_the_color_of_the_fragment() {
        let (a, b) = (Cell::Skin([1; 3]), Cell::Skin([2; 3]));
        let mut cells = vec![Cell::Air; 4 * 3];
        cells[0] = a;
        cells[1] = a;
        cells[4 * 2 + 3] = b;
        bridge(&mut cells, [4, 1, 3]);
        let of = |want| cells.iter().filter(|&&c| c == want).count();
        // Four steps apart: three blocks join them.
        assert_eq!((of(a), of(b)), (2, 1 + 3));
        let v = Voxels {
            size: [4, 1, 3],
            cells,
        };
        assert_eq!(components(&v), 1);
    }

    fn holding(right: Hand, left: Hand, pose: Pose, arms: ArmModel, scale: u8) -> Voxels {
        let o = Options {
            scale,
            pose,
            tools: Tools { right, left },
            ..Options::default()
        };
        build(&test_skin(arms), &o, &Items::default())
    }

    const PICK: Hand = Hand {
        kind: ToolKind::Pico,
        metal: Metal::Diamante,
    };
    const SWORD: Hand = Hand {
        kind: ToolKind::Espada,
        metal: Metal::Netherita,
    };

    #[test]
    fn tools_leave_one_face_connected_piece() {
        for preset in Preset::ALL {
            for s in [1, 2] {
                for arms in ARMS {
                    let v = holding(PICK, SWORD, preset.pose(), arms, s);
                    assert_eq!(components(&v), 1, "{preset:?} scale {s} {arms:?}");
                }
            }
        }
        for pose in random_poses(100) {
            let v = holding(SWORD, PICK, pose, ArmModel::Classic, 1);
            assert_eq!(components(&v), 1, "{pose:?}");
        }
    }

    #[test]
    fn sword_points_forward_from_each_hand() {
        let empty = Hand::default();
        let bare = holding(empty, empty, Pose::default(), ArmModel::Classic, 1);
        assert_eq!(bare, plain(Overlay::Relief));
        for (right, left, low_x) in [(SWORD, empty, true), (empty, SWORD, false)] {
            let v = holding(right, left, Pose::default(), ArmModel::Classic, 1);
            let size = v.size.map(|d| d as usize);
            let tool: Vec<([usize; 3], bool)> = positions(size)
                .zip(&v.cells)
                .filter_map(|(p, c)| match *c {
                    Cell::Tool { blade, .. } => Some((p, blade)),
                    _ => None,
                })
                .collect();
            // One block thick, in front of the arm and far beyond the statue's face.
            assert!(tool.iter().all(|(p, _)| p[0] == tool[0].0[0]), "{tool:?}");
            assert_eq!(tool[0].0[0] < size[0] / 2, low_x);
            assert!(v.size[2] > bare.size[2] + 4, "{:?}", v.size);
            // Forward and slightly up: the tip is above the hand, at y 14 in this grid.
            let tip = tool.iter().max_by_key(|(p, _)| p[2]).unwrap().0;
            assert!(tip[1] > 14 && tip[2] > 18, "{tip:?}");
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
