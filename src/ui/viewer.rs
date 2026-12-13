//! Orthographic CPU preview of a `BlockGrid`, seen from outside: x east, y up, z south.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eframe::egui::epaint::Vertex;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, TextureId};

use crate::grid::BlockGrid;
use crate::textures::{Side, WHITE, texture_name};

/// The block atlas and where each texture is in it.
pub type Atlas<'a> = (TextureId, &'a HashMap<String, Rect>);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub center: [f32; 3],
    /// 0..6: +x, -x, +y, -y, +z, -z.
    pub dir: u8,
    pub rgb: [u8; 3],
    pub cell: [u32; 3],
    pub block: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// 0 looks from the south; positive moves the viewer east.
    pub yaw: f32,
    /// Positive looks from above.
    pub pitch: f32,
    /// Multiplier on the size that fits the whole statue.
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.35,
            zoom: 1.0,
        }
    }
}

/// Outward normal of each `Face::dir`.
const NORMALS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];
const SHADE: [f32; 6] = [0.7, 0.7, 1.0, 0.5, 0.85, 0.85];
/// For each `Face::dir`, the world directions of the texture's u (right) and v (down).
const UV_AXES: [[[f32; 3]; 2]; 6] = [
    [[0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
    [[0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
    [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
    [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
];
/// Smaller blocks are drawn flat: without mipmaps their texture would only be noise.
const MIN_TEXTURED_PX: f32 = 4.0;

impl Hash for Face {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.center.map(f32::to_bits).hash(state);
        (self.dir, self.rgb, self.block).hash(state);
    }
}

/// The faces that can be seen. With `max_y`, the layers above it are not there yet.
pub fn visible_faces(g: &BlockGrid, max_y: Option<u32>) -> Vec<Face> {
    let [sx, sy, sz] = g.size.map(|v| v as i32);
    let sy = max_y.map_or(sy, |y| sy.min(y as i32 + 1));
    let cell = |[x, y, z]: [i32; 3]| {
        let inside = (0..sx).contains(&x) && (0..sy).contains(&y) && (0..sz).contains(&z);
        if !inside {
            return 0;
        }
        let i = (y * sz + z) * sx + x;
        g.cells.get(i as usize).copied().unwrap_or(0)
    };
    let mut faces = Vec::new();
    for y in 0..sy {
        for z in 0..sz {
            for x in 0..sx {
                let Some(block) = usize::from(cell([x, y, z]))
                    .checked_sub(1)
                    .and_then(|k| g.palette.get(k))
                else {
                    continue;
                };
                for (dir, n) in NORMALS.iter().enumerate() {
                    if cell([x + n[0], y + n[1], z + n[2]]) != 0 {
                        continue;
                    }
                    faces.push(Face {
                        center: std::array::from_fn(|i| {
                            [x, y, z][i] as f32 + 0.5 + 0.5 * n[i] as f32
                        }),
                        dir: dir as u8,
                        rgb: block.rgb,
                        cell: [x, y, z].map(|v| v as u32),
                        block: block.id,
                    });
                }
            }
        }
    }
    faces
}

/// Screen right, screen down and towards the viewer, as directions in the world.
fn basis(cam: &Camera) -> [[f32; 3]; 3] {
    let (sy, cy) = cam.yaw.sin_cos();
    let (sp, cp) = cam.pitch.sin_cos();
    [
        [cy, 0.0, -sy],
        [sy * sp, -cp, cy * sp],
        [sy * cp, sp, cy * cp],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Screen right, screen down (both in blocks) and nearness of a point.
fn project(p: [f32; 3], cam: &Camera) -> [f32; 3] {
    basis(cam).map(|axis| dot(axis, p))
}

/// Indices of the faces turned to the camera, farthest first.
fn draw_order(faces: &[Face], cam: &Camera) -> Vec<usize> {
    let toward = basis(cam)[2];
    let normal = |f: &Face| NORMALS[usize::from(f.dir) % 6].map(|v| v as f32);
    let mut order: Vec<(f32, usize)> = faces
        .iter()
        .enumerate()
        .filter(|(_, f)| dot(normal(f), toward) > 1e-4)
        // The depth of the block, not of the face: only that order is exact for a voxel grid.
        .map(|(i, f)| (dot(f.center, toward) - 0.5 * dot(normal(f), toward), i))
        .collect();
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    order.into_iter().map(|(_, i)| i).collect()
}

/// A block face that was clicked.
pub struct Pick {
    pub cell: [u32; 3],
    pub block: &'static str,
    /// Clicked with the secondary button.
    pub secondary: bool,
}

/// Where the statue lands on screen; drawing and picking must agree.
struct Projection {
    cam: Camera,
    origin: [f32; 3],
    center: Pos2,
    scale: f32,
}

impl Projection {
    fn new(faces: &[Face], cam: &Camera, rect: Rect) -> Self {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for f in faces {
            for i in 0..3 {
                lo[i] = lo[i].min(f.center[i]);
                hi[i] = hi[i].max(f.center[i]);
            }
        }
        let middle = std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0);
        // Fitting the bounding sphere keeps the size steady while rotating.
        let diameter = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f32>().sqrt();
        Self {
            cam: *cam,
            origin: project(middle, cam),
            center: rect.center(),
            scale: rect.width().min(rect.height()) / diameter.max(1.0) * cam.zoom,
        }
    }

    fn screen(&self, p: [f32; 3]) -> Pos2 {
        let q = project(p, &self.cam);
        self.center + self.scale * egui::vec2(q[0] - self.origin[0], q[1] - self.origin[1])
    }

    /// The corners of a face, in the order of the texture's (0,0), (1,0), (1,1), (0,1).
    fn corners(&self, f: &Face) -> [Pos2; 4] {
        let [right, down] = UV_AXES[usize::from(f.dir) % 6];
        CORNERS.map(|(u, v)| {
            self.screen(std::array::from_fn(|i| {
                f.center[i] + (u - 0.5) * right[i] + (v - 0.5) * down[i]
            }))
        })
    }
}

const CORNERS: [(f32, f32); 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

/// The nearest face under `pos`: the drawing order, backwards.
fn pick(faces: &[Face], order: &[usize], view: &Projection, pos: Pos2) -> Option<usize> {
    order.iter().rev().copied().find(|&i| {
        let c = view.corners(&faces[i]);
        // Inside a convex quad, the point is on the same side of all four edges.
        let side = |k: usize| {
            let (edge, to) = (c[(k + 1) % 4] - c[k], pos - c[k]);
            edge.x * to.y - edge.y * to.x
        };
        (0..4).all(|k| side(k) >= 0.0) || (0..4).all(|k| side(k) <= 0.0)
    })
}

fn tessellate(
    faces: &[Face],
    order: &[usize],
    view: &Projection,
    atlas: Option<Atlas>,
    pixels_per_point: f32,
) -> Mesh {
    let textured = atlas.filter(|_| view.scale * pixels_per_point >= MIN_TEXTURED_PX);
    let white = atlas
        .and_then(|(_, uv)| uv.get(WHITE))
        .map_or(egui::epaint::WHITE_UV, |r| r.center());
    let mut found: HashMap<(&str, Side), Option<Rect>> = HashMap::new();

    let mut mesh = Mesh::default();
    if let Some((texture, _)) = atlas {
        mesh.texture_id = texture;
    }
    mesh.reserve_vertices(order.len() * 4);
    mesh.reserve_triangles(order.len() * 2);
    for f in order.iter().map(|&i| &faces[i]) {
        let dir = usize::from(f.dir) % 6;
        let tile = textured.and_then(|(_, uv)| {
            let side = match dir {
                2 => Side::Top,
                3 => Side::Bottom,
                _ => Side::Side,
            };
            *found
                .entry((f.block, side))
                .or_insert_with(|| uv.get(&texture_name(f.block, side)).copied())
        });
        let rgb = if tile.is_some() { [255; 3] } else { f.rgb };
        let [r, g, b] = rgb.map(|c| (f32::from(c) * SHADE[dir]) as u8);
        let color = Color32::from_rgb(r, g, b);
        let first = mesh.vertices.len() as u32;
        for (pos, (u, v)) in view.corners(f).into_iter().zip(CORNERS) {
            let uv = tile.map_or(white, |r| r.min + egui::vec2(u, v) * r.size());
            mesh.vertices.push(Vertex {
                pos,
                uv: Pos2::new(uv.x, uv.y),
                color,
            });
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    mesh
}

// shortcut: projects and sorts on the CPU; move to the GPU if scale 8 drags slowly.
pub fn show(
    ui: &mut egui::Ui,
    faces: &[Face],
    cam: &mut Camera,
    atlas: Option<Atlas>,
) -> Option<Pick> {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());

    let drag = response.drag_delta();
    cam.yaw -= drag.x * 0.01;
    cam.pitch = (cam.pitch + drag.y * 0.01).clamp(-1.5, 1.5);
    if response.hovered() {
        // The scroll is taken, so that nothing around the preview scrolls with it.
        let (scroll, pinch) = ui.input_mut(|i| {
            let scroll = std::mem::take(&mut i.smooth_scroll_delta).y;
            (scroll, i.zoom_delta())
        });
        cam.zoom = (cam.zoom * pinch * (scroll * 0.002).exp()).clamp(0.2, 20.0);
    }

    let view = [cam.yaw, cam.pitch, cam.zoom].map(f32::to_bits);
    let area = [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(f32::to_bits);
    let ppp = ui.ctx().pixels_per_point();
    let texture = atlas.map(|(id, _)| id);
    let key = egui::IdSalt::new((faces, view, area, texture, ppp.to_bits()));
    type Cached = (Arc<Mesh>, Arc<Vec<usize>>);
    let cached = ui.data(|d| d.get_temp::<(egui::IdSalt, Cached)>(response.id));
    let projection = Projection::new(faces, cam, rect);
    let drawn = match cached {
        Some((old, drawn)) if old == key => drawn,
        _ => {
            let order = draw_order(faces, cam);
            let mesh = tessellate(faces, &order, &projection, atlas, ppp);
            let drawn = (Arc::new(mesh), Arc::new(order));
            ui.data_mut(|d| d.insert_temp(response.id, (key, drawn.clone())));
            drawn
        }
    };
    let painter = ui.painter_at(rect);
    painter.add(Shape::Mesh(drawn.0.clone()));

    let pointer = response.hover_pos().filter(|_| !response.dragged())?;
    let face = &faces[pick(faces, &drawn.1, &projection, pointer)?];
    let outline = projection.corners(face).to_vec();
    painter.add(Shape::closed_line(
        outline,
        Stroke::new(2.0, Color32::YELLOW),
    ));
    let secondary = response.secondary_clicked();
    (response.clicked() || secondary).then_some(Pick {
        cell: face.cell,
        block: face.block,
        secondary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::filler;

    fn grid(size: [u32; 3], cells: Vec<u16>) -> BlockGrid {
        BlockGrid {
            size,
            palette: vec![filler()],
            cells,
        }
    }

    fn face(center: [f32; 3], dir: u8) -> Face {
        Face {
            center,
            dir,
            rgb: [0; 3],
            cell: [0; 3],
            block: filler().id,
        }
    }

    #[test]
    fn single_block_6_faces() {
        let faces = visible_faces(&grid([1; 3], vec![1]), None);
        assert_eq!(faces.len(), 6);
        for (i, f) in faces.iter().enumerate() {
            assert_eq!(f.dir, i as u8);
            assert_eq!(f.rgb, filler().rgb);
        }
        assert_eq!(faces[0].center, [1.0, 0.5, 0.5]);
        assert_eq!(faces[3].center, [0.5, 0.0, 0.5]);
        assert_eq!(faces[4].center, [0.5, 0.5, 1.0]);
    }

    #[test]
    fn two_adjacent_10_faces() {
        for size in [[2, 1, 1], [1, 2, 1], [1, 1, 2]] {
            assert_eq!(visible_faces(&grid(size, vec![1, 1]), None).len(), 10);
        }
    }

    #[test]
    fn cut_layers_get_a_lid() {
        let tower = grid([1, 3, 1], vec![1, 1, 1]);
        let faces = visible_faces(&tower, Some(1));
        assert_eq!(faces.len(), 10);
        let top = faces.iter().filter(|f| f.dir == 2).map(|f| f.center[1]);
        assert_eq!(top.collect::<Vec<_>>(), [2.0]);
        assert_eq!(visible_faces(&tower, Some(9)).len(), 14);
    }

    #[test]
    fn faces_follow_grid_order() {
        let faces = visible_faces(&grid([2, 2, 2], vec![0, 0, 0, 0, 0, 0, 0, 1]), None);
        assert_eq!(faces[4].center, [1.5, 1.5, 2.0]);
    }

    #[test]
    fn default_view_is_not_mirrored() {
        let cam = Camera::default();
        let at = |x, y, z| project([x, y, z], &cam);
        assert!(at(0.0, 0.0, 0.0)[0] < at(1.0, 0.0, 0.0)[0]);
        assert!(at(0.0, 1.0, 0.0)[1] < at(0.0, 0.0, 0.0)[1]);
        // South and above are nearer.
        assert!(at(0.0, 0.0, 1.0)[2] > at(0.0, 0.0, 0.0)[2]);
        assert!(at(0.0, 1.0, 0.0)[2] > at(0.0, 0.0, 0.0)[2]);
    }

    #[test]
    fn nearer_faces_drawn_last_and_back_faces_dropped() {
        let faces = [
            face([0.5, 0.5, 3.0], 4),
            face([0.5, 0.5, 0.0], 5),
            face([0.5, 0.5, 1.0], 4),
        ];
        assert_eq!(draw_order(&faces, &Camera::default()), [2, 0]);
    }

    #[test]
    fn order_is_by_block_not_by_face_center() {
        // The top of the near block has a lower face depth than the side of the far one.
        let cam = Camera {
            yaw: 1.2,
            pitch: 0.1,
            zoom: 1.0,
        };
        let far_side = face([1.0, 0.5, 0.5], 0);
        let near_top = face([0.5, 1.0, 1.5], 2);
        assert!(project(far_side.center, &cam)[2] > project(near_top.center, &cam)[2]);
        assert_eq!(draw_order(&[near_top, far_side], &cam), [1, 0]);
    }

    #[test]
    fn show_handles_empty_and_changing_faces() {
        let ctx = egui::Context::default();
        let mut cam = Camera::default();
        let one = visible_faces(&grid([1; 3], vec![1]), None);
        let two = visible_faces(&grid([2, 1, 1], vec![1, 1]), None);
        for (faces, quads) in [(&[][..], 0), (&one, 2), (&one, 2), (&two, 4)] {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                show(ui, faces, &mut cam, None);
            });
            let vertices: usize = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Mesh(m) => Some(m.vertices.len()),
                    _ => None,
                })
                .sum();
            out.textures_delta.clear();
            assert_eq!(vertices, quads * 4);
        }
    }

    #[test]
    fn the_mesh_is_not_copied_every_frame() {
        let ctx = egui::Context::default();
        let mut cam = Camera::default();
        let faces = visible_faces(&grid([1; 3], vec![1]), None);
        let mut frame = || {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                show(ui, &faces, &mut cam, None);
            });
            out.textures_delta.clear();
            let mesh = out.shapes.into_iter().find_map(|s| match s.shape {
                Shape::Mesh(m) => Some(m),
                _ => None,
            });
            mesh.unwrap()
        };
        // The first frame may still be settling the size of the window.
        frame();
        assert!(Arc::ptr_eq(&frame(), &frame()));
    }

    /// A single face of a one-block statue, textured with the whole atlas.
    fn textured(dir: u8, cam: &Camera, zoom: f32) -> Mesh {
        let faces = visible_faces(&grid([1; 3], vec![1]), None);
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let uv = HashMap::from([
            ("cobblestone".to_owned(), whole),
            (
                WHITE.to_owned(),
                Rect::from_min_max(Pos2::new(0.5, 0.5), Pos2::new(0.5, 0.5)),
            ),
        ]);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 200.0));
        let cam = Camera { zoom, ..*cam };
        let face = [faces[usize::from(dir)]];
        let view = Projection::new(&face, &cam, rect);
        let order = draw_order(&face, &cam);
        tessellate(&face, &order, &view, Some((TextureId::User(1), &uv)), 1.0)
    }

    #[test]
    fn picking_a_cube() {
        let faces = visible_faces(&grid([1; 3], vec![1]), None);
        let cam = Camera::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 200.0));
        let view = Projection::new(&faces, &cam, rect);
        let order = draw_order(&faces, &cam);
        let hit = pick(&faces, &order, &view, rect.center()).map(|i| faces[i].dir);
        assert!(matches!(hit, Some(2 | 4)), "{hit:?}");
        assert_eq!(pick(&faces, &order, &view, Pos2::new(1.0, 1.0)), None);
    }

    #[test]
    fn textures_are_not_mirrored() {
        use std::f32::consts::{FRAC_PI_2, PI};
        for (dir, yaw, pitch) in [
            (0, FRAC_PI_2, 0.0),
            (1, -FRAC_PI_2, 0.0),
            (2, 0.0, 0.35),
            (3, 0.0, -0.35),
            (4, 0.0, 0.0),
            (5, PI, 0.0),
        ] {
            let cam = Camera {
                yaw,
                pitch,
                zoom: 1.0,
            };
            let mesh = textured(dir, &cam, 1.0);
            assert_eq!(mesh.vertices.len(), 4, "{dir}");
            for a in &mesh.vertices {
                for b in &mesh.vertices {
                    if a.uv.x < b.uv.x {
                        assert!(a.pos.x < b.pos.x, "u of {dir}");
                    }
                    if a.uv.y < b.uv.y {
                        assert!(a.pos.y < b.pos.y, "v of {dir}");
                    }
                }
            }
        }
    }

    #[test]
    fn tiny_blocks_are_flat() {
        // At zoom 0.001 the block is far below 4 pixels.
        let mesh = textured(4, &Camera::default(), 0.001);
        assert!(mesh.vertices.iter().all(|v| v.uv == Pos2::new(0.5, 0.5)));
        assert_ne!(mesh.vertices[0].color, Color32::from_gray(216));
    }
}
