//! The layer by layer guide: a plan of one layer, its materials and what is already built.

use std::collections::BTreeMap;

use eframe::egui::epaint::Vertex;
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Mesh, Modifiers, Pos2, ProgressBar, Rect, ScrollArea,
    Sense, Shape, Slider, Vec2, pos2, vec2,
};

use crate::blocks::{BlockDef, find};
use crate::config::{self, PROGRESS, Statue};
use crate::grid::BlockGrid;
use crate::materials::materials_layer;
use crate::textures::{Side, WHITE, texture_name};

use super::palettes::icon;
use super::state::display_name;
use super::viewer::{Atlas, visible_faces};
use super::{App, Status, disk};

pub(super) struct Guide {
    pub layer: u32,
    /// The preview stops at `layer`.
    pub cut: bool,
    /// Multiplier on the size that fits the whole plan.
    zoom: f32,
    pan: Vec2,
}

impl Default for Guide {
    fn default() -> Self {
        Self {
            layer: 0,
            cut: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

/// Opacity of the layer below, which is also drawn smaller so that dark blocks tell apart.
const BELOW_ALPHA: u8 = 70;
const BELOW_INSET: f32 = 0.2;
/// A stronger grid line every so many blocks, to count by.
const MARK: u32 = 8;

/// The block at a cell, `None` for air or outside.
fn block_at(g: &BlockGrid, [x, y, z]: [u32; 3]) -> Option<&'static BlockDef> {
    let [sx, sy, sz] = g.size;
    if x >= sx || y >= sy || z >= sz {
        return None;
    }
    let i = (y as usize * sz as usize + z as usize) * sx as usize + x as usize;
    let k = usize::from(*g.cells.get(i)?).checked_sub(1)?;
    g.palette.get(k).copied()
}

/// Layer `y` seen from above, x to the right and z downwards (north up), with its corner of
/// lowest x and z at `origin`. Where it has air, the layer below shows faintly.
fn plan_mesh(
    g: &BlockGrid,
    y: u32,
    origin: Pos2,
    cell: f32,
    atlas: Option<Atlas>,
    line: Color32,
) -> Mesh {
    let mut mesh = Mesh::default();
    if let Some((texture, _)) = atlas {
        mesh.texture_id = texture;
    }
    let white = atlas
        .and_then(|(_, uv)| uv.get(WHITE))
        .map_or(egui::epaint::WHITE_UV, |r| r.center());
    let flat = Rect::from_min_max(white, white);
    let mut quad = |rect: Rect, uv: Rect, color: Color32| {
        let first = mesh.vertices.len() as u32;
        for (pos, uv) in [
            (rect.left_top(), uv.left_top()),
            (rect.right_top(), uv.right_top()),
            (rect.right_bottom(), uv.right_bottom()),
            (rect.left_bottom(), uv.left_bottom()),
        ] {
            mesh.vertices.push(Vertex { pos, uv, color });
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    };

    let [sx, _, sz] = g.size;
    for z in 0..sz {
        for x in 0..sx {
            let here = block_at(g, [x, y, z]);
            let below = || y.checked_sub(1).and_then(|y| block_at(g, [x, y, z]));
            let Some(block) = here.or_else(below) else {
                continue;
            };
            let mut rect =
                Rect::from_min_size(origin + cell * vec2(x as f32, z as f32), Vec2::splat(cell));
            let alpha = if here.is_some() {
                255
            } else {
                rect = rect.shrink(cell * BELOW_INSET);
                BELOW_ALPHA
            };
            // The top face: u goes +x and v goes +z, as the plan does.
            let tile = atlas.and_then(|(_, uv)| uv.get(&texture_name(block.id, Side::Top)));
            match tile {
                Some(&uv) => quad(rect, uv, Color32::from_white_alpha(alpha)),
                None => {
                    let [r, g, b] = block.rgb;
                    quad(rect, flat, Color32::from_rgba_unmultiplied(r, g, b, alpha));
                }
            }
        }
    }

    let size = cell * vec2(sx as f32, sz as f32);
    for (count, vertical) in [(sx, true), (sz, false)] {
        for i in 0..=count {
            let marked = i % MARK == 0;
            // Thin lines would hide small cells.
            if !marked && i != count && cell < 6.0 {
                continue;
            }
            let width = if marked { 2.0 } else { 0.5 };
            let at = i as f32 * cell - width / 2.0;
            let rect = if vertical {
                Rect::from_min_size(origin + vec2(at, 0.0), vec2(width, size.y))
            } else {
                Rect::from_min_size(origin + vec2(0.0, at), vec2(size.x, width))
            };
            quad(rect, flat, line);
        }
    }
    mesh
}

impl App {
    /// The preview faces, cut at the current layer if asked.
    pub(super) fn reface(&mut self) {
        let cut = self.guide.cut.then_some(self.guide.layer);
        self.faces = self
            .grid
            .as_ref()
            .map(|g| visible_faces(g, cut))
            .unwrap_or_default();
    }

    fn layers(&self) -> u32 {
        self.grid.as_ref().map_or(0, |g| g.size[1])
    }

    pub(super) fn go_to_layer(&mut self, layer: u32) {
        // Without a statue the layer being built must not be lost.
        let Some(top) = self.layers().checked_sub(1) else {
            return;
        };
        let layer = layer.min(top);
        if layer != self.guide.layer {
            self.guide.layer = layer;
            if self.guide.cut {
                self.reface();
            }
        }
    }

    pub(super) fn set_done(&mut self, layer: u32, done: bool) {
        if done {
            self.done.insert(layer);
        } else {
            self.done.remove(&layer);
        }
        self.save_progress();
    }

    /// Keeps the paint, the layer and the done layers of the current statue, on disk if they
    /// changed.
    pub(super) fn save_progress(&mut self) {
        if self.key.is_empty() {
            return;
        }
        let mut paint: BTreeMap<String, Vec<[u32; 3]>> = BTreeMap::new();
        for &(cell, id) in &self.state.edits.paint {
            paint.entry(id.to_owned()).or_default().push(cell);
        }
        let old = self.progress.get(&self.key);
        let mut statue = Statue {
            done: self.done.clone(),
            layer: self.guide.layer,
            paint,
            used: old.map_or(0, |s| s.used),
        };
        let empty = statue.done.is_empty() && statue.paint.is_empty() && statue.layer == 0;
        if old == Some(&statue) || (old.is_none() && empty) {
            return;
        }
        if empty {
            self.progress.remove(&self.key);
        } else {
            let last = self.progress.values().map(|s| s.used).max();
            statue.used = last.unwrap_or(0).saturating_add(1);
            self.progress.insert(self.key.clone(), statue);
        }
        let Some(dir) = &self.data else { return };
        if self.keep_progress {
            return;
        }
        match config::save_progress(&dir.join(PROGRESS), &mut self.progress, &self.key) {
            Ok(0) => {}
            Ok(n) => self.warnings.push(format!(
                "{PROGRESS} está lleno: se olvidó el trabajo de {n} estatuas antiguas"
            )),
            Err(e) => {
                self.status = Status::Error(format!("No se guardó el progreso: {}", disk(&e)));
            }
        }
    }

    /// Arrows move between layers: up and right go up, down and left go down.
    pub(super) fn layer_keys(&mut self, ctx: &egui::Context) {
        let pressed = |a, b| {
            ctx.input_mut(|i| {
                // Both are taken, so that a focused slider does not move a second time.
                let a = i.consume_key(Modifiers::NONE, a);
                i.consume_key(Modifiers::NONE, b) || a
            })
        };
        if pressed(Key::ArrowRight, Key::ArrowUp) {
            self.go_to_layer(self.guide.layer + 1);
        }
        if pressed(Key::ArrowLeft, Key::ArrowDown) {
            self.go_to_layer(self.guide.layer.saturating_sub(1));
        }
    }

    /// The right panel: whether the layer is done and what it takes.
    pub(super) fn layer_panel(&mut self, ui: &mut egui::Ui) {
        let Some(grid) = &self.grid else { return };
        let (layer, total) = (self.guide.layer, grid.size[1]);
        let lines = materials_layer(grid, layer);
        // A hand edited file may list layers the statue does not have.
        let count = self.done.range(..total).count();
        let mut this = self.done.contains(&layer);

        ui.heading(format!("Capa {}", layer + 1));
        if ui.checkbox(&mut this, "Hecha").changed() {
            self.set_done(layer, this);
        }
        let fraction = count as f32 / total.max(1) as f32;
        ui.add(ProgressBar::new(fraction).text(format!("{count} / {total} capas")));
        ui.separator();
        let blocks: u32 = lines.iter().map(|l| l.count).sum();
        ui.strong(format!("Esta capa: {blocks} bloques"));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for line in &lines {
                ui.horizontal(|ui| {
                    if let Some(block) = find(line.block) {
                        ui.add(icon(self.atlas(), block, 16.0));
                    }
                    let name = display_name(line.block);
                    ui.label(format!("{}× {name}", line.count));
                });
                if line.stacks > 0 {
                    ui.weak(format!("{} stacks + {}", line.stacks, line.rest));
                }
            }
        });
    }

    /// The central panel: layer selector and plan.
    pub(super) fn plan(&mut self, ui: &mut egui::Ui) {
        let total = self.layers();
        if total == 0 {
            ui.label("Carga una skin para ver la guía por capas.");
            return;
        }
        let mut n = self.guide.layer + 1;
        ui.horizontal(|ui| {
            if ui
                .button("‹ Abajo")
                .on_hover_text("Capa de abajo")
                .clicked()
            {
                n = n.saturating_sub(1);
            }
            ui.add(Slider::new(&mut n, 1..=total).show_value(false));
            if ui
                .button("Arriba ›")
                .on_hover_text("Capa de arriba")
                .clicked()
            {
                n += 1;
            }
            ui.strong(format!("Capa {} / {total}", self.guide.layer + 1));
            if ui.button("Centrar").clicked() {
                self.guide.zoom = 1.0;
                self.guide.pan = Vec2::ZERO;
            }
        });
        self.go_to_layer(n.clamp(1, total) - 1);
        ui.weak("Rueda: acercar. Arrastrar: desplazar. Flechas: cambiar de capa. Capa 1 = abajo.");

        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let Some(grid) = &self.grid else { return };
        let [sx, _, sz] = grid.size;
        let blocks = vec2(sx as f32, sz as f32);
        let fit = ((rect.width() - 16.0) / blocks.x)
            .min((rect.height() - 40.0) / blocks.y)
            .max(1.0);
        let guide = &mut self.guide;
        guide.pan += response.drag_delta();
        let corner = |zoom: f32, pan: Vec2| rect.center() - blocks * fit * zoom / 2.0 + pan;
        if let Some(pointer) = response.hover_pos() {
            let (scroll, pinch) = ui.input_mut(|i| {
                let scroll = std::mem::take(&mut i.smooth_scroll_delta).y;
                (scroll, i.zoom_delta())
            });
            let zoom = (guide.zoom * pinch * (scroll * 0.002).exp()).clamp(0.5, 20.0);
            // The block under the pointer stays there.
            let origin = pointer - (pointer - corner(guide.zoom, guide.pan)) * (zoom / guide.zoom);
            guide.pan += origin - corner(zoom, guide.pan);
            guide.zoom = zoom;
        }
        let origin = corner(guide.zoom, guide.pan);
        let cell = fit * guide.zoom;
        let layer = guide.layer;

        let color = ui.visuals().weak_text_color();
        let painter = ui.painter_at(rect);
        let mesh = plan_mesh(grid, layer, origin, cell, self.atlas(), color);
        painter.add(Shape::mesh(mesh));
        painter.text(
            pos2(rect.center().x, rect.top() + 2.0),
            Align2::CENTER_TOP,
            "N (norte)",
            FontId::proportional(14.0),
            ui.visuals().strong_text_color(),
        );

        let Some(pointer) = response.hover_pos() else {
            return;
        };
        let at = (pointer - origin) / cell;
        if at.x >= 0.0 && at.y >= 0.0 && at.x < blocks.x && at.y < blocks.y {
            let (x, z) = (at.x as u32, at.y as u32);
            let name = block_at(grid, [x, layer, z])
                .map_or_else(|| "aire".to_owned(), |b| display_name(b.id));
            // Relative to the corner every export is placed by: lowest x, y and z.
            response.on_hover_text_at_pointer(format!("x {x}, y {layer}, z {z}: {name}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::filler;

    #[test]
    fn plan_shows_the_layer_over_a_faint_one_below() {
        let grid = BlockGrid {
            size: [2, 2, 1],
            palette: vec![filler()],
            cells: vec![1, 1, 1, 0],
        };
        // Cells below the size of the thin grid lines, to count only blocks and marks.
        let mesh = plan_mesh(&grid, 1, Pos2::ZERO, 5.0, None, Color32::RED);
        let blocks: Vec<_> = mesh
            .vertices
            .chunks(4)
            .filter(|q| q[0].color != Color32::RED)
            .map(|q| (q[0].pos, q[0].color.a()))
            .collect();
        assert_eq!(
            blocks,
            [(pos2(0.0, 0.0), 255), (pos2(6.0, 1.0), BELOW_ALPHA)]
        );
    }
}
