//! The window: controls on the left, preview in the middle, materials below it.

mod state;
mod viewer;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::{self, Color32, ComboBox, Panel, Rect, ScrollArea, Slider, TextureHandle};

use crate::blocks::{Family, VERSIONS, palette};
use crate::color::Adjust;
use crate::export::{Format, export, formats_for, structure_limit};
use crate::grid::BlockGrid;
use crate::materials::{Line, materials};
use crate::model::{Interior, Overlay};
use crate::mojang::{FetchError, fetch_skin};
use crate::skin::Skin;
use crate::textures;

use state::{State, display_name, export_error, export_path, generate, materials_text, splits};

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

const OVERLAYS: [(Overlay, &str); 3] = [
    (Overlay::Relief, "Relieve"),
    (Overlay::Flat, "Plana"),
    (Overlay::Hidden, "Oculta"),
];

const INTERIORS: [(Interior, &str); 2] = [(Interior::Hollow, "Hueco"), (Interior::Solid, "Macizo")];

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Info(String),
    Error(String),
}

/// An export waiting for the user to accept that files get replaced.
struct Pending {
    format: Format,
    path: PathBuf,
    question: String,
}

struct Download {
    name: String,
    result: Receiver<Result<Skin, FetchError>>,
}

#[derive(Default)]
enum Textures {
    /// Never asked for: flat colors.
    #[default]
    Off,
    Loading(Receiver<Result<textures::Atlas, String>>),
    Ready(TextureHandle, HashMap<String, Rect>),
    Failed(String),
}

/// Reads the cache, downloading it first if there is none.
fn cached_atlas(dir: &std::path::Path) -> Result<textures::Atlas, String> {
    if textures::load_cached(dir).is_none() {
        textures::download(dir).map_err(|e| e.to_string())?;
    }
    textures::load_cached(dir)
        .map(|tiles| textures::build_atlas(&tiles))
        .ok_or_else(|| textures::TextureError::Disk.to_string())
}

#[derive(Default)]
pub struct App {
    state: State,
    username: String,
    /// Name of the player in `state.skin`, offered as file name.
    loaded: String,
    download: Option<Download>,
    /// `None` without a skin or without any allowed block.
    grid: Option<BlockGrid>,
    faces: Vec<viewer::Face>,
    lines: Vec<Line>,
    camera: viewer::Camera,
    textures: Textures,
    /// The user turned the textures off.
    flat: bool,
    /// The inputs changed since the last generation.
    dirty: bool,
    /// A slider is being dragged and its value is not applied yet.
    adjusting: bool,
    status: Status,
    pending: Option<Pending>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut app = Self::default();
        app.load_textures(ctx);
        app
    }

    fn load_textures(&mut self, ctx: &egui::Context) {
        let Some(dir) = textures::cache_dir() else {
            self.textures = Textures::Failed("no hay carpeta donde guardarlas".to_owned());
            return;
        };
        let (send, result) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Fails only if the window is already gone.
            let _ = send.send(cached_atlas(&dir));
            ctx.request_repaint();
        });
        self.textures = Textures::Loading(result);
    }

    fn poll_textures(&mut self, ctx: &egui::Context) {
        let Textures::Loading(result) = &self.textures else {
            return;
        };
        self.textures = match result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(atlas)) => {
                let options = egui::TextureOptions::NEAREST;
                let handle = ctx.load_texture("blocks", atlas.image, options);
                Textures::Ready(handle, atlas.uv)
            }
            Ok(Err(e)) => Textures::Failed(e),
            Err(TryRecvError::Disconnected) => Textures::Failed("la descarga falló".to_owned()),
        };
    }

    fn atlas(&self) -> Option<viewer::Atlas<'_>> {
        match &self.textures {
            Textures::Ready(handle, uv) if !self.flat => Some((handle.id(), uv)),
            _ => None,
        }
    }

    fn texture_controls(&mut self, ui: &mut egui::Ui) {
        let mut on = !self.flat;
        ui.checkbox(&mut on, "Texturas");
        self.flat = !on;
        match &self.textures {
            Textures::Loading(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Texturas: descargando…");
                });
            }
            Textures::Failed(e) => {
                warn(ui, &format!("Texturas: colores planos ({e})"));
                if ui.button("Reintentar").clicked() {
                    self.load_textures(ui.ctx());
                }
            }
            Textures::Off | Textures::Ready(..) => {}
        }
    }

    fn start_download(&mut self, ctx: &egui::Context) {
        let name = self.username.trim().to_owned();
        let (send, result) = channel();
        let (ctx, player) = (ctx.clone(), name.clone());
        std::thread::spawn(move || {
            // Fails only if the window is already gone.
            let _ = send.send(fetch_skin(&player));
            ctx.request_repaint();
        });
        self.status = Status::Info(format!("Cargando la skin de {name}…"));
        self.download = Some(Download { name, result });
    }

    fn poll_download(&mut self) {
        let Some(download) = &self.download else {
            return;
        };
        let result = match download.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => result.map_err(|e| e.to_string()),
            Err(TryRecvError::Disconnected) => Err("La descarga falló".to_owned()),
        };
        let name = self.download.take().map(|d| d.name).unwrap_or_default();
        match result {
            Ok(skin) => {
                self.status = Status::Info(format!("Skin de {name} cargada"));
                self.state.skin = Some(skin);
                self.loaded = name;
                self.dirty = true;
            }
            // The previous statue stays.
            Err(e) => self.status = Status::Error(e),
        }
    }

    fn regenerate(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        self.adjusting = false;
        self.grid = generate(&self.state).and_then(Result::ok);
        let grid = self.grid.as_ref();
        self.faces = grid.map(viewer::visible_faces).unwrap_or_default();
        self.lines = grid.map(materials).unwrap_or_default();
    }

    /// Generating takes long enough at scale 8 that a drag only applies when released.
    fn slider_change(&mut self, changed: bool, dragged: bool, stopped: bool) {
        self.adjusting |= changed && dragged;
        self.dirty |= (changed && !dragged) || (stopped && self.adjusting);
    }

    fn username_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Usuario:");
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.username)
                    .char_limit(16)
                    .desired_width(180.0),
            );
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let idle = self.download.is_none();
            let ready = idle && !self.username.trim().is_empty();
            let clicked = ui.add_enabled(ready, egui::Button::new("Cargar")).clicked();
            if clicked || (enter && ready) {
                self.start_download(ui.ctx());
            }
            if !idle {
                ui.spinner();
            }
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let s = &mut self.state;
        let mut changed = false;

        let before = s.version.data_version;
        ComboBox::from_label("Versión")
            .selected_text(s.version.name)
            .show_ui(ui, |ui| {
                for v in VERSIONS.iter().rev() {
                    let selected = s.version.data_version == v.data_version;
                    if ui.selectable_label(selected, v.name).clicked() {
                        s.version = v;
                    }
                }
            });
        changed |= s.version.data_version != before;

        let mut sliders = vec![ui.add(Slider::new(&mut s.options.scale, 1..=8).text("Escala"))];
        let height = 32 * u32::from(s.options.scale);
        // The statue on screen is stale while the slider moves.
        let grid = self.grid.as_ref().filter(|_| !self.adjusting);
        let height = grid.map_or(height, |g| g.size[1]);
        ui.label(format!("Altura: {height} bloques"));
        if height > s.version.height {
            warn(
                ui,
                &format!(
                    "Supera la altura del mundo en {} ({} bloques)",
                    s.version.name, s.version.height
                ),
            );
        }

        changed |= choice(ui, "2ª capa", &mut s.options.overlay, &OVERLAYS);
        changed |= choice(ui, "Interior", &mut s.options.interior, &INTERIORS);

        ui.separator();
        let a = &mut s.adjust;
        sliders.push(ui.add(Slider::new(&mut a.brightness, -1.0..=1.0).text("Brillo")));
        sliders.push(ui.add(Slider::new(&mut a.contrast, 0.0..=2.0).text("Contraste")));
        sliders.push(ui.add(Slider::new(&mut a.saturation, 0.0..=2.0).text("Saturación")));
        if ui.button("Restablecer").clicked() {
            *a = Adjust::default();
            changed = true;
        }

        ui.separator();
        ui.label("Familias de bloques");
        for (family, name) in FAMILIES {
            let mut on = s.families.contains(&family);
            if ui.checkbox(&mut on, name).changed() {
                if on {
                    s.families.push(family);
                } else {
                    s.families.retain(|&f| f != family);
                }
                changed = true;
            }
        }

        let title = format!("Excluir bloques ({})", s.excluded.len());
        egui::CollapsingHeader::new(title)
            .id_salt("excluded")
            .show(ui, |ui| {
                if !s.excluded.is_empty() && ui.button("Quitar exclusiones").clicked() {
                    s.excluded.clear();
                    changed = true;
                }
                for block in palette(s.version, &s.families, &[]) {
                    let mut out = s.excluded.contains(&block.id);
                    if ui.checkbox(&mut out, display_name(block.id)).changed() {
                        if out {
                            s.excluded.push(block.id);
                        } else {
                            s.excluded.retain(|&id| id != block.id);
                        }
                        changed = true;
                    }
                }
            });
        self.dirty |= changed;
        for r in sliders {
            self.slider_change(r.changed(), r.dragged(), r.drag_stopped());
        }

        ui.separator();
        self.texture_controls(ui);

        ui.separator();
        if self.state.skin.is_some() && self.grid.is_none() && !self.dirty {
            warn(
                ui,
                "No queda ningún bloque permitido: activa una familia o quita exclusiones.",
            );
        }
        let mut wanted = None;
        let current = !self.dirty && !self.adjusting;
        ui.add_enabled_ui(self.grid.is_some() && current, |ui| {
            ui.menu_button("Exportar…", |ui| {
                for &format in formats_for(self.state.version) {
                    let name = match format {
                        Format::Litematic => "Litematica",
                        Format::Sponge => "WorldEdit",
                        Format::McEdit => "WorldEdit 1.12",
                        Format::Structure => "Bloque de estructura",
                    };
                    let label = format!("{name} (.{})", format.extension());
                    if ui.button(label).clicked() {
                        wanted = Some(format);
                    }
                }
            });
        });
        if let Some(format) = wanted {
            self.choose_path(format, frame);
        }
    }

    fn choose_path(&mut self, format: Format, frame: &eframe::Frame) {
        let Some(grid) = &self.grid else { return };
        let suggested = export_path(self.loaded.as_ref(), format);
        let chosen = rfd::FileDialog::new()
            .set_parent(frame)
            .set_title("Exportar estatua")
            .add_filter(format.extension(), &[format.extension()])
            .set_file_name(suggested.to_string_lossy())
            .save_file();
        let Some(chosen) = chosen else { return };
        let path = export_path(&chosen, format);
        let version = self.state.version;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // The dialog only asked about the name typed, not about the one really written.
        let question = if format == Format::Structure && splits(grid.size, version) {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            Some(format!(
                "La estatua supera los {} bloques por lado de un bloque de estructura. Se \
                 escribirán varios archivos {stem}_N.nbt y {stem}_posiciones.txt en esa \
                 carpeta, y se reemplazarán los que ya existan con esos nombres. Solo las piezas \
                 listadas en {stem}_posiciones.txt son de esta estatua: cualquier otro \
                 {stem}_N.nbt de la carpeta es de una exportación anterior.",
                structure_limit(version)
            ))
        } else if path != chosen && path.exists() {
            Some(format!("{name} ya existe. ¿Quieres reemplazarlo?"))
        } else {
            None
        };
        match question {
            Some(question) => {
                self.pending = Some(Pending {
                    format,
                    path,
                    question,
                });
            }
            None => self.write(format, &path),
        }
    }

    fn write(&mut self, format: Format, path: &std::path::Path) {
        let Some(grid) = &self.grid else { return };
        self.status = match export(grid, self.state.version, format, path) {
            Ok(files) => {
                let list: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
                Status::Info(format!("Exportado:\n{}", list.join("\n")))
            }
            Err(e) => Status::Error(export_error(&e)),
        };
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending else { return };
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(&pending.question);
            ui.horizontal(|ui| {
                if ui.button("Exportar").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancelar").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() {
            answer.get_or_insert(false);
        }
        let Some(accepted) = answer else { return };
        if let Some(p) = self.pending.take()
            && accepted
        {
            self.write(p.format, &p.path);
        }
    }

    fn materials_panel(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let total: u32 = self.lines.iter().map(|l| l.count).sum();
            ui.strong(format!(
                "Materiales: {total} bloques ({} stacks + {})",
                total / 64,
                total % 64
            ));
            let some = !self.lines.is_empty();
            if ui.add_enabled(some, egui::Button::new("Copiar")).clicked() {
                ui.ctx().copy_text(materials_text(&self.lines));
            }
        });
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("materials").striped(true).show(ui, |ui| {
                for title in ["Bloque", "Total", "Stacks + resto"] {
                    ui.strong(title);
                }
                ui.end_row();
                for line in &self.lines {
                    ui.label(display_name(line.block));
                    ui.label(line.count.to_string());
                    ui.label(format!("{} + {}", line.stacks, line.rest));
                    ui.end_row();
                }
            });
        });
    }

    fn status_line(&self, ui: &mut egui::Ui) {
        // A split export lists many files.
        ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
            match &self.status {
                Status::Idle => ui.label("Escribe un nombre de usuario y pulsa Cargar"),
                Status::Info(text) => ui.label(text),
                Status::Error(text) => ui.colored_label(ui.visuals().error_fg_color, text),
            };
        });
    }
}

fn warn(ui: &mut egui::Ui, text: &str) {
    let color: Color32 = ui.visuals().warn_fg_color;
    ui.colored_label(color, text);
}

/// A combo box over named values; true when the choice changed.
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let before = *value;
    let selected = options.iter().find(|(v, _)| *v == before);
    ComboBox::from_label(label)
        .selected_text(selected.map_or("", |(_, name)| name))
        .show_ui(ui, |ui| {
            for &(option, name) in options {
                ui.selectable_value(value, option, name);
            }
        });
    *value != before
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.poll_download();
        self.poll_textures(ui.ctx());
        Panel::top("user").show(ui, |ui| self.username_bar(ui));
        Panel::bottom("status").show(ui, |ui| self.status_line(ui));
        Panel::left("controls").default_size(280.0).show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.controls(ui, frame));
        });
        if self.dirty {
            // The controls were drawn with the old statue.
            ui.ctx().request_repaint();
            self.regenerate();
        }
        Panel::bottom("materials")
            .resizable(true)
            .default_size(200.0)
            .min_size(80.0)
            .show(ui, |ui| self.materials_panel(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            let mut camera = self.camera;
            viewer::show(ui, &self.faces, &mut camera, self.atlas());
            self.camera = camera;
        });
        self.confirm(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::{ArmModel, test_skin};

    fn loaded() -> App {
        let mut app = App {
            dirty: true,
            ..App::default()
        };
        app.state.skin = Some(test_skin(ArmModel::Classic));
        app.regenerate();
        app
    }

    #[test]
    fn download_error_keeps_the_statue() {
        let mut app = loaded();
        let faces = app.faces.len();
        let (send, result) = channel();
        send.send(Err(FetchError::NotFound)).unwrap();
        app.download = Some(Download {
            name: "nadie".to_owned(),
            result,
        });
        app.poll_download();
        app.regenerate();
        assert!(app.download.is_none());
        assert!(matches!(&app.status, Status::Error(e) if e.contains("jugador")));
        assert!(app.state.skin.is_some() && app.grid.is_some());
        assert_eq!(app.faces.len(), faces);
    }

    #[test]
    fn slider_drag_regenerates_only_on_release() {
        let mut app = loaded();
        app.slider_change(true, true, false);
        assert!(app.adjusting && !app.dirty);
        app.slider_change(false, true, false);
        assert!(app.adjusting && !app.dirty);
        app.slider_change(false, false, true);
        assert!(app.dirty);
        app.regenerate();
        assert!(!app.adjusting && !app.dirty);
        // Typed or keyboard changes apply at once.
        app.slider_change(true, false, false);
        assert!(app.dirty);
    }

    #[test]
    fn textures_arrive_and_can_be_turned_off() {
        let ctx = egui::Context::default();
        let mut app = loaded();
        let (send, result) = channel();
        app.textures = Textures::Loading(result);
        app.poll_textures(&ctx);
        assert!(app.atlas().is_none());
        send.send(Ok(textures::build_atlas(&HashMap::new())))
            .unwrap();
        app.poll_textures(&ctx);
        assert!(app.atlas().is_some());
        app.flat = true;
        assert!(app.atlas().is_none());
    }

    #[test]
    fn window_draws_with_and_without_statue() {
        let ctx = egui::Context::default();
        let mut frame = eframe::Frame::_new_kittest();
        let mut empty = loaded();
        empty.state.families.clear();
        empty.dirty = true;
        let failed = App {
            textures: Textures::Failed("sin conexión".to_owned()),
            ..loaded()
        };
        for mut app in [App::default(), loaded(), empty, failed] {
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    eframe::App::ui(&mut app, ui, &mut frame)
                });
                out.textures_delta.clear();
                assert!(!out.shapes.is_empty());
            }
        }
    }
}
