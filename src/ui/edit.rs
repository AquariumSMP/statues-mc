//! Painting and replacing blocks, with undo.

use eframe::egui::{self, Button, ScrollArea};

use crate::blocks::find;
use crate::grid::{Edits, geometry_key};

use super::palettes::{block_picker, icon};
use super::state::display_name;
use super::viewer::Pick;
use super::{App, warn};

const MAX_UNDO: usize = 100;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Tool {
    #[default]
    Rotate,
    Brush,
}

/// What the block picker is open for.
#[derive(Clone, Copy)]
pub(super) enum Choosing {
    Brush,
    Replace(&'static str),
}

impl App {
    /// Takes `edits` as the new state, keeping the old one to undo.
    pub(super) fn edit(&mut self, edits: Edits) {
        if edits == self.state.edits {
            return;
        }
        if self.history.len() == MAX_UNDO {
            self.history.remove(0);
        }
        self.history
            .push(std::mem::replace(&mut self.state.edits, edits));
        self.dirty = true;
    }

    pub(super) fn undo(&mut self) {
        if let Some(edits) = self.history.pop() {
            self.state.edits = edits;
            self.dirty = true;
        }
    }

    /// The block of the brush; stone when none was chosen or this version lacks it.
    pub(super) fn brush(&self) -> &'static str {
        let version = self.state.version.data_version;
        self.brush
            .filter(|id| find(id).is_some_and(|b| b.since <= version))
            .unwrap_or("minecraft:stone")
    }

    pub(super) fn picked(&mut self, pick: Pick) {
        if pick.secondary {
            self.open_picker(Choosing::Replace(pick.block));
        } else if self.tool == Tool::Brush && pick.block != self.brush() {
            let mut edits = self.state.edits.clone();
            edits.paint(pick.cell, self.brush());
            self.edit(edits);
        }
    }

    pub(super) fn open_picker(&mut self, choosing: Choosing) {
        self.search.clear();
        self.choosing = Some(choosing);
    }

    fn chosen(&mut self, choosing: Choosing, id: &'static str) {
        match choosing {
            Choosing::Brush => {
                self.brush = Some(id);
                self.tool = Tool::Brush;
            }
            Choosing::Replace(from) => {
                let mut edits = self.state.edits.clone();
                edits.replace(from, id);
                self.edit(edits);
            }
        }
    }

    pub(super) fn picker(&mut self, ctx: &egui::Context) {
        let Some(choosing) = self.choosing else {
            return;
        };
        let title = match choosing {
            Choosing::Brush => "Bloque del pincel".to_owned(),
            Choosing::Replace(from) => format!("Cambiar {} por…", display_name(from)),
        };
        let mut chosen = None;
        let mut cancel = false;
        let mut search = std::mem::take(&mut self.search);
        let modal = egui::Modal::new(egui::Id::unique("picker")).show(ctx, |ui| {
            ui.set_width(560.0_f32.min(ui.ctx().content_rect().width() - 40.0));
            ui.strong(title);
            chosen = block_picker(ui, &mut search, self.state.version, self.atlas());
            cancel = ui.button("Cancelar").clicked();
        });
        self.search = search;
        if let Some(id) = chosen {
            self.chosen(choosing, id);
        }
        if chosen.is_some() || cancel || modal.should_close() {
            self.choosing = None;
        }
    }

    pub(super) fn edit_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Herramienta:");
            ui.selectable_value(&mut self.tool, Tool::Rotate, "Girar");
            ui.selectable_value(&mut self.tool, Tool::Brush, "Pincel")
                .on_hover_text(
                    "Clic en la vista 3D para pintar un bloque; arrastrar sigue girando",
                );
        });
        if let Some(block) = find(self.brush()) {
            let button = Button::new((icon(self.atlas(), block, 24.0), display_name(block.id)));
            if ui.add(button).on_hover_text("Bloque del pincel").clicked() {
                self.open_picker(Choosing::Brush);
            }
        }
        ui.label("Clic derecho en un bloque: cambiarlo en toda la estatua.");
        ui.horizontal_wrapped(|ui| {
            let can = !self.history.is_empty();
            if ui
                .add_enabled(can, Button::new("Deshacer"))
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                self.undo();
            }
            let painted = self.state.edits.paint.len();
            let label = format!("Borrar pintura ({painted})");
            if ui.add_enabled(painted > 0, Button::new(label)).clicked() {
                let mut edits = self.state.edits.clone();
                edits.paint.clear();
                self.edit(edits);
            }
        });
        let count = self.state.edits.replace.len();
        ui.label(format!("Reemplazos ({count})"));
        let mut removed = None;
        ScrollArea::vertical()
            .id_salt("replacements")
            .max_height(120.0)
            .show(ui, |ui| {
                for (i, (from, to)) in self.state.edits.replace.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Quitar").clicked() {
                            removed = Some(i);
                        }
                        ui.label(format!("{} » {}", display_name(from), display_name(to)));
                    });
                }
            });
        if let Some(i) = removed {
            let mut edits = self.state.edits.clone();
            edits.replace.remove(i);
            self.edit(edits);
        }
        if count > 0 && self.grid.is_none() && self.state.skin.is_some() {
            warn(ui, "Los reemplazos se aplican cuando haya una estatua.");
        }
    }

    /// Paint and progress belong to one shape of the statue: they are put away when it changes
    /// and brought back when it returns. Without a skin there is no shape yet.
    pub(super) fn check_edits(&mut self) {
        if let Some(skin) = &self.state.skin {
            let icons = self.state.items.icons;
            let key = geometry_key(&self.loaded, skin, &self.state.options, icons);
            if key != self.key {
                self.save_progress();
                self.key = key;
                // Older states hold paint for another shape.
                self.history.clear();
                let statue = self.progress.get(&self.key);
                self.done = statue.map(|s| s.done.clone()).unwrap_or_default();
                if let Some(s) = statue {
                    self.guide.layer = s.layer;
                }
                self.state.edits.paint = statue
                    .into_iter()
                    .flat_map(|s| &s.paint)
                    .filter_map(|(id, cells)| Some((find(id)?.id, cells)))
                    .flat_map(|(id, cells)| cells.iter().map(move |&cell| (cell, id)))
                    .collect();
            }
        }
        let version = self.state.version;
        let skipped = self.state.edits.unavailable(version);
        if skipped > 0 && self.warned.insert(version.name) {
            self.warnings.push(format!(
                "{skipped} cambios usan bloques que no existen en {}: se conservan, pero no se \
                 aplican",
                version.name
            ));
        }
    }
}
