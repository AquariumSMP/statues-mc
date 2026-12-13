//! The named palettes and the editor where their blocks are chosen.

use eframe::egui::{self, Button, ComboBox, Rect, ScrollArea, TextureId, vec2};

use crate::blocks::{BlockDef, Family, McVersion, available, default_allowed, family_ids};
use crate::blocks_data::BLOCKS;
use crate::config::{Palette, palette_name};
use crate::textures::{Side, texture_name};

use super::state::display_name;
use super::viewer::Atlas;

const FAMILIES: [(Family, &str); 8] = [
    (Family::Wool, "Lana"),
    (Family::Concrete, "Hormigón"),
    (Family::Terracotta, "Terracota"),
    (Family::Planks, "Madera (tablones)"),
    (Family::Stone, "Piedra y variantes"),
    (Family::Masonry, "Ladrillos, areniscas y prismarina"),
    (Family::Other, "Otros"),
    (Family::Expensive, "Caros (minerales, netherita…)"),
];

/// Never empty, and names are unique.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    palettes: Vec<Palette>,
    active: usize,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            palettes: vec![Palette {
                name: "Predeterminada".to_owned(),
                blocks: default_allowed(),
            }],
            active: 0,
        }
    }
}

impl Library {
    /// The default library when there is nothing to take.
    pub fn new(palettes: Vec<Palette>, active: &str) -> Self {
        let mut library = Self {
            palettes: Vec::new(),
            active: 0,
        };
        for p in palettes {
            library.add(&p.name, p.blocks);
        }
        if library.palettes.is_empty() {
            return Self::default();
        }
        library.active = 0;
        library.select(active);
        library
    }

    pub fn all(&self) -> &[Palette] {
        &self.palettes
    }

    pub fn current(&self) -> &Palette {
        &self.palettes[self.active]
    }

    pub fn blocks_mut(&mut self) -> &mut Vec<&'static str> {
        &mut self.palettes[self.active].blocks
    }

    pub fn select(&mut self, name: &str) {
        if let Some(i) = self.palettes.iter().position(|p| p.name == name) {
            self.active = i;
        }
    }

    /// Appends a palette, renamed if the name is taken, and makes it the active one.
    pub fn add(&mut self, name: &str, blocks: Vec<&'static str>) {
        let base = palette_name(name);
        let taken = |n: &str| self.palettes.iter().any(|p| p.name == n);
        let mut name = base.clone();
        let mut i = 2;
        while taken(&name) {
            name = format!("{base} ({i})");
            i += 1;
        }
        self.palettes.push(Palette { name, blocks });
        self.active = self.palettes.len() - 1;
    }

    /// The last palette stays.
    pub fn remove_current(&mut self) {
        if self.palettes.len() > 1 {
            self.palettes.remove(self.active);
            self.active = self.active.min(self.palettes.len() - 1);
        }
    }
}

/// The side texture of a block, or a square of its color without textures.
pub fn icon(atlas: Option<Atlas>, block: &BlockDef, size: f32) -> egui::Image<'static> {
    let size = vec2(size, size);
    let tile = atlas.and_then(|(id, uv)| {
        let rect = uv.get(&texture_name(block.id, Side::Side))?;
        Some((id, *rect))
    });
    match tile {
        Some((id, uv)) => egui::Image::new((id, size)).uv(uv),
        None => {
            let [r, g, b] = block.rgb;
            // The white pixel of the font texture, tinted.
            let white = Rect::from_min_max(egui::epaint::WHITE_UV, egui::epaint::WHITE_UV);
            egui::Image::new((TextureId::default(), size))
                .uv(white)
                .tint(egui::Color32::from_rgb(r, g, b))
        }
    }
    .fit_to_exact_size(size)
}

/// What the user asked for in the editor.
pub enum Command {
    Select(String),
    /// Replace the blocks of the active palette.
    Set(Vec<&'static str>),
    Create(String, Vec<&'static str>),
    Delete,
    Import,
    Export,
}

/// The palette selector, shared by the side panel and the editor.
pub fn selector(ui: &mut egui::Ui, library: &Library, id: &str) -> Option<Command> {
    let mut command = None;
    ui.push_id(id, |ui| {
        ComboBox::from_label("Paleta")
            .selected_text(&library.current().name)
            .truncate()
            .show_ui(ui, |ui| {
                for p in library.all() {
                    let selected = p.name == library.current().name;
                    if ui.selectable_label(selected, &p.name).clicked() {
                        command = Some(Command::Select(p.name.clone()));
                    }
                }
            });
    });
    command
}

/// Every block of the version with its icon; returns the one clicked.
pub fn block_picker(
    ui: &mut egui::Ui,
    search: &mut String,
    version: &McVersion,
    atlas: Option<Atlas>,
) -> Option<&'static str> {
    ui.horizontal(|ui| {
        let label = ui.label("Buscar:");
        ui.add(egui::TextEdit::singleline(search).desired_width(180.0))
            .labelled_by(label.id);
    });
    let wanted = search.trim().to_lowercase();
    let mut chosen = None;
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for block in available(version) {
                let name = display_name(block.id);
                if !name.contains(&wanted) {
                    continue;
                }
                let button = Button::new((icon(atlas, block, 24.0), name.as_str())).truncate();
                let size = vec2(180.0, 30.0);
                let response = ui.allocate_ui(size, |ui| ui.add(button.min_size(size)));
                if response.inner.on_hover_text(&name).clicked() {
                    chosen = Some(block.id);
                }
            }
        });
    });
    chosen
}

#[derive(Default)]
pub struct Editor {
    search: String,
    new_name: String,
}

impl Editor {
    /// The blocks that pass the search, in table order.
    fn visible(&self) -> Vec<&'static BlockDef> {
        let wanted = self.search.trim().to_lowercase();
        BLOCKS
            .iter()
            .filter(|b| display_name(b.id).contains(&wanted))
            .collect()
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        library: &Library,
        version: &McVersion,
        atlas: Option<Atlas>,
    ) -> Option<Command> {
        let mut command = None;
        let current = library.current();
        ui.horizontal_wrapped(|ui| {
            command = selector(ui, library, "editor");
            if ui.button("Duplicar").clicked() {
                let name = format!("{} (copia)", current.name);
                command = Some(Command::Create(name, current.blocks.clone()));
            }
            let several = library.all().len() > 1;
            if ui.add_enabled(several, Button::new("Borrar")).clicked() {
                command = Some(Command::Delete);
            }
            if ui.button("Importar…").clicked() {
                command = Some(Command::Import);
            }
            if ui.button("Exportar paleta…").clicked() {
                command = Some(Command::Export);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text("Nombre nuevo")
                    .desired_width(180.0),
            );
            let named = !self.new_name.trim().is_empty();
            if ui.add_enabled(named, Button::new("Guardar como")).clicked() {
                let name = std::mem::take(&mut self.new_name);
                command = Some(Command::Create(name, current.blocks.clone()));
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Buscar:");
            ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(180.0))
                .labelled_by(label.id);
            if ui
                .button("Solo estos")
                .on_hover_text("La paleta queda con los bloques que se ven")
                .clicked()
            {
                command = Some(Command::Set(self.visible().iter().map(|b| b.id).collect()));
            }
            ui.label(format!("{} bloques en la paleta", current.blocks.len()));
        });
        let visible = self.visible();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if visible.is_empty() {
                ui.label("Ningún bloque coincide con la búsqueda");
            }
            for (family, title) in FAMILIES {
                let blocks: Vec<_> = visible.iter().filter(|b| b.family == family).collect();
                if blocks.is_empty() {
                    continue;
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.strong(title);
                    if ui.small_button("Todo").clicked() {
                        let mut set = current.blocks.clone();
                        for id in family_ids(family) {
                            if !set.contains(&id) {
                                set.push(id);
                            }
                        }
                        command = Some(Command::Set(set));
                    }
                    if ui.small_button("Nada").clicked() {
                        let out = family_ids(family);
                        let mut set = current.blocks.clone();
                        set.retain(|id| !out.contains(id));
                        command = Some(Command::Set(set));
                    }
                    if ui.small_button("Solo esta familia").clicked() {
                        command = Some(Command::Set(family_ids(family)));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for block in blocks {
                        let on = current.blocks.contains(&block.id);
                        let name = display_name(block.id);
                        let exists = block.since <= version.data_version;
                        let button = Button::new((icon(atlas, block, 32.0), name.as_str()))
                            .selected(on)
                            .truncate()
                            .min_size(vec2(190.0, 40.0));
                        let response = ui
                            .add_enabled_ui(exists, |ui| {
                                ui.allocate_ui(vec2(190.0, 40.0), |ui| ui.add(button)).inner
                            })
                            .inner
                            .on_hover_text(&name)
                            .on_disabled_hover_text(format!("No existe en {}", version.name));
                        if response.clicked() {
                            let mut set = current.blocks.clone();
                            if on {
                                set.retain(|&id| id != block.id);
                            } else {
                                set.push(block.id);
                            }
                            command = Some(Command::Set(set));
                        }
                    }
                });
            }
        });
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_unique_and_one_palette_remains() {
        let mut l = Library::default();
        l.add("Predeterminada", Vec::new());
        assert_eq!(l.current().name, "Predeterminada (2)");
        l.select("Predeterminada");
        l.remove_current();
        assert_eq!(l.current().name, "Predeterminada (2)");
        l.remove_current();
        assert_eq!(l.all().len(), 1);
        assert_eq!(Library::new(Vec::new(), "x"), Library::default());
    }

    #[test]
    fn search_filters_by_name() {
        let editor = Editor {
            search: " Deepslate ".to_owned(),
            ..Editor::default()
        };
        let found = editor.visible();
        assert!(!found.is_empty() && found.len() < BLOCKS.len());
        assert!(found.iter().all(|b| b.id.contains("deepslate")));
    }
}
