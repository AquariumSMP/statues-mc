//! The window: controls on the left, preview in the middle, materials below it.

mod build;
mod edit;
mod palettes;
mod state;
mod viewer;

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::{self, Color32, ComboBox, Panel, Rect, ScrollArea, Slider, TextureHandle};

use crate::blocks::{VERSIONS, find};
use crate::cache::{self, Source};
use crate::color::{Adjust, ColorStyle};
use crate::config::{self, Loaded, PALETTES, PROGRESS, Progress, RawPalette, SETTINGS, Settings};
use crate::export::{Format, export, formats_for, structure_limit};
use crate::grid::{BlockGrid, Edits};
use crate::items::Items;
use crate::materials::{Line, materials};
use crate::model::{Hand, Interior, Metal, Overlay, Pose, Preset, ToolKind};
use crate::mojang::{FetchError, fetch_skin, validate_username};
use crate::skin::Skin;
use crate::textures;

use build::Guide;
use edit::{Choosing, Tool};
use palettes::{Command, Editor, Library, icon};
use state::{State, display_name, export_error, export_path, generate, materials_text, splits};

const STYLES: [(ColorStyle, &str); 4] = [
    (ColorStyle::Fiel, "Fiel"),
    (ColorStyle::Liso, "Liso"),
    (ColorStyle::Tramado, "Tramado"),
    (ColorStyle::Clasico, "Clásico"),
];
const OVERLAYS: [(Overlay, &str); 3] = [
    (Overlay::Relief, "Relieve"),
    (Overlay::Flat, "Plana"),
    (Overlay::Hidden, "Oculta"),
];

const TOOLS: [(ToolKind, &str); 3] = [
    (ToolKind::Ninguna, "Ninguna"),
    (ToolKind::Pico, "Pico"),
    (ToolKind::Espada, "Espada"),
];
const METALS: [(Metal, &str); 2] = [
    (Metal::Diamante, "Diamante"),
    (Metal::Netherita, "Netherita"),
];

const PALETTES_KEPT: &str = "Los cambios de paletas no se guardarán: palettes.json está dañado";

const INTERIORS: [(Interior, &str); 2] = [(Interior::Hollow, "Hueco"), (Interior::Solid, "Macizo")];

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Info(String),
    Error(String),
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Mode {
    #[default]
    View,
    Palettes,
    Build,
}

/// Something that waits for the user to accept it.
enum Action {
    /// An export that replaces files.
    Export(Format, PathBuf),
    DeletePalette,
}

struct Pending {
    action: Action,
    question: String,
}

struct Download {
    name: String,
    result: Receiver<Result<(Skin, Source), FetchError>>,
}

#[derive(Default)]
enum Textures {
    /// Never asked for: flat colors.
    #[default]
    Off,
    Loading(Receiver<Result<(textures::Atlas, Items), String>>),
    Ready(TextureHandle, HashMap<String, Rect>),
    Failed(String),
}

/// Reads the cache, downloading it first if there is none.
fn cached_atlas(dir: &std::path::Path) -> Result<(textures::Atlas, Items), String> {
    if textures::load_cached(dir).is_none() {
        textures::download(dir).map_err(|e| e.to_string())?;
    } else if !textures::asked_items(dir) {
        // An older cache: fetch the icons too, but it serves as it is if that fails.
        let _ = textures::download(dir);
    }
    let tiles =
        textures::load_cached(dir).ok_or_else(|| textures::TextureError::Disk.to_string())?;
    Ok((textures::build_atlas(&tiles), textures::load_items(dir)))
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
    mode: Mode,
    library: Library,
    editor: Editor,
    /// Where settings and palettes are kept; `None` keeps nothing.
    data: Option<PathBuf>,
    /// Set when the file on disk could not be understood, so that it is not overwritten.
    keep_settings: bool,
    keep_palettes: bool,
    /// The settings as last written.
    saved: Option<Settings>,
    last_user: String,
    /// Palette named in settings.json, kept there while palettes.json cannot be read.
    stored_palette: String,
    /// Problems to tell about, shown until closed.
    warnings: Vec<String>,
    tool: Tool,
    brush: Option<&'static str>,
    choosing: Option<Choosing>,
    /// Text typed in the block picker.
    search: String,
    /// Edits before each change, newest last.
    history: Vec<Edits>,
    guide: Guide,
    /// `geometry_key` of the statue that paint and `done` refer to; empty before any skin.
    key: String,
    /// Layers built of that statue.
    done: BTreeSet<u32>,
    /// Versions already warned about changes they cannot apply.
    warned: BTreeSet<&'static str>,
    progress: Progress,
    keep_progress: bool,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut app = Self::default();
        app.load_data(config::dir());
        // Before any statue, since the icons shape it; the drawings do until there are some.
        if let Some(dir) = textures::cache_dir() {
            app.state.items = textures::load_items(&dir);
        }
        if app.wants_textures() {
            app.load_textures(ctx);
        }
        if !app.last_user.is_empty() {
            app.start_download(ctx, false);
        }
        app
    }

    fn load_data(&mut self, dir: Option<PathBuf>) {
        let Some(dir) = dir else {
            self.warnings.push(
                "No hay carpeta de datos: los ajustes y las paletas no se conservarán".to_owned(),
            );
            return;
        };
        let settings = match config::load_from::<Settings>(&dir.join(SETTINGS)) {
            Loaded::Missing => Settings::default(),
            Loaded::Ok(settings) => settings,
            Loaded::Corrupt(why) => {
                self.keep_settings = true;
                self.warnings.push(unusable(SETTINGS, &why));
                Settings::default()
            }
        };
        let raw = match config::load_from::<Vec<RawPalette>>(&dir.join(PALETTES)) {
            Loaded::Missing => Vec::new(),
            Loaded::Ok(raw) => raw,
            Loaded::Corrupt(why) => {
                self.keep_palettes = true;
                self.warnings.push(unusable(PALETTES, &why));
                Vec::new()
            }
        };
        let mut unknown = 0;
        let palettes = raw.into_iter().map(|p| {
            let (palette, n) = p.resolve();
            unknown += n;
            palette
        });
        self.library = Library::new(palettes.collect(), &settings.palette);
        self.stored_palette.clone_from(&settings.palette);
        if unknown > 0 {
            self.warnings.push(ignored(unknown));
        }
        let mut progress = config::load_from::<Progress>(&dir.join(PROGRESS));
        // Painted blocks this program does not know would be lost on the next save.
        if let Loaded::Ok(p) = &progress
            && p.values()
                .flat_map(|s| s.paint.keys())
                .any(|id| find(id).is_none())
        {
            progress = Loaded::Corrupt("tiene bloques desconocidos".to_owned());
        }
        match progress {
            Loaded::Missing => {}
            Loaded::Ok(progress) => self.progress = progress,
            Loaded::Corrupt(why) => {
                self.keep_progress = true;
                self.warnings.push(format!(
                    "{} La pintura y el progreso no se guardarán.",
                    unusable(PROGRESS, &why)
                ));
            }
        }
        self.data = Some(dir);
        self.apply_settings(settings);
        self.apply_palette();
    }

    /// Values out of range are brought back into it.
    fn apply_settings(&mut self, s: Settings) {
        let state = &mut self.state;
        let version = VERSIONS.iter().find(|v| v.name == s.version);
        state.version = version.unwrap_or(&VERSIONS[VERSIONS.len() - 1]);
        state.options = s.options;
        state.options.scale = state.options.scale.clamp(1, 8);
        // The sliders would clamp them later, without the statue noticing.
        let pose = &mut state.options.pose;
        for angles in [
            &mut pose.head,
            &mut pose.right_arm,
            &mut pose.left_arm,
            &mut pose.right_leg,
            &mut pose.left_leg,
        ] {
            *angles = angles.map(|a| a.clamp(-180, 180));
        }
        pose.head[1] = pose.head[1].clamp(-90, 90);
        state.adjust = Adjust {
            brightness: s.adjust.brightness.clamp(-1.0, 1.0),
            contrast: s.adjust.contrast.clamp(0.0, 2.0),
            saturation: s.adjust.saturation.clamp(0.0, 2.0),
            style: s.adjust.style,
        };
        state.real_blocks = s.real_blocks;
        if validate_username(&s.last_user) {
            self.username = s.last_user.clone();
            self.last_user = s.last_user;
        }
        self.flat = !s.textures;
        for (from, to) in &s.replacements {
            match (find(from), find(to)) {
                (Some(from), Some(to)) => state.edits.replace(from.id, to.id),
                _ => self.warnings.push(format!(
                    "Reemplazo ignorado por un bloque desconocido: {from} » {to}"
                )),
            }
        }
    }

    fn settings(&self) -> Settings {
        Settings {
            version: self.state.version.name.to_owned(),
            options: self.state.options,
            adjust: self.state.adjust,
            real_blocks: self.state.real_blocks,
            last_user: self.last_user.clone(),
            // With the palettes unreadable, the one on screen is only a stand-in.
            palette: if self.keep_palettes {
                self.stored_palette.clone()
            } else {
                self.library.current().name.clone()
            },
            textures: !self.flat,
            replacements: self
                .state
                .edits
                .replace
                .iter()
                .map(|&(from, to)| (from.to_owned(), to.to_owned()))
                .collect(),
        }
    }

    fn save_settings(&mut self) {
        let Some(dir) = &self.data else { return };
        let settings = self.settings();
        if self.keep_settings || self.saved.as_ref() == Some(&settings) {
            return;
        }
        if let Err(e) = config::save_to(&dir.join(SETTINGS), &settings) {
            self.status = Status::Error(format!("No se guardaron los ajustes: {}", disk(&e)));
        }
        // Also after a failure, which would otherwise repeat every frame.
        self.saved = Some(settings);
    }

    fn save_palettes(&mut self) {
        let Some(dir) = &self.data else { return };
        if self.keep_palettes {
            self.status = Status::Error(PALETTES_KEPT.to_owned());
            return;
        }
        if let Err(e) = config::save_to(&dir.join(PALETTES), self.library.all()) {
            self.status = Status::Error(format!("No se guardaron las paletas: {}", disk(&e)));
        }
    }

    /// Generates again with the blocks of the active palette.
    fn apply_palette(&mut self) {
        self.state
            .allowed
            .clone_from(&self.library.current().blocks);
        self.dirty = true;
    }

    fn run(&mut self, command: Command, frame: &eframe::Frame) {
        match command {
            Command::Select(name) => self.library.select(&name),
            Command::Set(blocks) => {
                *self.library.blocks_mut() = blocks;
                self.save_palettes();
            }
            Command::Create(name, blocks) => {
                self.library.add(&name, blocks);
                self.save_palettes();
            }
            Command::Rename(name) => {
                self.library.rename(&name);
                self.save_palettes();
            }
            Command::Delete => {
                let name = &self.library.current().name;
                self.pending = Some(Pending {
                    question: format!("¿Borrar la paleta \"{name}\"? No se puede deshacer."),
                    action: Action::DeletePalette,
                });
            }
            Command::Import => {
                let chosen = palette_dialog(frame, "Importar paleta").pick_file();
                if let Some(path) = chosen {
                    self.import_palette(&path);
                }
            }
            Command::Export => {
                let name = self.library.current().name.replace(['/', '\\'], "_");
                let chosen = palette_dialog(frame, "Exportar paleta")
                    .set_file_name(format!("{name}.json"))
                    .save_file();
                if let Some(path) = chosen {
                    self.export_palette(&path);
                }
            }
        }
        self.apply_palette();
    }

    fn import_palette(&mut self, path: &Path) {
        self.status = match config::load_from::<RawPalette>(path) {
            Loaded::Missing => Status::Error("No se encontró el archivo".to_owned()),
            Loaded::Corrupt(why) => Status::Error(format!("No se pudo importar la paleta: {why}")),
            Loaded::Ok(raw) => {
                let (palette, unknown) = raw.resolve();
                self.library.add(&palette.name, palette.blocks);
                self.save_palettes();
                let mut text = format!("Paleta \"{}\" importada", self.library.current().name);
                if unknown > 0 {
                    text = format!("{text}. {}", ignored(unknown));
                }
                if self.keep_palettes {
                    text = format!("{text}. {PALETTES_KEPT}");
                }
                Status::Info(text)
            }
        };
    }

    fn export_palette(&mut self, path: &Path) {
        self.status = match config::save_to(path, self.library.current()) {
            Ok(()) => Status::Info(format!("Paleta exportada:\n{}", path.display())),
            Err(e) => Status::Error(export_error(&e)),
        };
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
            Ok(Ok((atlas, items))) => {
                if items != self.state.items {
                    self.state.items = items;
                    self.dirty = true;
                }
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

    /// Enabled and never asked for.
    fn wants_textures(&self) -> bool {
        !self.flat && matches!(self.textures, Textures::Off)
    }

    fn texture_controls(&mut self, ui: &mut egui::Ui) {
        let mut on = !self.flat;
        let toggled = ui.checkbox(&mut on, "Texturas").changed();
        self.flat = !on;
        if toggled && self.wants_textures() {
            self.load_textures(ui.ctx());
        }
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

    /// `refresh` downloads even when the skin is saved.
    fn start_download(&mut self, ctx: &egui::Context, refresh: bool) {
        let name = self.username.trim().to_owned();
        let (send, result) = channel();
        let (ctx, player) = (ctx.clone(), name.clone());
        let dir = self.data.as_ref().map(|d| d.join("skins"));
        std::thread::spawn(move || {
            let skin = cache::load(dir.as_deref(), &player, refresh, fetch_skin);
            // Fails only if the window is already gone.
            let _ = send.send(skin);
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
            Ok((skin, source)) => {
                self.status = match source {
                    Source::Downloaded => Status::Info(format!("Skin de {name} cargada")),
                    Source::Saved => Status::Info(format!("Skin de {name}: se usa la guardada")),
                    Source::NotSaved(e) => Status::Error(format!(
                        "Skin de {name} cargada, pero no se pudo guardar: {}",
                        disk(&e)
                    )),
                    Source::Kept(e) => Status::Error(format!(
                        "No se pudo actualizar la skin de {name} ({e}). Se usa la guardada."
                    )),
                };
                self.state.skin = Some(skin);
                self.last_user.clone_from(&name);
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
        self.check_edits();
        self.grid = generate(&self.state).and_then(Result::ok);
        let grid = self.grid.as_ref();
        self.lines = grid.map(materials).unwrap_or_default();
        if let Some(grid) = grid {
            self.guide.layer = self.guide.layer.min(grid.size[1].saturating_sub(1));
        }
        self.reface();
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
            let refresh = ui
                .add_enabled(ready, egui::Button::new("Actualizar skin"))
                .on_hover_text("Descarga la skin actual y sustituye la guardada")
                .clicked();
            if clicked || refresh || (enter && ready) {
                self.start_download(ui.ctx(), refresh);
            }
            if !idle {
                ui.spinner();
            }
            ui.separator();
            ui.selectable_value(&mut self.mode, Mode::View, "Vista");
            ui.selectable_value(&mut self.mode, Mode::Palettes, "Paletas");
            ui.selectable_value(&mut self.mode, Mode::Build, "Construir");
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
        let presets = Preset::ALL.map(|p| (p.pose(), preset_name(p)));
        changed |= choice(ui, "Pose", &mut s.options.pose, &presets);
        ui.collapsing("Ángulos", |ui| {
            pose_sliders(ui, &mut s.options.pose, &mut sliders);
            if ui.button("Restablecer pose").clicked() {
                s.options.pose = Pose::default();
                changed = true;
            }
        });

        ui.separator();
        let tools = &mut s.options.tools;
        changed |= hand(ui, "Mano derecha", "derecha", &mut tools.right);
        changed |= hand(ui, "Mano izquierda", "izquierda", &mut tools.left);
        changed |= ui
            .checkbox(&mut s.real_blocks, "Usar bloques reales")
            .on_hover_text(
                "La hoja usa el bloque de diamante o de netherita, esté o no en la paleta",
            )
            .changed();
        let netherite = [tools.right, tools.left]
            .iter()
            .any(|h| h.kind != ToolKind::Ninguna && h.metal == Metal::Netherita);
        let too_old =
            find(Metal::Netherita.block()).is_some_and(|b| b.since > s.version.data_version);
        if s.real_blocks && netherite && too_old {
            warn(
                ui,
                &format!(
                    "El bloque de netherita no existe en {}: se usan bloques de la paleta",
                    s.version.name
                ),
            );
        }

        ui.separator();
        let a = &mut s.adjust;
        sliders.push(ui.add(Slider::new(&mut a.brightness, -1.0..=1.0).text("Brillo")));
        sliders.push(ui.add(Slider::new(&mut a.contrast, 0.0..=2.0).text("Contraste")));
        sliders.push(ui.add(Slider::new(&mut a.saturation, 0.0..=2.0).text("Saturación")));
        changed |= choice(ui, "Estilo de color", &mut a.style, &STYLES);
        if ui.button("Restablecer").clicked() {
            *a = Adjust::default();
            changed = true;
        }

        ui.separator();
        let command = palettes::selector(ui, &self.library, "side");
        self.dirty |= changed;
        for r in sliders {
            self.slider_change(r.changed(), r.dragged(), r.drag_stopped());
        }

        if let Some(command) = command {
            self.run(command, frame);
        }

        ui.separator();
        self.edit_controls(ui);

        ui.separator();
        self.texture_controls(ui);

        ui.separator();
        if self.state.skin.is_some() && self.grid.is_none() && !self.dirty {
            warn(
                ui,
                "La paleta no tiene ningún bloque de esta versión: añade alguno en Paletas.",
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
                    action: Action::Export(format, path),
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
                let accept = match pending.action {
                    Action::Export(..) => "Exportar",
                    Action::DeletePalette => "Borrar",
                };
                if ui.button(accept).clicked() {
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
            match p.action {
                Action::Export(format, path) => self.write(format, &path),
                Action::DeletePalette => {
                    self.library.remove_current();
                    self.save_palettes();
                    self.apply_palette();
                }
            }
        }
    }

    fn materials_panel(&mut self, ui: &mut egui::Ui) {
        let mut replace = None;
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
                for title in ["Bloque", "Total", "Stacks + resto", ""] {
                    ui.strong(title);
                }
                ui.end_row();
                for line in &self.lines {
                    ui.horizontal(|ui| {
                        if let Some(block) = find(line.block) {
                            ui.add(icon(self.atlas(), block, 16.0));
                        }
                        ui.label(display_name(line.block));
                    });
                    ui.label(line.count.to_string());
                    ui.label(format!("{} + {}", line.stacks, line.rest));
                    if ui.small_button("Cambiar por…").clicked() {
                        replace = Some(line.block);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(block) = replace {
            self.open_picker(Choosing::Replace(block));
        }
    }

    fn status_line(&mut self, ui: &mut egui::Ui) {
        // A split export lists many files.
        ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
            if !self.warnings.is_empty() {
                for text in &self.warnings {
                    warn(ui, text);
                }
                if ui.small_button("Cerrar avisos").clicked() {
                    self.warnings.clear();
                }
            }
            match &self.status {
                Status::Idle => ui.label("Escribe un nombre de usuario y pulsa Cargar"),
                Status::Info(text) => ui.label(text),
                Status::Error(text) => ui.colored_label(ui.visuals().error_fg_color, text),
            };
        });
    }
}

fn unusable(file: &str, why: &str) -> String {
    format!("No se usa {file} ({why}). No se sobrescribirá: arréglalo o bórralo.")
}

fn ignored(unknown: usize) -> String {
    format!("{unknown} bloques desconocidos ignorados")
}

/// The system's own error text is English.
fn disk(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "no hay permiso para escribir",
        std::io::ErrorKind::StorageFull => "no queda espacio en el disco",
        std::io::ErrorKind::FileTooLarge => "hay demasiados bloques pintados",
        _ => "error al escribir en el disco",
    }
}

fn palette_dialog(frame: &eframe::Frame, title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_parent(frame)
        .set_title(title)
        .add_filter("json", &["json"])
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
        .selected_text(selected.map_or("Personalizada", |(_, name)| name))
        .show_ui(ui, |ui| {
            for &(option, name) in options {
                ui.selectable_value(value, option, name);
            }
        });
    *value != before
}

fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::DePie => "De pie",
        Preset::Caminando => "Caminando",
        Preset::Saludando => "Saludando",
        Preset::Atacando => "Atacando",
        Preset::Minando => "Minando",
        Preset::Sentado => "Sentado",
        Preset::BrazosArriba => "Brazos arriba",
    }
}

/// What one hand holds; true when it changed.
fn hand(ui: &mut egui::Ui, label: &str, side: &str, hand: &mut Hand) -> bool {
    let mut changed = choice(ui, label, &mut hand.kind, &TOOLS);
    if hand.kind != ToolKind::Ninguna {
        changed |= choice(ui, &format!("Metal ({side})"), &mut hand.metal, &METALS);
    }
    changed
}

/// Pitch and roll for every part that moves, and yaw for the head.
fn pose_sliders(ui: &mut egui::Ui, pose: &mut Pose, responses: &mut Vec<egui::Response>) {
    for (name, angles) in [
        ("Cabeza", &mut pose.head),
        ("Brazo derecho", &mut pose.right_arm),
        ("Brazo izquierdo", &mut pose.left_arm),
        ("Pierna derecha", &mut pose.right_leg),
        ("Pierna izquierda", &mut pose.left_leg),
    ] {
        ui.label(name);
        let head = name == "Cabeza";
        let [pitch, yaw, roll] = angles;
        let forward = if head { "Inclinación" } else { "Adelante" };
        responses.push(ui.add(Slider::new(pitch, -180..=180).text(forward)));
        if head {
            responses.push(ui.add(Slider::new(yaw, -90..=90).text("Giro")));
        }
        let side = if head { "Ladeo" } else { "Separación" };
        responses.push(ui.add(Slider::new(roll, -180..=180).text(side)));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.poll_download();
        self.poll_textures(ui.ctx());
        // Text fields have their own undo, and a dialog holds the statue still.
        let free = self.pending.is_none() && self.choosing.is_none();
        if free
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z))
        {
            self.undo();
        }
        if free && self.mode == Mode::Build && !ui.ctx().egui_wants_keyboard_input() {
            self.layer_keys(ui.ctx());
        }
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
        match self.mode {
            Mode::View => {
                Panel::bottom("materials")
                    .resizable(true)
                    .default_size(200.0)
                    .min_size(80.0)
                    .show(ui, |ui| self.materials_panel(ui));
                egui::CentralPanel::default().show(ui, |ui| {
                    let label = format!(
                        "Mostrar solo hasta la capa actual ({})",
                        self.guide.layer + 1
                    );
                    if ui.checkbox(&mut self.guide.cut, label).changed() {
                        self.reface();
                    }
                    let mut camera = self.camera;
                    let pick = viewer::show(ui, &self.faces, &mut camera, self.atlas());
                    self.camera = camera;
                    if let Some(pick) = pick {
                        self.picked(pick);
                    }
                });
            }
            Mode::Build => {
                if self.grid.is_some() {
                    Panel::right("layer")
                        .default_size(220.0)
                        .show(ui, |ui| self.layer_panel(ui));
                }
                egui::CentralPanel::default().show(ui, |ui| self.plan(ui));
            }
            Mode::Palettes => {
                let command = egui::CentralPanel::default()
                    .show(ui, |ui| {
                        // Apart, so that the editor can be borrowed along with the textures.
                        let mut editor = std::mem::take(&mut self.editor);
                        let saves = self.data.is_some() && !self.keep_palettes;
                        let version = self.state.version;
                        let command = editor.show(ui, &self.library, version, self.atlas(), saves);
                        self.editor = editor;
                        command
                    })
                    .inner;
                if let Some(command) = command {
                    self.run(command, frame);
                }
            }
        }
        self.picker(ui.ctx());
        self.confirm(ui.ctx());
        // Changed after the statue was generated: draw another frame to apply it.
        if self.dirty {
            ui.ctx().request_repaint();
        }
        // A drag saves once, when it is over.
        if !self.adjusting {
            self.save_settings();
            self.save_progress();
        }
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

    fn stored(dir: &Path) -> App {
        let mut app = App::default();
        app.load_data(Some(dir.to_owned()));
        app
    }

    #[test]
    fn settings_and_palettes_survive_a_restart() {
        let dir = config::test_dir("restart");
        let frame = eframe::Frame::_new_kittest();
        let mut app = stored(&dir);
        assert!(app.warnings.is_empty());
        app.state.version = &VERSIONS[0];
        app.state.options.scale = 3;
        app.state.options.tools.left = Hand {
            kind: ToolKind::Espada,
            metal: Metal::Netherita,
        };
        app.state.real_blocks = true;
        app.last_user = "Notch".to_owned();
        app.run(
            Command::Create("Piedra".to_owned(), vec!["minecraft:stone"]),
            &frame,
        );
        app.save_settings();

        let again = stored(&dir);
        assert_eq!(again.settings(), app.settings());
        assert_eq!(again.library, app.library);
        assert_eq!(again.state.allowed, ["minecraft:stone"]);
        assert_eq!(again.username, "Notch");
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn ids(app: &App) -> Vec<&'static str> {
        let grid = app.grid.as_ref().unwrap();
        grid.palette.iter().map(|b| b.id).collect()
    }

    #[test]
    fn painting_replacing_and_undo() {
        let mut app = loaded();
        let original = app.lines.iter().map(|l| l.count).sum::<u32>();
        let face = app.faces[0];
        app.tool = Tool::Brush;
        app.brush = Some("minecraft:bricks");
        app.picked(viewer::Pick {
            cell: face.cell,
            block: face.block,
            secondary: false,
        });
        app.regenerate();
        assert!(ids(&app).contains(&"minecraft:bricks"));
        assert_eq!(app.lines.iter().map(|l| l.count).sum::<u32>(), original);
        app.undo();
        app.regenerate();
        assert!(!ids(&app).contains(&"minecraft:bricks"));
        assert!(app.history.is_empty());

        for i in 0..150 {
            let mut edits = app.state.edits.clone();
            edits.paint([i, 0, 0], "minecraft:bricks");
            app.edit(edits);
        }
        assert_eq!(app.history.len(), 100);
    }

    #[test]
    fn replacements_are_saved_and_follow_the_version() {
        let dir = config::test_dir("replace");
        std::fs::create_dir_all(&dir).unwrap();
        let settings = r#"{"replacements":[["minecraft:stone","minecraft:tuff"],["x","y"]]}"#;
        std::fs::write(dir.join(SETTINGS), settings).unwrap();
        let mut app = stored(&dir);
        assert_eq!(app.warnings.len(), 1);
        app.save_settings();
        assert_eq!(
            stored(&dir).state.edits.replace,
            [("minecraft:stone", "minecraft:tuff")]
        );
        app.state.edits.paint([0, 0, 0], "minecraft:tuff");
        let edits = app.state.edits.clone();
        // Twice to 1.12.2, which has no tuff: nothing is lost and it is said once.
        for v in [0, VERSIONS.len() - 1, 0] {
            app.state.version = &VERSIONS[v];
            app.dirty = true;
            app.regenerate();
        }
        assert_eq!(app.state.edits, edits);
        assert_eq!(app.warnings.len(), 2);
        assert!(app.warnings[1].contains("1.12.2"));
        app.save_settings();
        assert_eq!(stored(&dir).state.edits.replace, edits.replace);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unreadable_palettes_keep_the_saved_name() {
        let dir = config::test_dir("name");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SETTINGS), r#"{"palette":"Mía"}"#).unwrap();
        std::fs::write(dir.join(PALETTES), "roto").unwrap();
        let mut app = stored(&dir);
        app.state.options.scale = 2;
        app.save_settings();
        assert_eq!(stored(&dir).settings().palette, "Mía");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The skin arriving, as on a download.
    fn arrive(app: &mut App) {
        let (send, result) = channel();
        let skin = test_skin(ArmModel::Classic);
        send.send(Ok((skin, Source::Downloaded))).unwrap();
        app.download = Some(Download {
            name: "Notch".to_owned(),
            result,
        });
        app.poll_download();
        app.regenerate();
    }

    #[test]
    fn work_survives_a_restart() {
        let dir = config::test_dir("progress");
        let mut app = stored(&dir);
        arrive(&mut app);
        app.state.edits.paint([0, 0, 0], "minecraft:bricks");
        app.state.edits.replace("minecraft:stone", "minecraft:tuff");
        app.go_to_layer(5);
        app.set_done(0, true);
        app.set_done(3, true);
        app.set_done(3, false);
        app.save_progress();
        app.save_settings();

        let mut again = stored(&dir);
        assert_eq!(again.username, "Notch");
        // Startup generates before there is any skin, and must not save over the work.
        again.regenerate();
        again.save_progress();
        arrive(&mut again);
        assert_eq!(again.state.edits, app.state.edits);
        assert_eq!(again.guide.layer, 5);
        assert_eq!(again.done, [0].into());

        std::fs::write(dir.join(PROGRESS), "[1]").unwrap();
        let mut broken = stored(&dir);
        assert_eq!(broken.warnings.len(), 1);
        arrive(&mut broken);
        broken.set_done(1, true);
        assert_eq!(std::fs::read_to_string(dir.join(PROGRESS)).unwrap(), "[1]");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paint_and_progress_follow_the_geometry_not_the_blocks() {
        let mut app = loaded();
        app.state.edits.paint([0, 0, 0], "minecraft:bricks");
        app.go_to_layer(4);
        app.set_done(0, true);
        let change = |app: &mut App, scale| {
            app.state.options.scale = scale;
            app.dirty = true;
            app.regenerate();
        };
        change(&mut app, 2);
        assert!(app.state.edits.paint.is_empty() && app.done.is_empty());
        assert!(app.history.is_empty());
        change(&mut app, 1);
        assert_eq!(app.state.edits.paint, [([0, 0, 0], "minecraft:bricks")]);
        assert_eq!((app.guide.layer, app.done.len()), (4, 1));
        // Other blocks, same statue.
        app.state.allowed = vec!["minecraft:stone"];
        app.dirty = true;
        app.regenerate();
        assert_eq!((app.state.edits.paint.len(), app.done.len()), (1, 1));
    }

    #[test]
    fn textures_are_wanted_only_when_enabled() {
        let mut app = App::default();
        assert!(app.wants_textures());
        app.flat = true;
        assert!(!app.wants_textures());
    }

    #[test]
    fn layers_stay_in_range_and_cut_the_preview() {
        let mut app = loaded();
        let all = app.faces.len();
        app.guide.cut = true;
        app.reface();
        assert!(app.faces.len() < all);
        app.go_to_layer(1000);
        assert_eq!(app.guide.layer, app.grid.as_ref().unwrap().size[1] - 1);
        assert_eq!(app.faces.len(), all);
    }

    #[test]
    fn corrupt_files_are_not_overwritten() {
        let dir = config::test_dir("keep");
        std::fs::create_dir_all(&dir).unwrap();
        for file in [SETTINGS, PALETTES] {
            std::fs::write(dir.join(file), "roto").unwrap();
        }
        let mut app = stored(&dir);
        assert_eq!(app.warnings.len(), 2);
        app.run(
            Command::Create("x".to_owned(), Vec::new()),
            &eframe::Frame::_new_kittest(),
        );
        assert!(matches!(&app.status, Status::Error(e) if e.contains("no se guardar")));
        let shared = dir.join("shared.json");
        app.export_palette(&shared);
        app.import_palette(&shared);
        assert!(matches!(&app.status, Status::Info(t) if t.contains("no se guardar")));
        app.save_settings();
        for file in [SETTINGS, PALETTES] {
            assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), "roto");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stored_values_are_checked_and_unknown_blocks_reported() {
        let dir = config::test_dir("ranges");
        std::fs::create_dir_all(&dir).unwrap();
        let settings = r#"{"version":"0.1","options":{"scale":200,"pose":{"head":[0,500,0]}},"adjust":{"contrast":1e39},
            "last_user":"../x","palette":"b"}"#;
        std::fs::write(dir.join(SETTINGS), settings).unwrap();
        let palettes = r#"[{"name":"a","blocks":[]},
            {"name":"b","blocks":["minecraft:stone","nope"]}]"#;
        std::fs::write(dir.join(PALETTES), palettes).unwrap();
        let app = stored(&dir);
        assert_eq!(app.state.version.name, VERSIONS[VERSIONS.len() - 1].name);
        assert_eq!(app.state.options.scale, 8);
        assert_eq!(app.state.options.pose.head, [0, 90, 0]);
        assert!(app.state.adjust.contrast <= 2.0);
        assert_eq!(app.username, "");
        assert_eq!(app.state.allowed, ["minecraft:stone"]);
        assert_eq!(app.warnings, ["1 bloques desconocidos ignorados"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn palette_export_and_import() {
        let dir = config::test_dir("share");
        let path = dir.join("p.json");
        let mut app = loaded();
        app.export_palette(&path);
        app.import_palette(&path);
        assert_eq!(app.library.current().name, "Predeterminada (2)");
        std::fs::write(&path, "[]").unwrap();
        app.import_palette(&path);
        assert!(matches!(app.status, Status::Error(_)));
        assert_eq!(app.library.all().len(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn textures_arrive_and_can_be_turned_off() {
        let ctx = egui::Context::default();
        let mut app = loaded();
        let (send, result) = channel();
        app.textures = Textures::Loading(result);
        app.poll_textures(&ctx);
        assert!(app.atlas().is_none());
        let atlas = textures::build_atlas(&HashMap::new());
        send.send(Ok((atlas, Items::default()))).unwrap();
        app.poll_textures(&ctx);
        assert!(app.atlas().is_some());
        app.flat = true;
        assert!(app.atlas().is_none());
    }

    #[test]
    fn palette_tiles_wrap_inside_the_panel() {
        let mut frame = eframe::Frame::_new_kittest();
        // The minimum window and the one of the report.
        for (width, height) in [(640.0, 440.0), (1650.0, 830.0)] {
            let ctx = egui::Context::default();
            let mut app = App {
                mode: Mode::Palettes,
                ..loaded()
            };
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, height),
                )),
                ..Default::default()
            };
            for _ in 0..3 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    eframe::App::ui(&mut app, ui, &mut frame)
                });
                out.textures_delta.clear();
            }
            let (panel, tiles) = &app.editor.drawn;
            let panel = panel.unwrap();
            assert!(panel.right() <= width, "{panel:?}");
            let chosen = app.library.current().blocks.len();
            assert_eq!(tiles.len(), chosen + crate::blocks_data::BLOCKS.len());
            for (id, tile) in tiles {
                assert!(
                    tile.left() >= panel.left() && tile.right() <= panel.right(),
                    "{id} {tile:?} outside {panel:?} at {width}"
                );
            }
        }
    }

    #[test]
    fn window_draws_with_and_without_statue() {
        let ctx = egui::Context::default();
        let mut frame = eframe::Frame::_new_kittest();
        let mut empty = loaded();
        empty.state.allowed.clear();
        empty.dirty = true;
        let failed = App {
            textures: Textures::Failed("sin conexión".to_owned()),
            ..loaded()
        };
        let editor = App {
            mode: Mode::Palettes,
            warnings: vec!["aviso".to_owned()],
            ..loaded()
        };
        let building = |mut app: App| {
            app.mode = Mode::Build;
            app
        };
        let empty_guide = building(App::default());
        let guide = building(loaded());
        for mut app in [
            App::default(),
            loaded(),
            empty,
            failed,
            editor,
            empty_guide,
            guide,
        ] {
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
