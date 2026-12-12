//! Orthographic CPU preview of a `BlockGrid`, seen from outside: x east, y up, z south.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eframe::egui::{self, Color32, Mesh, Rect, Sense, Shape};

use crate::grid::BlockGrid;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub center: [f32; 3],
    /// 0..6: +x, -x, +y, -y, +z, -z.
    pub dir: u8,
    pub rgb: [u8; 3],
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

impl Hash for Face {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.center.map(f32::to_bits).hash(state);
        (self.dir, self.rgb).hash(state);
    }
}

pub fn visible_faces(g: &BlockGrid) -> Vec<Face> {
    let [sx, sy, sz] = g.size.map(|v| v as i32);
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

fn tessellate(faces: &[Face], cam: &Camera, rect: Rect) -> Mesh {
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
    let scale = rect.width().min(rect.height()) / diameter.max(1.0) * cam.zoom;
    let origin = project(middle, cam);
    let screen = |p: [f32; 3]| {
        let q = project(p, cam);
        rect.center() + scale * egui::vec2(q[0] - origin[0], q[1] - origin[1])
    };

    let order = draw_order(faces, cam);
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(order.len() * 4);
    mesh.reserve_triangles(order.len() * 2);
    for f in order.into_iter().map(|i| &faces[i]) {
        let dir = usize::from(f.dir) % 6;
        let [r, g, b] = f.rgb.map(|c| (f32::from(c) * SHADE[dir]) as u8);
        let color = Color32::from_rgb(r, g, b);
        let axis = dir / 2;
        let first = mesh.vertices.len() as u32;
        for (u, v) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            let mut corner = f.center;
            corner[(axis + 1) % 3] += u;
            corner[(axis + 2) % 3] += v;
            mesh.colored_vertex(screen(corner), color);
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    mesh
}

// shortcut: projects and sorts on the CPU; move to the GPU if scale 8 drags slowly.
pub fn show(ui: &mut egui::Ui, faces: &[Face], cam: &mut Camera) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::drag());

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
    let key = egui::IdSalt::new((faces, view, area));
    let cached = ui.data(|d| d.get_temp::<(egui::IdSalt, Arc<Mesh>)>(response.id));
    let mesh = match cached {
        Some((old, mesh)) if old == key => mesh,
        _ => {
            let mesh = Arc::new(tessellate(faces, cam, rect));
            ui.data_mut(|d| d.insert_temp(response.id, (key, mesh.clone())));
            mesh
        }
    };
    ui.painter_at(rect).add(Shape::Mesh(mesh));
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
        }
    }

    #[test]
    fn single_block_6_faces() {
        let faces = visible_faces(&grid([1; 3], vec![1]));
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
            assert_eq!(visible_faces(&grid(size, vec![1, 1])).len(), 10);
        }
    }

    #[test]
    fn faces_follow_grid_order() {
        let faces = visible_faces(&grid([2, 2, 2], vec![0, 0, 0, 0, 0, 0, 0, 1]));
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
        let one = visible_faces(&grid([1; 3], vec![1]));
        let two = visible_faces(&grid([2, 1, 1], vec![1, 1]));
        for (faces, quads) in [(&[][..], 0), (&one, 2), (&one, 2), (&two, 4)] {
            let mut out = ctx.run_ui(Default::default(), |ui| show(ui, faces, &mut cam));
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
}
