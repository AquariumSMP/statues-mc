//! The named palettes and the editor where their blocks are chosen.

use eframe::egui::{
    self, Button, ComboBox, Key, Rect, Response, RichText, Role, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, TextureId, Vec2, WidgetInfo, vec2,
};

use crate::blocks::{BlockDef, Family, McVersion, available, default_allowed, family_ids, find};
use crate::blocks_data::BLOCKS;
use crate::config::{Palette, palette_name};
use crate::textures::{Side, texture_name};

use super::state::display_name;
use super::viewer::Atlas;
use super::warn;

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

    /// `name` made usable and different from every palette but `except`.
    fn unique(&self, name: &str, except: Option<usize>) -> String {
        let base = palette_name(name);
        let taken = |n: &str| {
            let mut all = self.palettes.iter().enumerate();
            all.any(|(i, p)| Some(i) != except && p.name == n)
        };
        let mut name = base.clone();
        let mut i = 2;
        while taken(&name) {
            name = format!("{base} ({i})");
            i += 1;
        }
        name
    }

    /// Appends a palette, renamed if the name is taken, and makes it the active one.
    pub fn add(&mut self, name: &str, blocks: Vec<&'static str>) {
        let name = self.unique(name, None);
        self.palettes.push(Palette { name, blocks });
        self.active = self.palettes.len() - 1;
    }

    pub fn rename(&mut self, name: &str) {
        self.palettes[self.active].name = self.unique(name, Some(self.active));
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
    Rename(String),
    Delete,
    Import,
    Export,
}

/// The palette selector, shared by the side panel and the editor.
pub fn selector(ui: &mut egui::Ui, library: &Library, id: &str) -> Option<Command> {
    let mut command = None;
    ui.horizontal(|ui| {
        let label = ui.label("Paleta:");
        ComboBox::from_id_salt(id)
            .width(180.0)
            .selected_text(&library.current().name)
            .truncate()
            .show_ui(ui, |ui| {
                for p in library.all() {
                    let selected = p.name == library.current().name;
                    if ui.selectable_label(selected, &p.name).clicked() {
                        command = Some(Command::Select(p.name.clone()));
                    }
                }
            })
            .response
            .labelled_by(label.id);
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

/// Side of a tile in the grid (its texture is 8 less) and in the chosen strip.
const TILE: f32 = 48.0;
const CHOSEN_TILE: f32 = 32.0;

/// A block as a square; `marked` adds the border and check mark of a chosen one.
fn tile(
    ui: &mut egui::Ui,
    atlas: Option<Atlas>,
    block: &BlockDef,
    size: f32,
    marked: bool,
    dim: bool,
    sense: Sense,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    response.widget_info(|| {
        let name = display_name(block.id);
        WidgetInfo::selected(Role::CheckBox, sense.senses_click(), marked, name)
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let (accent, back) = (visuals.selection.stroke.color, visuals.extreme_bg_color);
        let veil = visuals.panel_fill.gamma_multiply(0.7);
        let hover = visuals.widgets.hovered.fg_stroke.color;
        let inner = rect.shrink(4.0);
        icon(atlas, block, inner.width()).paint_at(ui, inner);
        let painter = ui.painter();
        if dim {
            painter.rect_filled(inner, 0.0, veil);
        }
        let border = |color, width| {
            painter.rect_stroke(rect, 4.0, Stroke::new(width, color), StrokeKind::Inside);
        };
        if marked {
            border(accent, 3.0);
            // Drawn, as the default font may lack a check mark.
            let c = rect.right_top() + vec2(-9.0, 9.0);
            painter.circle_filled(c, 8.0, accent);
            let points = vec![
                c + vec2(-4.0, 0.0),
                c + vec2(-1.0, 3.0),
                c + vec2(4.0, -3.0),
            ];
            painter.add(Shape::line(points, Stroke::new(2.0, back)));
        }
        if response.hovered() || response.has_focus() {
            border(hover, 1.5);
        }
    }
    response
}

/// The inline field for a new or changed palette name.
struct Naming {
    /// Palette that was active when the field opened; it closes if that changes.
    of: String,
    rename: bool,
    text: String,
    focus: bool,
}

#[derive(Default)]
pub struct Editor {
    search: String,
    naming: Option<Naming>,
    /// Where the editor and each of its tiles were last drawn.
    #[cfg(test)]
    pub(super) drawn: (Option<Rect>, Vec<(&'static str, Rect)>),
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

    /// `saves` is false when changes to palettes are not written to disk.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        library: &Library,
        version: &McVersion,
        atlas: Option<Atlas>,
        saves: bool,
    ) -> Option<Command> {
        #[cfg(test)]
        {
            self.drawn = (Some(ui.max_rect()), Vec::new());
        }
        let mut command = self.toolbar(ui, library);
        if saves {
            ui.weak("Los cambios se guardan automáticamente.");
        } else {
            warn(ui, "Los cambios de paletas no se guardarán.");
        }
        ui.separator();
        command = self.chosen(ui, library, version, atlas).or(command);
        ui.separator();
        self.grid(ui, library, version, atlas).or(command)
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, library: &Library) -> Option<Command> {
        let current = library.current();
        if self.naming.as_ref().is_some_and(|n| n.of != current.name) {
            self.naming = None;
        }
        let mut command = None;
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            command = selector(ui, library, "editor");
            let visuals = ui.visuals();
            let text = RichText::new("+ Nueva paleta")
                .strong()
                .color(visuals.selection.stroke.color);
            let new = Button::new(text).fill(visuals.selection.bg_fill);
            if ui.add(new).clicked() {
                open = Some((false, String::new()));
            }
            if ui.button("Renombrar").clicked() {
                open = Some((true, current.name.clone()));
            }
            if ui.button("Duplicar").clicked() {
                let name = format!("{} (copia)", current.name);
                command = Some(Command::Create(name, current.blocks.clone()));
            }
            let several = library.all().len() > 1;
            if ui
                .add_enabled(several, Button::new("Borrar"))
                .on_disabled_hover_text("Es la única paleta")
                .clicked()
            {
                command = Some(Command::Delete);
            }
            if ui.button("Importar…").clicked() {
                command = Some(Command::Import);
            }
            if ui.button("Exportar paleta…").clicked() {
                command = Some(Command::Export);
            }
        });
        if let Some((rename, text)) = open {
            self.naming = Some(Naming {
                of: current.name.clone(),
                rename,
                text,
                focus: true,
            });
        }
        let Some(naming) = &mut self.naming else {
            return command;
        };
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut naming.text)
                    .hint_text("Nombre de la paleta")
                    .desired_width(200.0),
            );
            if std::mem::take(&mut naming.focus) {
                field.request_focus();
            }
            let key = |key| field.lost_focus() && ui.input(|i| i.key_pressed(key));
            let (enter, escape) = (key(Key::Enter), key(Key::Escape));
            let named = !naming.text.trim().is_empty();
            let accept = if naming.rename { "Renombrar" } else { "Crear" };
            // Its own id: the toolbar has a "Renombrar" too.
            let clicked = ui
                .push_id("accept", |ui| ui.add_enabled(named, Button::new(accept)))
                .inner
                .clicked();
            if named && (enter || clicked) {
                let name = naming.text.clone();
                command = Some(if naming.rename {
                    Command::Rename(name)
                } else {
                    Command::Create(name, Vec::new())
                });
                close = true;
            }
            close |= ui.button("Cancelar").clicked() || escape;
        });
        if close {
            self.naming = None;
        }
        command
    }

    /// The blocks of the palette; a click removes one.
    fn chosen(
        &mut self,
        ui: &mut egui::Ui,
        library: &Library,
        version: &McVersion,
        atlas: Option<Atlas>,
    ) -> Option<Command> {
        let current = library.current();
        ui.strong(format!("En tu paleta ({})", current.blocks.len()));
        if current.blocks.is_empty() {
            warn(
                ui,
                "La paleta está vacía. Haz clic en los bloques para añadirlos.",
            );
            return None;
        }
        let exists = |id: &str| find(id).is_some_and(|b| b.since <= version.data_version);
        if !current.blocks.iter().any(|id| exists(id)) {
            warn(ui, &format!("Ningún bloque existe en {}.", version.name));
        }
        let mut command = None;
        // Leaves room for the grid in a small window.
        let height = (ui.available_height() * 0.25).clamp(CHOSEN_TILE, 112.0);
        ScrollArea::vertical()
            .id_salt("chosen")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    for block in current.blocks.iter().filter_map(|id| find(id)) {
                        let missing = !exists(block.id);
                        let size = CHOSEN_TILE;
                        let response = tile(ui, atlas, block, size, false, missing, Sense::click());
                        #[cfg(test)]
                        self.drawn.1.push((block.id, response.rect));
                        let mut tip = display_name(block.id);
                        if missing {
                            tip = format!("{tip}\nNo existe en {}", version.name);
                        }
                        if response
                            .on_hover_text(format!("{tip}\nClic para quitar"))
                            .clicked()
                        {
                            let mut set = current.blocks.clone();
                            set.retain(|&id| id != block.id);
                            command = Some(Command::Set(set));
                        }
                    }
                });
            });
        command
    }

    /// Search, then every block by family.
    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        library: &Library,
        version: &McVersion,
        atlas: Option<Atlas>,
    ) -> Option<Command> {
        let current = library.current();
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Buscar:");
            ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(160.0))
                .labelled_by(label.id);
            let searching = !self.search.trim().is_empty();
            if ui
                .add_enabled(searching, Button::new("Solo estos"))
                .on_hover_text("La paleta queda con los bloques que se ven")
                .clicked()
            {
                command = Some(Command::Set(self.visible().iter().map(|b| b.id).collect()));
            }
            if ui.button("Marcar todo").clicked() {
                command = Some(Command::Set(BLOCKS.iter().map(|b| b.id).collect()));
            }
            if ui.button("Vaciar").clicked() {
                command = Some(Command::Set(Vec::new()));
            }
        });
        let visible = self.visible();
        ScrollArea::vertical()
            .id_salt("blocks")
            .auto_shrink(false)
            .show(ui, |ui| {
                if visible.is_empty() {
                    ui.label("Ningún bloque coincide con la búsqueda");
                }
                for (family, title) in FAMILIES {
                    let blocks: Vec<_> = visible.iter().filter(|b| b.family == family).collect();
                    if blocks.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut here = available(version);
                        here.retain(|b| b.family == family);
                        let on = here.iter().filter(|b| current.blocks.contains(&b.id));
                        ui.strong(format!("{title} {}/{}", on.count(), here.len()));
                        if ui.small_button("todo").clicked() {
                            let mut set = current.blocks.clone();
                            for id in family_ids(family) {
                                if !set.contains(&id) {
                                    set.push(id);
                                }
                            }
                            command = Some(Command::Set(set));
                        }
                        if ui.small_button("nada").clicked() {
                            let out = family_ids(family);
                            let mut set = current.blocks.clone();
                            set.retain(|id| !out.contains(id));
                            command = Some(Command::Set(set));
                        }
                        if ui
                            .small_button("solo")
                            .on_hover_text("La paleta queda solo con esta familia")
                            .clicked()
                        {
                            command = Some(Command::Set(family_ids(family)));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                        for block in blocks {
                            let on = current.blocks.contains(&block.id);
                            let exists = block.since <= version.data_version;
                            let sense = if exists {
                                Sense::click()
                            } else {
                                Sense::hover()
                            };
                            let dim = !on || !exists;
                            let response = tile(ui, atlas, block, TILE, on, dim, sense);
                            #[cfg(test)]
                            self.drawn.1.push((block.id, response.rect));
                            let mut tip = display_name(block.id);
                            if !exists {
                                tip = format!("{tip}\nNo existe en {}", version.name);
                            }
                            if response.on_hover_text(tip).clicked() {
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
    fn rename_keeps_names_unique() {
        let mut l = Library::default();
        l.add("Mía", Vec::new());
        l.rename("Mía");
        assert_eq!(l.current().name, "Mía");
        l.rename(" Predeterminada ");
        assert_eq!(l.current().name, "Predeterminada (2)");
    }

    /// One frame of the editor alone.
    fn frame(
        ctx: &egui::Context,
        editor: &mut Editor,
        library: &Library,
        events: Vec<egui::Event>,
    ) -> Option<Command> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 800.0))),
            events,
            ..Default::default()
        };
        let version = &crate::blocks::VERSIONS[crate::blocks::VERSIONS.len() - 1];
        let mut command = None;
        let mut out = ctx.run_ui(input, |ui| {
            command = editor
                .show(ui, library, version, None, true)
                .or(command.take());
        });
        out.textures_delta.clear();
        command
    }

    fn key(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn enter_creates_an_empty_palette() {
        let ctx = egui::Context::default();
        let library = Library::default();
        let mut editor = Editor {
            naming: Some(Naming {
                of: library.current().name.clone(),
                rename: false,
                text: String::new(),
                focus: true,
            }),
            ..Editor::default()
        };
        assert!(frame(&ctx, &mut editor, &library, Vec::new()).is_none());
        let typed = vec![egui::Event::Text("Nieve".to_owned())];
        assert!(frame(&ctx, &mut editor, &library, typed).is_none());
        let command = frame(&ctx, &mut editor, &library, vec![key(Key::Enter)]);
        assert!(matches!(command, Some(Command::Create(n, b)) if n == "Nieve" && b.is_empty()));
        assert!(editor.naming.is_none());
    }

    #[test]
    fn click_on_a_tile_adds_its_block() {
        let ctx = egui::Context::default();
        let mut library = Library::default();
        library.add("Vacía", Vec::new());
        let mut editor = Editor::default();
        frame(&ctx, &mut editor, &library, Vec::new());
        let (id, rect) = editor.drawn.1[0];
        let pos = rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let moved = egui::Event::PointerMoved(pos);
        frame(&ctx, &mut editor, &library, vec![moved, button(true)]);
        let command = frame(&ctx, &mut editor, &library, vec![button(false)]);
        assert!(matches!(command, Some(Command::Set(set)) if set == [id]));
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
