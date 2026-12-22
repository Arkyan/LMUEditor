#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assist;
mod chat;
mod chat_panel;
mod commands;
mod editing;
mod generator;
mod home;
mod info_panel;
mod actions_window;
mod layer_editor;
mod layer_names;
mod layers_panel;
mod livery_panel;
mod logos_panel;
mod paint;
mod palettes_panel;
mod pins_panel;
mod settings_window;
mod templates_panel;
mod texts;
mod theme;
mod updater;
mod viewer;
mod widgets;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use eframe::egui::{self, Align, Align2, Layout, Margin, Rect, RichText, Sense, Vec2};
use eframe::{egui_wgpu, wgpu};
use layers_panel::LayerAction;
use lmueditor_core::compose::{Composite, TopImage, default_visibility};
use lmueditor_core::decompose::{self, Naming};
use lmueditor_core::edit::{self, EditLayer, Kind};
use lmueditor_core::fit;
use lmueditor_core::folders;
use lmueditor_core::library::{self, LiveryProject};
use lmueditor_core::livery::{self, Livery};
use lmueditor_core::overlays::{self, Overlay};
use lmueditor_core::pieces::Pieces;
use lmueditor_core::pins::Pins;
use lmueditor_core::share;
use lmueditor_core::profile::{self, LoadedProfile};
use lmueditor_core::{Project, PsdError, RgbaImage, Settings};
use settings_window::SettingsChange;
use templates_panel::BrowserAction;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    // DirectX 12 on Windows: the Vulkan swapchain flickers while the window is moved or resized.
    let mut wgpu_options = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends =
            wgpu::Backends::from_env().unwrap_or(if cfg!(windows) {
                wgpu::Backends::DX12
            } else {
                wgpu::Backends::PRIMARY
            });
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(texts::WINDOW_TITLE)
            .with_icon(theme::window_icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1000.0, 600.0]),
        wgpu_options,
        ..Default::default()
    };
    eframe::run_native(
        texts::WINDOW_TITLE,
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(EditorApp::from_args()))
        }),
    )
}

/// Address of the MCP endpoint, or why it could not start.
type McpStatus = Result<String, String>;

/// A template opened in the background: layers decoded (or read from cache) and composed.
struct Opened {
    project: Project,
    composite: Composite,
    /// Pieces, or why they could not be found.
    pieces: Result<Pieces, String>,
    /// Car profile (`None`: none for this template), or why it could not be read.
    profile: Result<Option<LoadedProfile>, String>,
    pins: Result<Pins, String>,
    secs: f32,
}

type OpenResult = (PathBuf, Result<Opened, PsdError>);

/// Name shown for a livery: its file, or its folder when the file is the game's
/// `customskin.tga` (every livery has one, the folder tells them apart).
fn livery_name(path: &Path) -> String {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let generic = path
        .file_stem()
        .is_some_and(|s| s.eq_ignore_ascii_case("customskin"));
    generic
        .then(|| path.parent().and_then(name))
        .flatten()
        .or_else(|| name(path))
        .unwrap_or_default()
}

/// The livery shown over the template.
struct OpenLivery {
    path: PathBuf,
    /// File name, for display.
    name: String,
    /// Its pixels, at the template's size (shared with the composite).
    image: Arc<RgbaImage>,
    /// Its region map, if `<name>_region` sits next to it.
    materials: Option<Arc<Vec<u8>>>,
    /// Dates of its files when loaded: a change reloads it.
    stamp: livery::Stamp,
    visible: bool,
}

type LiveryResult = (PathBuf, livery::Stamp, Result<Livery, String>);

/// The livery of the library being worked on.
struct Doc {
    /// Its folder: `<library>/<car>/<name>`.
    dir: PathBuf,
    project: LiveryProject,
    /// Something changed since the last save.
    dirty: bool,
    /// The livery (base image and layers) is shown over the template (`L`).
    shown: bool,
    /// The layers as last saved.
    saved_layers: Vec<EditLayer>,
    /// The folders as last saved.
    saved_folders: Vec<folders::Folder>,
    edit: editing::Editing,
    /// Since when it has had changes not saved (saved on its own after a while).
    dirty_since: Option<Instant>,
}

/// An export done: the livery's folder, and what sending it to the game did.
struct Exported {
    dir: PathBuf,
    sent: Option<lmueditor_core::export::SendReport>,
}

type ExportResult = Result<Exported, String>;

/// The base image cut into layers (`decompose`), not yet added to the livery.
struct Split {
    /// The livery's folder: the layers only go to that livery.
    dir: PathBuf,
    /// Bottom to top, ids not given yet.
    layers: Vec<EditLayer>,
    fills: usize,
    elements: usize,
    /// Elements that stood twice, once each side: one layer with its copy across the axis.
    mirrored: usize,
    fidelity: f32,
}

type SplitResult = Result<Split, String>;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum SideTab {
    /// The livery's base image and layers (a livery of the library only).
    Livery,
    #[default]
    Layers,
    Pins,
    /// The logo library.
    Logos,
    /// The conversation with Claude.
    Claude,
}

#[derive(Default)]
struct EditorApp {
    settings: Settings,
    settings_window: settings_window::SettingsWindow,
    /// The ready-made actions (a colour everywhere, a liseré, the number, the sponsors).
    actions_window: actions_window::ActionsWindow,
    templates: templates_panel::TemplatesPanel,
    /// Template browser shown as a dialog (when a template is already open).
    browser_open: bool,
    help_open: bool,
    /// The help was opened this frame (from a menu): that click does not close it.
    help_just_opened: bool,
    /// Where the "?" button is: a click on it must not count as "clicked elsewhere".
    help_button: Option<Rect>,
    livery: Option<OpenLivery>,
    /// Livery being loaded (or reloaded) in the background.
    livery_loading: Option<Receiver<LiveryResult>>,
    /// Last time the livery's files were checked for changes.
    livery_checked: Option<Instant>,
    /// Livery to show as soon as the template being opened is ready.
    livery_pending: Option<PathBuf>,
    /// The livery about to load was saved hidden.
    livery_start_hidden: bool,
    /// The livery about to load is a base image brought back by an undo: the template layers
    /// it shows are already the ones it had.
    livery_keep_visibility: bool,
    home: home::Home,
    doc: Option<Doc>,
    /// Livery of the library whose template is being opened.
    doc_pending: Option<library::Entry>,
    /// Where the settings are saved (`None`: `%APPDATA%\LMUEditor\settings.json`).
    settings_path: Option<PathBuf>,
    /// Export running in the background.
    export_job: Option<Receiver<ExportResult>>,
    /// Claude's export calls waiting for it.
    export_replies: Vec<lmueditor_mcp::Reply>,
    /// Base image being cut into layers in the background.
    split_job: Option<Receiver<SplitResult>>,
    /// Claude's split_base calls waiting for it.
    split_replies: Vec<lmueditor_mcp::Reply>,
    /// Cut the base image into layers once it is shown (a livery imported from the game).
    split_pending: bool,
    /// The conversation with Claude (Claude Code) about what is open.
    chat: chat::Chat,
    /// Fonts offered for text layers.
    fonts: Vec<(&'static str, &'static str)>,
    tab: SideTab,
    project: Option<Project>,
    composite: Option<Arc<RwLock<Composite>>>,
    pieces: Option<Arc<Pieces>>,
    /// State read by the MCP server (Claude).
    shared: lmueditor_mcp::Shared,
    mcp_status: Option<McpStatus>,
    pieces_error: Option<String>,
    profile: Option<LoadedProfile>,
    profile_error: Option<String>,
    selected: Option<u16>,
    pins: Option<Pins>,
    selected_pin: Option<String>,
    editing_pin: Option<pins_panel::Editing>,
    hovered_pin: Option<String>,
    viewer: viewer::Viewer,
    /// The livery's layers the materials view was built for.
    materials_of: Option<editing::Snapshot>,
    /// The livery's region map as its export writes it, and the state it was made for: what
    /// Claude's renders and probes see.
    doc_materials: Option<(editing::Snapshot, Arc<Vec<u8>>)>,
    /// That map being made in the background, for this state.
    materials_job: Option<(editing::Snapshot, Receiver<Option<Vec<u8>>>)>,
    /// Template being opened in the background.
    loading: Option<Receiver<OpenResult>>,
    layers: layers_panel::LayersPanel,
    /// "125 calques · ouvert en 0.02 s"
    info: String,
    error: Option<String>,
    pixel_zoom: f32,
    frames: FrameStats,
    /// The drawing tools.
    paint: paint::Paint,
    /// The "Logos" tab.
    logos: logos_panel::LogosPanel,
    /// The user's colour palettes, kept with the logo library.
    palettes: palettes_panel::Palettes,
    /// The review's card over the view: the remark looked at.
    review: assist::Review,
    /// The selection shown in the view (its `selection_gen`).
    shown_selection: u64,
    /// The mesh lines' opacity, read once per template (`Some(None)`: it has none).
    wire_alpha: Option<Option<Arc<Vec<u8>>>>,
    /// New versions on GitHub: the check and its card.
    updater: updater::Updater,
    /// "Générer une livrée": colours and a look, variants made as concepts.
    generator: generator::Generator,
}

/// A path's points on the texture: from its centre, turned with it.
fn path_to_texture(points: &[[f32; 2]], place: &edit::Placement) -> Vec<Vec2> {
    let (sin, cos) = place.rotation.to_radians().sin_cos();
    points
        .iter()
        .map(|p| {
            Vec2::new(
                place.x + p[0] * cos - p[1] * sin,
                place.y + p[0] * sin + p[1] * cos,
            )
        })
        .collect()
}

/// Frame timing, logged at debug level (`RUST_LOG=LMUEditor=debug`) to check the 60 fps target.
#[derive(Default)]
struct FrameStats {
    since: Option<Instant>,
    count: u32,
    worst_cpu: f32,
}

impl FrameStats {
    fn record(&mut self, cpu: Option<f32>) {
        let now = Instant::now();
        let since = *self.since.get_or_insert(now);
        self.count += 1;
        self.worst_cpu = self.worst_cpu.max(cpu.unwrap_or(0.0));
        let elapsed = now.duration_since(since).as_secs_f32();
        if elapsed >= 2.0 {
            tracing::debug!(
                fps = self.count as f32 / elapsed,
                worst_cpu_ms = self.worst_cpu * 1000.0,
                "frames"
            );
            *self = FrameStats::default();
        }
    }
}

impl EditorApp {
    /// A PSD path given on the command line is opened at start-up.
    fn from_args() -> Self {
        let mut app = Self {
            settings: Settings::load(),
            fonts: edit::common_fonts(),
            ..Self::default()
        };
        let port = lmueditor_mcp::port();
        let mut served = lmueditor_mcp::serve_http(app.shared.clone(), port);
        // Started by an update: the copy closing may still hold the port for a moment.
        if std::env::var_os(updater::RESTARTED_ENV).is_some() {
            for _ in 0..50 {
                if served.is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                served = lmueditor_mcp::serve_http(app.shared.clone(), port);
            }
        }
        app.mcp_status = Some(
            served
                .map(|s| texts::mcp_listening(&s.addr.to_string()))
                .map_err(|e| texts::mcp_error(&e.to_string())),
        );
        updater::clean_up();
        app.updater
            .check_at_start(app.settings.skipped_update.clone());
        app.templates.reload(app.settings.game.templates.as_deref());
        app.home.reload(&app.settings.library_dir());
        // `LMUEditor <template.psd> [livery.tga]`, or `LMUEditor <livery folder>`
        app.open_files(std::env::args_os().skip(1).map(PathBuf::from).collect());
        app
    }

    fn save_settings(&self) -> std::io::Result<()> {
        match &self.settings_path {
            Some(p) => self.settings.save_to(p),
            None => self.settings.save(),
        }
    }

    fn open(&mut self, path: PathBuf) {
        if self.loading.is_some() {
            return;
        }
        // The livery being left is saved first.
        self.save_doc();
        self.doc_pending = None;
        self.error = None;
        self.browser_open = false;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let result = Project::open(&path).and_then(|project| {
                let size = project.header.width.min(project.header.height);
                let visible = default_visibility(project.layers());
                // Both read the layers from the cache: side by side, the template opens sooner.
                let (composite, pieces) = std::thread::scope(|s| {
                    let pieces =
                        s.spawn(|| Pieces::load(&project.cache, size).map_err(|e| e.to_string()));
                    let composite = Composite::new(&project.cache, size, visible);
                    (composite, pieces.join().expect("pieces thread"))
                });
                let composite = composite?;
                let profile = profile::find(&path, &profile::user_dir()).map_err(|e| e.to_string());
                let pins = Pins::load(&path).map_err(|e| e.to_string());
                Ok(Opened {
                    project,
                    composite,
                    pieces,
                    profile,
                    pins,
                    secs: t0.elapsed().as_secs_f32(),
                })
            });
            let _ = tx.send((path, result));
        });
        self.loading = Some(rx);
    }

    fn poll_loading(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.loading else { return };
        let Ok((path, result)) = rx.try_recv() else {
            return;
        };
        self.loading = None;
        let shown = path.display().to_string();
        match result {
            Ok(o) => {
                tracing::info!(path = %shown, secs = o.secs, from_cache = o.project.cache.reused, "template opened");
                self.info = texts::opened(o.project.layers().len(), o.project.cache.reused, o.secs);
                self.viewer.load(ctx, &o.composite.image);
                self.layers = Default::default();
                self.selected = None;
                let (pieces, error) = match o.pieces {
                    Ok(p) => (Some(Arc::new(p)), None),
                    Err(e) => (None, Some(texts::pieces_error(&e))),
                };
                self.viewer.available = Vec::new();
                if o.project
                    .layers()
                    .iter()
                    .any(|l| l.has_pixels && lmueditor_core::compose::is_wire(l))
                {
                    self.viewer.available.push(Overlay::Wire);
                }
                if let Some(p) = &pieces {
                    self.viewer.available.push(Overlay::Pieces);
                    if !p.region_layers.is_empty() {
                        self.viewer.available.push(Overlay::Materials);
                    }
                }
                self.viewer.shown = Default::default();
                self.livery = None;
                self.livery_loading = None;
                self.pieces = pieces;
                self.pieces_error = error;
                self.selected_pin = None;
                self.editing_pin = None;
                match o.pins {
                    Ok(p) => self.pins = Some(p),
                    Err(e) => {
                        self.pins = None;
                        self.error = Some(texts::pins_error(&e));
                    }
                }
                match o.profile {
                    Ok(p) => {
                        self.profile = p;
                        self.profile_error = None;
                    }
                    Err(e) => {
                        self.profile = None;
                        self.profile_error = Some(texts::profile_error(&e));
                    }
                }
                self.project = Some(o.project);
                self.wire_alpha = None;
                let composite = Arc::new(RwLock::new(o.composite));
                self.composite = Some(composite.clone());
                if let (Ok(mut shared), Some(project)) = (self.shared.write(), &self.project) {
                    shared.project = Some(lmueditor_mcp::ProjectState {
                        psd_path: project.psd_path.clone(),
                        size: project.header.width,
                        cache: project.cache.clone(),
                        composite,
                        pieces: self.pieces.clone(),
                        profile: self.profile.clone(),
                        pins: self
                            .pins
                            .as_ref()
                            .map(|p| p.pins.clone())
                            .unwrap_or_default(),
                        selection: None,
                        view: None,
                        livery: None,
                        livery_materials: None,
                        document: None,
                    });
                }
                self.doc = None;
                self.tab = SideTab::Layers;
                if let Some(entry) = self.doc_pending.take() {
                    self.enter_doc(ctx, entry, path.clone());
                }
                // The opened template now has a cache: refresh the markers.
                self.templates
                    .reload(self.settings.game.templates.as_deref());
                if let Some(livery) = self.livery_pending.take() {
                    self.open_livery(livery);
                }
            }
            Err(e) => {
                self.livery_pending = None;
                self.doc_pending = None;
                tracing::warn!(path = %shown, error = %e, "open failed");
                self.error = Some(texts::open_error(&shown, &e));
            }
        }
    }

    fn pick_and_open(&mut self) {
        if self.loading.is_some() {
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(texts::DIALOG_FILTER_PSD, &["psd"])
            .pick_file()
        {
            self.open(path);
        }
    }

    // ------------------------------------------------------------------ library

    /// Opens a livery of the library: its template first, then what its project says.
    fn open_doc(&mut self, dir: PathBuf) {
        if self.loading.is_some() {
            return;
        }
        let entry = match library::load(&dir) {
            Ok(e) => e,
            Err(e) => {
                self.error = Some(texts::library_error(&e.to_string()));
                return;
            }
        };
        let Some(template) = entry
            .project
            .resolve_template(self.settings.game.templates.as_deref())
        else {
            self.error = Some(texts::TEMPLATE_MISSING.to_owned());
            return;
        };
        self.open(template);
        self.doc_pending = Some(entry);
    }

    /// Applies a livery of the library to its template, which just opened.
    fn enter_doc(&mut self, ctx: &egui::Context, entry: library::Entry, template: PathBuf) {
        let livery = entry.livery_path();
        let has_thumbnail = entry.thumbnail().is_some();
        let library::Entry { dir, mut project } = entry;
        // First-version projects: their base image leaves the export's place.
        let migrated = match library::migrate_base(&dir, &mut project) {
            Ok(m) => m,
            Err(e) => {
                self.error = Some(texts::library_error(&e.to_string()));
                false
            }
        };
        let livery = project
            .livery
            .as_ref()
            .map(|f| dir.join(f))
            .filter(|p| p.is_file())
            .or(livery.filter(|_| !migrated));
        let default = self
            .project
            .as_ref()
            .map(|p| default_visibility(p.layers()))
            .unwrap_or_default();
        let visible = project.visibility(&default);
        if visible != default {
            self.set_visibility(ctx, visible);
        }
        self.pins = Some(Pins::in_project(project.pins.clone()));
        self.livery_start_hidden = project.livery_hidden && livery.is_some();
        // The template may have moved since the last save.
        let moved = project.template.path != template;
        project.template.path = template;
        tracing::info!(dir = %dir.display(), "livery opened");
        self.tab = SideTab::Livery;
        self.doc = Some(Doc {
            shown: !project.livery_hidden,
            saved_layers: project.layers.clone(),
            saved_folders: project.folders.clone(),
            edit: {
                let mut e = editing::Editing::new(&dir);
                // The folders as the list was left: open or closed.
                e.closed = project.closed_folders.iter().copied().collect();
                e
            },
            dir,
            project,
            // A first save gives every livery its thumbnail.
            dirty: moved || migrated || !has_thumbnail,
            dirty_since: None,
        });
        // An image given along with the livery (command line, drop) wins over its own.
        if self.livery_pending.is_none() {
            self.livery_pending = livery;
        }
    }

    /// Writes the open livery (project file and thumbnail) if it has unsaved changes.
    fn save_doc(&mut self) {
        let (Some(doc), Some(project), Some(composite)) =
            (&mut self.doc, &self.project, &self.composite)
        else {
            return;
        };
        if !doc.dirty {
            return;
        }
        let Ok(c) = composite.read() else { return };
        doc.project
            .set_visibility(&default_visibility(project.layers()), &c.visible);
        if let Some(p) = &self.pins {
            doc.project.pins = p.pins.clone();
        }
        doc.project.livery_hidden = !doc.shown;
        let saved = library::save(&doc.dir, &mut doc.project).and_then(|()| {
            // Thumbnail: what is on screen, from the mip level of that size.
            let levels = c.image.levels.len();
            let level = (0..levels)
                .find(|&l| c.image.level_size(l) <= library::THUMBNAIL_SIZE)
                .unwrap_or(levels - 1);
            library::save_thumbnail(&doc.dir, c.image.level_size(level), &c.image.levels[level])
        });
        match saved {
            Ok(()) => {
                doc.dirty = false;
                doc.saved_layers = doc.project.layers.clone();
                doc.saved_folders = doc.project.folders.clone();
                tracing::info!(dir = %doc.dir.display(), "livery saved");
                self.info = texts::saved_in(&doc.dir.display().to_string());
            }
            Err(e) => {
                tracing::warn!(dir = %doc.dir.display(), error = %e, "livery not saved");
                self.error = Some(texts::save_error(&e.to_string()));
            }
        }
    }

    /// Saves the livery on its own once it has had changes for a while and nothing is going on:
    /// a crash or a power cut loses half a minute at most.
    fn autosave(&mut self, ctx: &egui::Context, idle: bool) {
        const AFTER: std::time::Duration = std::time::Duration::from_secs(30);
        let Some(doc) = &mut self.doc else { return };
        if !doc.dirty {
            doc.dirty_since = None;
            return;
        }
        let since = *doc.dirty_since.get_or_insert_with(Instant::now);
        let busy = self.export_job.is_some()
            || self.split_job.is_some()
            || self.paint.stroke.is_some()
            || self.loading.is_some();
        if since.elapsed() < AFTER || !idle || busy {
            // Woken up to save even if nothing else happens.
            ctx.request_repaint_after(
                AFTER
                    .saturating_sub(since.elapsed())
                    .max(std::time::Duration::from_secs(1)),
            );
            return;
        }
        self.save_doc();
        if self.doc.as_ref().is_some_and(|d| !d.dirty) {
            self.info = texts::AUTOSAVED.to_owned();
        }
    }

    /// Back to the home screen: the open livery is saved, the template closed.
    fn go_home(&mut self) {
        if self.loading.is_some() {
            return;
        }
        self.save_doc();
        if self.doc.as_ref().is_some_and(|d| d.dirty) {
            // Not saved (the error is shown): stay rather than lose the changes.
            return;
        }
        // The drawings kept for undo go with its history.
        if let Some(doc) = &self.doc {
            commands::prune_drawings(&doc.dir, &doc.project.layers);
        }
        self.doc = None;
        self.project = None;
        self.wire_alpha = None;
        self.set_selection(None);
        self.composite = None;
        self.pieces = None;
        self.pieces_error = None;
        self.profile = None;
        self.profile_error = None;
        self.pins = None;
        self.selected = None;
        self.selected_pin = None;
        self.editing_pin = None;
        self.hovered_pin = None;
        self.livery = None;
        self.livery_loading = None;
        self.livery_pending = None;
        self.split_pending = false;
        self.chat.close();
        self.viewer = Default::default();
        self.layers = Default::default();
        self.browser_open = false;
        self.help_open = false;
        self.info.clear();
        if let Ok(mut shared) = self.shared.write() {
            shared.project = None;
        }
        self.home.reload(&self.settings.library_dir());
    }

    fn handle_home(&mut self, action: home::HomeAction) {
        match action {
            home::HomeAction::None => {}
            home::HomeAction::Open(dir) => self.open_doc(dir),
            home::HomeAction::Import { dir, split } => {
                self.open_doc(dir);
                self.split_pending = split && self.doc_pending.is_some();
            }
            home::HomeAction::BrowseTemplates => self.browser_open = true,
            home::HomeAction::Settings => self.settings_window.open = true,
            home::HomeAction::Share(dir) => self.share_livery(&dir),
            home::HomeAction::OpenShared => self.open_shared(),
        }
    }

    /// Writes a livery in one file, where the user says, to send to a friend.
    fn share_livery(&mut self, dir: &Path) {
        let entry = match library::load(dir) {
            Ok(e) => e,
            Err(e) => {
                self.error = Some(texts::shared_error(&e.to_string()));
                return;
            }
        };
        let Some(out) = rfd::FileDialog::new()
            .add_filter(texts::DIALOG_FILTER_SHARE, &[share::EXTENSION])
            .set_file_name(share::file_name(&entry.project))
            .save_file()
        else {
            return;
        };
        self.share_to(dir, &out);
    }

    fn share_to(&mut self, dir: &Path, out: &Path) {
        match share::export(dir, out) {
            Ok(report) => {
                self.info = texts::shared(&out.display().to_string(), &report.missing);
            }
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "livery not shared");
                self.error = Some(texts::shared_error(&e.to_string()));
            }
        }
    }

    /// Adds a livery a friend sent to the library, and opens it.
    fn open_shared(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(texts::DIALOG_FILTER_SHARE, &[share::EXTENSION])
            .pick_file()
        else {
            return;
        };
        self.open_shared_file(&path);
    }

    fn open_shared_file(&mut self, path: &Path) {
        let root = self.settings.library_dir();
        match share::import(&root, path, self.settings.game.templates.as_deref()) {
            Ok(entry) => {
                self.home.reload(&root);
                let name = entry.project.name.clone();
                self.open_doc(entry.dir);
                self.info = texts::shared_opened(&name);
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "shared livery not opened");
                self.error = Some(texts::open_shared_error(&e.to_string()));
            }
        }
    }

    // ------------------------------------------------------------------ livery

    /// Region map of the livery, while the livery is shown.
    fn livery_materials(&self) -> Option<Arc<Vec<u8>>> {
        self.livery
            .as_ref()
            .filter(|l| l.visible)
            .and_then(|l| l.materials.clone())
    }

    /// The material map the materials view shows: with a livery of the library, the one its
    /// export writes (its logos as sticker, the materials chosen for its layers); else the
    /// shown livery image's, or the template's.
    fn materials_map(&self) -> Option<Vec<u8>> {
        if self.doc.is_none() {
            return self.livery_materials().map(|m| m.to_vec());
        }
        if let (Some((s, map)), Some(now)) = (&self.doc_materials, self.snapshot())
            && *s == now
        {
            return Some(map.to_vec());
        }
        self.livery_region_map()?()
    }

    /// What makes the livery's region map (as its export writes it), to run here or on
    /// another thread. `None` without a livery of the library.
    fn livery_region_map(&self) -> Option<impl FnOnce() -> Option<Vec<u8>> + Send + 'static> {
        let (Some(doc), Some(project), Some(composite), Some(pieces)) =
            (&self.doc, &self.project, &self.composite, &self.pieces)
        else {
            return None;
        };
        let drawn = folders::drawn(&doc.project.layers, &doc.project.folders);
        let (rasters, uses) = doc.edit.rasters(&drawn);
        let frozen = composite.read().ok()?.freeze().with_livery(rasters);
        let base = self.livery.as_ref().and_then(|l| l.materials.clone());
        let cache = project.cache.clone();
        let pieces = pieces.clone();
        let default = default_visibility(project.layers());
        Some(move || {
            lmueditor_core::export::region_map(
                &frozen,
                &cache,
                &pieces,
                base.as_deref().map(|m| m.as_slice()),
                &default,
                &uses,
            )
            .map_err(|e| tracing::warn!(error = %e, "materials of the livery"))
            .ok()
        })
    }

    /// Keeps the livery's region map up to date for Claude: made in the background after a
    /// change of the user's, at once (`now`) after one of Claude's, so its next render sees it.
    fn refresh_doc_materials(&mut self, now: bool) {
        if let Some((s, rx)) = &self.materials_job
            && let Ok(map) = rx.try_recv()
        {
            let s = s.clone();
            self.materials_job = None;
            if let Some(map) = map
                && self.snapshot().as_ref() == Some(&s)
            {
                self.doc_materials = Some((s, Arc::new(map)));
            }
        }
        let Some(snapshot) = self.snapshot() else {
            self.doc_materials = None;
            return;
        };
        if self
            .doc_materials
            .as_ref()
            .is_some_and(|(s, _)| *s == snapshot)
        {
            return;
        }
        let Some(make) = self.livery_region_map() else {
            return;
        };
        if now {
            if let Some(map) = make() {
                self.doc_materials = Some((snapshot, Arc::new(map)));
            }
        } else if self.materials_job.is_none() {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(make());
            });
            self.materials_job = Some((snapshot, rx));
        }
    }

    /// Overlays that exist for what is on screen (the livery can bring its own materials).
    fn refresh_available(&mut self) {
        let mut available = Vec::new();
        if let Some(p) = &self.project
            && p.layers()
                .iter()
                .any(|l| l.has_pixels && lmueditor_core::compose::is_wire(l))
        {
            available.push(Overlay::Wire);
        }
        if let Some(p) = &self.pieces {
            available.push(Overlay::Pieces);
            if !p.region_layers.is_empty()
                || self.livery_materials().is_some()
                || self.doc.is_some()
            {
                available.push(Overlay::Materials);
            }
        }
        if !available.contains(&Overlay::Materials) {
            self.viewer.shown.materials = false;
        }
        self.viewer.available = available;
        // The materials overlay follows the livery: rebuild it when shown next.
        self.viewer.drop_overlay(Overlay::Materials);
    }

    /// Loads a livery in the background and shows it over the open template.
    fn open_livery(&mut self, path: PathBuf) {
        if self.loading.is_some() {
            // A template is on its way: the livery goes on top of it once it is open.
            self.livery_pending = Some(path);
            return;
        }
        let Some(project) = &self.project else {
            self.error = Some(texts::LIVERY_NEEDS_TEMPLATE.to_owned());
            return;
        };
        if self.livery_loading.is_some() {
            return;
        }
        self.error = None;
        let size = project.header.width;
        // A livery of the library keeps its image in its own folder.
        let import_into = self.doc.as_ref().map(|d| d.dir.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let path = match &import_into {
                Some(dir) => match library::import_livery(dir, &path) {
                    Ok(file) => dir.join(file),
                    Err(e) => {
                        let stamp = livery::stamp(&path);
                        let _ = tx.send((path, stamp, Err(e.to_string())));
                        return;
                    }
                },
                None => path,
            };
            let stamp = livery::stamp(&path);
            let result = Livery::load(&path, size).map_err(|e| e.to_string());
            let _ = tx.send((path, stamp, result));
        });
        self.livery_loading = Some(rx);
    }

    fn poll_livery(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.livery_loading else {
            return;
        };
        let Ok((path, stamp, result)) = rx.try_recv() else {
            return;
        };
        self.livery_loading = None;
        let shown = path.display().to_string();
        let loaded = match result {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(path = %shown, error = %e, "livery not loaded");
                self.split_pending = false;
                self.livery_keep_visibility = false;
                self.error = Some(texts::livery_error(&shown, &e));
                // Keep what is on screen, and do not retry until the file changes again.
                if let Some(l) = &mut self.livery
                    && l.path == path
                {
                    l.stamp = stamp;
                }
                return;
            }
        };
        let (Some(project), Some(composite)) = (&self.project, &self.composite) else {
            return;
        };
        // A reload keeps the livery shown or hidden as it was.
        let reloaded = self.livery.as_ref().filter(|l| l.path == path);
        let is_reload = reloaded.is_some();
        let visible = match reloaded {
            Some(l) => l.visible,
            None => !std::mem::take(&mut self.livery_start_hidden),
        };
        let image = Arc::new(loaded.image);
        let top = TopImage {
            image: image.clone(),
            pieces: self.pieces.clone(),
            visible,
        };
        // A new image (not the same one rebuilt): unless the livery already says which template
        // layers it shows, hide the template stickers the image leaves out, as its script did.
        let restored = std::mem::take(&mut self.livery_keep_visibility);
        let choices_saved = restored
            || self.doc.as_ref().is_some_and(|d| {
                (!d.project.shown_layers.is_empty() || !d.project.hidden_layers.is_empty())
                    && d.project
                        .livery
                        .as_deref()
                        .is_some_and(|f| d.dir.join(f) == path)
            });
        let mut hide = Vec::new();
        if let Ok(mut c) = composite.write() {
            if let Err(e) = c.set_top(&project.cache, Some(top)) {
                self.error = Some(e.to_string());
                return;
            }
            let tiles = c.image.all_tiles();
            self.viewer.update(ctx, &c.image, &tiles);
            if !is_reload && !choices_saved {
                hide = c.stickers_missing_from(&project.cache, &image);
            }
        }
        if !hide.is_empty() {
            let visible = self
                .composite
                .as_ref()
                .and_then(|c| c.read().ok())
                .map(|c| {
                    let mut v = c.visible.clone();
                    for &i in &hide {
                        v[i] = false;
                    }
                    v
                });
            if let Some(v) = visible {
                tracing::info!(layers = ?hide, "template stickers missing from the livery hidden");
                self.set_visibility(ctx, v);
                self.info = texts::stickers_hidden(hide.len());
            }
        }
        tracing::info!(path = %shown, region = loaded.region_path.is_some(), "livery shown");
        let mut initial = false;
        if let Some(doc) = &mut self.doc
            && let Ok(file) = path.strip_prefix(&doc.dir)
        {
            let file = file.to_string_lossy().into_owned();
            // A new image, or the same file rebuilt: the project and its thumbnail follow.
            if is_reload || doc.project.livery.as_deref() != Some(file.as_str()) {
                doc.project.livery = Some(file);
                doc.dirty = true;
            } else {
                // The livery's own image, shown as it opens (or as an undo brings it back): what
                // it hides of the template is not a change to undo.
                initial = true;
            }
        }
        self.livery = Some(OpenLivery {
            name: livery_name(&path),
            path,
            image,
            materials: loaded.materials.map(Arc::new),
            stamp,
            visible,
        });
        self.refresh_available();
        if initial
            && let Some(now) = self.snapshot()
            && let Some(doc) = &mut self.doc
        {
            doc.edit.start_from(now);
        }
        if std::mem::take(&mut self.split_pending) && self.doc.is_some() {
            self.split_base();
        }
    }

    fn set_livery_visible(&mut self, ctx: &egui::Context, visible: bool) {
        if let Some(doc) = &mut self.doc {
            doc.dirty = true;
            // The whole livery: its layers follow on the next frame.
            doc.shown = visible;
        }
        let (Some(project), Some(composite), Some(l)) =
            (&self.project, &self.composite, &mut self.livery)
        else {
            return;
        };
        l.visible = visible;
        if let Ok(mut c) = composite.write() {
            match c.set_top_visible(&project.cache, visible) {
                Ok(true) => {
                    let tiles = c.image.all_tiles();
                    self.viewer.update(ctx, &c.image, &tiles);
                }
                Ok(false) => {}
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        self.refresh_available();
    }

    fn close_livery(&mut self, ctx: &egui::Context) {
        if let (Some(project), Some(composite)) = (&self.project, &self.composite)
            && let Ok(mut c) = composite.write()
        {
            match c.set_top(&project.cache, None) {
                Ok(()) => {
                    let tiles = c.image.all_tiles();
                    self.viewer.update(ctx, &c.image, &tiles);
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        self.livery = None;
        if let Some(doc) = &mut self.doc {
            // The file stays in the folder; the livery just no longer shows it.
            doc.project.livery = None;
            doc.dirty = true;
        }
        self.refresh_available();
    }

    fn pick_livery(&mut self) {
        let mut dialog =
            rfd::FileDialog::new().add_filter(texts::DIALOG_FILTER_LIVERY, livery::EXTENSIONS);
        let start = self
            .livery
            .as_ref()
            .and_then(|l| l.path.parent().map(|p| p.to_path_buf()))
            .or_else(|| self.settings.game.liveries.clone())
            .filter(|d| d.is_dir());
        if let Some(dir) = start {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_livery(path);
        }
    }

    /// Once a second: reload the livery if its files changed (the script rebuilt it).
    fn watch_livery(&mut self) {
        let Some(l) = &self.livery else { return };
        if self.livery_loading.is_some()
            || self
                .livery_checked
                .is_some_and(|t| t.elapsed().as_secs_f32() < 1.0)
        {
            return;
        }
        self.livery_checked = Some(Instant::now());
        if livery::stamp(&l.path) != l.stamp {
            let path = l.path.clone();
            self.open_livery(path);
        }
    }

    /// Images pasted (Ctrl+V of an image, a screenshot): on the Claude tab, they go with the
    /// next message.
    fn handle_pasted_images(&mut self, ctx: &egui::Context) {
        let pasted: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::PasteImage(img) => Some(img.clone()),
                    _ => None,
                })
                .collect()
        });
        if pasted.is_empty() || self.tab != SideTab::Claude || self.project.is_none() {
            return;
        }
        for img in pasted {
            if let Err(e) = self.chat.attach_image(&img) {
                self.error = Some(texts::chat_attach_error(texts::PASTED_IMAGE, &e));
            }
        }
    }

    /// Files dropped on the window: a PSD opens as a template, an image as a livery.
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        // On the Logos tab, images go into the library.
        if self.tab == SideTab::Logos && !dropped.is_empty() {
            let category = self.logos.category.clone().unwrap_or_default();
            self.add_logos(&dropped, &category);
            return;
        }
        // On the Claude tab, images go with the next message.
        if self.tab == SideTab::Claude && self.project.is_some() && !dropped.is_empty() {
            self.chat.attach(dropped);
            return;
        }
        self.open_files(dropped);
    }

    /// Opens files given together: the template first, then the livery that goes on it.
    fn open_files(&mut self, paths: Vec<PathBuf>) {
        // A livery folder of the library, or its project file.
        let doc = paths.iter().find_map(|p| {
            if p.join(library::PROJECT_FILE).is_file() {
                Some(p.clone())
            } else if p.file_name().is_some_and(|n| n == library::PROJECT_FILE) {
                p.parent().map(Path::to_path_buf)
            } else {
                None
            }
        });
        if let Some(dir) = doc {
            self.open_doc(dir);
            // An image given with it is imported into the livery.
            if let Some(image) = paths.into_iter().find(|p| livery::is_livery_file(p)) {
                self.open_livery(image);
            }
            return;
        }
        let (liveries, templates): (Vec<_>, Vec<_>) =
            paths.into_iter().partition(|p| livery::is_livery_file(p));
        if let Some(path) = templates.into_iter().next() {
            self.open(path);
        }
        if let Some(path) = liveries.into_iter().next() {
            self.open_livery(path);
        }
    }

    /// The template's mesh layer: shown as the "Lignes" overlay, over everything, never in the
    /// texture.
    /// The mesh lines' opacity (read the first time it is asked).
    fn wire(&mut self) -> Option<Arc<Vec<u8>>> {
        if self.wire_alpha.is_none() {
            let (Some(project), Some(pieces)) = (&self.project, &self.pieces) else {
                return None;
            };
            let w = lmueditor_core::overlays::wire_alpha(&project.cache, pieces.size)
                .ok()
                .flatten()
                .map(Arc::new);
            self.wire_alpha = Some(w);
        }
        self.wire_alpha.clone().flatten()
    }

    fn wire_layer(&self) -> Option<usize> {
        self.project
            .as_ref()?
            .layers()
            .iter()
            .position(|l| l.has_pixels && lmueditor_core::compose::is_wire(l))
    }

    fn set_visibility(&mut self, ctx: &egui::Context, mut visible: Vec<bool>) {
        // The mesh asked in the texture (a saved choice) goes over everything instead.
        if let Some(w) = self.wire_layer()
            && let Some(v) = visible.get_mut(w)
        {
            if *v {
                self.viewer.shown.wire = true;
            }
            *v = false;
        }
        let (Some(p), Some(c)) = (&self.project, &self.composite) else {
            return;
        };
        let Ok(mut c) = c.write() else { return };
        match c.set_all_visible(&p.cache, visible) {
            Ok(Some(rect)) => {
                let tiles = c.image.tiles_in(rect);
                self.viewer.update(ctx, &c.image, &tiles);
                if let Some(doc) = &mut self.doc {
                    doc.dirty = true;
                }
            }
            Ok(None) => {}
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    // ------------------------------------------------------------------ livery layers

    // ------------------------------------------------------------------ drawing tools

    /// A click with the pen: a point; on the first point, the shape closed; on the last point
    /// (a double-click), the line finished.
    fn pen_click(&mut self, p: [f32; 2], ctx: &egui::Context) {
        // 8 screen points, in texels.
        let tol = 8.0 * ctx.pixels_per_point() / self.pixel_zoom.max(1e-3);
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= tol;
        let pts = self.paint.pen.get_or_insert_with(Vec::new);
        if pts.len() >= 3 && near(p, pts[0]) {
            self.finish_pen(true);
        } else if pts.last().is_some_and(|l| near(p, *l)) {
            self.finish_pen(false);
        } else {
            pts.push(p);
        }
    }

    /// Enter finishes the pen's line, Backspace takes its last point back, Escape drops it.
    fn pen_keys(&mut self, ctx: &egui::Context) {
        if self.paint.pen.is_none() || ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            self.finish_pen(false);
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.paint.pen = None;
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace))
            && let Some(pts) = &mut self.paint.pen
        {
            pts.pop();
            if pts.is_empty() {
                self.paint.pen = None;
            }
        }
    }

    /// The pen's line becomes a path layer (a shape when filled or closed).
    fn finish_pen(&mut self, closed: bool) {
        let Some(pts) = self.paint.pen.take() else {
            return;
        };
        if pts.len() < 2 {
            return;
        }
        let Ok((centre, rel)) = commands::path_points(&pts) else {
            return;
        };
        let fill = self.paint.pen_fill.then_some(self.paint.pen_fill_color);
        let name = if fill.is_some() {
            texts::SHAPE_NAME
        } else {
            texts::PATH_NAME
        };
        self.add_layer(
            EditLayer {
                id: 0,
                name: name.to_owned(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Path {
                    points: rel,
                    width: self.paint.pen_width,
                    colors: vec![self.paint.color],
                    smooth: self.paint.pen_smooth,
                    closed: closed || fill.is_some(),
                    place: edit::Placement {
                        x: centre[0],
                        y: centre[1],
                        rotation: 0.0,
                        clip: edit::Clip::Pieces,
                        sticker: false,
                        warp: Default::default(),
                    },
                    fill,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
    }

    /// The selected path's points dragged, added or removed in the view.
    fn handle_path_events(&mut self, events: Vec<viewer::PathEvent>) {
        use viewer::PathEvent as E;
        let Some(doc) = &mut self.doc else { return };
        let Some(l) = doc
            .project
            .layers
            .iter_mut()
            .find(|l| Some(l.id) == doc.edit.selected)
        else {
            return;
        };
        // Its corners dragged: its warp.
        if doc.edit.warping == Some(l.id) {
            for e in events {
                if let E::Move(i, t) = e {
                    edit::move_corner(l, &mut doc.edit.assets, i, [t.x, t.y]);
                }
            }
            return;
        }
        let (points, place) = match &mut l.kind {
            Kind::Path { points, place, .. } => (points, place),
            Kind::Text {
                curve: Some(c),
                place,
                ..
            } => (&mut c.points, place),
            _ => return,
        };
        // From the texture to the path's own frame: its centre, its turn.
        let (sin, cos) = place.rotation.to_radians().sin_cos();
        let to_rel = |t: Vec2| {
            let (dx, dy) = (t.x - place.x, t.y - place.y);
            [
                (dx * cos + dy * sin).round(),
                (-dx * sin + dy * cos).round(),
            ]
        };
        for e in events {
            match e {
                E::Move(i, t) => {
                    if let Some(p) = points.get_mut(i) {
                        *p = to_rel(t);
                    }
                }
                E::Insert(i, t) => {
                    let i = i.min(points.len());
                    points.insert(i, to_rel(t));
                }
                E::Remove(i) => {
                    if points.len() > 2 && i < points.len() {
                        points.remove(i);
                    }
                }
                E::Begin | E::End => {}
            }
        }
    }

    /// What the drawing tools did in the view.
    fn handle_paint(&mut self, ctx: &egui::Context, events: Vec<viewer::PaintEvent>) {
        use viewer::PaintEvent as E;
        if events.is_empty() {
            return;
        }
        let mods = ctx.input(|i| i.modifiers);
        ctx.request_repaint();
        for e in events {
            match e {
                E::Down(t) => {
                    let p = [t.x, t.y];
                    let combine = if mods.shift {
                        lmueditor_core::fill::Combine::Add
                    } else if mods.alt {
                        lmueditor_core::fill::Combine::Subtract
                    } else {
                        lmueditor_core::fill::Combine::Replace
                    };
                    if self.paint.tool == paint::Tool::Lasso {
                        self.paint.lasso = Some((vec![p], combine));
                    } else if self.paint.tool == paint::Tool::Wand {
                        if let Some(area) = self.bucket_area(p) {
                            self.set_selection(lmueditor_core::fill::combine(
                                self.paint.selection.as_ref(),
                                &area,
                                combine,
                            ));
                        }
                    } else if self.paint.tool == paint::Tool::Pen {
                        if self.doc.is_some() {
                            self.pen_click(p, ctx);
                        }
                    } else if self.paint.tool == paint::Tool::Annotate {
                        if self.doc.is_some() {
                            self.paint.note = Some(vec![p, p]);
                        }
                    } else if self.paint.tool == paint::Tool::Picker || mods.alt {
                        self.pick_color(p);
                    } else if self.doc.is_none() {
                        self.error = Some(texts::PAINT_NEEDS_LIVERY.to_owned());
                    } else if self.paint.tool == paint::Tool::Bucket {
                        self.bucket(p);
                    } else {
                        self.begin_stroke(p, mods.shift);
                    }
                }
                E::Drag(t) => {
                    if let Some((pts, _)) = &mut self.paint.lasso
                        && pts
                            .last()
                            .is_some_and(|l| (l[0] - t.x).hypot(l[1] - t.y) >= 1.0)
                    {
                        pts.push([t.x, t.y]);
                    }
                    self.extend_note([t.x, t.y], mods.shift);
                    self.extend_stroke([t.x, t.y], mods.shift);
                }
                E::Up(t) => {
                    if let Some((mut pts, combine)) = self.paint.lasso.take() {
                        pts.push([t.x, t.y]);
                        let size = self.pieces.as_ref().map_or(4096, |p| p.size);
                        match lmueditor_core::fill::polygon(&pts, size) {
                            Some(area) => self.set_selection(lmueditor_core::fill::combine(
                                self.paint.selection.as_ref(),
                                &area,
                                combine,
                            )),
                            // A click alone: nothing selected any more.
                            None if combine == lmueditor_core::fill::Combine::Replace => {
                                self.set_selection(None)
                            }
                            None => {}
                        }
                    }
                    self.extend_note([t.x, t.y], mods.shift);
                    self.end_note();
                    self.extend_stroke([t.x, t.y], mods.shift);
                    self.end_stroke();
                }
            }
        }
        self.stroke_preview();
    }

    fn pick_color(&mut self, p: [f32; 2]) {
        let Some(c) = &self.composite else { return };
        if let Some(px) = c
            .read()
            .ok()
            .and_then(|c| c.image.pixel(p[0].max(0.0) as u32, p[1].max(0.0) as u32))
        {
            self.paint.color = [px[0], px[1], px[2]];
        }
    }

    /// The selected layer, and whether it is a drawing (what the tools paint on).
    fn drawing_target(&mut self) -> (Option<EditLayer>, Option<EditLayer>) {
        let Some(doc) = &mut self.doc else {
            return (None, None);
        };
        let selected = doc
            .edit
            .selected
            .and_then(|id| doc.project.layers.iter().find(|l| l.id == id))
            .cloned();
        let target = selected
            .clone()
            .filter(|l| commands::is_drawing(l, &mut doc.edit.assets));
        (selected, target)
    }

    fn begin_stroke(&mut self, p: [f32; 2], shift: bool) {
        let Some((tip, size, erase)) = self.paint.tip() else {
            return;
        };
        let (selected, target) = self.drawing_target();
        if erase && target.is_none() {
            self.error = Some(texts::ERASER_NEEDS_DRAWING.to_owned());
            return;
        }
        let Some(pieces) = &self.pieces else { return };
        let piece = self
            .paint
            .in_piece
            .then(|| pieces.piece_at(p[0].max(0.0) as u32, p[1].max(0.0) as u32))
            .flatten();
        let (clip, layer_opacity) = target
            .as_ref()
            .and_then(|l| Some((l.placement()?.clip, l.opacity)))
            .unwrap_or((edit::Clip::Pieces, 1.0));
        let clip = match (clip, piece) {
            (edit::Clip::Pieces, Some(pc)) => edit::Clip::Piece(pc),
            (c, _) => c,
        };
        let mut cover = lmueditor_core::draw::Cover::default();
        let from = if shift {
            self.paint.last.unwrap_or(p)
        } else {
            p
        };
        cover.segment(from, p, size, tip, pieces.size);
        let ruler = self.paint.ruler;
        self.paint.stroke = Some(paint::PaintStroke {
            target: target.map(|l| l.id),
            above: selected.map(|l| l.id),
            cover,
            start: if ruler { from } else { p },
            ruler,
            last: p,
            piece,
            erase,
            tip,
            size,
            clip,
            layer_opacity,
        });
    }

    fn extend_stroke(&mut self, p: [f32; 2], shift: bool) {
        let (Some(st), Some(pieces)) = (&mut self.paint.stroke, &self.pieces) else {
            return;
        };
        if st.ruler {
            // A straight line from where it began: drawn again as the pointer moves.
            let p = if shift { paint::snap(st.start, p) } else { p };
            if st.last != p {
                st.cover = lmueditor_core::draw::Cover::default();
                st.cover.segment(st.start, p, st.size, st.tip, pieces.size);
                st.last = p;
            }
        } else if st.last != p {
            st.cover.segment(st.last, p, st.size, st.tip, pieces.size);
            st.last = p;
        }
    }

    /// The annotation being drawn follows the pointer: a straight line from where it began,
    /// or (by hand) a point every texel or so.
    fn extend_note(&mut self, p: [f32; 2], shift: bool) {
        let freehand = self.paint.note_freehand;
        let Some(note) = &mut self.paint.note else {
            return;
        };
        if freehand {
            let last = note[note.len() - 1];
            if (p[0] - last[0]).hypot(p[1] - last[1]) >= 1.0 {
                note.push(p);
            }
        } else {
            let start = note[0];
            note.truncate(1);
            note.push(if shift { paint::snap(start, p) } else { p });
        }
    }

    /// Makes the generator's variants of `brief`, each a concept folder (the first shown), in
    /// place of the last ones not kept. One undo step.
    fn generate_livery(&mut self, brief: &lmueditor_core::generate::Brief) {
        let Some(pieces) = self.pieces.clone() else {
            self.error = Some(texts::GEN_NO_PIECES.to_owned());
            return;
        };
        let variants = lmueditor_core::generate::generate(
            brief,
            generator::VARIANTS,
            &pieces,
            self.profile.as_ref().map(|p| &p.profile),
        );
        self.record_now();
        let Some(doc) = &mut self.doc else { return };
        let (layers, all) = (&mut doc.project.layers, &mut doc.project.folders);
        // The last variants not kept go: these replace them.
        let gone: Vec<u32> = all
            .iter()
            .filter(|f| f.concept && self.generator.made.contains(&f.id))
            .flat_map(|f| f.layers.iter().copied())
            .collect();
        layers.retain(|l| !gone.contains(&l.id));
        all.retain(|f| !(f.concept && self.generator.made.contains(&f.id)));
        // Over the livery's base colours (they would cover it), under all the rest.
        let mut at = layers
            .iter()
            .rposition(|l| {
                l.visible
                    && matches!(
                        l.kind,
                        Kind::Fill {
                            piece: None,
                            area: None,
                            ..
                        }
                    )
            })
            .map_or(0, |i| i + 1);
        let mut id = edit::next_id(layers);
        self.generator.made.clear();
        for (i, v) in variants.into_iter().enumerate() {
            let folder = folders::next_id(all);
            let mut members = Vec::new();
            for mut l in v.layers {
                l.id = id;
                id += 1;
                members.push(l.id);
                layers.insert(at, l);
                at += 1;
            }
            all.push(folders::Folder {
                id: folder,
                name: v.name,
                visible: i == 0,
                layers: members,
                concept: true,
            });
            self.generator.made.push(folder);
        }
        // One concept shown, of all of them (Claude's too).
        if let Some(&first) = self.generator.made.first() {
            folders::show_concept(all, first);
        }
        doc.edit.selected = None;
        doc.dirty = true;
        doc.shown = true;
        self.tab = SideTab::Livery;
        self.info = texts::generated(self.generator.made.len());
        self.record_now();
    }

    /// Looks at a concept (the others hidden), or keeps it as the livery.
    fn handle_concept(&mut self, action: assist::ConceptAction) {
        use assist::ConceptAction as A;
        if action == A::None {
            return;
        }
        // A step of its own: Ctrl+Z brings the other concepts back.
        self.record_now();
        let Some(doc) = &mut self.doc else { return };
        match action {
            A::None => {}
            A::Show(id) => folders::show_concept(&mut doc.project.folders, id),
            A::Keep(id) => {
                folders::keep_concept(&mut doc.project.layers, &mut doc.project.folders, id);
                // Kept: the generator's next variants go next to it, not in its place.
                self.generator.made.clear();
                if doc
                    .edit
                    .selected
                    .is_some_and(|s| !doc.project.layers.iter().any(|l| l.id == s))
                {
                    doc.edit.selected = None;
                }
            }
        }
        doc.dirty = true;
    }

    /// The remark looked at: the layer it is about is selected.
    fn select_remark(&mut self, id: u32) -> Option<[f32; 2]> {
        let doc = self.doc.as_mut()?;
        let r = doc.project.remarks.iter().find(|r| r.id == id)?;
        if let Some(l) = r
            .layer
            .filter(|l| doc.project.layers.iter().any(|x| x.id == *l))
        {
            doc.edit.selected = Some(l);
            doc.edit.picking = None;
        }
        Some(r.at)
    }

    /// The review's list: go to a remark, tick one off, or clear them.
    fn handle_review(&mut self, action: assist::ReviewAction) {
        use assist::ReviewAction as A;
        match action {
            A::None => {}
            A::Show(id) => {
                if let Some(at) = self.select_remark(id) {
                    self.viewer
                        .frame_point(at[0].max(0.0) as u32, at[1].max(0.0) as u32);
                }
            }
            A::Done(id) => {
                if let Some(doc) = &mut self.doc {
                    doc.project.remarks.retain(|r| r.id != id);
                    doc.dirty = true;
                }
            }
            A::Clear => {
                if let Some(doc) = &mut self.doc {
                    doc.project.remarks.clear();
                    doc.dirty = true;
                }
            }
        }
    }

    /// The annotation drawn goes with the livery's (Claude sees it).
    fn end_note(&mut self) {
        let Some(note) = self.paint.note.take() else {
            return;
        };
        let Some(doc) = &mut self.doc else { return };
        let points = lmueditor_core::annotations::simplify(&note, 0.75);
        let points = if points.len() == 2 && points[0] == points[1] {
            vec![points[0]]
        } else {
            points
        };
        let id = lmueditor_core::annotations::next_id(&doc.project.annotations);
        doc.project
            .annotations
            .push(lmueditor_core::annotations::Annotation { id, points });
        doc.dirty = true;
    }

    /// The stroke goes into its drawing layer.
    fn end_stroke(&mut self) {
        let Some(mut st) = self.paint.stroke.take() else {
            return;
        };
        if let (Some(pc), Some(pieces)) = (st.piece, &self.pieces) {
            let n = pieces.size as i32;
            st.cover.keep(|x, y| {
                x >= 0 && y >= 0 && x < n && y < n && pieces.labels[(y * n + x) as usize] == pc
            });
        }
        if let Some(sel) = &self.paint.selection {
            st.cover
                .weight(|x, y| lmueditor_core::fill::at(sel, x, y) as f32 / 255.0);
        }
        self.paint.last = Some(st.last);
        let op = lmueditor_core::draw::Op {
            shape: st.cover.to_shape(),
            color: self.paint.color,
            opacity: if st.erase { 1.0 } else { self.paint.opacity },
            antialias: false,
            erase: st.erase,
        };
        self.commit_drawing(&[op], st.target);
    }

    /// Fills the area clicked, within the selection.
    fn bucket(&mut self, p: [f32; 2]) {
        let Some(mut area) = self.bucket_area(p) else {
            return;
        };
        if self.paint.soft_bucket
            && let Some(pieces) = &self.pieces
        {
            area = lmueditor_core::fill::soften(pieces, &area);
        }
        if let Some(sel) = &self.paint.selection {
            let r = area.0;
            let w = (r[2] - r[0]) as usize;
            for (i, c) in area.1.iter_mut().enumerate() {
                let (x, y) = (r[0] + (i % w) as i32, r[1] + (i / w) as i32);
                *c = (*c as u32 * lmueditor_core::fill::at(sel, x, y) as u32 / 255) as u8;
            }
        }
        let (rect, cover) = area;
        let (_, target) = self.drawing_target();
        let op = lmueditor_core::draw::Op {
            shape: lmueditor_core::draw::Shape::Mask { rect, cover },
            color: self.paint.color,
            opacity: self.paint.opacity,
            antialias: false,
            erase: false,
        };
        self.paint.last = Some(p);
        self.commit_drawing(&[op], target.map(|l| l.id));
    }

    /// The area the bucket or the magic wand takes from `p` (an error shown when none).
    fn bucket_area(&mut self, p: [f32; 2]) -> Option<lmueditor_core::fill::Area> {
        let bounds = self.paint.bucket.bounds(self.paint.tolerance);
        let wire = match bounds {
            lmueditor_core::fill::Bounds::Wire { .. } => match self.wire() {
                Some(w) => Some(w),
                None => {
                    self.error = Some(texts::BUCKET_NO_WIRE.to_owned());
                    return None;
                }
            },
            _ => None,
        };
        let (Some(pieces), Some(composite)) = (&self.pieces, &self.composite) else {
            return None;
        };
        let area = {
            let shown = composite.read().ok();
            let color_at = |x: u32, y: u32| {
                shown
                    .as_ref()
                    .and_then(|c| c.image.pixel(x, y))
                    .unwrap_or_default()
            };
            lmueditor_core::fill::area(
                pieces,
                wire.as_deref().map(Vec::as_slice),
                &color_at,
                (p[0].max(0.0) as u32, p[1].max(0.0) as u32),
                bounds,
            )
        };
        if area.is_none() {
            self.error = Some(texts::BUCKET_OFF_PIECE.to_owned());
        }
        area
    }

    /// Puts the selection in place, and shows it.
    fn set_selection(&mut self, sel: Option<lmueditor_core::fill::Area>) {
        self.paint.selection = sel;
        self.paint.selection_gen += 1;
    }

    /// Fill, erase, copy the selection, or forget it.
    fn selection_action(&mut self, a: paint::SelectionAction) {
        use paint::SelectionAction as A;
        let Some(sel) = self.paint.selection.clone() else {
            return;
        };
        match a {
            A::Clear => self.set_selection(None),
            A::Fill | A::Erase => {
                let (_, target) = self.drawing_target();
                if a == A::Erase && target.is_none() {
                    self.error = Some(texts::ERASER_NEEDS_DRAWING.to_owned());
                    return;
                }
                let op = lmueditor_core::draw::Op {
                    shape: lmueditor_core::draw::Shape::Mask {
                        rect: sel.0,
                        cover: sel.1,
                    },
                    color: self.paint.color,
                    opacity: if a == A::Erase {
                        1.0
                    } else {
                        self.paint.opacity
                    },
                    antialias: false,
                    erase: a == A::Erase,
                };
                self.commit_drawing(&[op], target.map(|l| l.id));
            }
            A::Copy => {
                let (Some(composite), Some(doc), Some(pieces)) =
                    (&self.composite, &mut self.doc, &self.pieces)
                else {
                    return;
                };
                let (r, cover) = &sel;
                let (w, h) = ((r[2] - r[0]) as u32, (r[3] - r[1]) as u32);
                let mut img = image::RgbaImage::new(w, h);
                if let Ok(c) = composite.read() {
                    for (x, y, p) in img.enumerate_pixels_mut() {
                        let a = cover[(y * w + x) as usize];
                        if a == 0 {
                            continue;
                        }
                        let px = c
                            .image
                            .pixel(r[0] as u32 + x, r[1] as u32 + y)
                            .unwrap_or_default();
                        *p = image::Rgba([px[0], px[1], px[2], a]);
                    }
                }
                let mut t = commands::Target {
                    dir: &doc.dir,
                    pieces,
                    assets: &mut doc.edit.assets,
                    fonts: &self.fonts,
                    profile: self.profile.as_ref().map(|p| &p.profile),
                    wire: None,
                    color_at: None,
                    selection: None,
                };
                let canvas = lmueditor_core::draw::Canvas {
                    origin: [r[0], r[1]],
                    image: img,
                };
                match commands::save_drawing(canvas, None, Some(texts::SEL_COPY_NAME), None, &mut t)
                {
                    Ok(layer) => self.add_layer(layer, false),
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    /// Draws on the drawing layer `target`, or on a new one above the selected layer.
    fn commit_drawing(&mut self, ops: &[lmueditor_core::draw::Op], target: Option<u32>) {
        let (Some(doc), Some(pieces)) = (&mut self.doc, &self.pieces) else {
            return;
        };
        let existing =
            target.and_then(|id| doc.project.layers.iter().find(|l| l.id == id).cloned());
        let mut t = commands::Target {
            dir: &doc.dir,
            pieces,
            assets: &mut doc.edit.assets,
            fonts: &self.fonts,
            profile: self.profile.as_ref().map(|p| &p.profile),
            wire: None,
            color_at: None,
            selection: None,
        };
        let drawn = commands::draw_on(
            ops,
            existing.as_ref(),
            existing.is_none().then_some(texts::DRAWING_NAME),
            None,
            &mut t,
        );
        match (drawn, existing) {
            (Ok(layer), Some(_)) => {
                if let Some(l) = doc.project.layers.iter_mut().find(|l| l.id == layer.id) {
                    *l = layer;
                }
            }
            (Ok(layer), None) => self.add_layer(layer, false),
            // All of it erased: the layer goes.
            (Err(e), Some(l)) if e == commands::EMPTY_DRAWING => {
                doc.project.layers.retain(|x| x.id != l.id);
                doc.edit.selected = None;
            }
            (Err(e), None) if e == commands::EMPTY_DRAWING => {}
            (Err(e), _) => self.error = Some(e),
        }
        if let Some(doc) = &mut self.doc {
            doc.edit.set_preview(None);
            doc.shown = true;
        }
    }

    /// The stroke being painted, on screen before it goes into its layer.
    fn stroke_preview(&mut self) {
        let (Some(doc), Some(pieces)) = (&mut self.doc, &self.pieces) else {
            return;
        };
        let Some(st) = &self.paint.stroke else {
            doc.edit.set_preview(None);
            return;
        };
        let r = st.cover.rect;
        let (w, h) = ((r[2] - r[0]).max(0) as u32, (r[3] - r[1]).max(0) as u32);
        if w == 0 || h == 0 {
            return;
        }
        // Within the selection.
        let mut st_cover = st.cover.clone();
        if let Some(sel) = &self.paint.selection {
            st_cover.weight(|x, y| lmueditor_core::fill::at(sel, x, y) as f32 / 255.0);
        }
        let st_cover = &st_cover;
        let preview = if !st.erase {
            let c = self.paint.color;
            let mut px = Vec::with_capacity(st.cover.data.len() * 4);
            for v in &st_cover.data {
                px.extend_from_slice(&[c[0], c[1], c[2], (v * 255.0).round() as u8]);
            }
            let raster = edit::placed_raster(
                (r[0], r[1], w, h, px),
                st.clip,
                self.paint.opacity * st.layer_opacity,
                pieces,
            );
            editing::Preview::Over {
                after: st.target.or(st.above),
                raster: Arc::new(raster),
            }
        } else {
            let Some(id) = st.target else { return };
            let Some(layer) = doc.project.layers.iter().find(|l| l.id == id) else {
                return;
            };
            let Ok(mut canvas) = commands::canvas_of(layer, &mut doc.edit.assets) else {
                return;
            };
            let mut cover = st_cover.clone();
            if let Some(pc) = st.piece {
                let n = pieces.size as i32;
                cover.keep(|x, y| {
                    x >= 0 && y >= 0 && x < n && y < n && pieces.labels[(y * n + x) as usize] == pc
                });
            }
            canvas.draw(
                &[lmueditor_core::draw::Op {
                    shape: cover.to_shape(),
                    color: [0, 0, 0],
                    opacity: 1.0,
                    antialias: false,
                    erase: true,
                }],
                pieces.size,
            );
            let (cw, ch) = canvas.image.dimensions();
            let clip = layer.placement().map_or(edit::Clip::Pieces, |p| p.clip);
            let raster = edit::placed_raster(
                (
                    canvas.origin[0],
                    canvas.origin[1],
                    cw,
                    ch,
                    canvas.image.into_raw(),
                ),
                clip,
                layer.opacity,
                pieces,
            );
            editing::Preview::Replace {
                id,
                raster: Arc::new(raster),
            }
        };
        doc.edit.set_preview(Some(preview));
    }

    /// Sends changed layers to the composite and re-uploads what they touched.
    fn sync_edits(&mut self, ctx: &egui::Context) {
        let (Some(doc), Some(project), Some(composite), Some(pieces)) =
            (&mut self.doc, &self.project, &self.composite, &self.pieces)
        else {
            return;
        };
        // A hidden folder hides its layers.
        let drawn = folders::drawn(&doc.project.layers, &doc.project.folders);
        match doc.edit.sync(
            &drawn,
            doc.shown,
            pieces,
            self.profile.as_ref().map(|p| &p.profile),
            &project.cache,
            composite,
        ) {
            Ok(Some(rect)) => {
                if let Ok(c) = composite.read() {
                    self.viewer.update_rect(ctx, &c.image, rect);
                }
            }
            Ok(None) => {}
            Err(e) => self.error = Some(e),
        }
    }

    /// Adds a layer above the selected one (else on top) and selects it.
    fn add_layer(&mut self, mut layer: EditLayer, at_bottom: bool) {
        let Some(doc) = &mut self.doc else { return };
        let layers = &mut doc.project.layers;
        layer.id = edit::next_id(layers);
        let at = if at_bottom {
            0
        } else {
            doc.edit
                .selected
                .and_then(|id| layers.iter().position(|l| l.id == id))
                .map_or(layers.len(), |i| i + 1)
        };
        // Above a layer of a folder: in that folder.
        let folder = doc
            .edit
            .selected
            .filter(|_| !at_bottom)
            .and_then(|id| folders::folder_of(&doc.project.folders, id))
            .map(|f| f.id);
        folders::put(&mut doc.project.folders, layer.id, folder);
        doc.edit.selected = Some(layer.id);
        layers.insert(at, layer);
        doc.dirty = true;
        doc.shown = true;
        self.tab = SideTab::Livery;
    }

    /// Piece a new image or text goes on: the selected piece, else the one of the selected
    /// layer (a fill, or a logo limited to a piece).
    fn target_piece(&self) -> Option<u16> {
        self.selected.or_else(|| {
            let doc = self.doc.as_ref()?;
            let l = doc
                .project
                .layers
                .iter()
                .find(|l| Some(l.id) == doc.edit.selected)?;
            match &l.kind {
                Kind::Fill { piece, .. } => *piece,
                Kind::Border { piece, .. } => Some(*piece),
                Kind::Zone { place, .. }
                | Kind::Path { place, .. }
                | Kind::Image { place, .. }
                | Kind::Text { place, .. } => match place.clip {
                    edit::Clip::Piece(id) => Some(id),
                    edit::Clip::Pieces => None,
                },
            }
        })
    }

    fn piece_name(&self, id: u16) -> String {
        info_panel::piece_name(self.profile.as_ref().map(|p| &p.profile), id)
            .unwrap_or_else(|| texts::UNNAMED_PIECE.to_owned())
    }

    fn add_fill(&mut self) {
        let piece = self.selected;
        let name = match piece {
            Some(id) => texts::fill_name(&self.piece_name(id)),
            None => texts::BASE_COLOR.to_owned(),
        };
        let layer = EditLayer {
            id: 0,
            name,
            visible: true,
            opacity: 1.0,
            kind: Kind::Fill {
                color: [200, 32, 44],
                piece,
                area: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        };
        // The base colour goes under everything else.
        self.add_layer(layer, piece.is_none());
    }

    /// The template's carbon of a piece becomes paint: an invisible fill of it set to paint.
    fn remove_carbon(&mut self, piece: u16) {
        let name = texts::no_carbon_name(
            &info_panel::piece_name(self.profile.as_ref().map(|p| &p.profile), piece)
                .unwrap_or_else(|| texts::piece_number(piece)),
        );
        self.add_layer(
            EditLayer {
                id: 0,
                name,
                visible: true,
                opacity: 1.0,
                kind: Kind::Fill {
                    color: [0, 0, 0],
                    piece: Some(piece),
                    area: None,
                },
                material: Some(lmueditor_core::pieces::Material::Paint),
                mirror: None,
                material_only: true,
                style: Default::default(),
            },
            false,
        );
    }

    /// A line all round a piece's edge, just inside it: one path layer, cut by the piece.
    fn trace_edge(&mut self, piece: u16) {
        const WIDTH: f32 = 12.0;
        let Some(pieces) = &self.pieces else { return };
        let Some((abs, closed)) = pieces.edge_line(piece, None, false, WIDTH / 2.0, 16.0) else {
            return;
        };
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &abs {
            (x0, y0, x1, y1) = (x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1]));
        }
        let c = [((x0 + x1) / 2.0).round(), ((y0 + y1) / 2.0).round()];
        let name = texts::path_name(&self.piece_name(piece));
        self.add_layer(
            EditLayer {
                id: 0,
                name,
                visible: true,
                opacity: 1.0,
                kind: Kind::Path {
                    points: abs.iter().map(|p| [p[0] - c[0], p[1] - c[1]]).collect(),
                    width: WIDTH,
                    colors: vec![[245, 245, 245]],
                    smooth: true,
                    closed,
                    fill: None,
                    place: edit::Placement {
                        x: c[0],
                        y: c[1],
                        rotation: 0.0,
                        clip: edit::Clip::Piece(piece),
                        sticker: false,
                        warp: Default::default(),
                    },
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
    }

    /// A carbon eraser: an invisible zone set to paint, on the selected piece (else in view).
    fn add_eraser(&mut self) {
        let target = self.target_piece();
        let Some(pieces) = &self.pieces else { return };
        let (mut place, room) = editing::spot(pieces, target, self.viewer.visible_texture_rect());
        place.sticker = false;
        self.add_layer(
            EditLayer {
                id: 0,
                name: texts::ERASER_NAME.to_owned(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Zone {
                    color: [235, 64, 52],
                    width: (room * 0.5).round(),
                    height: (room * 0.3).round(),
                    shape: edit::ZoneShape::Rectangle,
                    edge: None,
                    place,
                },
                material: Some(lmueditor_core::pieces::Material::Paint),
                mirror: None,
                material_only: true,
                style: Default::default(),
            },
            false,
        );
        // Its effect shows in the materials view.
        self.viewer.shown.materials = true;
    }

    /// A border of the selected piece (or of the selected layer's): one white band along all
    /// its edges, to set.
    fn add_border(&mut self) {
        let Some(piece) = self.target_piece() else {
            self.error = Some(texts::BORDER_NEEDS_PIECE.to_owned());
            return;
        };
        self.add_layer(
            EditLayer {
                id: 0,
                name: texts::BORDER_NAME.to_owned(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Border {
                    piece,
                    bands: vec![lmueditor_core::border::Band {
                        width: 8.0,
                        color: [245, 245, 245],
                    }],
                    edges: lmueditor_core::border::Edges::All,
                    area: None,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
    }

    /// A rectangle, an ellipse, or a band along the car (on its axis, with pinstripes, as
    /// the skill's centre stripe).
    fn add_zone(&mut self, kind: livery_panel::ZoneKind) {
        use livery_panel::ZoneKind as Z;
        let target = self.target_piece();
        let Some(pieces) = &self.pieces else { return };
        let (mut place, room) = editing::spot(pieces, target, self.viewer.visible_texture_rect());
        place.sticker = false;
        let (name, width, height, shape, edge) = match kind {
            Z::Rectangle => (
                texts::ZONE_NAME,
                (room * 0.8).round(),
                (room * 0.3).round(),
                edit::ZoneShape::Rectangle,
                None,
            ),
            Z::Ellipse => (
                texts::ELLIPSE_NAME,
                (room * 0.5).round(),
                (room * 0.5).round(),
                edit::ZoneShape::Ellipse,
                None,
            ),
            Z::Band => {
                // On the mirror axis: the car's centre line.
                place.y = pieces.axis2 as f32 / 2.0;
                (
                    texts::BAND_NAME,
                    pieces.size as f32,
                    330.0,
                    edit::ZoneShape::Rectangle,
                    Some(edit::Edge {
                        width: 42.0,
                        gap: 18.0,
                        color: [200, 24, 38],
                    }),
                )
            }
        };
        let color = if kind == Z::Band {
            [242, 242, 240]
        } else {
            [20, 20, 22]
        };
        self.add_layer(
            EditLayer {
                id: 0,
                name: name.to_owned(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Zone {
                    color,
                    width,
                    height,
                    shape,
                    edge,
                    place,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
    }

    fn add_image(&mut self) {
        if self.doc.is_none() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                texts::DIALOG_FILTER_IMAGE,
                &["png", "svg", "jpg", "jpeg", "tga", "bmp"],
            )
            .pick_file()
        else {
            return;
        };
        self.add_image_file(&path);
    }

    /// What the Logos tab asked for.
    fn handle_logo_action(&mut self, action: logos_panel::LogoAction) {
        use logos_panel::LogoAction as A;
        let dir = self.settings.logos_dir();
        match action {
            A::None => {}
            A::Place(path) => self.add_image_file(&path),
            A::Add(category) => {
                let exts: Vec<&str> = lmueditor_core::logos::EXTENSIONS.to_vec();
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter(texts::DIALOG_FILTER_IMAGE, &exts)
                    .pick_files()
                {
                    self.add_logos(&files, &category);
                }
            }
            A::NewCategory(name) => {
                let folder = dir.join(library::safe_name(&name));
                if let Err(e) = std::fs::create_dir_all(&folder) {
                    self.error = Some(texts::library_error(&e.to_string()));
                }
                self.logos.refresh();
            }
            A::Delete(path) => {
                if let Err(e) = trash::delete(&path) {
                    self.error = Some(texts::library_error(&e.to_string()));
                }
                self.logos.selected = None;
                self.logos.refresh();
            }
            A::OpenFolder => {
                let _ = std::fs::create_dir_all(&dir);
                home::reveal(&dir);
            }
        }
    }

    /// Copies image files into the logo library.
    fn add_logos(&mut self, files: &[PathBuf], category: &str) {
        let dir = self.settings.logos_dir();
        let mut added = 0;
        for f in files {
            match lmueditor_core::logos::add(&dir, f, category, None) {
                Ok(l) => {
                    added += 1;
                    self.logos.selected = Some(l.path);
                }
                Err(e) => self.error = Some(texts::library_error(&e.to_string())),
            }
        }
        if added > 0 {
            self.info = texts::logos_added(added);
        }
        self.logos.refresh();
    }

    /// An image layer of a file (copied into the livery), on the selected piece.
    fn add_image_file(&mut self, path: &Path) {
        let target = self.target_piece();
        let (Some(doc), Some(pieces)) = (&mut self.doc, &self.pieces) else {
            return;
        };
        let file = match library::import_source(&doc.dir, path) {
            Ok(f) => f,
            Err(e) => {
                self.error = Some(texts::library_error(&e.to_string()));
                return;
            }
        };
        let img = match doc.edit.assets.image(&file) {
            Ok(i) => i,
            Err(e) => {
                self.error = Some(texts::layer_error(&e.to_string()));
                return;
            }
        };
        let (place, room) = editing::spot(pieces, target, self.viewer.visible_texture_rect());
        let width = (img.width() as f32).min(room).round();
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| texts::ADD_IMAGE.to_owned());
        self.add_layer(
            EditLayer {
                id: 0,
                name,
                visible: true,
                opacity: 1.0,
                kind: Kind::Image {
                    file,
                    width,
                    place,
                    remove_background: false,
                    recolor: None,
                    outline: None,
                    shadow: None,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
    }

    fn add_text(&mut self) {
        let target = self.target_piece();
        let Some(pieces) = &self.pieces else { return };
        let (place, room) = editing::spot(pieces, target, self.viewer.visible_texture_rect());
        let font = self.fonts.first().map_or("arialbd.ttf", |f| f.1).to_owned();
        self.add_layer(
            EditLayer {
                id: 0,
                name: texts::NEW_TEXT.to_owned(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Text {
                    text: texts::NEW_TEXT.to_owned(),
                    font,
                    size: (room / 4.0).clamp(24.0, 160.0).round(),
                    color: [245, 245, 245],
                    place,
                    outline: None,
                    shadow: None,
                    curve: None,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
    }

    fn handle_livery_action(&mut self, ctx: &egui::Context, action: livery_panel::LiveryAction) {
        use livery_panel::LiveryAction as A;
        let layer_change = !matches!(
            action,
            A::None | A::ImportBase | A::RemoveBase | A::SplitBase | A::Generate
        );
        match action {
            A::None => {}
            A::Select(id) => {
                if let Some(doc) = &mut self.doc {
                    doc.edit.selected = Some(id);
                    doc.edit.picking = None;
                }
            }
            A::Duplicate(id) | A::Delete(id) => {
                let delete = matches!(action, A::Delete(_));
                if let Some(doc) = &mut self.doc {
                    doc.edit.selected = Some(id);
                }
                self.handle_editor_action(if delete {
                    layer_editor::EditorAction::Delete
                } else {
                    layer_editor::EditorAction::Duplicate
                });
            }
            A::ToggleVisible(id) => {
                if let Some(l) = self
                    .doc
                    .as_mut()
                    .and_then(|d| d.project.layers.iter_mut().find(|l| l.id == id))
                {
                    l.visible = !l.visible;
                }
            }
            A::AddFill => self.add_fill(),
            A::AddZone(k) => self.add_zone(k),
            A::AddEraser => self.add_eraser(),
            A::AddBorder => self.add_border(),
            A::Move(id, to, folder) => {
                if let Some(doc) = &mut self.doc
                    && let Some(from) = doc.project.layers.iter().position(|l| l.id == id)
                {
                    let l = doc.project.layers.remove(from);
                    let to = if from < to { to - 1 } else { to };
                    doc.project
                        .layers
                        .insert(to.min(doc.project.layers.len()), l);
                    // Dropped among a folder's layers: in that folder; elsewhere: out of any.
                    folders::put(&mut doc.project.folders, id, folder);
                    doc.edit.selected = Some(id);
                }
            }
            A::NewFolder(layer) => {
                if let Some(doc) = &mut self.doc {
                    let id = folders::next_id(&doc.project.folders);
                    let name = texts::folder_name(id);
                    doc.project.folders.push(folders::Folder {
                        id,
                        name: name.clone(),
                        visible: true,
                        layers: Vec::new(),
                        concept: false,
                    });
                    if let Some(l) = layer {
                        folders::put(&mut doc.project.folders, l, Some(id));
                    }
                    // Named at once.
                    doc.edit.renaming = Some((id, name));
                    doc.dirty = true;
                }
            }
            A::ToggleFolder(id) => {
                if let Some(doc) = &mut self.doc
                    && let Some(f) = doc.project.folders.iter_mut().find(|f| f.id == id)
                {
                    f.visible = !f.visible;
                    // One concept at a time.
                    if f.visible && f.concept {
                        folders::show_concept(&mut doc.project.folders, id);
                    }
                    doc.dirty = true;
                }
            }
            A::RenameFolder(id, name) => {
                if let Some(doc) = &mut self.doc
                    && let Some(f) = doc.project.folders.iter_mut().find(|f| f.id == id)
                    && !name.is_empty()
                    && f.name != name
                {
                    f.name = name;
                    doc.dirty = true;
                }
            }
            A::DeleteFolder(id, with_layers) => {
                if let Some(doc) = &mut self.doc
                    && let Some(i) = doc.project.folders.iter().position(|f| f.id == id)
                {
                    let f = doc.project.folders.remove(i);
                    if with_layers {
                        doc.project.layers.retain(|l| !f.layers.contains(&l.id));
                        if doc.edit.selected.is_some_and(|s| f.layers.contains(&s)) {
                            doc.edit.selected = None;
                        }
                    }
                    doc.edit.closed.remove(&id);
                    doc.dirty = true;
                }
            }
            A::MoveFolder(id, to) => {
                if let Some(doc) = &mut self.doc {
                    folders::move_folder(&mut doc.project.layers, &doc.project.folders, id, to);
                    doc.dirty = true;
                }
            }
            A::PutInFolder(id, folder) => {
                if let Some(doc) = &mut self.doc {
                    folders::put_and_place(
                        &mut doc.project.layers,
                        &mut doc.project.folders,
                        id,
                        folder,
                    );
                    doc.dirty = true;
                }
            }
            A::AddImage => self.add_image(),
            A::AddText => self.add_text(),
            A::ImportBase => self.pick_livery(),
            A::RemoveBase => self.close_livery(ctx),
            A::SplitBase => self.split_base(),
            A::Generate => self.generator.open = true,
        }
        // A layer selected or added: the piece's highlight would hide its colours.
        if layer_change
            && self.selected.is_some()
            && self.doc.as_ref().is_some_and(|d| d.edit.selected.is_some())
        {
            self.select(ctx, None);
        }
    }

    fn handle_editor_action(&mut self, action: layer_editor::EditorAction) {
        use layer_editor::EditorAction as A;
        let profile = self.profile.as_ref().map(|p| &p.profile);
        // What the template draws over the livery: a layer grown to fit keeps off it.
        let covered = match (&action, &self.composite, &self.project) {
            (A::Fit, Some(c), Some(project)) => c.read().ok().map(|c| c.covered(project.layers())),
            _ => None,
        };
        if matches!(action, A::SaveToLogos) {
            let found = self.doc.as_ref().and_then(|doc| {
                let l = doc
                    .project
                    .layers
                    .iter()
                    .find(|l| Some(l.id) == doc.edit.selected)?;
                match &l.kind {
                    Kind::Image { file, .. } => Some((doc.dir.join(file), l.name.clone())),
                    _ => None,
                }
            });
            if let Some((path, name)) = found {
                let dir = self.settings.logos_dir();
                let category = self.logos.category.clone().unwrap_or_default();
                match lmueditor_core::logos::add(&dir, &path, &category, Some(&name)) {
                    Ok(l) => {
                        self.info = texts::logos_added(1);
                        self.logos.selected = Some(l.path);
                        self.logos.refresh();
                    }
                    Err(e) => self.error = Some(texts::library_error(&e.to_string())),
                }
            }
            return;
        }
        if matches!(action, A::Deselect) {
            if let Some(doc) = &mut self.doc {
                doc.edit.selected = None;
                doc.edit.picking = None;
            }
            return;
        }
        let Some(doc) = &mut self.doc else { return };
        let Some(id) = doc.edit.selected else { return };
        let layers = &mut doc.project.layers;
        let Some(i) = layers.iter().position(|l| l.id == id) else {
            return;
        };
        match action {
            A::None | A::Deselect | A::SaveToLogos => {}
            A::Center(across) => {
                if let (Some(pieces), Some(p)) = (&self.pieces, layers[i].placement_mut()) {
                    let piece = match p.clip {
                        edit::Clip::Piece(id) => Some(id),
                        edit::Clip::Pieces => {
                            pieces.piece_at(p.x.max(0.0) as u32, p.y.max(0.0) as u32)
                        }
                    };
                    if let Some(b) = piece.and_then(|id| pieces.piece(id)).map(|pc| pc.bbox) {
                        if across {
                            p.x = ((b[0] + b[2]) as f32 / 2.0).round();
                        } else {
                            p.y = ((b[1] + b[3]) as f32 / 2.0).round();
                        }
                    }
                }
            }
            A::OnAxis => {
                if let (Some(pieces), Some(p)) = (&self.pieces, layers[i].placement_mut()) {
                    p.y = pieces.axis2 as f32 / 2.0;
                }
            }
            A::Delete => {
                layers.remove(i);
                doc.edit.selected = None;
            }
            A::Duplicate => {
                let mut copy = layers[i].clone();
                copy.id = edit::next_id(layers);
                copy.name = texts::copy_name(&copy.name);
                if let Some(p) = copy.placement_mut() {
                    // Offset, so the copy is seen.
                    p.x += 24.0;
                    p.y += 24.0;
                }
                doc.edit.selected = Some(copy.id);
                // In the folder of the original.
                let folder = folders::folder_of(&doc.project.folders, layers[i].id).map(|f| f.id);
                folders::put(&mut doc.project.folders, copy.id, folder);
                layers.insert(i + 1, copy);
            }
            A::Fit => {
                let Some(pieces) = &self.pieces else { return };
                match fit::largest(
                    &layers[i],
                    pieces,
                    covered.as_deref(),
                    fit::MARGIN,
                    &mut doc.edit.assets,
                ) {
                    Ok(l) => layers[i] = l,
                    Err(e) => self.error = Some(texts::fit_error(&e)),
                }
            }
            A::DetachMirror => {
                let Some(pieces) = &self.pieces else { return };
                let Some(mut copy) = layers[i].mirror_copy(pieces, profile) else {
                    return;
                };
                copy.id = edit::next_id(layers);
                copy.name = texts::other_side_name(&copy.name);
                layers[i].mirror = None;
                doc.edit.selected = Some(copy.id);
                layers.insert(i + 1, copy);
            }
            A::Pick(pick) => {
                doc.edit.picking = (doc.edit.picking != Some(pick)).then_some(pick);
            }
            A::ToggleWarp => {
                let id = layers[i].id;
                doc.edit.warping = (doc.edit.warping != Some(id)).then_some(id);
                // The corners are dragged with the selection tool.
                if doc.edit.warping.is_some() {
                    self.paint.tool = paint::Tool::Select;
                }
            }
            A::FollowPath(path) => {
                // The text takes the path's place and its points; the path stays as it is.
                let line = layers
                    .iter()
                    .find(|l| l.id == path)
                    .and_then(|l| match &l.kind {
                        Kind::Path {
                            points,
                            smooth,
                            place,
                            ..
                        } => Some((points.clone(), *smooth, *place)),
                        _ => None,
                    });
                if let (
                    Some((points, smooth, at)),
                    Kind::Text {
                        curve, place, size, ..
                    },
                ) = (line, &mut layers[i].kind)
                {
                    place.x = at.x;
                    place.y = at.y;
                    place.rotation = at.rotation;
                    // Just above the line: the letters stand on it.
                    let offset = curve.as_ref().map_or(*size * 0.6, |c| c.offset);
                    *curve = Some(edit::Curve {
                        bend: 0.0,
                        points,
                        smooth,
                        offset,
                    });
                }
            }
        }
    }

    /// A click on the texture while editing: the picked piece, or the layer under it.
    /// Returns true when the click was used.
    fn click_livery(&mut self, x: u32, y: u32) -> bool {
        let (Some(doc), Some(pieces)) = (&mut self.doc, &self.pieces) else {
            return false;
        };
        if let Some(pick) = doc.edit.picking.take() {
            let piece = pieces.piece_at(x, y);
            let (editing::Pick::Fill(id) | editing::Pick::Clip(id)) = pick;
            if let (Some(piece), Some(l)) =
                (piece, doc.project.layers.iter_mut().find(|l| l.id == id))
            {
                match (&mut l.kind, pick) {
                    (Kind::Fill { piece: p, .. }, editing::Pick::Fill(_)) => *p = Some(piece),
                    (Kind::Border { piece: p, area, .. }, editing::Pick::Fill(_)) => {
                        *p = piece;
                        *area = None;
                    }
                    (
                        Kind::Zone { place, .. }
                        | Kind::Image { place, .. }
                        | Kind::Text { place, .. },
                        _,
                    ) => {
                        place.clip = edit::Clip::Piece(piece);
                    }
                    _ => {}
                }
            }
            return true;
        }
        if !doc.shown {
            return false;
        }
        match doc.edit.hit(&doc.project.layers, x, y, pieces) {
            Some(id) => {
                doc.edit.selected = Some(id);
                true
            }
            None => {
                doc.edit.selected = None;
                false
            }
        }
    }

    /// Ctrl+C / Ctrl+V of a layer, through the clipboard: between liveries, even of
    /// another car (its image is copied into the other livery's sources).
    fn copy_paste(&mut self, ctx: &egui::Context) {
        let Some(doc) = &mut self.doc else { return };
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (copy, paste) = ctx.input(|i| {
            let mut paste = None;
            let mut copy = false;
            for e in &i.events {
                match e {
                    egui::Event::Copy => copy = true,
                    egui::Event::Paste(t) => paste = Some(t.clone()),
                    _ => {}
                }
            }
            (copy, paste)
        });
        if copy
            && let Some(l) = doc
                .edit
                .selected
                .and_then(|id| doc.project.layers.iter().find(|l| l.id == id))
        {
            let clip = serde_json::json!({ "lmueditor_layer": l, "dir": doc.dir });
            ctx.copy_text(clip.to_string());
        }
        let Some(text) = paste else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        let Some(Ok(mut layer)) = v
            .get("lmueditor_layer")
            .map(|l| serde_json::from_value::<EditLayer>(l.clone()))
        else {
            return;
        };
        let from_dir = v.get("dir").and_then(|d| d.as_str()).map(PathBuf::from);
        if let (Kind::Image { file, .. }, Some(from)) = (&mut layer.kind, &from_dir)
            && *from != doc.dir
        {
            match library::import_source(&doc.dir, &from.join(&*file)) {
                Ok(f) => *file = f,
                Err(e) => {
                    self.error = Some(texts::library_error(&e.to_string()));
                    return;
                }
            }
        }
        // A piece number means something only on the same car.
        if from_dir.as_ref().and_then(|d| d.parent()) != doc.dir.parent() {
            match &mut layer.kind {
                Kind::Fill { piece, area, .. } => {
                    *piece = None;
                    *area = None;
                }
                Kind::Border { .. } => {
                    self.error = Some(texts::BORDER_OTHER_CAR.to_owned());
                    return;
                }
                Kind::Zone { place, .. }
                | Kind::Path { place, .. }
                | Kind::Image { place, .. }
                | Kind::Text { place, .. } => {
                    place.clip = edit::Clip::Pieces;
                }
            }
        } else if from_dir.as_ref() == Some(&doc.dir)
            && let Some(p) = layer.placement_mut()
        {
            // Pasted in the same livery: offset, so the copy is seen.
            p.x += 24.0;
            p.y += 24.0;
        }
        self.add_layer(layer, false);
    }

    /// Keys of the livery editor: undo, redo, delete, duplicate, nudge.
    fn livery_keys(&mut self, ctx: &egui::Context) {
        self.copy_paste(ctx);
        if self.doc.is_none() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let shift_cmd = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undo_redo(ctx, false);
        }
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                || i.consume_key(shift_cmd, egui::Key::Z)
        }) {
            self.undo_redo(ctx, true);
        }
        let Some(doc) = &mut self.doc else { return };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if doc.edit.picking.is_some() {
                doc.edit.picking = None;
            } else {
                doc.edit.selected = None;
            }
        }
        let Some(id) = doc.edit.selected else { return };
        if self.selected_pin.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
            self.handle_editor_action(layer_editor::EditorAction::Delete);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D)) {
            self.handle_editor_action(layer_editor::EditorAction::Duplicate);
            return;
        }
        let Some(doc) = &mut self.doc else { return };
        let (dx, dy, step) = ctx.input(|i| {
            let step = if i.modifiers.shift { 10.0 } else { 1.0 };
            let k = |key| i.key_pressed(key) as i32 as f32;
            (
                k(egui::Key::ArrowRight) - k(egui::Key::ArrowLeft),
                k(egui::Key::ArrowDown) - k(egui::Key::ArrowUp),
                step,
            )
        });
        if (dx, dy) != (0.0, 0.0)
            && let Some(p) = doc
                .project
                .layers
                .iter_mut()
                .find(|l| l.id == id)
                .and_then(|l| l.placement_mut())
        {
            p.x += dx * step;
            p.y += dy * step;
        }
    }

    /// Writes customskin.tga and customskin_region.tga into the livery's folder.
    /// The livery as an undo would bring it back.
    fn snapshot(&self) -> Option<editing::Snapshot> {
        let doc = self.doc.as_ref()?;
        let template = self.composite.as_ref()?.read().ok()?.visible.clone();
        Some(editing::Snapshot {
            layers: doc.project.layers.clone(),
            folders: doc.project.folders.clone(),
            base: doc.project.livery.clone(),
            template,
            annotations: doc.project.annotations.clone(),
        })
    }

    /// Records the livery for undo now: a change made for the user is a step of its own.
    fn record_now(&mut self) {
        if let Some(now) = self.snapshot()
            && let Some(doc) = &mut self.doc
        {
            doc.edit.record(&now, true);
        }
    }

    /// Ctrl+Z (or Ctrl+Y with `redo`): the layers, the base image and the template layers shown
    /// come back as they were.
    fn undo_redo(&mut self, ctx: &egui::Context, redo: bool) {
        let Some(now) = self.snapshot() else { return };
        let Some(doc) = &mut self.doc else { return };
        let target = if redo {
            doc.edit.redo(now)
        } else {
            doc.edit.undo(now)
        };
        let Some(s) = target else { return };
        doc.project.layers = s.layers;
        doc.project.folders = s.folders;
        doc.project.annotations = s.annotations;
        doc.dirty = true;
        if doc.project.livery != s.base {
            doc.project.livery = s.base.clone();
            match s.base.map(|f| doc.dir.join(f)) {
                Some(path) => {
                    self.livery_keep_visibility = true;
                    self.open_livery(path);
                }
                None => self.close_livery(ctx),
            }
        }
        let shown = self
            .composite
            .as_ref()
            .and_then(|c| c.read().ok().map(|c| c.visible.clone()));
        if shown.is_some_and(|v| v != s.template) {
            self.set_visibility(ctx, s.template);
        }
    }

    /// Cuts the base image into layers in the background: a fill per piece colour, an image
    /// per logo or mark (see `decompose`). Claude's calls waiting for it get the answer.
    fn split_base(&mut self) {
        if self.split_job.is_some() {
            return;
        }
        let ready = (|| {
            let doc = self.doc.as_ref()?;
            let livery = self.livery.as_ref()?;
            let project = self.project.as_ref()?;
            let pieces = self.pieces.clone()?;
            let excluded = self
                .composite
                .as_ref()?
                .read()
                .ok()?
                .template_over(project.layers(), decompose::TEMPLATE_ALPHA);
            let prof = self.profile.as_ref().map(|p| &p.profile);
            let names: std::collections::HashMap<u16, String> = pieces
                .pieces
                .iter()
                .map(|p| {
                    let name = info_panel::piece_name(prof, p.id)
                        .unwrap_or_else(|| texts::piece_number(p.id));
                    (p.id, name)
                })
                .collect();
            Some((
                doc.dir.clone(),
                livery.image.clone(),
                livery.materials.clone(),
                pieces,
                excluded,
                names,
            ))
        })();
        let profile = self.profile.as_ref().map(|p| p.profile.clone());
        let Some((dir, image, materials, pieces, excluded, names)) = ready else {
            let e = texts::SPLIT_NEEDS_BASE.to_owned();
            for reply in self.split_replies.drain(..) {
                let _ = reply.send(Err(e.clone()));
            }
            self.error = Some(e);
            return;
        };
        self.error = None;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let plan = decompose::analyse(
                &image,
                materials.as_deref().map(|m| m.as_slice()),
                &pieces,
                &excluded,
            );
            let piece = |id: u16| {
                names
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| texts::piece_number(id))
            };
            let result = plan
                .write_layers(&dir, &|n| match n {
                    Naming::Base => texts::BASE_COLOR.to_owned(),
                    Naming::Fill(id) => texts::fill_name(&piece(id)),
                    Naming::Element(id, k) => texts::element_name(&piece(id), k),
                    Naming::WholePiece(id) => texts::whole_piece_name(&piece(id)),
                    Naming::Zone(id, k) => texts::zone_name(&piece(id), k),
                })
                .map(|mut layers| {
                    // A logo on both sides: one layer, its copy follows it.
                    let mut assets = edit::Assets::new(&dir);
                    let mirrored = decompose::fold_mirrors(
                        &mut layers,
                        &pieces,
                        profile.as_ref(),
                        &mut assets,
                    );
                    Split {
                        fills: plan.fills.len() + usize::from(plan.base.is_some()),
                        elements: plan.elements.len() - mirrored,
                        mirrored,
                        fidelity: plan.fidelity,
                        dir: dir.clone(),
                        layers,
                    }
                })
                .map_err(|e| e.to_string());
            tracing::info!(
                dir = %dir.display(),
                secs = t0.elapsed().as_secs_f32(),
                fidelity = plan.fidelity,
                "base image split into layers"
            );
            let _ = tx.send(result);
        });
        self.split_job = Some(rx);
    }

    fn poll_split(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.split_job else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let Ok(result) = rx.try_recv() else { return };
        self.split_job = None;
        // The split is one undo step: layers added and base image removed together.
        self.record_now();
        let result = result.and_then(|split| {
            let doc = self
                .doc
                .as_mut()
                .filter(|d| d.dir == split.dir)
                .ok_or_else(|| texts::SPLIT_LIVERY_CLOSED.to_owned())?;
            let mut layers = split.layers;
            for (id, l) in (edit::next_id(&doc.project.layers)..).zip(layers.iter_mut()) {
                l.id = id;
            }
            let answer = serde_json::json!({
                "added": layers.len(),
                "fills": split.fills,
                "elements": split.elements,
                "mirrored": split.mirrored,
                "fidelity": (split.fidelity * 10000.0).round() / 10000.0,
                "layers": layers.iter().map(|l| serde_json::json!({ "id": l.id, "name": l.name })).collect::<Vec<_>>(),
            });
            // Put away by kind: the colours, the plain shapes, the logos and marks.
            for (name, of_kind) in [
                (
                    texts::FOLDER_FLATS,
                    (|k: &Kind| matches!(k, Kind::Fill { .. })) as fn(&Kind) -> bool,
                ),
                (texts::FOLDER_ZONES, |k: &Kind| matches!(k, Kind::Zone { .. })),
                (texts::FOLDER_ELEMENTS, |k: &Kind| matches!(k, Kind::Image { .. })),
            ] {
                let members: Vec<u32> = layers
                    .iter()
                    .filter(|l| of_kind(&l.kind))
                    .map(|l| l.id)
                    .collect();
                if !members.is_empty() {
                    let id = folders::next_id(&doc.project.folders);
                    doc.project.folders.push(folders::Folder {
                        id,
                        name: name.to_owned(),
                        visible: true,
                        layers: members,
    concept: false,
                    });
                }
            }
            // Under the livery's own layers: they stay on top of what they were drawn on.
            doc.project.layers.splice(0..0, layers);
            doc.edit.selected = None;
            doc.dirty = true;
            doc.shown = true;
            Ok((
                answer,
                split.fills,
                split.elements,
                split.mirrored,
                split.fidelity,
            ))
        });
        for reply in self.split_replies.drain(..) {
            let _ = reply.send(result.as_ref().map(|r| r.0.clone()).map_err(Clone::clone));
        }
        match result {
            Ok((_, fills, elements, mirrored, fidelity)) => {
                // The layers now draw the livery: its image would stay under a moved logo.
                self.close_livery(ctx);
                self.record_now();
                self.tab = SideTab::Livery;
                self.info = texts::split_done(fills, elements, mirrored, fidelity);
            }
            Err(e) => self.error = Some(texts::split_error(&e)),
        }
    }

    fn export_doc(&mut self, to_game: bool) {
        if self.export_job.is_some() {
            return;
        }
        // Where the game reads the livery: asked for first if it is not set.
        let game_dir = match (to_game, &self.settings.game.liveries) {
            (false, _) => None,
            (true, Some(d)) => Some(d.clone()),
            (true, None) => {
                self.error = Some(texts::GAME_FOLDER_NEEDED.to_owned());
                self.settings_window.open = true;
                for reply in self.export_replies.drain(..) {
                    let _ = reply.send(Err(texts::GAME_FOLDER_NEEDED.to_owned()));
                }
                return;
            }
        };
        let last = self.settings.sent.clone();
        let name = self
            .doc
            .as_ref()
            .map(|d| d.project.name.clone())
            .unwrap_or_default();
        self.save_doc();
        let (Some(doc), Some(project), Some(composite), Some(pieces)) =
            (&self.doc, &self.project, &self.composite, &self.pieces)
        else {
            return;
        };
        let drawn = folders::drawn(&doc.project.layers, &doc.project.folders);
        let (rasters, uses) = doc.edit.rasters(&drawn);
        let Ok(c) = composite.read() else { return };
        let frozen = c.freeze().with_livery(rasters);
        drop(c);
        let cache = project.cache.clone();
        let pieces = pieces.clone();
        let base = self.livery.as_ref().and_then(|l| l.materials.clone());
        let default = default_visibility(project.layers());
        let dir = doc.dir.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let result = lmueditor_core::export::export(
                &dir,
                &frozen,
                &cache,
                &pieces,
                base.as_deref().map(|m| m.as_slice()),
                &default,
                &uses,
            )
            .map_err(|e| e.to_string())
            .and_then(|_| {
                tracing::info!(dir = %dir.display(), secs = t0.elapsed().as_secs_f32(), "livery exported");
                let sent = game_dir
                    .map(|g| {
                        lmueditor_core::export::send_to_game(&dir, &name, &g, last.as_ref())
                            .map_err(|e| texts::send_error(&e.to_string()))
                    })
                    .transpose()?;
                if let Some(s) = &sent {
                    tracing::info!(target = %s.target.display(), backup = ?s.backup, "livery sent to the game");
                }
                Ok(Exported {
                    dir: dir.clone(),
                    sent,
                })
            });
            let _ = tx.send(result);
        });
        self.export_job = Some(rx);
    }

    fn poll_export(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.export_job else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let Ok(result) = rx.try_recv() else { return };
        self.export_job = None;
        let answer = result.as_ref().map(|done| {
            let path = |f: &str| done.dir.join(f).display().to_string();
            serde_json::json!({
                "skin": path(lmueditor_core::export::SKIN_FILE),
                "region": path(lmueditor_core::export::REGION_FILE),
                "sent_to_game": done.sent.as_ref().map(|s| serde_json::json!({
                    "folder": s.target.display().to_string(),
                    "previous_livery_put_aside_in": s.backup.as_ref().map(|b| b.display().to_string()),
                })),
            })
        });
        for reply in self.export_replies.drain(..) {
            let _ = reply.send(answer.clone().map_err(Clone::clone));
        }
        match result {
            Ok(Exported {
                sent: Some(report), ..
            }) => {
                self.error = None;
                self.info = texts::sent(
                    &report.target.display().to_string(),
                    report
                        .backup
                        .as_ref()
                        .map(|b| b.display().to_string())
                        .as_deref(),
                );
                self.settings.sent = Some(report.sent);
                if let Err(e) = self.save_settings() {
                    tracing::warn!(error = %e, "settings not saved");
                }
            }
            Ok(Exported { dir, sent: None }) => {
                self.error = None;
                self.info = texts::exported(&dir.display().to_string());
            }
            Err(e) => self.error = Some(texts::export_error(&e)),
        }
    }

    /// Changes Claude asked for through MCP, done between two frames.
    fn handle_commands(&mut self, ctx: &egui::Context) {
        let commands = match self.shared.try_write() {
            Ok(mut s) => {
                if s.waker.is_none() {
                    let ctx = ctx.clone();
                    s.waker = Some(Arc::new(move || ctx.request_repaint()));
                }
                std::mem::take(&mut s.commands)
            }
            Err(_) => return,
        };
        if commands.is_empty() {
            return;
        }
        let mut replies = Vec::new();
        // What the user was doing is one undo step, each change of Claude another.
        self.record_now();
        for cmd in commands {
            tracing::info!(tool = %cmd.tool, "MCP command");
            if cmd.tool == "export" {
                if self.doc.is_none() {
                    let _ = cmd.reply.send(Err("no livery open".into()));
                    continue;
                }
                let to_game = cmd.args.get("to_game").and_then(|v| v.as_bool()) == Some(true);
                self.export_replies.push(cmd.reply);
                self.export_doc(to_game);
                continue;
            }
            if cmd.tool == "set_template_layers" {
                let result = self.set_template_layers(ctx, cmd.args);
                replies.push((cmd.reply, result));
                self.record_now();
                continue;
            }
            if cmd.tool == "split_base" {
                self.split_replies.push(cmd.reply);
                self.split_base();
                continue;
            }
            let result = self.run_command(&cmd.tool, cmd.args);
            replies.push((cmd.reply, result));
            self.record_now();
        }
        // Claude's next call must see the change: the shared state first, then the answers.
        // Its materials too (a render of them, a probe), as the export would write them.
        if self.doc.is_some() {
            self.sync_edits(ctx);
            self.refresh_doc_materials(true);
        }
        if let (Ok(mut shared), Some(doc)) = (self.shared.write(), &self.doc)
            && let Some(state) = shared.project.as_mut()
            && let Some(d) = state.document.as_mut()
        {
            d.layers = doc.project.layers.clone();
            if let Some((_, m)) = &self.doc_materials {
                state.livery_materials = Some(m.clone());
            }
        }
        for (reply, result) in replies {
            let _ = reply.send(result);
        }
    }

    /// Claude shows or hides template layers, as the eyes of the Layers tab do.
    fn set_template_layers(
        &mut self,
        ctx: &egui::Context,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let a: lmueditor_mcp::SetTemplateLayersArgs =
            serde_json::from_value(args).map_err(|e| e.to_string())?;
        let (Some(project), Some(composite)) = (&self.project, &self.composite) else {
            return Err("no template open".into());
        };
        let layers = project.layers();
        let mut visible = composite
            .read()
            .map_err(|_| "composite lock poisoned".to_owned())?
            .visible
            .clone();
        let changed = layers_panel::set_shown(layers, &mut visible, &a.layers, a.visible)?;
        let changed: Vec<_> = changed
            .into_iter()
            .map(|i| serde_json::json!({ "index": i, "name": layers[i].name }))
            .collect();
        self.set_visibility(ctx, visible);
        Ok(serde_json::json!({ "visible": a.visible, "changed": changed }))
    }

    fn run_command(
        &mut self,
        tool: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let view = self.viewer.visible_texture_rect();
        let covered = match (tool, &self.composite, &self.project) {
            ("fit_layer", Some(c), Some(project)) => {
                c.read().ok().map(|c| c.covered(project.layers()))
            }
            _ => None,
        };
        let wire = if tool == "draw" { self.wire() } else { None };
        let selection = self.paint.selection.clone();
        let composite = self.composite.clone();
        let shown = composite.as_ref().and_then(|c| c.read().ok());
        let color_at = |x: u32, y: u32| {
            shown
                .as_ref()
                .and_then(|c| c.image.pixel(x, y))
                .unwrap_or_default()
        };
        let (Some(doc), Some(pieces)) = (&mut self.doc, &self.pieces) else {
            return Err("no livery open".into());
        };
        let logos_dir = self.settings.logos_dir();
        let parse = |v: serde_json::Value| -> Result<lmueditor_mcp::LayerArgs, String> {
            let mut a: lmueditor_mcp::LayerArgs =
                serde_json::from_value(v).map_err(|e| e.to_string())?;
            commands::resolve_logo(&mut a, &logos_dir)?;
            Ok(a)
        };
        let mut target = commands::Target {
            dir: &doc.dir,
            pieces,
            assets: &mut doc.edit.assets,
            fonts: &self.fonts,
            profile: self.profile.as_ref().map(|p| &p.profile),
            wire: wire.as_deref().map(Vec::as_slice),
            color_at: Some(&color_at),
            selection: selection.as_ref(),
        };
        let layers = &mut doc.project.layers;
        let reply = |l: &EditLayer| serde_json::json!({ "id": l.id, "layer": l });
        match tool {
            "add_layer" | "fill_piece" => {
                let a = if tool == "fill_piece" {
                    let f: lmueditor_mcp::FillPieceArgs =
                        serde_json::from_value(args).map_err(|e| e.to_string())?;
                    lmueditor_mcp::LayerArgs {
                        kind: Some("fill".into()),
                        piece: Some(f.piece),
                        color: Some(f.color),
                        name: f.name,
                        ..Default::default()
                    }
                } else {
                    parse(args)?
                };
                let mut layer = commands::new_layer(&a, &mut target, view)?;
                if a.name.is_none()
                    && let Kind::Fill { piece, .. } = &layer.kind
                {
                    layer.name = match piece {
                        Some(id) => texts::fill_name(
                            &info_panel::piece_name(self.profile.as_ref().map(|p| &p.profile), *id)
                                .unwrap_or_else(|| texts::UNNAMED_PIECE.to_owned()),
                        ),
                        None => texts::BASE_COLOR.to_owned(),
                    };
                }
                layer.id = edit::next_id(layers);
                let at = match a.above {
                    Some(id) => {
                        layers
                            .iter()
                            .position(|l| l.id == id)
                            .ok_or(format!("no layer {id}"))?
                            + 1
                    }
                    None if matches!(layer.kind, Kind::Fill { piece: None, .. }) => 0,
                    None => layers.len(),
                };
                let out = reply(&layer);
                let id = layer.id;
                doc.edit.selected = Some(id);
                layers.insert(at, layer);
                doc.shown = true;
                if let Some(name) = &a.folder {
                    put_in_named_folder(&mut doc.project.folders, id, name);
                }
                Ok(out)
            }
            "update_layer" => {
                let mut u: lmueditor_mcp::UpdateLayerArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                commands::resolve_logo(&mut u.fields, &logos_dir)?;
                let i = layers
                    .iter()
                    .position(|l| l.id == u.id)
                    .ok_or(format!("no layer {}", u.id))?;
                let mut layer = layers[i].clone();
                commands::apply(&mut layer, &u.fields, &mut target)?;
                let out = reply(&layer);
                layers[i] = layer;
                if let Some(name) = &u.fields.folder {
                    put_in_named_folder(&mut doc.project.folders, u.id, name);
                }
                Ok(out)
            }
            "draw" => {
                let a: lmueditor_mcp::DrawArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                let i = match a.layer {
                    Some(id) => Some(
                        layers
                            .iter()
                            .position(|l| l.id == id)
                            .ok_or(format!("no layer {id}"))?,
                    ),
                    None => None,
                };
                let mut layer = commands::draw(&a, i.map(|i| &layers[i]), &mut target)?;
                let id = match i {
                    Some(i) => {
                        layers[i] = layer.clone();
                        layer.id
                    }
                    None => {
                        layer.id = edit::next_id(layers);
                        let at = match a.above {
                            Some(id) => {
                                layers
                                    .iter()
                                    .position(|l| l.id == id)
                                    .ok_or(format!("no layer {id}"))?
                                    + 1
                            }
                            None => layers.len(),
                        };
                        layers.insert(at, layer.clone());
                        if let Some(name) = &a.folder {
                            put_in_named_folder(&mut doc.project.folders, layer.id, name);
                        }
                        layer.id
                    }
                };
                doc.edit.selected = Some(id);
                doc.shown = true;
                let (w, h) = match &layer.kind {
                    Kind::Image { file, .. } => doc
                        .edit
                        .assets
                        .image(file)
                        .map(|i| (i.width(), i.height()))
                        .unwrap_or_default(),
                    _ => (0, 0),
                };
                let (x, y) = layer.placement().map_or((0.0, 0.0), |p| (p.x, p.y));
                let x0 = (x - w as f32 / 2.0).round() as i32;
                let y0 = (y - h as f32 / 2.0).round() as i32;
                Ok(serde_json::json!({
                    "id": id,
                    "layer": layer,
                    "box": [x0, y0, x0 + w as i32, y0 + h as i32],
                }))
            }
            "remove_annotations" => {
                let r: lmueditor_mcp::RemoveAnnotationsArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                let before = doc.project.annotations.len();
                match &r.ids {
                    Some(ids) => doc.project.annotations.retain(|a| !ids.contains(&a.id)),
                    None => doc.project.annotations.clear(),
                }
                doc.dirty = true;
                Ok(serde_json::json!({
                    "removed": before - doc.project.annotations.len(),
                    "left": doc.project.annotations.iter().map(|a| a.id).collect::<Vec<_>>(),
                }))
            }
            "add_remarks" => {
                let r: lmueditor_mcp::AddRemarksArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                let list = &mut doc.project.remarks;
                if r.replace == Some(true) {
                    list.clear();
                }
                let (mut added, mut skipped) = (Vec::new(), 0);
                for x in &r.remarks {
                    let layer = x.layer.filter(|id| layers.iter().any(|l| l.id == *id));
                    let title = x.title.as_deref().unwrap_or("");
                    match lmueditor_core::remarks::add(
                        list,
                        [x.x, x.y],
                        title,
                        &x.text,
                        layer,
                        pieces.size,
                    ) {
                        Some(id) => added.push(id),
                        None => skipped += 1,
                    }
                }
                doc.dirty = true;
                self.review.opened(added.first().copied());
                Ok(serde_json::json!({
                    "added": added,
                    "skipped": skipped,
                    "remarks": doc.project.remarks.len(),
                }))
            }
            "remove_remarks" => {
                let r: lmueditor_mcp::RemoveRemarksArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                let before = doc.project.remarks.len();
                match &r.ids {
                    Some(ids) => doc.project.remarks.retain(|x| !ids.contains(&x.id)),
                    None => doc.project.remarks.clear(),
                }
                doc.dirty = true;
                Ok(serde_json::json!({
                    "removed": before - doc.project.remarks.len(),
                    "left": doc.project.remarks.iter().map(|x| x.id).collect::<Vec<_>>(),
                }))
            }
            "folder" => {
                let f: lmueditor_mcp::FolderArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                folder_command(&f, layers, &mut doc.project.folders)?;
                Ok(serde_json::json!({ "folders": doc.project.folders }))
            }
            "remove_layer" => {
                let r: lmueditor_mcp::LayerIdArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                let i = layers
                    .iter()
                    .position(|l| l.id == r.id)
                    .ok_or(format!("no layer {}", r.id))?;
                let removed = layers.remove(i);
                if doc.edit.selected == Some(removed.id) {
                    doc.edit.selected = None;
                }
                Ok(serde_json::json!({ "removed": removed.id }))
            }
            "fit_layer" => {
                let f: lmueditor_mcp::FitLayerArgs =
                    serde_json::from_value(args).map_err(|e| e.to_string())?;
                let i = layers
                    .iter()
                    .position(|l| l.id == f.id)
                    .ok_or(format!("no layer {}", f.id))?;
                let margin = f.margin.unwrap_or(fit::MARGIN).clamp(0.0, 200.0);
                let layer = fit::largest(
                    &layers[i],
                    pieces,
                    covered.as_deref(),
                    margin,
                    target.assets,
                )
                .map_err(|e| e.to_string())?;
                let out = reply(&layer);
                layers[i] = layer;
                Ok(out)
            }
            other => Err(format!("unknown command {other}")),
        }
    }

    /// Copies what the user is pointing at into the state read by Claude. Skipped for a frame
    /// if a tool is reading (render_region), so the UI never waits for it.
    fn sync_shared(&mut self) {
        let Ok(mut shared) = self.shared.try_write() else {
            return;
        };
        let logos = Some(self.settings.logos_dir());
        if shared.logos_dir != logos {
            shared.logos_dir = logos;
        }
        let Some(state) = shared.project.as_mut() else {
            return;
        };
        state.selection = self.selected;
        let shown = self.livery.as_ref().filter(|l| l.visible);
        state.livery = shown.map(|l| l.path.clone());
        state.livery_materials = match &self.doc {
            // A livery of the library: what its export writes (layers' materials included).
            Some(_) => self
                .doc_materials
                .as_ref()
                .map(|(_, m)| m.clone())
                .or_else(|| shown.and_then(|l| l.materials.clone())),
            None => shown.and_then(|l| l.materials.clone()),
        };
        state.view =
            self.viewer
                .visible_texture_rect()
                .map(|[x0, y0, x1, y1]| lmueditor_mcp::View {
                    x0,
                    y0,
                    x1,
                    y1,
                    zoom: self.pixel_zoom,
                });
        if let Some(p) = &self.pins
            && state.pins != p.pins
        {
            state.pins = p.pins.clone();
        }
        let document = self.doc.as_ref().map(|d| lmueditor_mcp::Document {
            name: d.project.name.clone(),
            dir: d.dir.clone(),
            layers: d.project.layers.clone(),
            folders: d.project.folders.clone(),
            annotations: d.project.annotations.clone(),
            remarks: d.project.remarks.clone(),
        });
        if state.document != document {
            state.document = document;
        }
    }

    fn save_pins(&mut self) {
        if let Some(doc) = &mut self.doc {
            // The pins of a livery are saved with it.
            doc.dirty = true;
            return;
        }
        if let Some(p) = &self.pins
            && let Err(e) = p.save()
        {
            tracing::warn!(error = %e, "pins not saved");
            self.error = Some(texts::pins_error(&e.to_string()));
        }
    }

    fn delete_pin(&mut self, id: &str) {
        if let Some(p) = &mut self.pins {
            p.remove(id);
        }
        if self.selected_pin.as_deref() == Some(id) {
            self.selected_pin = None;
        }
        if self.editing_pin.as_ref().is_some_and(|e| e.id == id) {
            self.editing_pin = None;
        }
        self.save_pins();
    }

    fn piece_at(&self, x: u32, y: u32) -> Option<u16> {
        self.pieces.as_ref().and_then(|p| p.piece_at(x, y))
    }

    fn handle_pin_events(&mut self, events: Vec<viewer::PinEvent>) {
        for event in events {
            match event {
                viewer::PinEvent::Add(x, y) => {
                    let piece = self.piece_at(x, y);
                    if let Some(p) = &mut self.pins {
                        let id = p.add(x, y, piece, "");
                        tracing::debug!(%id, x, y, ?piece, "pin added");
                        self.selected_pin = Some(id.clone());
                        self.editing_pin = Some(pins_panel::Editing::new(id, String::new(), true));
                        self.save_pins();
                    }
                }
                viewer::PinEvent::Clicked(id) => {
                    let text = self
                        .pins
                        .as_ref()
                        .and_then(|p| p.get(&id))
                        .map(|p| p.comment.clone())
                        .unwrap_or_default();
                    self.selected_pin = Some(id.clone());
                    self.editing_pin = Some(pins_panel::Editing::new(id, text, false));
                }
                viewer::PinEvent::Moved(id, x, y) => {
                    let piece = self.piece_at(x, y);
                    if let Some(p) = &mut self.pins {
                        p.move_to(&id, x, y, piece);
                    }
                    self.selected_pin = Some(id);
                }
                viewer::PinEvent::Dropped(id) => {
                    tracing::debug!(%id, "pin moved");
                    self.save_pins();
                }
            }
        }
    }

    /// Comment popup of the pin being edited.
    fn pin_popup(&mut self, ctx: &egui::Context) {
        let Some(editing) = &mut self.editing_pin else {
            return;
        };
        let Some(pin) = self.pins.as_ref().and_then(|p| p.get(&editing.id)).cloned() else {
            self.editing_pin = None;
            return;
        };
        let at = self.viewer.screen_pos(pin.x, pin.y) - Vec2::new(0.0, 16.0);
        let prof = self.profile.as_ref().map(|lp| &lp.profile);
        match pins_panel::popup(ctx, at, editing, pin.piece, prof) {
            pins_panel::PopupResult::Open => {}
            pins_panel::PopupResult::Commit(text) => {
                if let Some(p) = self.pins.as_mut().and_then(|p| p.get_mut(&pin.id)) {
                    p.comment = text.trim().to_owned();
                }
                self.editing_pin = None;
                self.save_pins();
            }
            pins_panel::PopupResult::Cancel => {
                let remove = editing.new && pin.comment.is_empty();
                self.editing_pin = None;
                if remove {
                    self.delete_pin(&pin.id);
                }
            }
            pins_panel::PopupResult::Delete => self.delete_pin(&pin.id),
        }
    }

    /// Selects a piece (or nothing) and highlights it.
    fn select(&mut self, ctx: &egui::Context, id: Option<u16>) {
        self.selected = id;
        let items = match (&self.pieces, id) {
            (Some(p), Some(id)) => overlays::highlight(p, id, theme::SELECTION_RGB)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        self.viewer.set_highlights(ctx, items);
    }

    /// Builds the overlays that were switched on and are not uploaded yet.
    fn build_overlays(&mut self, ctx: &egui::Context) {
        for o in [Overlay::Wire, Overlay::Materials, Overlay::Pieces] {
            if !self.viewer.shown.get(o) || self.viewer.has_overlay(o) {
                continue;
            }
            let t0 = Instant::now();
            let pyramid = match (o, &self.project, &self.pieces) {
                (Overlay::Wire, Some(project), _) => {
                    match overlays::wire(&project.cache, project.header.width) {
                        Ok(p) => p,
                        Err(e) => {
                            self.error = Some(e.to_string());
                            None
                        }
                    }
                }
                (Overlay::Materials, _, Some(p)) => {
                    self.materials_of = self.snapshot();
                    Some(match self.materials_map() {
                        Some(map) => overlays::materials_from(p, &map),
                        None => overlays::materials(p),
                    })
                }
                (Overlay::Pieces, _, Some(p)) => Some(overlays::piece_outlines(p)),
                _ => None,
            };
            match pyramid {
                Some(p) => {
                    self.viewer.set_overlay(ctx, o, &p);
                    tracing::debug!(overlay = ?o, elapsed = ?t0.elapsed(), "overlay built");
                }
                None => match o {
                    Overlay::Wire => self.viewer.shown.wire = false,
                    Overlay::Materials => self.viewer.shown.materials = false,
                    Overlay::Pieces => self.viewer.shown.pieces = false,
                },
            }
        }
    }

    // ------------------------------------------------------------------ toolbar

    /// How much of the toolbar fits in the window: 0 = every label, 1 = view toggles as
    /// icons, 2 = every control as an icon and no tag next to the name.
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let mut go_home = false;
        let mut save = false;
        let mut export = false;
        let mut send = false;
        let mut share_it = false;
        let mut open_action: Option<actions_window::Tab> = None;
        let (mut undo, mut redo) = (false, false);
        // A step of the history clicked: so many undos (> 0) or redos (< 0).
        let mut history_jump: Option<i64> = None;
        let mut open_template = false;
        // The name shown: the livery of the library (with its car), else the template.
        let (icon, name, mut tags, clickable) = match (&self.doc, &self.project) {
            (Some(doc), _) => {
                let t = doc.project.template_entry();
                let tags = std::iter::once(doc.project.car.clone())
                    .chain(t.tags)
                    .collect();
                (theme::icon::BRUSH, doc.project.name.clone(), tags, false)
            }
            (None, Some(p)) => {
                let (name, tags) = templates_panel::TemplatesPanel::describe(&p.psd_path);
                (theme::icon::CAR, name, tags, true)
            }
            (None, None) => (
                theme::icon::CAR,
                texts::APP_NAME.to_owned(),
                Vec::new(),
                false,
            ),
        };
        let subtitle = tags.join(" · ");
        tags.clear();
        let dirty = self.doc.as_ref().is_some_and(|d| d.dirty);
        let hidden = self.doc.as_ref().is_some_and(|d| !d.shown);
        let mut edit_action = layer_editor::EditorAction::None;
        let mut layer_action = livery_panel::LiveryAction::None;
        let mut deselect = false;
        let mut history_open = false;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // The app's mark, then (a livery or a template open) the way home.
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            theme::paint_logo(ui, mark);
            ui.add_space(4.0);
            if self.project.is_some() {
                go_home = widgets::icon_button(ui, theme::icon::HOME, texts::HOME).clicked();
                ui.add_space(4.0);
            }
            // ---- Fichier
            let file = menu_title(ui, texts::MORE_MENU);
            egui::Popup::menu(&file).show(|ui| {
                ui.set_width(270.0);
                if self.project.is_some() && menu_item(ui, texts::MENU_HOME, "", true) {
                    go_home = true;
                }
                if menu_item(ui, texts::MENU_OPEN_TEMPLATE, "Ctrl+O", true) {
                    self.browser_open = self.project.is_some();
                    if self.project.is_none() {
                        open_template = true;
                    }
                }
                if let Some(doc) = &self.doc {
                    ui.separator();
                    if menu_item(ui, texts::SAVE, "Ctrl+S", doc.dirty) {
                        save = true;
                    }
                    let busy = self.export_job.is_some();
                    if menu_item(ui, texts::EXPORT_ONLY, "", !busy) {
                        export = true;
                    }
                    if menu_item(ui, texts::SEND_TO_GAME, "", !busy) {
                        send = true;
                    }
                    if menu_item(ui, texts::SHARE, "", true) {
                        share_it = true;
                    }
                    if menu_item(ui, texts::OPEN_DOC_FOLDER, "", true) {
                        home::reveal(&doc.dir);
                    }
                }
                ui.separator();
                if menu_item(ui, texts::MENU_SETTINGS_LONG, "", true) {
                    self.settings_window.open = true;
                }
                if menu_item(
                    ui,
                    texts::MENU_CHECK_UPDATES,
                    updater::CURRENT,
                    !self.updater.busy(),
                ) {
                    self.updater.check(true);
                }
            });
            // ---- Édition
            if let Some(doc) = &self.doc {
                let edit = menu_title(ui, texts::MENU_EDIT);
                let (can_undo, can_redo) = (doc.edit.can_undo(), doc.edit.can_redo());
                let layer = doc.edit.selected.is_some();
                let selection = self.paint.selection.is_some();
                egui::Popup::menu(&edit).show(|ui| {
                    ui.set_width(250.0);
                    if menu_item(ui, texts::MENU_UNDO, "Ctrl+Z", can_undo) {
                        undo = true;
                    }
                    if menu_item(ui, texts::MENU_REDO, "Ctrl+Y", can_redo) {
                        redo = true;
                    }
                    if menu_item(ui, texts::HISTORY, "", can_undo || can_redo) {
                        history_open = true;
                    }
                    ui.separator();
                    if menu_item(ui, texts::SEL_CLEAR, "Échap", layer || selection) {
                        deselect = true;
                    }
                });
            }
            // ---- Calque: everything that can be added, and the selected layer.
            if let Some(doc) = &self.doc {
                let layer = doc.edit.selected.is_some();
                let m = menu_title(ui, texts::MENU_LAYER);
                egui::Popup::menu(&m).show(|ui| {
                    ui.set_width(250.0);
                    use livery_panel::{LiveryAction as A, ZoneKind as Z};
                    for (label, a) in [
                        (texts::ADD_FILL, A::AddFill),
                        (texts::ADD_ZONE, A::AddZone(Z::Rectangle)),
                        (texts::ADD_ELLIPSE, A::AddZone(Z::Ellipse)),
                        (texts::ADD_BAND, A::AddZone(Z::Band)),
                        (texts::ADD_BORDER, A::AddBorder),
                        (texts::ADD_IMAGE, A::AddImage),
                        (texts::ADD_TEXT, A::AddText),
                        (texts::ADD_ERASER, A::AddEraser),
                    ] {
                        if menu_item(ui, &texts::menu_add(label), "", true) {
                            layer_action = a;
                        }
                    }
                    ui.separator();
                    if menu_item(ui, texts::MENU_GENERATE, "", true) {
                        layer_action = A::Generate;
                    }
                    ui.separator();
                    if menu_item(ui, texts::MENU_DUPLICATE, "Ctrl+D", layer) {
                        edit_action = layer_editor::EditorAction::Duplicate;
                    }
                    if menu_item(ui, texts::MENU_DELETE, "Suppr", layer) {
                        edit_action = layer_editor::EditorAction::Delete;
                    }
                });
            }
            // ---- Actions: what is done again and again, in one click, without Claude.
            if self.doc.is_some() {
                let m = menu_title(ui, texts::MENU_ACTIONS);
                egui::Popup::menu(&m).show(|ui| {
                    ui.set_width(250.0);
                    use actions_window::Tab;
                    for (label, tab) in [
                        (texts::ACTION_RECOLOR_MENU, Tab::Recolor),
                        (texts::ACTION_BORDER_MENU, Tab::Border),
                        (texts::ACTION_NUMBER_MENU, Tab::Number),
                        (texts::ACTION_SPONSORS_MENU, Tab::Sponsors),
                    ] {
                        if menu_item(ui, label, "", true) {
                            open_action = Some(tab);
                        }
                    }
                });
            }
            // ---- Affichage
            if self.project.is_some() {
                self.view_menu(ui);
            }
            // ---- Aide
            let help = menu_title(ui, texts::MENU_HELP);
            egui::Popup::menu(&help).show(|ui| {
                ui.set_width(200.0);
                if menu_item(ui, texts::HELP, "", true) {
                    self.help_open = true;
                    self.help_just_opened = true;
                }
            });
            self.help_button = Some(help.rect);

            divider(ui);
            // On the home screen the mark and the banner say the app's name.
            if (self.doc.is_some() || self.project.is_some())
                && title_button(ui, icon, &name, &subtitle, dirty, clickable).clicked()
            {
                self.browser_open = true;
            }
            if hidden {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(texts::LIVERY_HIDDEN)
                        .size(11.5)
                        .color(theme::PIN),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // The main action, on the right: the livery in the game.
                if self.doc.is_some() {
                    let busy = self.export_job.is_some();
                    let hint = match &self.settings.game.liveries {
                        Some(d) => texts::send_hint(&d.display().to_string()),
                        None => texts::GAME_FOLDER_NEEDED.to_owned(),
                    };
                    ui.add_enabled_ui(!busy, |ui| {
                        let text = if busy {
                            texts::EXPORTING
                        } else {
                            texts::SEND_TO_GAME
                        };
                        send |= widgets::button(ui, Some(theme::icon::SEND), text, true)
                            .on_hover_text(hint)
                            .clicked();
                    });
                    divider(ui);
                }
                if self.project.is_some() {
                    if widgets::icon_button(ui, theme::icon::FIT, texts::ZOOM_FIT).clicked() {
                        self.viewer.request_fit();
                    }
                    if widgets::icon_button(ui, theme::icon::ZOOM_IN, texts::ZOOM_IN).clicked() {
                        self.viewer.zoom_by(1.25);
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::hover());
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        texts::zoom(self.pixel_zoom),
                        theme::body(12.0),
                        theme::TEXT_WEAK,
                    );
                    if widgets::icon_button(ui, theme::icon::ZOOM_OUT, texts::ZOOM_OUT).clicked() {
                        self.viewer.zoom_by(0.8);
                    }
                }
                if let Some(doc) = &self.doc {
                    divider(ui);
                    let (can_undo, can_redo) = (doc.edit.can_undo(), doc.edit.can_redo());
                    let btn = widgets::icon_button(ui, theme::icon::HISTORY, texts::HISTORY_HINT);
                    ui.add_enabled_ui(can_redo, |ui| {
                        redo |= widgets::icon_button(ui, theme::icon::REDO, texts::REDO).clicked();
                    });
                    ui.add_enabled_ui(can_undo, |ui| {
                        undo |= widgets::icon_button(ui, theme::icon::UNDO, texts::UNDO).clicked();
                    });
                    if history_open {
                        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&btn));
                    }
                    let (done, undone) = doc.edit.history();
                    egui::Popup::menu(&btn)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            ui.set_width(260.0);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            widgets::section(ui, texts::HISTORY);
                            egui::ScrollArea::vertical()
                                .max_height(420.0)
                                .show(ui, |ui| {
                                    // Undone steps, the furthest first: a click redoes up to
                                    // it.
                                    for (i, label) in undone.iter().enumerate().rev() {
                                        if history_row(ui, label, false, true) {
                                            history_jump = Some(-(i as i64 + 1));
                                        }
                                    }
                                    // Steps done, the last (where the livery is) first.
                                    for (i, label) in done.iter().enumerate() {
                                        if history_row(ui, label, i == 0, false) && i > 0 {
                                            history_jump = Some(i as i64);
                                        }
                                    }
                                    if history_row(ui, texts::HISTORY_START, done.is_empty(), false)
                                        && !done.is_empty()
                                    {
                                        history_jump = Some(done.len() as i64);
                                    }
                                });
                        });
                }
            });
        });
        if open_template {
            self.pick_and_open();
        }
        if deselect {
            self.set_selection(None);
            if let Some(doc) = &mut self.doc {
                doc.edit.selected = None;
            }
        }
        self.handle_editor_action(edit_action);
        let ctx = ui.ctx().clone();
        self.handle_livery_action(&ctx, layer_action);
        if save {
            self.save_doc();
        }
        if export || send {
            self.export_doc(send);
        }
        if let Some(tab) = open_action {
            self.actions_window.show(tab, self.settings.logos_dir());
        }
        if share_it && let Some(dir) = self.doc.as_ref().map(|d| d.dir.clone()) {
            // What the friend gets is what is on screen.
            if self.doc.as_ref().is_some_and(|d| d.dirty) {
                self.save_doc();
            }
            self.share_livery(&dir);
        }
        if undo || redo {
            let ctx = ui.ctx().clone();
            self.undo_redo(&ctx, redo);
        }
        if let Some(n) = history_jump {
            let ctx = ui.ctx().clone();
            for _ in 0..n.unsigned_abs() {
                self.undo_redo(&ctx, n < 0);
            }
        }
        if go_home {
            self.go_home();
        }
    }

    /// "Affichage": what is shown over the texture, named, in one menu. The button says which
    /// views are on.
    fn view_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let has = |o: Overlay| self.viewer.available.contains(&o);
        let livery_on = match (&self.doc, &self.livery) {
            (Some(doc), _) => Some(doc.shown),
            (None, Some(l)) => Some(l.visible),
            (None, None) => None,
        };
        let button = menu_title(ui, texts::VIEW_MENU);
        let mut livery = livery_on;
        let mut open_livery = false;
        let mut close_livery = false;
        let mut fit = false;
        egui::Popup::menu(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(260.0);
                match &mut livery {
                    Some(v) => {
                        ui.checkbox(v, texts::VIEW_LIVERY);
                    }
                    None => {
                        if ui
                            .button(texts::OPEN_LIVERY)
                            .on_hover_text(texts::OPEN_LIVERY_HINT)
                            .clicked()
                        {
                            open_livery = true;
                            ui.close();
                        }
                    }
                }
                if self.doc.is_none()
                    && self.livery.is_some()
                    && ui.button(texts::CLOSE_LIVERY).clicked()
                {
                    close_livery = true;
                    ui.close();
                }
                ui.separator();
                let shown = &mut self.viewer.shown;
                ui.add_enabled(
                    has(Overlay::Materials),
                    egui::Checkbox::new(&mut shown.materials, texts::VIEW_MATERIALS),
                )
                .on_hover_text(texts::TIP_MATERIALS);
                ui.add_enabled(
                    has(Overlay::Pieces),
                    egui::Checkbox::new(&mut shown.pieces, texts::VIEW_OUTLINES),
                )
                .on_hover_text(texts::TIP_OUTLINES);
                ui.add_enabled(
                    has(Overlay::Wire),
                    egui::Checkbox::new(&mut shown.wire, texts::VIEW_WIRE),
                )
                .on_hover_text(texts::TIP_WIRE);
                ui.checkbox(&mut shown.pins, texts::VIEW_PINS)
                    .on_hover_text(texts::TIP_PINS);
                ui.separator();
                if menu_item(ui, texts::MENU_ZOOM_FIT, "F", true) {
                    fit = true;
                }
            });
        if fit {
            self.viewer.request_fit();
        }
        if livery != livery_on
            && let Some(v) = livery
        {
            self.set_livery_visible(&ctx, v);
        }
        if open_livery {
            self.pick_livery();
        }
        if close_livery {
            self.close_livery(&ctx);
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if self.doc.as_ref().is_some_and(|d| d.edit.picking.is_some()) {
                ui.label(widgets::icon(theme::icon::TARGET, 12.0, theme::ACCENT));
                ui.label(
                    RichText::new(texts::PICKING)
                        .size(12.0)
                        .color(theme::ACCENT),
                );
            } else if let Some(err) = &self.error {
                ui.label(widgets::icon(theme::icon::WARNING, 12.0, theme::DANGER));
                ui.label(RichText::new(err).size(12.0).color(theme::DANGER));
            } else if let (Some((x, y)), Some(c)) = (
                self.viewer.hover,
                self.composite.as_ref().and_then(|c| c.read().ok()),
            ) {
                ui.label(
                    RichText::new(format!("x {x:>4}   y {y:>4}"))
                        .font(theme::mono(11.5))
                        .color(theme::TEXT_WEAK),
                );
                if let Some([r, g, b, _]) = c.image.pixel(x, y) {
                    let (sw, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter()
                        .rect_filled(sw, 2.0, egui::Color32::from_rgb(r, g, b));
                    ui.painter().rect_stroke(
                        sw,
                        2.0,
                        egui::Stroke::new(1.0, theme::BORDER),
                        egui::StrokeKind::Outside,
                    );
                    ui.label(
                        RichText::new(format!("#{r:02X}{g:02X}{b:02X}"))
                            .font(theme::mono(11.5))
                            .color(theme::TEXT_WEAK),
                    );
                }
                // The piece, its material, the template layers there.
                if let Some(project) = &self.project
                    && let Some(line) =
                        info_panel::under_cursor_line(&info_panel::InfoContext {
                            pieces: self.pieces.as_deref(),
                            pieces_error: None,
                            profile: self.profile.as_ref(),
                            profile_error: None,
                            composite: &c,
                            livery: self.livery.as_ref().filter(|l| l.visible).map(|l| {
                                (l.name.as_str(), l.materials.as_ref().map(|m| m.as_slice()))
                            }),
                            layers: project.layers(),
                            hover: Some((x, y)),
                            selected: None,
                            materials: self
                                .doc_materials
                                .as_ref()
                                .filter(|_| self.doc.is_some())
                                .map(|(_, m)| m.as_slice()),
                            editable: false,
                        })
                {
                    ui.add(
                        egui::Label::new(RichText::new(line).size(12.0).color(theme::TEXT_WEAK))
                            .truncate(),
                    );
                }
            } else if self.doc.is_some() && self.paint.tool != paint::Tool::Select {
                // How the tool in hand is used.
                let help = match self.paint.tool {
                    paint::Tool::Pen => texts::PEN_HELP,
                    paint::Tool::Lasso | paint::Tool::Wand => texts::SEL_NONE,
                    _ => texts::PAINT_HELP,
                };
                ui.add(
                    egui::Label::new(RichText::new(help).size(11.5).color(theme::TEXT_WEAK))
                        .truncate(),
                );
            } else if self.project.is_some() {
                ui.label(
                    RichText::new(&self.info)
                        .size(11.5)
                        .color(theme::TEXT_FAINT),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (ok, label, tip) = match &self.mcp_status {
                    Some(Ok(tip)) => (true, texts::MCP_ON, tip.as_str()),
                    Some(Err(tip)) => (false, texts::MCP_OFF, tip.as_str()),
                    None => return,
                };
                let resp = ui.label(RichText::new(label).size(12.0).color(theme::TEXT_WEAK));
                let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    3.5,
                    if ok { theme::OK } else { theme::DANGER },
                );
                resp.on_hover_text(tip);
            });
        });
    }

    // ------------------------------------------------------------------ panels

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let pin_count = self.pins.as_ref().map(|p| p.pins.len());
        let doc = self.doc.is_some();
        if !doc && self.tab == SideTab::Livery {
            self.tab = SideTab::Layers;
        }
        let mut tabs = Vec::new();
        if doc {
            tabs.push((SideTab::Livery, theme::icon::BRUSH, texts::TAB_LIVERY, None));
        }
        tabs.push((
            SideTab::Layers,
            theme::icon::LAYERS,
            texts::TAB_LAYERS,
            None,
        ));
        tabs.push((
            SideTab::Pins,
            theme::icon::PIN,
            texts::TAB_PINS,
            pin_count.filter(|n| *n > 0),
        ));
        tabs.push((SideTab::Logos, theme::icon::IMAGE, texts::TAB_LOGOS, None));
        tabs.push((SideTab::Claude, theme::icon::CHAT, texts::TAB_CLAUDE, None));
        let bar: Vec<widgets::Tab> = tabs
            .iter()
            .map(|&(_, _, label, count)| widgets::Tab { label, count })
            .collect();
        let current = tabs.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        if let Some(i) = widgets::tab_bar(ui, &bar, current) {
            self.tab = tabs[i].0;
        }
        let mut livery_action = livery_panel::LiveryAction::None;
        let mut chat_action = chat_panel::ChatAction::None;
        let mut logo_action = logos_panel::LogoAction::None;
        let chat_unavailable = match &self.mcp_status {
            Some(Err(e)) => Some(texts::chat_unavailable(e)),
            _ => None,
        };
        widgets::separator(ui);
        egui::Frame::new()
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| match (self.tab, &self.project, &self.composite) {
                (SideTab::Livery, _, _) => {
                    if let Some(doc) = &mut self.doc {
                        let base = self.livery.as_ref().map(|l| {
                            l.path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        });
                        let in_game = self
                            .settings
                            .sent
                            .as_ref()
                            .filter(|s| s.livery == doc.dir)
                            .and_then(|s| library::day_of(&s.at))
                            .map(|(y, m, d)| texts::in_game_since(&texts::short_date(y, m, d)));
                        livery_action = livery_panel::ui(
                            ui,
                            &doc.project.layers,
                            &doc.project.folders,
                            &mut doc.edit.closed,
                            &mut doc.edit.renaming,
                            doc.edit.selected,
                            &doc.edit.errors,
                            base.as_deref(),
                            in_game.as_deref(),
                            self.split_job.is_some(),
                        );
                    }
                }
                (SideTab::Claude, _, _) => {
                    chat_action = chat_panel::ui(
                        ui,
                        &mut self.chat,
                        chat_unavailable.as_deref(),
                        &self.settings.requests,
                    );
                }
                (SideTab::Logos, _, _) => {
                    let dir = self.settings.logos_dir();
                    logo_action = self.logos.ui(ui, &dir, self.doc.is_some());
                }
                (SideTab::Pins, Some(_), _) if self.pins.is_some() => {
                    let prof = self.profile.as_ref().map(|lp| &lp.profile);
                    let pins = self.pins.as_mut().unwrap();
                    match pins_panel::list(ui, pins, self.selected_pin.as_deref(), prof) {
                        pins_panel::PinAction::None => {}
                        pins_panel::PinAction::Edited => self.save_pins(),
                        pins_panel::PinAction::Delete(id) => self.delete_pin(&id),
                        pins_panel::PinAction::Show(id) => {
                            if let Some(p) = self.pins.as_ref().and_then(|ps| ps.get(&id)) {
                                self.viewer.frame_point(p.x, p.y);
                            }
                            self.selected_pin = Some(id);
                        }
                    }
                }
                (_, Some(p), Some(c)) => {
                    let prof = self.profile.as_ref().map(|lp| &lp.profile);
                    let mut visible = c.read().map(|c| c.visible.clone()).unwrap_or_default();
                    // The mesh layer's eye is the "Lignes" overlay.
                    let wire = self.wire_layer();
                    if let Some(v) = wire.and_then(|w| visible.get_mut(w)) {
                        *v = self.viewer.shown.wire;
                    }
                    if let LayerAction::SetVisible(v) =
                        self.layers.ui(ui, p.layers(), &visible, prof)
                    {
                        if let Some(on) = wire.and_then(|w| v.get(w)) {
                            self.viewer.shown.wire = *on;
                        }
                        let ctx = ui.ctx().clone();
                        self.set_visibility(&ctx, v);
                    }
                }
                _ => {}
            });
        let ctx = ui.ctx().clone();
        self.handle_livery_action(&ctx, livery_action);
        self.handle_logo_action(logo_action);
        match chat_action {
            chat_panel::ChatAction::None => {}
            chat_panel::ChatAction::Send => self.chat.send(&ctx, lmueditor_mcp::port()),
            chat_panel::ChatAction::Stop => self.chat.stop(),
            chat_panel::ChatAction::Clear => self.chat.clear(),
            chat_panel::ChatAction::Attach => {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter(texts::DIALOG_FILTER_IMAGE, chat::ATTACH_EXTENSIONS)
                    .pick_files()
                {
                    self.chat.attach(files);
                }
            }
            chat_panel::ChatAction::Model(m) => {
                self.settings.claude_model = m;
                if let Err(e) = self.save_settings() {
                    tracing::warn!(error = %e, "settings not saved");
                }
            }
            chat_panel::ChatAction::Ask(text) => {
                self.chat.input = text;
                self.chat.send(&ctx, lmueditor_mcp::port());
            }
            chat_panel::ChatAction::KeepRequest(text) => {
                if !self.settings.requests.contains(&text) {
                    self.settings.requests.push(text);
                    if let Err(e) = self.save_settings() {
                        tracing::warn!(error = %e, "settings not saved");
                    }
                }
            }
            chat_panel::ChatAction::ForgetRequest(i) => {
                if i < self.settings.requests.len() {
                    self.settings.requests.remove(i);
                    if let Err(e) = self.save_settings() {
                        tracing::warn!(error = %e, "settings not saved");
                    }
                }
            }
        }
    }

    fn handle_browser(&mut self, action: BrowserAction) {
        match action {
            BrowserAction::None => {}
            BrowserAction::Open(path) => self.open(path),
            BrowserAction::BrowseFile => {
                self.browser_open = false;
                self.pick_and_open();
            }
            BrowserAction::Settings => {
                self.browser_open = false;
                self.settings_window.open = true;
            }
        }
    }

    /// Template browser as a dialog over the open template.
    fn browser_dialog(&mut self, ctx: &egui::Context) {
        if !self.browser_open {
            return;
        }
        let height = (ctx.content_rect().height() - 140.0).clamp(320.0, 640.0);
        let current = self.project.as_ref().map(|p| p.psd_path.clone());
        let busy = self.loading.is_some();
        let modal = egui::Modal::new(egui::Id::unique("template-browser"))
            .frame(theme::popup_frame().inner_margin(Margin::same(20)))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.set_height(height);
                self.templates.ui(ui, current.as_deref(), busy)
            });
        let close = modal.should_close();
        self.handle_browser(modal.inner);
        if close {
            self.browser_open = false;
        }
    }

    /// Shortcut list under the "?" button.
    fn help_popup(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            return;
        }
        let screen = ctx.content_rect();
        let resp = egui::Area::new(egui::Id::unique("help-popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(screen.right() - 420.0, 46.0))
            .show(ctx, |ui| {
                theme::popup_frame().show(ui, |ui| {
                    ui.set_width(380.0);
                    widgets::section(ui, texts::GETTING_STARTED_TITLE);
                    for (n, step) in texts::GETTING_STARTED.iter().enumerate() {
                        ui.horizontal_top(|ui| {
                            ui.label(
                                RichText::new(format!("{}", n + 1))
                                    .font(theme::semibold(12.5))
                                    .color(theme::ACCENT),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(*step).size(12.5).color(theme::TEXT),
                                )
                                .wrap(),
                            );
                        });
                    }
                    widgets::section(ui, texts::HELP);
                    ui.add_space(2.0);
                    egui::Grid::new("shortcuts")
                        .num_columns(2)
                        .spacing([16.0, 7.0])
                        .show(ui, |ui| {
                            for (keys, what) in texts::SHORTCUTS {
                                ui.label(RichText::new(*keys).size(12.5).color(theme::TEXT));
                                ui.label(RichText::new(*what).size(12.5).color(theme::TEXT_WEAK));
                                ui.end_row();
                            }
                        });
                });
            })
            .response;
        let on_button = ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| self.help_button.is_some_and(|r| r.contains(p)));
        // The click on the menu item that opened it is not a click elsewhere.
        let just_opened = std::mem::take(&mut self.help_just_opened);
        if (resp.clicked_elsewhere() && !on_button && !just_opened)
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.help_open = false;
        }
    }
}

/// What Claude asks of the folders (the `folder` tool).
fn folder_command(
    f: &lmueditor_mcp::FolderArgs,
    layers: &mut Vec<EditLayer>,
    all: &mut Vec<folders::Folder>,
) -> Result<(), String> {
    let known = |layers: &[EditLayer], ids: &[u32]| -> Result<(), String> {
        match ids.iter().find(|id| !layers.iter().any(|l| l.id == **id)) {
            Some(id) => Err(format!("no layer {id}")),
            None => Ok(()),
        }
    };
    let which = |all: &[folders::Folder]| -> Result<u32, String> {
        let key = f.folder.as_deref().ok_or("folder: which one (its name)")?;
        folders::find(all, key).ok_or(format!("no folder {key:?}"))
    };
    let ids = f.layers.clone().unwrap_or_default();
    match f.action.as_str() {
        "create" => {
            let name = f
                .name
                .as_deref()
                .or(f.folder.as_deref())
                .unwrap_or("")
                .trim();
            if name.is_empty() {
                return Err("create: its name".into());
            }
            known(layers, &ids)?;
            let id = folders::next_id(all);
            let concept = f.concept == Some(true);
            all.push(folders::Folder {
                id,
                name: name.to_owned(),
                visible: true,
                layers: Vec::new(),
                concept,
            });
            // Together where the topmost of them is (tidied below).
            for l in ids {
                folders::put(all, l, Some(id));
            }
            // The new direction is the one looked at.
            if concept {
                folders::show_concept(all, id);
            }
        }
        "keep" => {
            let id = which(all)?;
            if !folders::keep_concept(layers, all, id) {
                return Err("keep: this folder is not a concept".into());
            }
        }
        "rename" => {
            let id = which(all)?;
            let name = f.name.as_deref().unwrap_or("").trim();
            if name.is_empty() {
                return Err("rename: the new name".into());
            }
            if let Some(x) = all.iter_mut().find(|x| x.id == id) {
                x.name = name.to_owned();
            }
        }
        "show" | "hide" => {
            let id = which(all)?;
            let show = f.action == "show";
            if let Some(x) = all.iter_mut().find(|x| x.id == id) {
                x.visible = show;
            }
            // One concept at a time.
            if show {
                folders::show_concept(all, id);
            }
        }
        "delete" => {
            let id = which(all)?;
            if let Some(i) = all.iter().position(|x| x.id == id) {
                let gone = all.remove(i);
                if f.with_layers == Some(true) {
                    layers.retain(|l| !gone.layers.contains(&l.id));
                }
            }
        }
        "put" => {
            known(layers, &ids)?;
            let target = match f.folder.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(key) => Some(folders::find(all, key).ok_or(format!("no folder {key:?}"))?),
            };
            for l in ids {
                folders::put_and_place(layers, all, l, target);
            }
        }
        "move" => {
            let id = which(all)?;
            let to = match f.above {
                None => layers.len(),
                Some(above) => {
                    let members = &all
                        .iter()
                        .find(|x| x.id == id)
                        .map(|x| x.layers.clone())
                        .unwrap_or_default();
                    if members.contains(&above) {
                        return Err(format!("layer {above} is in that folder"));
                    }
                    layers
                        .iter()
                        .position(|l| l.id == above)
                        .ok_or(format!("no layer {above}"))?
                        + 1
                }
            };
            folders::move_folder(layers, all, id, to);
        }
        other => {
            return Err(format!(
                "action {other:?}: create, rename, show, hide, delete, put or move"
            ));
        }
    }
    folders::tidy(layers, all);
    Ok(())
}

/// Puts a layer in the folder of that name (case aside), made if there is none; "" takes it out
/// of its folder.
fn put_in_named_folder(folders: &mut Vec<folders::Folder>, layer: u32, name: &str) {
    let name = name.trim();
    if name.is_empty() {
        folders::put(folders, layer, None);
        return;
    }
    let id = match folders.iter().find(|f| f.name.eq_ignore_ascii_case(name)) {
        Some(f) => f.id,
        None => {
            let id = folders::next_id(folders);
            folders.push(folders::Folder {
                id,
                name: name.to_owned(),
                visible: true,
                layers: Vec::new(),
                concept: false,
            });
            id
        }
    };
    folders::put(folders, layer, Some(id));
}

/// Thin vertical rule between toolbar groups.
fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(17.0, 22.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0, theme::BORDER),
    );
}

/// A menu's name in the menu bar.
fn menu_title(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::body(12.5), theme::TEXT);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 16.0, 24.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if resp.hovered() || open {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    ui.painter().galley(
        egui::pos2(
            rect.left() + 8.0,
            rect.center().y - galley.size().y / 2.0 - 0.5,
        ),
        galley,
        theme::TEXT,
    );
    resp
}

/// A line of a menu, its shortcut on the right. True when chosen (the menu closes).
fn menu_item(ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    let mut b = egui::Button::new(RichText::new(label).size(12.5)).frame(false);
    if !shortcut.is_empty() {
        b = b.shortcut_text(RichText::new(shortcut).size(11.5).color(theme::TEXT_FAINT));
    }
    let w = ui.available_width();
    let clicked = ui
        .add_enabled(enabled, b.min_size(Vec2::new(w, 24.0)))
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// A step of the history: the current one marked, the undone ones dimmed.
fn history_row(ui: &mut egui::Ui, label: &str, current: bool, undone: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(240.0), 24.0),
        Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let p = ui.painter();
    if current {
        p.rect_filled(rect, theme::RADIUS, theme::ACCENT_BG);
    } else if resp.hovered() {
        p.rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    let fg = if undone {
        theme::TEXT_FAINT
    } else {
        theme::TEXT
    };
    let galley = widgets::elided(p, label, theme::body(12.5), fg, rect.width() - 16.0);
    p.galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    resp.clicked()
}

/// A long name is cut in the toolbar.
const TITLE_MAX_NAME_W: f32 = 260.0;

/// The name in the bar: the livery (a dot when it has changes not saved) or the template (a
/// click opens the browser), and its car in a weaker tone.
fn title_button(
    ui: &mut egui::Ui,
    icon: char,
    name: &str,
    subtitle: &str,
    dirty: bool,
    clickable: bool,
) -> egui::Response {
    let painter = ui.painter().clone();
    let galley = widgets::elided(
        &painter,
        name,
        theme::semibold(12.5),
        theme::TEXT,
        TITLE_MAX_NAME_W,
    );
    let sub = painter.layout_no_wrap(subtitle.to_owned(), theme::body(12.0), theme::TEXT_FAINT);
    let sub_w = if subtitle.is_empty() || ui.available_width() < 700.0 {
        0.0
    } else {
        sub.size().x + 10.0
    };
    let chevron_w = if clickable { 16.0 } else { 0.0 };
    let dot_w = if dirty { 12.0 } else { 0.0 };
    let w = 6.0 + 16.0 + 6.0 + galley.size().x + dot_w + sub_w + chevron_w + 6.0;
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, 26.0),
        if clickable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if clickable {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    }
    if resp.hovered() && clickable {
        painter.rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    let mut x = rect.left() + 6.0;
    painter.text(
        egui::pos2(x + 8.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(14.0),
        theme::TEXT_WEAK,
    );
    x += 16.0 + 6.0;
    painter.galley(
        egui::pos2(x, rect.center().y - galley.size().y / 2.0 - 0.5),
        galley.clone(),
        theme::TEXT,
    );
    x += galley.size().x;
    if dirty {
        painter.circle_filled(egui::pos2(x + 7.0, rect.center().y), 2.5, theme::TEXT_WEAK);
        x += dot_w;
    }
    if sub_w > 0.0 {
        painter.galley(
            egui::pos2(x + 10.0, rect.center().y - sub.size().y / 2.0 - 0.5),
            sub,
            theme::TEXT_FAINT,
        );
        x += sub_w;
    }
    if clickable {
        painter.text(
            egui::pos2(x + 8.0, rect.center().y),
            Align2::CENTER_CENTER,
            theme::icon::CHEVRON_DOWN,
            theme::icons(10.0),
            theme::TEXT_WEAK,
        );
        return resp.on_hover_text(texts::CHOOSE_TEMPLATE_HINT);
    }
    if dirty {
        return resp.on_hover_text(texts::UNSAVED_HINT);
    }
    resp
}

impl eframe::App for EditorApp {
    fn on_exit(&mut self) {
        self.chat.close();
        if self.doc.is_some() {
            self.save_doc();
        } else {
            self.save_pins();
        }
        // After saving: the setup or the new version starts once all is written.
        self.updater.on_exit();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames.record(frame.info().cpu_usage);
        self.poll_loading(&ctx);
        if self.loading.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.pick_and_open();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_doc();
        }
        if self.project.is_none()
            && self.loading.is_none()
            && !self.home.dialog_open()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N))
        {
            self.home.new_livery();
        }
        if let Some(e) = self.home.error.take() {
            self.error = Some(e);
        }
        // The palettes of the library, for every colour chooser of this frame.
        self.palettes
            .refresh(&self.settings.logos_dir(), ctx.input(|i| i.time));
        self.palettes.share(&ctx);
        self.poll_export(&ctx);
        self.poll_split(&ctx);
        // The conversation follows the livery that is open (a template alone: a new one).
        if self.project.is_some() && self.loading.is_none() {
            let dir = self.doc.as_ref().map(|d| d.dir.clone());
            self.chat.open(dir.as_deref());
        }
        self.chat.set_model(self.settings.claude_model.clone());
        self.chat.poll(&ctx);
        self.handle_commands(&ctx);
        self.livery_keys(&ctx);
        self.poll_livery(&ctx);
        self.watch_livery();
        self.handle_dropped_files(&ctx);
        self.handle_pasted_images(&ctx);
        if self.livery.is_some() || self.livery_loading.is_some() {
            // Keep ticking so a rebuilt livery shows up without touching the mouse.
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::L))
            && let Some(visible) = self
                .doc
                .as_ref()
                .map(|d| d.shown)
                .or(self.livery.as_ref().map(|l| l.visible))
        {
            self.set_livery_visible(&ctx, !visible);
        }

        let bar = |h: i8, v: i8| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(Margin::symmetric(h, v))
        };
        egui::Panel::top("top")
            .frame(bar(8, 0))
            .exact_size(36.0)
            .show(ui, |ui| self.top_bar(ui));
        // The accent as a stripe under the bar, fading out: the app's mark.
        {
            let screen = ctx.content_rect();
            let y = screen.top() + 36.0;
            let w = (screen.width() * 0.45).min(620.0);
            let mut mesh = egui::Mesh::default();
            let clear = egui::Color32::from_rgba_unmultiplied(0xff, 0x8a, 0x3c, 0);
            mesh.colored_vertex(egui::pos2(screen.left(), y - 2.0), theme::ACCENT);
            mesh.colored_vertex(egui::pos2(screen.left() + w, y - 2.0), clear);
            mesh.colored_vertex(egui::pos2(screen.left() + w, y), clear);
            mesh.colored_vertex(egui::pos2(screen.left(), y), theme::ACCENT);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::unique("brand-stripe"),
            ))
            .add(egui::Shape::mesh(mesh));
        }
        egui::Panel::bottom("status")
            .frame(bar(10, 0))
            .exact_size(24.0)
            .show(ui, |ui| self.status_bar(ui));

        if self.doc.is_some() {
            let palette = self
                .doc
                .as_ref()
                .map(|d| layer_editor::palette(&d.project.layers))
                .unwrap_or_default();
            if let generator::GeneratorAction::Generate(brief) = self.generator.ui(&ctx, &palette) {
                self.generate_livery(&brief);
            }
        } else {
            self.generator.open = false;
        }
        if let SettingsChange::Folders { game, library } =
            self.settings_window.ui(&ctx, &self.settings)
        {
            let library_changed = self.settings.library != library;
            self.settings.game = game;
            self.settings.library = library;
            if library_changed && self.doc.is_none() {
                self.home.reload(&self.settings.library_dir());
            }
            if let Err(e) = self.save_settings() {
                tracing::warn!(error = %e, "settings not saved");
                self.error = Some(format!("{} : {e}", texts::SETTINGS_SAVE_FAILED));
            }
            self.templates
                .reload(self.settings.game.templates.as_deref());
        }
        self.actions_ui(&ctx);
        self.browser_dialog(&ctx);
        self.help_popup(&ctx);
        self.updater.poll(&ctx);
        match self.updater.ui(&ctx) {
            updater::UpdateAction::None => {}
            updater::UpdateAction::Skip(version) => {
                self.settings.skipped_update = Some(version);
                if let Err(e) = self.save_settings() {
                    tracing::warn!(error = %e, "settings not saved");
                }
            }
            updater::UpdateAction::Restart => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        let opened = self.project.is_some() && self.loading.is_none();
        if opened {
            egui::Panel::left("side")
                .frame(egui::Frame::new().fill(theme::PANEL))
                .resizable(true)
                .default_size(300.0)
                .size_range(250.0..=460.0)
                .show(ui, |ui| self.side_panel(ui));
        }

        let has_doc = self.doc.is_some();
        let mut info_action = info_panel::InfoAction::None;
        let mut editor_action = layer_editor::EditorAction::None;
        let mut quick_add = livery_panel::LiveryAction::None;
        if opened
            && let (Some(c), Some(project)) = (&self.composite, &self.project)
            && let Ok(c) = c.read()
        {
            let profile = self.profile.as_ref().map(|p| &p.profile);
            let pieces = self.pieces.as_deref();
            let fonts = &self.fonts;
            let doc = &mut self.doc;
            egui::Panel::right("info")
                .frame(
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .inner_margin(Margin::symmetric(10, 8)),
                )
                // Fixed width: hovering a piece with a long name must not move the texture.
                .resizable(false)
                .exact_size(290.0)
                .show(ui, |ui| {
                    // The selected layer of the livery: its settings, alone.
                    if let Some(doc) = doc
                        && let Some(id) = doc.edit.selected
                        && let Some(i) = doc.project.layers.iter().position(|l| l.id == id)
                    {
                        let palette = layer_editor::palette(&doc.project.layers);
                        // Lines a text can follow.
                        let paths: Vec<(u32, String)> = doc
                            .project
                            .layers
                            .iter()
                            .filter(|l| matches!(l.kind, Kind::Path { .. }))
                            .map(|l| (l.id, l.name.clone()))
                            .collect();
                        let mirror_possible = pieces.is_some_and(|pc| {
                            let mut l = doc.project.layers[i].clone();
                            l.mirror.get_or_insert_default();
                            l.mirror_copy(pc, profile).is_some()
                        });
                        let size = edit::natural_size(&doc.project.layers[i], &mut doc.edit.assets)
                            .map_or([1.0, 1.0], |(w, h)| [w, h]);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let a = layer_editor::ui(
                                    ui,
                                    &mut doc.project.layers[i],
                                    &layer_editor::EditorContext {
                                        profile,
                                        fonts,
                                        picking: doc.edit.picking,
                                        palette: &palette,
                                        mirror_possible,
                                        paths: &paths,
                                        warping: doc.edit.warping == Some(id),
                                        size,
                                    },
                                );
                                if !matches!(a, layer_editor::EditorAction::None) {
                                    editor_action = a;
                                }
                            });
                        return;
                    }
                    // No layer selected: the whole texture at a glance, the livery's
                    // colours, what to add; then the piece clicked.
                    widgets::section(ui, texts::NAVIGATOR);
                    self.viewer.navigator(ui);
                    if let Some(doc) = doc {
                        let palette = layer_editor::palette(&doc.project.layers);
                        self.palettes.section(ui, &mut self.paint.color, &palette);
                        if !palette.is_empty() {
                            widgets::section(ui, texts::LIVERY_COLORS);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                                for c in palette.iter().take(24) {
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    let on = self.paint.color == *c;
                                    ui.painter().rect_filled(
                                        r,
                                        4.0,
                                        egui::Color32::from_rgb(c[0], c[1], c[2]),
                                    );
                                    ui.painter().rect_stroke(
                                        r,
                                        4.0,
                                        egui::Stroke::new(
                                            if on { 2.0 } else { 1.0 },
                                            if on || resp.hovered() {
                                                theme::TEXT
                                            } else {
                                                theme::BORDER
                                            },
                                        ),
                                        egui::StrokeKind::Outside,
                                    );
                                    let hex = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
                                    if resp.on_hover_text(texts::livery_color_hint(&hex)).clicked()
                                    {
                                        self.paint.color = *c;
                                    }
                                }
                            });
                        }
                        widgets::section(ui, texts::QUICK_ADD);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                            use livery_panel::LiveryAction as A;
                            for (icon, label, a) in [
                                (theme::icon::IMAGE, texts::ADD_IMAGE, A::AddImage),
                                (theme::icon::FONT, texts::ADD_TEXT, A::AddText),
                                (
                                    theme::icon::ZONE,
                                    texts::QUICK_ZONE,
                                    A::AddZone(livery_panel::ZoneKind::Rectangle),
                                ),
                                (theme::icon::FILL, texts::ADD_FILL, A::AddFill),
                            ] {
                                if widgets::button(ui, Some(icon), label, false).clicked() {
                                    quick_add = a;
                                }
                            }
                        });
                    }
                    widgets::section(ui, texts::SELECTED_PIECE);
                    info_action = info_panel::ui(
                        ui,
                        &info_panel::InfoContext {
                            pieces: self.pieces.as_deref(),
                            pieces_error: self.pieces_error.as_deref(),
                            profile: self.profile.as_ref(),
                            profile_error: self.profile_error.as_deref(),
                            composite: &c,
                            livery: self.livery.as_ref().filter(|l| l.visible).map(|l| {
                                (l.name.as_str(), l.materials.as_ref().map(|m| m.as_slice()))
                            }),
                            layers: project.layers(),
                            hover: self.viewer.hover,
                            selected: self.selected,
                            materials: self
                                .doc_materials
                                .as_ref()
                                .filter(|_| has_doc)
                                .map(|(_, m)| m.as_slice()),
                            editable: has_doc,
                        },
                    );
                });
        }
        self.handle_livery_action(&ctx, quick_add);
        match info_action {
            info_panel::InfoAction::None => {}
            info_panel::InfoAction::Frame(bbox) => self.viewer.frame(bbox),
            info_panel::InfoAction::RemoveCarbon(piece) => self.remove_carbon(piece),
            info_panel::InfoAction::TraceEdge(piece) => {
                self.trace_edge(piece);
                self.select(&ctx, None);
            }
            info_panel::InfoAction::PaintPiece(piece) => {
                self.selected = Some(piece);
                self.add_fill();
                // Its colour is chosen next, the piece's highlight would hide it.
                self.select(&ctx, None);
            }
        }
        self.handle_editor_action(editor_action);
        self.sync_edits(&ctx);

        let mut clicked = None;
        let mut concept_action = assist::ConceptAction::None;
        let mut review_action = assist::ReviewAction::None;
        let mut pin_events = Vec::new();
        let mut gizmo_events = Vec::new();
        let mut paint_events = Vec::new();
        let mut path_events = Vec::new();
        if self.doc.is_some() {
            self.paint.keys(&ctx);
        }
        // The corners being dragged belong to the selected layer only.
        if let Some(d) = &mut self.doc
            && d.edit.warping.is_some()
            && d.edit.warping != d.edit.selected
        {
            d.edit.warping = None;
        }
        self.viewer.gizmo = self
            .doc
            .as_ref()
            .filter(|d| d.shown && d.edit.picking.is_none() && d.edit.warping.is_none())
            .and_then(|d| d.edit.gizmo(&d.project.layers));
        let mut home_action = home::HomeAction::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.loading.is_some() {
                    loading_state(ui);
                } else if self.viewer.is_empty() {
                    // Home: the liveries of the library.
                    self.home.game_dir = self.settings.game.liveries.clone();
                    home_action = self.home.ui(ui);
                } else {
                    let marks: Vec<viewer::PinMark> = self
                        .pins
                        .as_ref()
                        .map(|p| {
                            p.pins
                                .iter()
                                .map(|pin| viewer::PinMark {
                                    id: pin.id.clone(),
                                    x: pin.x,
                                    y: pin.y,
                                    selected: self.selected_pin.as_deref() == Some(pin.id.as_str()),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    // With a livery open: the drawing tools along the view, their settings
                    // above it.
                    let full = ui.max_rect();
                    let mut view = full;
                    if let Some(doc) = &self.doc {
                        let strip = Rect::from_min_size(full.min, Vec2::new(54.0, full.height()));
                        ui.painter().rect_filled(strip, 0.0, theme::PANEL);
                        ui.painter().vline(
                            strip.right(),
                            strip.y_range(),
                            egui::Stroke::new(1.0, theme::BORDER),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(strip.shrink2(Vec2::new(4.0, 6.0))),
                            |ui| self.paint.toolbar(ui),
                        );
                        view.min.x = strip.right() + 1.0;
                        if self.paint.tool != paint::Tool::Select {
                            let bar = Rect::from_min_size(view.min, Vec2::new(view.width(), 40.0));
                            ui.painter().rect_filled(bar, 0.0, theme::PANEL);
                            ui.painter().hline(
                                bar.x_range(),
                                bar.bottom(),
                                egui::Stroke::new(1.0, theme::BORDER),
                            );
                            let palette = layer_editor::palette(&doc.project.layers);
                            let has_wire = self.viewer.available.contains(&Overlay::Wire);
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(bar.shrink2(Vec2::new(12.0, 6.0)))
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    self.paint.options(
                                        ui,
                                        &palette,
                                        has_wire,
                                        doc.project.annotations.len(),
                                    );
                                },
                            );
                            view.min.y = bar.bottom() + 1.0;
                        }
                    }
                    self.viewer.brush = if self.doc.is_some() {
                        self.paint.cursor()
                    } else {
                        None
                    };
                    self.viewer.notes = self
                        .doc
                        .as_ref()
                        .map(|d| {
                            d.project
                                .annotations
                                .iter()
                                .map(|a| (a.id, a.points.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    self.viewer.remarks = self
                        .doc
                        .as_ref()
                        .map(|d| {
                            d.project
                                .remarks
                                .iter()
                                .map(|r| (r.id, r.at, self.review.selected == Some(r.id)))
                                .collect()
                        })
                        .unwrap_or_default();
                    self.viewer.note_live = self.paint.note.clone();
                    self.viewer.pen_live = self.paint.pen.clone();
                    self.viewer.lasso_live = self.paint.lasso.as_ref().map(|(p, _)| p.clone());
                    // The selected path's points, to drag with the selection tool.
                    let selecting = self.paint.tool == paint::Tool::Select;
                    let path = self
                        .doc
                        .as_mut()
                        .filter(|d| d.shown && selecting)
                        .and_then(|d| {
                            let l = d
                                .project
                                .layers
                                .iter()
                                .find(|l| Some(l.id) == d.edit.selected)?;
                            // Its four corners, to warp it.
                            if d.edit.warping == Some(l.id) {
                                let c = edit::corners(l, &mut d.edit.assets)?;
                                return Some((
                                    c.iter().map(|p| Vec2::new(p[0], p[1])).collect(),
                                    true,
                                ));
                            }
                            match &l.kind {
                                Kind::Path {
                                    points,
                                    place,
                                    closed,
                                    fill,
                                    ..
                                } => Some((
                                    path_to_texture(points, place),
                                    *closed || fill.is_some(),
                                )),
                                // The line a text follows.
                                Kind::Text {
                                    curve: Some(c),
                                    place,
                                    ..
                                } if c.points.len() >= 2 => {
                                    Some((path_to_texture(&c.points, place), false))
                                }
                                _ => None,
                            }
                        });
                    (self.viewer.path_points, self.viewer.path_closed) = path.unwrap_or_default();
                    let info = ui
                        .scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
                            self.viewer.ui(ui, &marks)
                        })
                        .inner;
                    // What Claude proposed, over the view: concepts to choose from, remarks.
                    if let Some(doc) = &self.doc {
                        concept_action = assist::concepts_bar(ui.ctx(), view, &doc.project.folders);
                        review_action = self.review.card(ui.ctx(), view, &doc.project.remarks);
                    }
                    self.pixel_zoom = info.pixel_zoom;
                    clicked = info.clicked;
                    self.hovered_pin = info.hovered_pin;
                    pin_events = info.pin_events;
                    gizmo_events = info.gizmo_events;
                    paint_events = info.paint;
                    path_events = info.path_events;
                }
            });
        // A click on a remark's mark looks at it, whatever is under it.
        if clicked.is_some()
            && let Some(id) = ctx
                .input(|i| i.pointer.interact_pos())
                .and_then(|p| self.viewer.remark_at(p))
        {
            clicked = None;
            self.review.opened(Some(id));
            self.select_remark(id);
        }
        self.handle_concept(concept_action);
        self.handle_review(review_action);
        self.handle_home(home_action);
        let dialog_action = self.home.dialogs(&ctx, &mut self.templates);
        self.handle_home(dialog_action);
        // A layer moved snaps to its piece, the axis and the other layers (Alt: freely).
        if !gizmo_events.is_empty()
            && let (Some(doc), Some(pieces)) = (&mut self.doc, &self.pieces)
        {
            let free = ctx.input(|i| i.modifiers.alt);
            doc.edit.snaps = match (free, doc.edit.selected) {
                (false, Some(id)) => {
                    let (xs, ys) = doc.edit.snap_targets(&doc.project.layers, pieces, id);
                    // 8 screen points.
                    let tolerance = 8.0 * ctx.pixels_per_point() / self.pixel_zoom.max(1e-3);
                    Some(editing::Snaps { xs, ys, tolerance })
                }
                _ => None,
            };
        }
        if let Some(doc) = &mut self.doc {
            for e in gizmo_events {
                doc.edit.drag(&mut doc.project.layers, e);
            }
            self.viewer.guides = doc.edit.guides.iter().map(|g| (g.vertical, g.at)).collect();
        }
        self.handle_paint(&ctx, paint_events);
        if let Some(a) = self.paint.selection_action.take() {
            self.selection_action(a);
        }
        if self.shown_selection != self.paint.selection_gen {
            self.viewer
                .set_selection(&ctx, self.paint.selection.as_ref());
            self.shown_selection = self.paint.selection_gen;
        }
        // Escape: nothing selected any more; then, back to the selection tool.
        if self.doc.is_some()
            && self.paint.pen.is_none()
            && self.paint.stroke.is_none()
            && !self.help_open
            && !ctx.egui_wants_keyboard_input()
            && (self.paint.selection.is_some() || self.paint.tool != paint::Tool::Select)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.paint.selection.is_some() {
                self.set_selection(None);
            } else {
                self.paint.tool = paint::Tool::Select;
            }
        }
        self.handle_path_events(path_events);
        self.pen_keys(&ctx);
        if let Some(all) = self.paint.clear_notes.take()
            && let Some(doc) = &mut self.doc
        {
            if all {
                doc.project.annotations.clear();
            } else {
                doc.project.annotations.pop();
            }
            doc.dirty = true;
        }
        if let Some((x, y)) = clicked
            && self.click_livery(x, y)
        {
            if self.doc.as_ref().is_some_and(|d| d.edit.selected.is_some()) {
                self.select(&ctx, None);
            }
        } else if let Some((x, y)) = clicked {
            let id = self.pieces.as_ref().and_then(|p| p.piece_at(x, y));
            tracing::debug!(x, y, piece = ?id, "click");
            self.select(&ctx, id);
            self.selected_pin = None;
        }
        self.handle_pin_events(pin_events);
        self.pin_popup(&ctx);
        // Changes are recorded for undo once over (no button down, no field being typed in).
        let idle = !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input();
        // Layers deleted or moved: their folders follow.
        if let Some(doc) = &mut self.doc {
            folders::tidy(&mut doc.project.layers, &mut doc.project.folders);
            // Folders opened or closed: kept with the livery (not a change to undo).
            let mut closed: Vec<u32> = doc
                .edit
                .closed
                .iter()
                .copied()
                .filter(|id| doc.project.folders.iter().any(|f| f.id == *id))
                .collect();
            closed.sort_unstable();
            if closed != doc.project.closed_folders {
                doc.project.closed_folders = closed;
                doc.dirty = true;
            }
        }
        if let Some(now) = self.snapshot()
            && let Some(doc) = &mut self.doc
        {
            doc.edit.record(&now, idle);
            if doc.project.layers != doc.saved_layers || doc.project.folders != doc.saved_folders {
                doc.dirty = true;
            }
        }
        self.sync_edits(&ctx);
        // The materials view follows the livery: its layers and their materials, its base
        // image, the template layers shown. Shown or not: hidden, it would come back stale.
        // Once a drag is over: rebuilt at each frame of it, the whole map would make it lag.
        // And once the livery's map for it is ready, made on another thread: until then the
        // view shows the one before, the window does not freeze to make it.
        if idle && self.doc.is_some() && self.viewer.has_overlay(Overlay::Materials) {
            let now = self.snapshot();
            let ready = self.doc_materials.as_ref().map(|(s, _)| s) == now.as_ref();
            if self.materials_of != now && ready {
                self.viewer.drop_overlay(Overlay::Materials);
            }
        }
        self.autosave(&ctx, idle);
        if idle {
            self.refresh_doc_materials(false);
        }
        if self.materials_job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // Delete removes the selected pin (not while typing).
        if self.editing_pin.is_none()
            && !ctx.egui_wants_keyboard_input()
            && let Some(id) = self.selected_pin.clone()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
        {
            self.delete_pin(&id);
        }
        self.build_overlays(&ctx);
        self.sync_shared();
    }
}

fn loading_state(ui: &mut egui::Ui) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(ui.available_height() * 0.4);
        ui.add(egui::Spinner::new().size(22.0).color(theme::ACCENT));
        ui.add_space(12.0);
        ui.label(RichText::new(texts::LOADING).font(theme::semibold(14.5)));
        ui.add_space(2.0);
        ui.label(
            RichText::new(texts::LOADING_FIRST)
                .size(12.5)
                .color(theme::TEXT_WEAK),
        );
    });
}

/// The whole app driven without a window (see the tests of `home`).
#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use lmueditor_core::game::GameFolders;
    use lmueditor_core::pieces::Material;

    /// Steps until the template (and the livery image) opening in the background is there.
    fn wait_until_open(h: &mut Harness<'static, EditorApp>) {
        for _ in 0..1000 {
            h.step();
            let app = h.state();
            if app.loading.is_none() && app.livery_loading.is_none() && app.livery_pending.is_none()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        h.run_steps(2);
    }

    /// A picture of the window when `LMUEDITOR_UI_SHOTS` names a folder (needs a GPU).
    fn shot(h: &mut Harness<'static, EditorApp>, name: &str) {
        if let Some(dir) = std::env::var_os("LMUEDITOR_UI_SHOTS") {
            h.run_steps(2);
            let image = h.render().expect("a rendered frame");
            image
                .save(Path::new(&dir).join(format!("{name}.png")))
                .unwrap();
        }
    }

    /// "Ajouter un calque", then an item of its menu.
    fn add(h: &mut Harness<'static, EditorApp>, label: &str) {
        click(h, texts::ADD_LAYER);
        click(h, label);
    }

    fn click(h: &mut Harness<'static, EditorApp>, label: &str) {
        h.get_by_role_and_label(egui::Role::Button, label).click();
        h.run_steps(2);
    }

    #[test]
    fn a_livery_is_opened_changed_saved_and_found_again() {
        let templates =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/LiveryTemplates");
        let psd = templates.join("Template_GT3_BMWM4LMGT3_2025.psd");
        if !psd.is_file() {
            eprintln!("skipped: {} not found", psd.display());
            return;
        }
        let root = std::env::temp_dir().join(format!("lmueditor-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("lib");
        let dir = library::create(&lib, "Essai", &psd).unwrap().dir;
        // A livery image to import: plain red, with a region map that is all sticker.
        let skin = root.join("v1.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([255, 0, 0]))
            .save(&skin)
            .unwrap();
        image::RgbImage::from_pixel(8, 8, image::Rgb([0, 0, 255]))
            .save(root.join("v1_region.png"))
            .unwrap();

        // The game's Liveries folder, with a livery of the user's own already active.
        let game = root.join("Le Mans Ultimate/UserData/Liveries");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("customskin.tga"), b"their livery").unwrap();
        std::fs::write(game.join("customskin_region.tga"), b"their region").unwrap();
        let settings = Settings {
            game: GameFolders {
                templates: Some(templates.clone()),
                liveries: None,
            },
            library: Some(lib.clone()),
            sent: None,
            claude_model: None,
            logos: None,
            requests: Vec::new(),
            skipped_update: None,
        };
        let settings_file = root.join("settings.json");
        let mut builder = Harness::builder();
        if std::env::var_os("LMUEDITOR_UI_SHOTS").is_some() {
            // The real GPU: a software one is too slow for a 4096 texture.
            let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
            setup.instance_descriptor.backends = wgpu::Backends::DX12;
            setup.power_preference = wgpu::PowerPreference::HighPerformance;
            builder = builder.wgpu_setup(egui_wgpu::WgpuSetup::CreateNew(setup));
        }
        let mut h = builder
            .with_size(egui::vec2(1400.0, 900.0))
            .allow_missing_glyphs()
            // The editor's canvas and layer rows have no accessible name yet.
            .with_accessibility_check(false)
            .with_context_setup(theme::apply)
            .build_eframe(|_| {
                let mut app = EditorApp {
                    settings,
                    // Never the user's own settings file.
                    settings_path: Some(settings_file),
                    ..Default::default()
                };
                app.templates.reload(Some(&templates));
                app.home.reload(&lib);
                app
            });
        h.run_steps(2);

        // Home -> the livery: its template opens, Claude is told which livery it is.
        click(&mut h, "Essai");
        wait_until_open(&mut h);
        let app = h.state();
        assert_eq!(app.doc.as_ref().map(|d| d.dir.clone()), Some(dir.clone()));
        assert!(app.project.is_some() && app.pins.as_ref().is_some_and(|p| p.pins.is_empty()));
        let document = app
            .shared
            .read()
            .unwrap()
            .project
            .as_ref()
            .unwrap()
            .document
            .clone();
        assert_eq!(
            document.map(|d| (d.name, d.dir)),
            Some(("Essai".to_owned(), dir.clone()))
        );

        // A pin and an imported image: the image is copied into the livery's folder.
        h.state_mut()
            .handle_pin_events(vec![viewer::PinEvent::Add(2000, 2000)]);
        // Its comment popup is left as it is (Escape would drop a new pin without comment).
        h.state_mut().editing_pin = None;
        h.state_mut().open_livery(skin);
        wait_until_open(&mut h);
        let app = h.state();
        assert!(app.doc.as_ref().is_some_and(|d| d.dirty));
        assert_eq!(
            app.livery.as_ref().map(|l| l.path.clone()),
            Some(dir.join("sources").join("base.png"))
        );
        assert!(dir.join("sources/base_region.png").is_file());
        assert!(app.livery_materials().is_some());

        // Layers: a fill of the selected piece (the roof and left flank), a text on it.
        let (fx, fy) = (2545, 3465);
        let ctx = h.ctx.clone();
        h.state_mut().select(&ctx, Some(84));
        h.state_mut().tab = SideTab::Livery;
        h.run_steps(2);
        add(&mut h, texts::ADD_FILL);
        add(&mut h, texts::ADD_TEXT);
        let layers = h.state().doc.as_ref().unwrap().project.layers.clone();
        assert_eq!(layers.len(), 2);
        assert!(matches!(
            layers[0].kind,
            Kind::Fill {
                piece: Some(84),
                ..
            }
        ));
        let Kind::Text { place, .. } = &layers[1].kind else {
            panic!("text expected")
        };
        assert_eq!(place.clip, edit::Clip::Piece(84));
        let text_at = (place.x as u32, place.y as u32);
        let px = |h: &Harness<'static, EditorApp>, x, y| {
            h.state()
                .composite
                .as_ref()
                .unwrap()
                .read()
                .unwrap()
                .image
                .pixel(x, y)
        };
        // The flank is the fill's red where the text is not.
        let away = (0..4096u32 * 4096)
            .map(|i| (i % 4096, i / 4096))
            .find(|&(x, y)| {
                h.state().pieces.as_ref().unwrap().piece_at(x, y) == Some(84)
                    && (x.abs_diff(text_at.0) > 600 || y.abs_diff(text_at.1) > 300)
            })
            .unwrap();
        assert_eq!(px(&h, away.0, away.1), Some([200, 32, 44, 255]));
        assert_eq!(px(&h, fx, fy).map(|p| p[3]), Some(255));
        // The text is selected: its handles are on screen, the arrows nudge it.
        assert!(h.state().viewer.gizmo.is_some());
        h.state_mut().viewer.frame([
            text_at.0 - 500,
            text_at.1 - 300,
            text_at.0 + 500,
            text_at.1 + 300,
        ]);
        shot(&mut h, "edit_text");
        // The mesh over everything, never in the texture: W, or the mesh layer's eye.
        let before = px(&h, away.0, away.1);
        h.key_press(egui::Key::W);
        h.run_steps(3);
        assert!(h.state().viewer.shown.wire);
        shot(&mut h, "edit_wire");
        let wire = h.state().wire_layer().expect("a mesh layer");
        let mut v = h
            .state()
            .composite
            .as_ref()
            .unwrap()
            .read()
            .unwrap()
            .visible
            .clone();
        v[wire] = true;
        h.state_mut().viewer.shown.wire = false;
        h.state_mut().set_visibility(&ctx, v);
        assert!(h.state().viewer.shown.wire);
        assert!(
            !h.state()
                .composite
                .as_ref()
                .unwrap()
                .read()
                .unwrap()
                .visible[wire]
        );
        assert_eq!(px(&h, away.0, away.1), before);
        h.key_press(egui::Key::W);
        h.run_steps(2);
        h.key_press(egui::Key::ArrowRight);
        h.run_steps(2);
        let moved =
            |h: &Harness<'static, EditorApp>| match &h.state().doc.as_ref().unwrap().project.layers
                [1]
            .kind
            {
                Kind::Text { place, .. } => place.x,
                _ => unreachable!(),
            };
        assert_eq!(moved(&h), text_at.0 as f32 + 1.0);
        // Undo, then redo, through the keyboard.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(2);
        assert_eq!(moved(&h), text_at.0 as f32);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
        h.run_steps(2);
        assert_eq!(moved(&h), text_at.0 as f32 + 1.0);

        // Export: the two TGAs in the livery's folder, the fill in the design.
        add(&mut h, texts::ADD_FILL);
        shot(&mut h, "edit_fill");
        click(&mut h, texts::DELETE);
        click(&mut h, texts::MORE_MENU);
        click(&mut h, texts::EXPORT_ONLY);
        for _ in 0..600 {
            h.step();
            if h.state().export_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(h.state().error.is_none(), "{:?}", h.state().error);
        let skin = image::open(dir.join("customskin.tga")).unwrap().into_rgb8();
        assert_eq!(skin.get_pixel(away.0, away.1).0, [200, 32, 44]);
        let region = image::open(dir.join("customskin_region.tga"))
            .unwrap()
            .into_rgb8();
        // The base image's region map (all sticker, blue) is the starting point.
        assert_eq!(region.get_pixel(away.0, away.1).0, [0, 0, 255]);

        // Ctrl+S writes the project and its thumbnail.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        h.run_steps(2);
        assert!(h.state().doc.as_ref().is_some_and(|d| !d.dirty));
        let saved = library::load(&dir).unwrap();
        assert_eq!(saved.project.pins.len(), 1);
        assert_eq!(saved.project.livery.as_deref(), Some("sources/base.png"));
        assert_eq!(saved.project.layers.len(), 2);
        assert!(saved.thumbnail().is_some());

        // Hidden livery, then home: saved on the way out, the template is closed.
        h.key_press(egui::Key::L);
        h.run_steps(2);
        assert!(h.state().doc.as_ref().is_some_and(|d| d.dirty));
        click(&mut h, texts::HOME);
        let app = h.state();
        assert!(app.doc.is_none() && app.project.is_none() && app.viewer.is_empty());
        assert!(app.shared.read().unwrap().project.is_none());
        assert!(library::load(&dir).unwrap().project.livery_hidden);

        // Opened again: the pin, the image and its hidden state are back, nothing to save.
        click(&mut h, "Essai");
        wait_until_open(&mut h);
        let app = h.state();
        assert_eq!(app.pins.as_ref().map(|p| p.pins.len()), Some(1));
        assert_eq!(app.livery.as_ref().map(|l| l.visible), Some(false));
        assert_eq!(app.doc.as_ref().map(|d| d.project.layers.len()), Some(2));
        // Hidden livery: the template shows, without the fill.
        assert_ne!(px(&h, away.0, away.1), Some([200, 32, 44, 255]));
        assert!(app.doc.as_ref().is_some_and(|d| !d.dirty));
        assert!(app.error.is_none(), "{:?}", app.error);

        // Claude's changes through MCP, done on the editor's frame.
        let command = |h: &mut Harness<'static, EditorApp>, tool: &str, args: serde_json::Value| {
            let (reply, mut rx) = lmueditor_mcp::reply_channel();
            h.state()
                .shared
                .write()
                .unwrap()
                .commands
                .push(lmueditor_mcp::Command {
                    tool: tool.to_owned(),
                    args,
                    reply,
                });
            for _ in 0..600 {
                h.step();
                if let Ok(answer) = rx.try_recv() {
                    return answer;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("no answer to {tool}");
        };
        let base = command(
            &mut h,
            "fill_piece",
            serde_json::json!({"piece": 0, "color": "#102030"}),
        )
        .unwrap();
        let layers = &h.state().doc.as_ref().unwrap().project.layers;
        assert_eq!(layers[0].id as u64, base["id"].as_u64().unwrap());
        assert_eq!(layers[0].name, texts::BASE_COLOR);
        assert!(h.state().doc.as_ref().unwrap().shown);
        let logo = root.join("logo.png");
        image::RgbaImage::from_pixel(64, 32, image::Rgba([0, 160, 80, 255]))
            .save(&logo)
            .unwrap();
        let added = command(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "image", "file": logo, "piece": 84, "width": 300, "rotation": -90}),
        )
        .unwrap();
        assert_eq!(added["layer"]["file"], "sources/logo.png");
        assert_eq!(
            added["layer"]["place"]["clip"],
            serde_json::json!({"piece": 84})
        );
        assert!(dir.join("sources/logo.png").is_file());
        let id = added["id"].clone();
        assert!(
            command(
                &mut h,
                "update_layer",
                serde_json::json!({"id": id, "color": "vert"})
            )
            .is_err()
        );
        assert!(
            command(
                &mut h,
                "update_layer",
                serde_json::json!({"id": id, "piece": 999})
            )
            .is_err()
        );
        assert!(
            command(
                &mut h,
                "add_layer",
                serde_json::json!({"type": "text", "text": "A", "font": "pas-une-police.ttf"})
            )
            .is_err()
        );
        assert!(command(&mut h, "add_layer", serde_json::json!({"type": "sticker"})).is_err());
        let moved = command(
            &mut h,
            "update_layer",
            serde_json::json!({"id": id, "x": 2500, "y": 3400}),
        )
        .unwrap();
        assert_eq!(moved["layer"]["place"]["x"], 2500.0);
        assert_eq!(h.state().doc.as_ref().unwrap().project.layers.len(), 4);

        // The new settings through MCP: a band, the roof part, a material, a cleaned logo.
        let band = command(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "band", "color": "#ffffff", "edge_width": 30, "edge_color": "#0055a4"}),
        )
        .unwrap();
        assert_eq!(band["layer"]["edge"]["width"], 30.0);
        assert_eq!(band["layer"]["place"]["y"], 2659.0);
        let roof = command(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "fill", "piece": 84, "part": "Toit", "color": "#111111", "material": "paint"}),
        )
        .unwrap();
        assert_eq!(
            roof["layer"]["area"],
            serde_json::json!([1846, 2272, 2834, 3060])
        );
        assert_eq!(roof["layer"]["material"], "Paint");
        assert!(
            command(
                &mut h,
                "update_layer",
                serde_json::json!({"id": roof["id"], "part": "Aileron"}),
            )
            .is_err()
        );
        let cleaned = command(
            &mut h,
            "update_layer",
            serde_json::json!({"id": id, "remove_background": true, "outline_width": 8, "recolor": "#ffffff"}),
        )
        .unwrap();
        assert_eq!(cleaned["layer"]["outline"]["width"], 8.0);
        assert_eq!(cleaned["layer"]["remove_background"], true);
        for l in [&band, &roof] {
            command(&mut h, "remove_layer", serde_json::json!({"id": l["id"]})).unwrap();
        }
        // Sending to the game without its folder: refused, the folders dialog opens.
        assert!(command(&mut h, "export", serde_json::json!({"to_game": true})).is_err());
        assert!(h.state().settings_window.open);
        h.state_mut().settings_window.open = false;
        // The app's settings file is not touched by the test: only the folder in memory.
        h.state_mut().settings.game.liveries = Some(game.clone());
        let sent = command(&mut h, "export", serde_json::json!({"to_game": true})).unwrap();
        let put_aside = sent["sent_to_game"]["previous_livery_put_aside_in"]
            .as_str()
            .expect("the user's livery put aside");
        assert_eq!(
            std::fs::read(Path::new(put_aside).join("customskin.tga")).unwrap(),
            b"their livery"
        );
        assert_eq!(
            std::fs::read(game.join("customskin.tga")).unwrap(),
            std::fs::read(dir.join("customskin.tga")).unwrap()
        );
        assert_eq!(
            h.state().settings.sent.as_ref().map(|s| s.livery.clone()),
            Some(dir.clone())
        );
        assert!(root.join("settings.json").is_file());
        // Sent again after a change: LMUEditor's own livery is replaced, nothing put aside.
        command(
            &mut h,
            "update_layer",
            serde_json::json!({"id": id, "x": 2510}),
        )
        .unwrap();
        let again = command(&mut h, "export", serde_json::json!({"to_game": true})).unwrap();
        assert!(again["sent_to_game"]["previous_livery_put_aside_in"].is_null());
        assert_eq!(
            std::fs::read_dir(game.join("ancienne_livree"))
                .unwrap()
                .count(),
            1
        );
        let exported = command(&mut h, "export", serde_json::json!({})).unwrap();
        assert!(
            exported["skin"]
                .as_str()
                .unwrap()
                .ends_with("customskin.tga")
        );
        // Claude sees the layers it made.
        h.run_steps(2);
        let shared = h.state().shared.read().unwrap();
        let doc = shared.project.as_ref().unwrap().document.as_ref().unwrap();
        assert_eq!(doc.layers.len(), 4);
        drop(shared);
        assert!(h.state().error.is_none(), "{:?}", h.state().error);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The app on a BMW livery of a fresh library, for the tests below.
    fn editor_on_bmw(tag: &str) -> Option<(Harness<'static, EditorApp>, PathBuf, PathBuf)> {
        let templates =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/LiveryTemplates");
        let psd = templates.join("Template_GT3_BMWM4LMGT3_2025.psd");
        if !psd.is_file() {
            eprintln!("skipped: {} not found", psd.display());
            return None;
        }
        let root = std::env::temp_dir().join(format!("lmueditor-app-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("lib");
        let dir = library::create(&lib, "Essai", &psd).unwrap().dir;
        let settings = Settings {
            game: GameFolders {
                templates: Some(templates.clone()),
                liveries: None,
            },
            library: Some(lib.clone()),
            sent: None,
            claude_model: None,
            logos: None,
            requests: Vec::new(),
            skipped_update: None,
        };
        let settings_file = root.join("settings.json");
        let mut builder = Harness::builder();
        if std::env::var_os("LMUEDITOR_UI_SHOTS").is_some() {
            let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
            setup.instance_descriptor.backends = wgpu::Backends::DX12;
            setup.power_preference = wgpu::PowerPreference::HighPerformance;
            builder = builder.wgpu_setup(egui_wgpu::WgpuSetup::CreateNew(setup));
        }
        let mut h = builder
            .with_size(egui::vec2(1400.0, 1000.0))
            .allow_missing_glyphs()
            .with_accessibility_check(false)
            .with_context_setup(theme::apply)
            .build_eframe(|_| {
                let mut app = EditorApp {
                    settings,
                    settings_path: Some(settings_file),
                    fonts: edit::common_fonts(),
                    ..Default::default()
                };
                app.templates.reload(Some(&templates));
                app.home.reload(&lib);
                app
            });
        h.run_steps(2);
        click(&mut h, "Essai");
        wait_until_open(&mut h);
        Some((h, root, dir))
    }

    fn layers(h: &Harness<'static, EditorApp>) -> Vec<EditLayer> {
        h.state().doc.as_ref().unwrap().project.layers.clone()
    }

    fn pixel(h: &Harness<'static, EditorApp>, x: u32, y: u32) -> [u8; 4] {
        let c = h.state().composite.as_ref().unwrap().read().unwrap();
        c.image.pixel(x, y).unwrap()
    }

    #[test]
    fn zones_parts_materials_logos_and_copy_paste() {
        let Some((mut h, root, dir)) = editor_on_bmw("zones") else {
            return;
        };
        // The roof alone: a fill of the roof-and-left-side piece, limited to its "Toit" part.
        let ctx = h.ctx.clone();
        h.state_mut().select(&ctx, Some(84));
        h.state_mut().tab = SideTab::Livery;
        h.run_steps(2);
        add(&mut h, texts::ADD_FILL);
        let roof = h
            .state()
            .profile
            .as_ref()
            .unwrap()
            .profile
            .parts_of(84)
            .next()
            .unwrap()
            .area;
        if let Kind::Fill { area, color, .. } =
            &mut h.state_mut().doc.as_mut().unwrap().project.layers[0].kind
        {
            *area = Some(roof);
            *color = [10, 10, 10];
        }
        h.run_steps(3);
        assert_eq!(pixel(&h, 2300, 2500), [10, 10, 10, 255]); // the roof
        let side = (0..4096u32 * 4096)
            .map(|i| (i % 4096, i / 4096))
            .find(|&(x, y)| {
                y > 3200 && h.state().pieces.as_ref().unwrap().piece_at(x, y) == Some(84)
            })
            .unwrap();
        assert_ne!(pixel(&h, side.0, side.1), [10, 10, 10, 255]); // the side keeps its colour

        // A band along the car, on its axis, with pinstripes; then stretched by its handles.
        add(&mut h, texts::ADD_BAND);
        let band = layers(&h).last().cloned().unwrap();
        let Kind::Zone {
            height,
            edge,
            place,
            ..
        } = &band.kind
        else {
            panic!("a zone")
        };
        assert_eq!((*height, place.y), (330.0, 2659.0));
        assert!(edge.is_some());
        assert_eq!(pixel(&h, 2300, 2659), [242, 242, 240, 255]); // white centre on the roof
        // Pinstripe: 165 + 18 + 21 off the axis.
        assert_eq!(pixel(&h, 2300, 2659 - 165 - 18 - 21), [200, 24, 38, 255]);
        let g = h.state().viewer.gizmo.expect("handles");
        assert!(g.stretch);
        let doc = h.state_mut().doc.as_mut().unwrap();
        doc.edit
            .drag(&mut doc.project.layers, viewer::GizmoEvent::Begin);
        doc.edit.drag(
            &mut doc.project.layers,
            viewer::GizmoEvent::Stretch(1.0, 0.5),
        );
        doc.edit
            .drag(&mut doc.project.layers, viewer::GizmoEvent::End);
        let all = layers(&h);
        let Kind::Zone { height, .. } = &all.last().unwrap().kind else {
            unreachable!()
        };
        assert_eq!(*height, 165.0);
        shot(&mut h, "zones_band");

        // An ellipse and a rectangle; the rectangle given the carbon material.
        add(&mut h, texts::ADD_ELLIPSE);
        add(&mut h, texts::ADD_ZONE);
        let n = layers(&h).len();
        assert_eq!(n, 4);
        h.state_mut().doc.as_mut().unwrap().project.layers[n - 1]
            .set_region_material(Some(lmueditor_core::pieces::Material::Carbon));
        h.run_steps(2);

        // A logo on a white background: background removed, recoloured, outlined.
        let logo = root.join("logo.png");
        let mut img = image::RgbaImage::from_pixel(80, 40, image::Rgba([255, 255, 255, 255]));
        for y in 10..30 {
            for x in 10..70 {
                img.put_pixel(x, y, image::Rgba([0, 0, 200, 255]));
            }
        }
        img.save(&logo).unwrap();
        let file = library::import_source(&dir, &logo).unwrap();
        h.state_mut().add_layer(
            EditLayer {
                id: 0,
                name: "Logo".into(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Image {
                    file,
                    width: 400.0,
                    place: edit::Placement {
                        x: 2300.0,
                        y: 2500.0,
                        rotation: 0.0,
                        clip: edit::Clip::Piece(84),
                        sticker: true,
                        warp: Default::default(),
                    },
                    remove_background: true,
                    recolor: Some([250, 200, 0]),
                    outline: Some(edit::Outline {
                        width: 10.0,
                        color: [255, 255, 255],
                    }),
                    shadow: None,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
        h.run_steps(3);
        assert_eq!(pixel(&h, 2300, 2500), [250, 200, 0, 255]); // recoloured
        assert_eq!(pixel(&h, 2300, 2500 - 50 - 5), [255, 255, 255, 255]); // the contour
        // The white background is gone: the band shows beside the logo.
        assert_ne!(pixel(&h, 2300 - 190, 2500 - 90), [255, 255, 255, 255]);
        shot(&mut h, "zones_logo");

        // Dragged to the bottom of the stack: the logo goes under the band.
        let logo_id = layers(&h).last().unwrap().id;
        h.state_mut()
            .handle_livery_action(&ctx, livery_panel::LiveryAction::Move(logo_id, 0, None));
        h.run_steps(2);
        assert_eq!(layers(&h)[0].id, logo_id);

        // Copy, then paste: a copy, offset, in the same livery.
        h.state_mut().doc.as_mut().unwrap().edit.selected = Some(logo_id);
        h.event(egui::Event::Copy);
        h.step();
        let copied = h
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            });
        let copied = copied.expect("the layer in the clipboard");
        assert!(copied.contains("lmueditor_layer"));
        h.event(egui::Event::Paste(copied));
        h.run_steps(2);
        let all = layers(&h);
        assert_eq!(all.len(), 6);
        let pasted = all
            .iter()
            .find(|l| l.id != logo_id && l.name == "Logo")
            .unwrap();
        assert_eq!(pasted.placement().unwrap().x, 2324.0);

        // Its palette: the colours already used.
        let palette = layer_editor::palette(&all);
        assert!(palette.contains(&[10, 10, 10]) && palette.contains(&[200, 24, 38]));

        // Export: the carbon zone is carbon in the region map, the logo a sticker, the roof
        // fill leaves the map alone.
        click(&mut h, texts::MORE_MENU);
        click(&mut h, texts::EXPORT_ONLY);
        for _ in 0..600 {
            h.step();
            if h.state().export_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(h.state().error.is_none(), "{:?}", h.state().error);
        let region = image::open(dir.join("customskin_region.tga"))
            .unwrap()
            .into_rgb8();
        let zone = layers(&h)
            .into_iter()
            .find(|l| l.material.is_some())
            .unwrap();
        let p = zone.placement().unwrap();
        assert_eq!(region.get_pixel(p.x as u32, p.y as u32).0, [255, 0, 0]);
        assert_eq!(region.get_pixel(2300, 2500).0, [0, 0, 255]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Colour of the livery rasters at (x, y), topmost first (copies included).
    fn drawn(h: &Harness<'static, EditorApp>, x: u32, y: u32) -> Option<[u8; 3]> {
        let doc = h.state().doc.as_ref().unwrap();
        let (rasters, _) = doc.edit.rasters(&doc.project.layers);
        rasters.iter().rev().find_map(|r| match &**r {
            edit::Raster::Pixels {
                x0,
                y0,
                w,
                h,
                pixels,
            } => {
                let (dx, dy) = (x as i32 - x0, y as i32 - y0);
                if dx < 0 || dy < 0 || dx >= *w as i32 || dy >= *h as i32 {
                    return None;
                }
                let p = &pixels[(dy as usize * *w as usize + dx as usize) * 4..][..4];
                (p[3] > 0).then(|| [p[0], p[1], p[2]])
            }
            edit::Raster::Fill { .. } | edit::Raster::Material(_) | edit::Raster::Blend(..) => None,
        })
    }

    #[test]
    fn a_logo_copied_on_the_other_side() {
        let Some((mut h, root, dir)) = editor_on_bmw("mirror") else {
            return;
        };
        h.state_mut().tab = SideTab::Livery;
        // Red on its left half, blue on its right: shows how the copy is turned.
        let logo = root.join("flag.png");
        let img = image::RgbaImage::from_fn(100, 40, |x, _| {
            image::Rgba(if x < 50 { [220, 0, 0, 255] } else { [0, 0, 220, 255] })
        });
        img.save(&logo).unwrap();
        let file = library::import_source(&dir, &logo).unwrap();
        h.state_mut().add_layer(
            EditLayer {
                id: 0,
                name: "Équipe".into(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Image {
                    file,
                    width: 200.0,
                    place: edit::Placement {
                        x: 1818.0,
                        y: 3522.0,
                        rotation: 0.0,
                        clip: edit::Clip::Piece(84),
                        sticker: true,
                        warp: Default::default(),
                    },
                    remove_background: false,
                    recolor: None,
                    outline: None,
                    shadow: None,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
        h.run_steps(3);
        const RED: Option<[u8; 3]> = Some([220, 0, 0]);
        const BLUE: Option<[u8; 3]> = Some([0, 0, 220]);
        assert_eq!((drawn(&h, 1768, 3522), drawn(&h, 1868, 3522)), (RED, BLUE));
        assert_eq!(drawn(&h, 1768, 1797), None);

        // Ticked in the inspector: the copy on the right door, turned to read from outside.
        h.get_by_role_and_label(egui::Role::CheckBox, texts::MIRROR_COPY)
            .click();
        h.run_steps(3);
        assert!(layers(&h)[0].mirror.is_some());
        assert_eq!((drawn(&h, 1768, 1797), drawn(&h, 1868, 1797)), (BLUE, RED));
        shot(&mut h, "mirror_copy");

        // It follows the layer.
        h.state_mut().doc.as_mut().unwrap().project.layers[0]
            .placement_mut()
            .unwrap()
            .x = 1918.0;
        h.run_steps(3);
        assert_eq!(drawn(&h, 1968, 1797), RED);
        // Same way round, if asked.
        h.state_mut().doc.as_mut().unwrap().project.layers[0].mirror =
            Some(edit::MirrorCopy {
                turn: edit::Turn::Same,
            });
        h.run_steps(3);
        assert_eq!((drawn(&h, 1868, 1797), drawn(&h, 1968, 1797)), (RED, BLUE));

        // Separated: a layer of its own, drawn the same, the original without its copy.
        click(&mut h, texts::DETACH_MIRROR);
        let all = layers(&h);
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|l| l.mirror.is_none()));
        assert_eq!(all[1].name, texts::other_side_name("Équipe"));
        assert_eq!(all[1].placement().unwrap().clip, edit::Clip::Piece(59));
        assert_eq!(h.state().doc.as_ref().unwrap().edit.selected, Some(all[1].id));
        assert_eq!((drawn(&h, 1868, 1797), drawn(&h, 1968, 1797)), (RED, BLUE));
        shot(&mut h, "mirror_detached");

        // Through MCP: a fill of the left door copied on the right one; a copy with nowhere
        // to go, or turned an unknown way, is refused.
        let added = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "fill", "piece": 84, "part": "Flanc gauche", "mirror": true}),
            )
            .unwrap();
        assert_eq!(added["layer"]["mirror"], serde_json::json!({"turn": "auto"}));
        let bonnet = h.state().pieces.as_ref().unwrap().piece_at(868, 2659).unwrap();
        let refused = h.state_mut().run_command(
            "add_layer",
            serde_json::json!({"type": "fill", "piece": bonnet, "mirror": true}),
        );
        assert!(refused.unwrap_err().contains("no copy possible"));
        let id = all[0].id;
        let bad = h.state_mut().run_command(
            "update_layer",
            serde_json::json!({"id": id, "mirror_turn": "flipped"}),
        );
        assert!(bad.is_err());
        assert!(layers(&h)[0].mirror.is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_logo_grown_to_the_largest_size_of_its_piece() {
        let Some((mut h, root, dir)) = editor_on_bmw("fit") else {
            return;
        };
        h.state_mut().tab = SideTab::Livery;
        let logo = root.join("wide.png");
        image::RgbaImage::from_pixel(300, 100, image::Rgba([0, 90, 160, 255]))
            .save(&logo)
            .unwrap();
        let file = library::import_source(&dir, &logo).unwrap();
        let mut layer = EditLayer {
            id: 0,
            name: "Sponsor".into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Image {
                file,
                width: 200.0,
                place: edit::Placement {
                    x: 1818.0,
                    y: 3522.0,
                    rotation: 0.0,
                    clip: edit::Clip::Piece(84),
                    sticker: true,
                    warp: Default::default(),
                },
                remove_background: false,
                recolor: None,
                outline: None,
                shadow: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        };
        h.state_mut().add_layer(layer.clone(), false);
        h.run_steps(3);
        click(&mut h, texts::FIT_LARGEST);
        let grown = layers(&h).remove(0);
        let Kind::Image { width, place, .. } = &grown.kind else {
            unreachable!()
        };
        // Grown on the door, between the template's window strip and number plates.
        assert!(*width > 300.0, "{width}");
        assert!(place.y > 3200.0 && place.clip == edit::Clip::Piece(84));
        assert!(h.state().error.is_none());
        shot(&mut h, "fit_largest");
        // One undo brings it back.
        h.state_mut().doc.as_mut().unwrap().edit.selected = Some(grown.id);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(3);
        assert_eq!(layers(&h)[0].kind, layer.kind);

        // Off every piece: refused with the reason.
        layer.placement_mut().unwrap().clip = edit::Clip::Pieces;
        layer.placement_mut().unwrap().x = 2.0;
        layer.placement_mut().unwrap().y = 2.0;
        h.state_mut().add_layer(layer, false);
        h.run_steps(3);
        click(&mut h, texts::FIT_LARGEST);
        let error = h.state().error.clone().unwrap_or_default();
        assert!(error.contains("aucune pièce"), "{error}");

        // Through MCP, with a wider margin: a little smaller than with the default one.
        let id = layers(&h)[0].id;
        let fitted = h
            .state_mut()
            .run_command("fit_layer", serde_json::json!({"id": id, "margin": 30}))
            .unwrap();
        let w = fitted["layer"]["width"].as_f64().unwrap() as f32;
        assert!(w > 200.0 && w < *width, "{w} vs {width}");
        let off = layers(&h)[1].id;
        let refused = h
            .state_mut()
            .run_command("fit_layer", serde_json::json!({"id": off}));
        assert!(refused.is_err());

        // The materials view shows the logo as the export writes it: sticker, then the
        // material chosen for it; it is rebuilt when the layer changes.
        let (x, y) = {
            let p = *layers(&h)[0].placement().unwrap();
            (p.x as u32, p.y as u32)
        };
        h.state_mut().viewer.shown.materials = true;
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        let map = h.state().materials_map().unwrap();
        eprintln!("materials map in {:?}", t0.elapsed());
        assert_eq!(map[(y * 4096 + x) as usize], Material::Sticker as u8);
        let shown_for = |h: &Harness<'static, EditorApp>| {
            h.state().materials_of.as_ref().map(|s| s.layers.clone())
        };
        assert_eq!(shown_for(&h), Some(layers(&h)));
        h.state_mut().doc.as_mut().unwrap().project.layers[0]
            .set_region_material(Some(Material::Other));
        h.run_steps(3);
        assert_eq!(shown_for(&h), Some(layers(&h)));
        let map = h.state().materials_map().unwrap();
        assert_eq!(map[(y * 4096 + x) as usize], Material::Other as u8);
        shot(&mut h, "materials_view");
        // Changed while the view is hidden (Claude at work): shown again, it is up to date.
        h.state_mut().viewer.shown.materials = false;
        h.run_steps(2);
        h.state_mut().doc.as_mut().unwrap().project.layers[0]
            .set_region_material(Some(Material::Carbon));
        h.run_steps(2);
        h.state_mut().viewer.shown.materials = true;
        h.run_steps(3);
        assert_eq!(shown_for(&h), Some(layers(&h)));
        // Claude's renders and probes see the same map once it is made.
        let t0 = std::time::Instant::now();
        loop {
            h.run_steps(1);
            let shared = h.state().shared.read().unwrap();
            let m = shared
                .project
                .as_ref()
                .and_then(|p| p.livery_materials.clone());
            if m.is_some_and(|m| m[(y * 4096 + x) as usize] == Material::Carbon as u8) {
                break;
            }
            drop(shared);
            assert!(t0.elapsed().as_secs() < 20, "the shared map never followed");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A car of two sides (a pair across the axis) and a roof on the axis, 256 texels.
    fn small_car() -> Pieces {
        use lmueditor_core::pieces::{MaskSource, Mirror, Piece};
        let n = 256u32;
        let mut labels = vec![0u16; (n * n) as usize];
        let mut pieces = Vec::new();
        for (id, [x0, y0, x1, y1], mirror) in [
            (1u16, [20, 20, 236, 100], Mirror::Pair(2)),
            (2, [20, 156, 236, 236], Mirror::Pair(1)),
            (3, [80, 110, 176, 146], Mirror::Centered),
        ] {
            for y in y0..y1 {
                for x in x0..x1 {
                    labels[(y * n + x) as usize] = id;
                }
            }
            pieces.push(Piece {
                id,
                bbox: [x0, y0, x1, y1],
                area: ((x1 - x0) * (y1 - y0)) as u64,
                mirror,
                mirror_share: 1.0,
                materials: [1.0, 0.0, 0.0, 0.0],
            });
        }
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: n,
            axis_score: 1.0,
            region_layers: Vec::new(),
            pieces,
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    #[test]
    fn generated_variants_come_as_concepts_and_one_is_kept() {
        let project: LiveryProject = serde_json::from_value(serde_json::json!({
            "version": 1, "name": "Essai", "car": "Test",
            "template": {"file": "t.psd", "path": "t.psd"},
            "created": "", "modified": "",
        }))
        .unwrap();
        let mut app = EditorApp {
            pieces: Some(Arc::new(small_car())),
            ..Default::default()
        };
        app.doc = Some(Doc {
            dir: std::env::temp_dir(),
            project,
            dirty: false,
            shown: true,
            saved_layers: Vec::new(),
            saved_folders: Vec::new(),
            edit: Default::default(),
            dirty_since: None,
        });
        // The user's own logo stays on top of what is generated.
        app.add_layer(
            EditLayer {
                id: 0,
                name: "mien".into(),
                visible: true,
                opacity: 1.0,
                kind: Kind::Fill {
                    color: [1, 2, 3],
                    piece: Some(3),
                    area: None,
                },
                material: None,
                mirror: None,
                material_only: false,
                style: Default::default(),
            },
            false,
        );
        let concepts = |app: &EditorApp| -> Vec<(u32, bool, usize)> {
            let doc = app.doc.as_ref().unwrap();
            doc.project
                .folders
                .iter()
                .filter(|f| f.concept)
                .map(|f| (f.id, f.visible, f.layers.len()))
                .collect()
        };
        let brief = app.generator.brief();
        app.generate_livery(&brief);
        let first = concepts(&app);
        assert_eq!(first.len(), generator::VARIANTS);
        assert_eq!(
            first.iter().filter(|c| c.1).count(),
            1,
            "one variant shown at a time"
        );
        assert!(first.iter().all(|c| c.2 >= 2));
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.project.layers.last().unwrap().name, "mien");
        // Every layer has its own id.
        let mut ids: Vec<u32> = doc.project.layers.iter().map(|l| l.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), doc.project.layers.len());

        // Other variants replace these.
        app.generator.seed += 1;
        let brief = app.generator.brief();
        app.generate_livery(&brief);
        let second = concepts(&app);
        assert_eq!(second.len(), generator::VARIANTS);
        let total: usize = second.iter().map(|c| c.2).sum();
        assert_eq!(app.doc.as_ref().unwrap().project.layers.len(), total + 1);

        // One kept: the others go, and the next ones go next to it.
        app.handle_concept(assist::ConceptAction::Keep(second[1].0));
        assert!(concepts(&app).is_empty());
        let kept = app.doc.as_ref().unwrap().project.layers.len();
        assert_eq!(kept, second[1].2 + 1);
        let brief = app.generator.brief();
        app.generate_livery(&brief);
        let doc = app.doc.as_ref().unwrap();
        assert!(doc.project.folders.iter().any(|f| f.id == second[1].0));
        assert_eq!(concepts(&app).len(), generator::VARIANTS);
    }

    #[test]
    fn the_generator_window_asks_for_variants() {
        let mut h = Harness::builder()
            .with_size(Vec2::new(900.0, 700.0))
            .allow_missing_glyphs()
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui,
                 g: &mut (
                    generator::Generator,
                    Option<lmueditor_core::generate::Brief>,
                )| {
                    if let generator::GeneratorAction::Generate(b) = g.0.ui(ui.ctx(), &[[9, 9, 9]])
                    {
                        g.1 = Some(b);
                    }
                },
                (
                    generator::Generator {
                        open: true,
                        ..Default::default()
                    },
                    None,
                ),
            );
        h.run_steps(2);
        if let Some(dir) = std::env::var_os("LMUEDITOR_UI_SHOTS") {
            h.render()
                .expect("a rendered frame")
                .save(Path::new(&dir).join("generator.png"))
                .unwrap();
        }
        h.get_by_role_and_label(egui::Role::Button, "Bandes")
            .click();
        h.run_steps(2);
        // The second colour set by hand, the accent left to the generator.
        h.get_all_by_role_and_label(egui::Role::Button, texts::GEN_AUTO)
            .next()
            .unwrap()
            .click();
        h.run_steps(2);
        click_in(&mut h, texts::GEN_GO);
        let brief = h.state().1.clone().expect("a brief");
        assert_eq!(brief.look, lmueditor_core::generate::Look::Stripes);
        assert_eq!(brief.colors.len(), 2);
        // Asked again: other variants.
        h.state_mut().0.made = vec![1];
        h.run_steps(2);
        click_in(&mut h, texts::GEN_AGAIN);
        assert_ne!(h.state().1.as_ref().unwrap().seed, brief.seed);
    }

    fn click_in<S>(h: &mut Harness<'static, S>, label: &str) {
        h.get_by_role_and_label(egui::Role::Button, label).click();
        h.run_steps(2);
    }

    #[test]
    fn claude_manages_folders() {
        let layer = |id: u32| EditLayer {
            id,
            name: format!("l{id}"),
            visible: true,
            opacity: 1.0,
            kind: Kind::Fill {
                color: [0, 0, 0],
                piece: Some(1),
                area: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        };
        let mut layers: Vec<EditLayer> = (1..=5).map(layer).collect();
        let mut all = Vec::new();
        let ask = |json: serde_json::Value,
                   layers: &mut Vec<EditLayer>,
                   all: &mut Vec<folders::Folder>| {
            let f: lmueditor_mcp::FolderArgs = serde_json::from_value(json).unwrap();
            folder_command(&f, layers, all)
        };
        let ids = |layers: &[EditLayer]| layers.iter().map(|l| l.id).collect::<Vec<_>>();
        // Created with two layers: they gather where the topmost is.
        ask(
            serde_json::json!({"action": "create", "name": "Sponsors", "layers": [1, 4]}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        assert_eq!(all[0].layers, [1, 4]);
        assert_eq!(ids(&layers), [2, 3, 1, 4, 5]);
        ask(
            serde_json::json!({"action": "put", "folder": "sponsors", "layers": [2]}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        assert_eq!(ids(&layers), [3, 1, 4, 2, 5]);
        ask(
            serde_json::json!({"action": "rename", "folder": "Sponsors", "name": "Partenaires"}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        ask(
            serde_json::json!({"action": "hide", "folder": "Partenaires"}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        assert!(!all[0].visible);
        // Moved to the bottom, above nothing: then to the top.
        ask(
            serde_json::json!({"action": "move", "folder": "Partenaires", "above": 3}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        assert_eq!(ids(&layers), [3, 1, 4, 2, 5]);
        ask(
            serde_json::json!({"action": "move", "folder": "Partenaires"}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        assert_eq!(ids(&layers), [3, 5, 1, 4, 2]);
        // Out of it, then the folder deleted with what is left in it.
        ask(
            serde_json::json!({"action": "put", "folder": "", "layers": [1]}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        ask(
            serde_json::json!({"action": "delete", "folder": "Partenaires", "with_layers": true}),
            &mut layers,
            &mut all,
        )
        .unwrap();
        assert!(all.is_empty());
        assert_eq!(ids(&layers), [3, 5, 1]);
        // What cannot be done is said.
        for bad in [
            serde_json::json!({"action": "rename", "folder": "Nope", "name": "x"}),
            serde_json::json!({"action": "create", "name": "X", "layers": [42]}),
            serde_json::json!({"action": "explode"}),
        ] {
            assert!(ask(bad, &mut layers, &mut all).is_err());
        }
    }

    /// A tour of the editor for pictures: `LMUEDITOR_TOUR=<templates folder>` (its first PSD)
    /// and `LMUEDITOR_UI_SHOTS=<folder>`. Run with `--ignored ui_tour`.
    #[test]
    #[ignore]
    fn ui_tour() {
        let Some(templates) = std::env::var_os("LMUEDITOR_TOUR").map(PathBuf::from) else {
            return;
        };
        let psd = std::fs::read_dir(&templates)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "psd"))
            .expect("a PSD");
        let root = std::env::temp_dir().join(format!("lmueditor-tour-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("lib");
        let livery = library::create(&lib, "Raccoon Racing", &psd).unwrap().dir;
        // Off Windows, its fonts are not there: one of the machine's, in the livery.
        if let Some(f) = std::env::var_os("LMUEDITOR_TOUR_FONT") {
            std::fs::copy(&f, livery.join("sources/font.ttf")).unwrap();
        }
        let settings = Settings {
            game: GameFolders {
                templates: Some(templates.clone()),
                liveries: Some(root.join("Liveries")),
            },
            library: Some(lib.clone()),
            sent: None,
            claude_model: None,
            logos: None,
            requests: Vec::new(),
            skipped_update: None,
        };
        let size = std::env::var("LMUEDITOR_TOUR_SIZE")
            .ok()
            .and_then(|s| {
                let (w, h) = s.split_once('x')?;
                Some(egui::vec2(w.parse().ok()?, h.parse().ok()?))
            })
            .unwrap_or(egui::vec2(1440.0, 900.0));
        let mut h = Harness::builder()
            .with_size(size)
            .allow_missing_glyphs()
            .with_accessibility_check(false)
            .with_context_setup(theme::apply)
            .wgpu()
            .build_eframe(|_| {
                let mut app = EditorApp {
                    settings,
                    settings_path: Some(root.join("settings.json")),
                    fonts: edit::common_fonts(),
                    ..Default::default()
                };
                app.templates.reload(Some(&templates));
                app.home.reload(&lib);
                app
            });
        h.run_steps(2);
        shot(&mut h, "tour_0_home");
        click(&mut h, "Raccoon Racing");
        wait_until_open(&mut h);
        shot(&mut h, "tour_1_open");
        // Easy to pick up: the Calque menu adds a layer, Escape brings the selection tool
        // back, a right-click on a layer removes it.
        click(&mut h, texts::MENU_LAYER);
        click(&mut h, &texts::menu_add(texts::ADD_FILL));
        h.run_steps(2);
        assert_eq!(h.state().doc.as_ref().unwrap().project.layers.len(), 1);
        h.state_mut().paint.tool = paint::Tool::Brush;
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert_eq!(h.state().paint.tool, paint::Tool::Select);
        let first = h.state().doc.as_ref().unwrap().project.layers[0].id;
        let egui_ctx = h.ctx.clone();
        h.state_mut()
            .handle_livery_action(&egui_ctx, livery_panel::LiveryAction::Delete(first));
        h.run_steps(2);
        assert!(h.state().doc.as_ref().unwrap().project.layers.is_empty());
        // A few layers, as a livery in progress has.
        let piece = {
            let app = h.state();
            let p = app.pieces.as_ref().expect("pieces");
            p.piece_at(1000, 900).expect("a piece at the door")
        };
        h.state_mut().selected = Some(piece);
        h.run_steps(2);
        shot(&mut h, "tour_2_piece");
        h.state_mut().selected = None;
        let cmd = |h: &mut Harness<'static, EditorApp>, tool: &str, args: serde_json::Value| {
            h.state_mut().run_command(tool, args).unwrap();
            h.run_steps(2);
        };
        cmd(
            &mut h,
            "fill_piece",
            serde_json::json!({"piece": 0, "color": "#1d3f8f"}),
        );
        cmd(
            &mut h,
            "fill_piece",
            serde_json::json!({"piece": piece, "color": "#d01c28"}),
        );
        cmd(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "band", "color": "#f2f2f0"}),
        );
        cmd(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "text", "text": "87", "size": 260, "piece": piece, "color": "#ffffff", "folder": "Numéro", "font": "sources/font.ttf"}),
        );
        cmd(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "text", "text": "RACCOON", "size": 120, "piece": piece, "color": "#ffd21f", "folder": "Sponsors", "mirror": true, "font": "sources/font.ttf"}),
        );
        cmd(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "zone", "piece": piece, "color": "#000000", "material": "paint", "material_only": true, "name": "Gomme à carbone"}),
        );
        h.state_mut().tab = SideTab::Livery;
        h.run_steps(3);
        shot(&mut h, "tour_3_layer_selected");
        let first = h.state().doc.as_ref().unwrap().project.layers[1].id;
        h.state_mut().doc.as_mut().unwrap().edit.selected = Some(first);
        h.run_steps(3);
        shot(&mut h, "tour_4_fill_selected");
        // A logo limited to a piece with a long name: its inspector.
        let logo = h
            .state()
            .doc
            .as_ref()
            .unwrap()
            .project
            .layers
            .iter()
            .find(|l| l.name == "RACCOON")
            .map(|l| l.id);
        h.state_mut().doc.as_mut().unwrap().edit.selected = logo;
        h.run_steps(3);
        shot(&mut h, "tour_4b_text_selected");
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        click(&mut h, texts::MENU_HELP);
        click(&mut h, texts::HELP);
        h.run_steps(2);
        assert!(h.state().help_open, "the help stays open");
        shot(&mut h, "tour_4c_help");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().tab = SideTab::Layers;
        h.run_steps(3);
        shot(&mut h, "tour_5_template_layers");
        click(&mut h, texts::VIEW_MENU);
        shot(&mut h, "tour_5b_view_menu");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().tab = SideTab::Pins;
        h.run_steps(3);
        shot(&mut h, "tour_6_pins");
        h.state_mut().tab = SideTab::Claude;
        h.run_steps(3);
        shot(&mut h, "tour_7_claude");
        h.state_mut().tab = SideTab::Livery;
        h.state_mut().viewer.shown.materials = true;
        h.run_steps(4);
        shot(&mut h, "tour_8_materials");
        h.state_mut().viewer.shown.materials = false;
        // A tricolour liseré along a rounded corner of the piece, one path layer.
        let edge = {
            let app = h.state();
            let p = app.pieces.as_ref().unwrap();
            let bb = p.piece(piece).unwrap().bbox;
            let from = [bb[0] as f32, bb[1] as f32 + 400.0];
            let to = [bb[0] as f32 + 500.0, bb[1] as f32];
            p.edge_line(piece, Some((from, to)), false, 9.0, 16.0)
                .unwrap()
                .0
        };
        cmd(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "path", "points": edge, "width": 18, "piece": piece,
                "colors": ["#0055a4", "#ffffff", "#ef4135"], "name": "Liseré FR"}),
        );
        let bb = h
            .state()
            .pieces
            .as_ref()
            .unwrap()
            .piece(piece)
            .unwrap()
            .bbox;
        h.state_mut()
            .viewer
            .frame([bb[0], bb[1], bb[0] + 520, bb[1] + 420]);
        h.run_steps(4);
        shot(&mut h, "tour_10_path");
        let px = |h: &Harness<'static, EditorApp>, x, y| {
            h.state()
                .composite
                .as_ref()
                .unwrap()
                .read()
                .unwrap()
                .image
                .pixel(x, y)
        };
        // A grey then red liseré round the window of the rear piece: exact to the texel.
        let rear = h
            .state()
            .pieces
            .as_ref()
            .unwrap()
            .piece_at(3000, 600)
            .unwrap();
        cmd(
            &mut h,
            "add_layer",
            serde_json::json!({"type": "border", "piece": rear, "edges": "holes",
                "bands": [{"width": 6, "color": "#a0a0a0"}, {"width": 8, "color": "#d01010"}],
                "name": "Liseré vitre"}),
        );
        // The window spans x 3100..3600: 6 texels of grey left of it, then 8 of red.
        for (x, want) in [
            (3099, Some([160, 160, 160])),
            (3094, Some([160, 160, 160])),
            (3093, Some([208, 16, 16])),
            (3086, Some([208, 16, 16])),
        ] {
            assert_eq!(px(&h, x, 620).map(|p| [p[0], p[1], p[2]]), want, "x {x}");
        }
        assert_ne!(
            px(&h, 3085, 620).map(|p| [p[0], p[1], p[2]]),
            Some([208, 16, 16])
        );
        // Pixels one by one and a one-texel line, on a drawing layer placed 1:1.
        let drawn = h
            .state_mut()
            .run_command(
                "draw",
                serde_json::json!({"name": "Détails", "piece": rear, "ops": [
                    {"shape": "pixels", "points": [[3200, 330], [3202, 330]], "color": "#00ff00"},
                    {"shape": "line", "points": [[3150, 350], [3250, 360]], "color": "#ffff00", "antialias": false},
                    {"shape": "rect", "points": [[3300, 330], [3304, 334]], "color": "#0000ff"}
                ]}),
            )
            .unwrap();
        h.run_steps(2);
        assert_eq!(drawn["box"], serde_json::json!([3150, 330, 3304, 361]));
        assert_eq!(px(&h, 3200, 330), Some([0, 255, 0, 255]));
        assert_ne!(px(&h, 3201, 330), Some([0, 255, 0, 255]));
        assert_eq!(px(&h, 3303, 333), Some([0, 0, 255, 255]));
        assert_ne!(px(&h, 3304, 333), Some([0, 0, 255, 255]));
        // Drawn on again: erased, and grown.
        h.state_mut()
            .run_command(
                "draw",
                serde_json::json!({"layer": drawn["id"], "ops": [
                    {"shape": "pixels", "points": [[3200, 330]], "erase": true},
                    {"shape": "pixels", "points": [[3140, 345]], "color": "#ff00ff"}
                ]}),
            )
            .unwrap();
        h.run_steps(2);
        assert_ne!(px(&h, 3200, 330), Some([0, 255, 0, 255]));
        assert_eq!(px(&h, 3202, 330), Some([0, 255, 0, 255]));
        assert_eq!(px(&h, 3140, 345), Some([255, 0, 255, 255]));
        let border = h
            .state()
            .doc
            .as_ref()
            .unwrap()
            .project
            .layers
            .iter()
            .find(|l| l.name == "Liseré vitre")
            .map(|l| l.id);
        h.state_mut().doc.as_mut().unwrap().edit.selected = border;
        h.state_mut().viewer.frame([3040, 300, 3660, 880]);
        h.run_steps(4);
        shot(&mut h, "tour_11_border");

        // The drawing tools. The bucket in a triangle of the mesh (lines every 220 px and
        // diagonals): inside the lines, then with them.
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        h.state_mut().viewer.shown.wire = true;
        h.state_mut().paint.tool = paint::Tool::Bucket;
        h.state_mut().paint.color = [255, 210, 31];
        let ctx = h.ctx.clone();
        let at = |x: f32, y: f32| viewer::PaintEvent::Down(Vec2::new(x, y));
        let up = |x: f32, y: f32| viewer::PaintEvent::Up(Vec2::new(x, y));
        let layers_before = h.state().doc.as_ref().unwrap().project.layers.len();
        let on_slope = px(&h, 3200, 1200);
        h.state_mut()
            .handle_paint(&ctx, vec![at(3250.5, 1250.5), up(3250.5, 1250.5)]);
        h.run_steps(2);
        let doc = h.state().doc.as_ref().unwrap();
        assert_eq!(doc.project.layers.len(), layers_before + 1);
        let drawing = doc.project.layers.last().unwrap().clone();
        assert_eq!(drawing.name, texts::DRAWING_NAME);
        assert_eq!(doc.edit.selected, Some(drawing.id));
        let yellow = Some([255, 210, 31, 255]);
        assert_eq!(px(&h, 3250, 1250), yellow);
        assert_eq!(px(&h, 3299, 1250), yellow);
        // The line at x = 3300 and the other side of the diagonal are left.
        assert_ne!(px(&h, 3300, 1250), yellow);
        assert_ne!(px(&h, 3150, 1150), yellow);
        // The slanted side is smoothed: its line texels take part of the colour.
        let mixed = px(&h, 3200, 1200);
        assert!(mixed != yellow && mixed != on_slope, "{mixed:?}");
        // Claude's bucket, smooth by default.
        let filled = h
            .state_mut()
            .run_command(
                "draw",
                serde_json::json!({"name": "Face", "ops": [
                    {"shape": "bucket", "points": [[3150, 1150]], "color": "#00ffff"}
                ]}),
            )
            .unwrap();
        h.run_steps(2);
        assert_eq!(px(&h, 3150, 1150), Some([0, 255, 255, 255]));
        h.state_mut()
            .run_command("remove_layer", serde_json::json!({"id": filled["id"]}))
            .unwrap();
        h.state_mut().doc.as_mut().unwrap().edit.selected =
            Some(h.state().doc.as_ref().unwrap().project.layers.last().unwrap().id);
        h.run_steps(2);
        h.state_mut().paint.bucket = paint::BucketMode::WithLines;
        h.state_mut()
            .handle_paint(&ctx, vec![at(3250.5, 1250.5), up(3250.5, 1250.5)]);
        h.run_steps(2);
        assert_eq!(px(&h, 3300, 1250), yellow);
        // Same layer: it was selected.
        assert_eq!(
            h.state().doc.as_ref().unwrap().project.layers.len(),
            layers_before + 1
        );
        // A brush stroke, then the eraser across it.
        h.state_mut().paint.tool = paint::Tool::Brush;
        h.state_mut().paint.brush = 10.0;
        h.state_mut().paint.color = [0, 200, 90];
        h.state_mut().handle_paint(
            &ctx,
            vec![
                at(3400.0, 1400.0),
                viewer::PaintEvent::Drag(Vec2::new(3500.0, 1400.0)),
                up(3600.0, 1400.0),
            ],
        );
        h.run_steps(2);
        assert_eq!(px(&h, 3500, 1400), Some([0, 200, 90, 255]));
        h.state_mut().paint.tool = paint::Tool::Eraser;
        h.state_mut()
            .handle_paint(&ctx, vec![at(3500.5, 1400.5), up(3500.5, 1400.5)]);
        h.run_steps(2);
        assert_ne!(px(&h, 3500, 1400), Some([0, 200, 90, 255]));
        assert_eq!(px(&h, 3420, 1400), Some([0, 200, 90, 255]));
        // The pencil with the mouse, as the user does: one texel, then Shift + click, a line.
        h.state_mut().paint.tool = paint::Tool::Pencil;
        h.state_mut().paint.pencil = 1.0;
        h.state_mut().paint.color = [255, 0, 255];
        h.state_mut().viewer.frame([3380, 1430, 3460, 1480]);
        h.run_steps(3);
        let click_at = |h: &mut Harness<'static, EditorApp>, x: u32, y: u32, shift: bool| {
            let pos = h.state().viewer.screen_pos(x, y);
            let modifiers = if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            h.event(egui::Event::ModifiersChanged(modifiers));
            h.event(egui::Event::PointerMoved(pos));
            h.step();
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                });
                h.step();
            }
            h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            h.run_steps(2);
        };
        click_at(&mut h, 3400, 1450, false);
        let magenta = Some([255, 0, 255, 255]);
        assert_eq!(px(&h, 3400, 1450), magenta);
        assert_ne!(px(&h, 3401, 1450), magenta);
        assert_ne!(px(&h, 3400, 1451), magenta);
        click_at(&mut h, 3410, 1455, true);
        for x in 3400..=3410 {
            let n = (1445..1460).filter(|&y| px(&h, x, y) == magenta).count();
            assert_eq!(n, 1, "column {x}");
        }
        // One undo: the line goes, the texel stays.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(3);
        assert_eq!(px(&h, 3400, 1450), magenta);
        assert_ne!(px(&h, 3405, 1452), magenta);
        // A straight line with the brush's ruler: from where it is pressed to where it is
        // released, whatever the way in between.
        h.state_mut().paint.tool = paint::Tool::Brush;
        h.state_mut().paint.ruler = true;
        h.state_mut().paint.brush = 4.0;
        h.state_mut().paint.color = [255, 128, 0];
        h.state_mut().viewer.frame([3060, 1080, 3540, 1480]);
        h.run_steps(3);
        let drag = |h: &mut Harness<'static, EditorApp>, path: &[(u32, u32)]| {
            let pos: Vec<egui::Pos2> = path
                .iter()
                .map(|&(x, y)| h.state().viewer.screen_pos(x, y))
                .collect();
            h.event(egui::Event::PointerMoved(pos[0]));
            h.step();
            h.event(egui::Event::PointerButton {
                pos: pos[0],
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
            for p in &pos[1..] {
                h.event(egui::Event::PointerMoved(*p));
                h.step();
            }
            let end = *pos.last().unwrap();
            h.event(egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(3);
        };
        drag(&mut h, &[(3100, 1460), (3200, 1400), (3300, 1460)]);
        let orange = Some([255, 128, 0, 255]);
        assert_eq!(px(&h, 3200, 1460), orange);
        assert_ne!(px(&h, 3200, 1400), orange);
        h.state_mut().paint.ruler = false;
        // Annotations for Claude: a straight line, then one by hand.
        h.state_mut().paint.tool = paint::Tool::Annotate;
        drag(&mut h, &[(3100, 1120), (3180, 1200), (3400, 1150)]);
        drag(
            &mut h,
            &[(3350, 1300), (3380, 1340), (3420, 1330), (3460, 1360)],
        );
        let notes = h.state().doc.as_ref().unwrap().project.annotations.clone();
        assert_eq!(notes.len(), 2);
        let near = |a: [f32; 2], x: f32, y: f32| (a[0] - x).abs() < 1.5 && (a[1] - y).abs() < 1.5;
        assert_eq!(notes[0].points.len(), 2, "straight: {:?}", notes[0].points);
        assert!(
            near(notes[0].points[0], 3100.5, 1120.5) && near(notes[0].points[1], 3400.5, 1150.5)
        );
        h.state_mut().paint.note_freehand = true;
        drag(
            &mut h,
            &[(3350, 1300), (3380, 1340), (3420, 1330), (3460, 1360)],
        );
        let notes = h.state().doc.as_ref().unwrap().project.annotations.clone();
        assert_eq!(notes.len(), 3);
        assert!(notes[2].points.len() >= 3, "by hand: {:?}", notes[2].points);
        // Nothing drawn in the livery; Claude reads them, and can remove one.
        assert_ne!(px(&h, 3250, 1135), Some([255, 40, 200, 255]));
        h.state_mut().sync_shared();
        let shared = h.state().shared.clone();
        let seen = shared
            .read()
            .unwrap()
            .project
            .as_ref()
            .and_then(|p| p.document.as_ref())
            .map(|d| d.annotations.len());
        assert_eq!(seen, Some(3));
        shot(&mut h, "tour_13_annotations");
        h.state_mut()
            .run_command("remove_annotations", serde_json::json!({"ids": [2]}))
            .unwrap();
        assert_eq!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .project
                .annotations
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            vec![1, 3]
        );
        // Kept with the livery.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        h.run_steps(2);
        assert_eq!(library::load(&livery).unwrap().project.annotations.len(), 2);
        // Batch 1: a band in a gradient, a stripe cut to it, a vector logo.
        h.state_mut().paint.tool = paint::Tool::Select;
        let band = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "zone", "piece": rear, "x": 2190, "y": 1050,
                    "width": 360, "height": 80, "color": "#ff0000", "name": "Bande dégradée",
                    "gradient": {"type": "linear", "angle": 0, "stops": [
                        {"at": 0, "color": "#ff0000"}, {"at": 1, "color": "#0000ff"}]}}),
            )
            .unwrap();
        let stripe = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "zone", "piece": rear, "x": 2190, "y": 1050,
                    "width": 40, "height": 400, "color": "#ffffff", "rotation": 30,
                    "name": "Rayure", "clip_below": true, "above": band["id"]}),
            )
            .unwrap();
        assert_eq!(stripe["layer"]["style"]["clip_below"], true);
        h.run_steps(3);
        let left = px(&h, 2020, 1050).unwrap();
        let right = px(&h, 2360, 1050).unwrap();
        assert!(left[0] > 200 && left[2] < 60, "{left:?}");
        assert!(right[2] > 200 && right[0] < 60, "{right:?}");
        assert_eq!(px(&h, 2190, 1050), Some([255, 255, 255, 255]));
        // Off the band, the stripe is cut.
        assert_ne!(px(&h, 2190, 1150), Some([255, 255, 255, 255]));
        let svg = root.join("logo.svg");
        std::fs::write(
            &svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
                <rect width="20" height="20" fill="#ffd21f"/>
                <circle cx="30" cy="10" r="9" fill="#00b050"/></svg>"##,
        )
        .unwrap();
        let logo = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "image", "file": svg, "piece": rear,
                    "x": 2190, "y": 1300, "width": 300}),
            )
            .unwrap();
        assert_eq!(logo["layer"]["file"], "sources/logo.svg");
        h.run_steps(3);
        // 300 x 150 from (2040, 1225): the square's edge at x 2190, sharp.
        assert_eq!(px(&h, 2189, 1300), Some([255, 210, 31, 255]));
        assert_ne!(px(&h, 2191, 1225 + 10), Some([255, 210, 31, 255]));
        // Batch 2: a halftone fade, chevrons cut to it, a shadow in multiply, snapping.
        let rb = h.state().pieces.as_ref().unwrap().piece(rear).unwrap().bbox;
        let halftone = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "zone", "piece": rear, "x": 2700, "y": 1250,
                    "width": 400, "height": 160, "color": "#ffffff", "name": "Trame",
                    "pattern": {"type": "dots", "size": 16, "ratio": 0.9, "fade": true,
                        "colors": [{"color": "#ffd21f"}, {"color": "#000000", "alpha": 0}]}}),
            )
            .unwrap();
        assert_eq!(halftone["layer"]["style"]["pattern"]["kind"], "dots");
        let shadow = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "zone", "piece": rear, "x": 2700, "y": 1400,
                    "width": 200, "height": 60, "color": "#808080", "name": "Ombre",
                    "blend": "multiply"}),
            )
            .unwrap();
        assert_eq!(shadow["layer"]["style"]["blend"], "multiply");
        h.run_steps(3);
        // Multiply: the base blue (#1d3f8f) darkened by half.
        assert_eq!(px(&h, 2700, 1400), Some([14, 31, 71, 255]));
        // Dots on the left of the band, fewer and fewer to the right.
        let yellow_in = |h: &Harness<'static, EditorApp>, x0: u32| {
            (x0..x0 + 60)
                .flat_map(|x| (1200..1300).map(move |y| (x, y)))
                .filter(|&(x, y)| {
                    px(h, x, y).is_some_and(|p| p[0] > 200 && p[1] > 150 && p[2] < 100)
                })
                .count()
        };
        let (left, right) = (yellow_in(&h, 2510), yellow_in(&h, 2830));
        assert!(left > 3 * right.max(1), "{left} {right}");
        // Moved with the mouse near the middle of its piece: it lands on it.
        let cx = ((rb[0] + rb[2]) / 2) as f32;
        let snap = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "zone", "piece": rear, "x": cx + 40.0, "y": 700,
                    "width": 120, "height": 40, "color": "#00ff88", "name": "Aimant"}),
            )
            .unwrap();
        let sid = snap["id"].as_u64().unwrap() as u32;
        h.state_mut().doc.as_mut().unwrap().edit.selected = Some(sid);
        h.state_mut()
            .viewer
            .frame([cx as u32 - 300, 500, cx as u32 + 300, 900]);
        h.run_steps(4);
        let from = h.state().viewer.screen_pos(cx as u32 + 40, 700);
        let to = h.state().viewer.screen_pos(cx as u32 + 3, 700);
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        for k in 1..=6 {
            h.event(egui::Event::PointerMoved(
                from + (to - from) * (k as f32 / 6.0),
            ));
            h.step();
        }
        assert!(
            !h.state().viewer.guides.is_empty(),
            "a guide shows while it snaps"
        );
        shot(&mut h, "tour_16_snap");
        h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(3);
        let placed = h
            .state()
            .doc
            .as_ref()
            .unwrap()
            .project
            .layers
            .iter()
            .find(|l| l.id == sid)
            .and_then(|l| l.placement().copied())
            .unwrap();
        assert_eq!(placed.x, cx, "snapped to the middle of the piece");
        h.state_mut().doc.as_mut().unwrap().edit.selected =
            halftone["id"].as_u64().map(|v| v as u32);
        h.state_mut().viewer.frame([2480, 1150, 2920, 1460]);
        h.run_steps(4);
        shot(&mut h, "tour_17_patterns");

        // Batch 3: a filled shape with the pen, its points edited with the mouse.
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        h.state_mut().paint.tool = paint::Tool::Pen;
        h.state_mut().paint.pen_fill = true;
        h.state_mut().paint.pen_fill_color = [255, 80, 0];
        h.state_mut().paint.pen_width = 0.0;
        h.state_mut().paint.pen_smooth = false;
        h.state_mut().viewer.frame([1960, 480, 2420, 900]);
        h.run_steps(4);
        let click_at = |h: &mut Harness<'static, EditorApp>, x: u32, y: u32, button| {
            let pos = h.state().viewer.screen_pos(x, y);
            h.event(egui::Event::PointerMoved(pos));
            h.step();
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                h.step();
            }
            // Not taken for a double-click with the next one.
            std::thread::sleep(std::time::Duration::from_millis(350));
            h.run_steps(2);
        };
        let left = egui::PointerButton::Primary;
        for (x, y) in [(2000, 520), (2350, 520), (2350, 820), (2000, 820)] {
            click_at(&mut h, x, y, left);
        }
        assert_eq!(h.state().paint.pen.as_ref().map(Vec::len), Some(4));
        click_at(&mut h, 2001, 521, left);
        assert!(h.state().paint.pen.is_none(), "closed on its first point");
        let doc = h.state().doc.as_ref().unwrap();
        let shape = doc
            .project
            .layers
            .iter()
            .find(|l| l.name == texts::SHAPE_NAME)
            .unwrap()
            .clone();
        assert_eq!(doc.edit.selected, Some(shape.id));
        assert_eq!(px(&h, 2200, 670), Some([255, 80, 0, 255]));
        // Its points with the selection tool: one dragged...
        h.state_mut().paint.tool = paint::Tool::Select;
        h.run_steps(3);
        assert_eq!(h.state().viewer.path_points.len(), 4);
        let from = h.state().viewer.screen_pos(2350, 820);
        let to = h.state().viewer.screen_pos(2380, 860);
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(egui::Event::PointerButton {
            pos: from,
            button: left,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        for k in 1..=5 {
            h.event(egui::Event::PointerMoved(
                from + (to - from) * (k as f32 / 5.0),
            ));
            h.step();
        }
        h.event(egui::Event::PointerButton {
            pos: to,
            button: left,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(3);
        let pts = |h: &Harness<'static, EditorApp>| h.state().viewer.path_points.clone();
        let moved = pts(&h)[2];
        assert!(
            (moved.x - 2380.0).abs() < 2.0 && (moved.y - 860.0).abs() < 2.0,
            "{moved:?}"
        );
        assert_eq!(px(&h, 2370, 845), Some([255, 80, 0, 255]));
        // ...one added by a double-click on the top line, one removed by a right-click.
        let top = h.state().viewer.screen_pos(2175, 520);
        // Alt + click (a double-click does the same, but the harness's frames are a quarter
        // of a second apart: too slow for one).
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::ALT));
        h.event(egui::Event::PointerMoved(top));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: top,
                button: left,
                pressed,
                modifiers: egui::Modifiers::ALT,
            });
            h.step();
        }
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        h.run_steps(3);
        assert_eq!(pts(&h).len(), 5, "a point added on the line");
        click_at(&mut h, 2175, 520, egui::PointerButton::Secondary);
        assert_eq!(pts(&h).len(), 4, "the point removed");
        shot(&mut h, "tour_18_pen");

        // Selections: a lasso filled, a mesh face with the magic wand that keeps a brush
        // stroke in it, a selection copied into a layer of its own.
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        h.state_mut().paint.tool = paint::Tool::Lasso;
        h.state_mut().paint.color = [0, 255, 255];
        h.state_mut().paint.opacity = 1.0;
        let d = |x: f32, y: f32| viewer::PaintEvent::Drag(Vec2::new(x, y));
        h.state_mut().handle_paint(
            &ctx,
            vec![
                at(3100.0, 1600.0),
                d(3300.0, 1600.0),
                d(3300.0, 1700.0),
                up(3100.0, 1700.0),
            ],
        );
        assert!(h.state().paint.selection.is_some());
        h.state_mut().selection_action(paint::SelectionAction::Fill);
        h.run_steps(3);
        let cyan = Some([0, 255, 255, 255]);
        assert_eq!(px(&h, 3200, 1650), cyan);
        assert_ne!(px(&h, 3320, 1650), cyan);
        // Shift: a second area added; then a magic-wand face replaces it.
        h.state_mut().paint.tool = paint::Tool::Wand;
        h.state_mut().paint.bucket = paint::BucketMode::Inside;
        h.state_mut()
            .handle_paint(&ctx, vec![at(3600.5, 1050.5), up(3600.5, 1050.5)]);
        let face = h.state().paint.selection.clone().unwrap();
        assert!(lmueditor_core::fill::at(&face, 3600, 1050) > 0);
        // A brush stroke across the face's edge: painted inside only.
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        h.state_mut().paint.tool = paint::Tool::Brush;
        h.state_mut().paint.ruler = false;
        h.state_mut().paint.brush = 8.0;
        h.state_mut().paint.color = [255, 0, 128];
        let edge_y = (1100..1400)
            .find(|&y| lmueditor_core::fill::at(&face, 3600, y) == 0)
            .unwrap() as f32;
        h.state_mut().handle_paint(
            &ctx,
            vec![
                at(3600.0, edge_y - 30.0),
                d(3600.0, edge_y),
                up(3600.0, edge_y + 30.0),
            ],
        );
        h.run_steps(3);
        let pink = Some([255, 0, 128, 255]);
        assert_eq!(px(&h, 3600, edge_y as u32 - 20), pink);
        assert_ne!(px(&h, 3600, edge_y as u32 + 20), pink);
        // Copied into a layer of its own.
        let before = h.state().doc.as_ref().unwrap().project.layers.len();
        h.state_mut().selection_action(paint::SelectionAction::Copy);
        h.run_steps(2);
        let doc = h.state().doc.as_ref().unwrap();
        assert_eq!(doc.project.layers.len(), before + 1);
        assert!(
            doc.project
                .layers
                .iter()
                .any(|l| l.name == texts::SEL_COPY_NAME)
        );
        h.state_mut().paint.tool = paint::Tool::Wand;
        h.state_mut().viewer.frame([3060, 900, 3900, 1500]);
        h.run_steps(4);
        shot(&mut h, "tour_19_selection");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(h.state().paint.selection.is_none());
        h.state_mut().paint.tool = paint::Tool::Select;
        // The history: each change named; a click on one goes back to it.
        h.run_steps(2);
        let done: Vec<String> = h
            .state()
            .doc
            .as_ref()
            .unwrap()
            .edit
            .history()
            .0
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            done[0],
            texts::history_added(texts::SEL_COPY_NAME),
            "{done:?}"
        );
        click(&mut h, texts::HISTORY_HINT);
        h.run_steps(2);
        shot(&mut h, "tour_20_history");
        // Several steps may bear the same name: the first in the list is the latest.
        h.get_all_by_label(&done[1]).next().unwrap().click();
        h.run_steps(3);
        assert!(
            !h.state()
                .doc
                .as_ref()
                .unwrap()
                .project
                .layers
                .iter()
                .any(|l| l.name == texts::SEL_COPY_NAME),
            "back before the copy"
        );
        assert!(h.state().doc.as_ref().unwrap().edit.can_redo());
        h.key_press(egui::Key::Escape);
        h.run_steps(2);

        // The logo library: added from a file, shown in its tab, put on the livery from it
        // and by Claude by its name.
        h.state_mut().settings.logos = Some(root.join("Logos"));
        h.state_mut()
            .add_logos(std::slice::from_ref(&svg), "Sponsors");
        std::fs::write(
            root.join("drapeau.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20">
                <rect width="10" height="20" fill="#0055a4"/><rect x="10" width="10" height="20" fill="#ffffff"/>
                <rect x="20" width="10" height="20" fill="#ef4135"/></svg>"##,
        )
        .unwrap();
        h.state_mut()
            .add_logos(&[root.join("drapeau.svg")], "Drapeaux");
        h.state_mut().tab = SideTab::Logos;
        h.run_steps(3);
        // Thumbnails are made in the background.
        for _ in 0..50 {
            h.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        shot(&mut h, "tour_15_logos");
        let before = h.state().doc.as_ref().unwrap().project.layers.len();
        let flag = root.join("Logos/Drapeaux/drapeau.svg");
        assert!(flag.is_file());
        h.state_mut()
            .handle_logo_action(logos_panel::LogoAction::Place(flag.clone()));
        h.run_steps(2);
        let doc = h.state().doc.as_ref().unwrap();
        assert_eq!(doc.project.layers.len(), before + 1);
        assert!(doc.project.layers.iter().any(|l| l.name == "drapeau"));
        let by_claude = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "image", "logo": "drapeau", "piece": rear,
                    "x": 2600, "y": 1300, "width": 120}),
            )
            .unwrap();
        assert_eq!(by_claude["layer"]["name"], "drapeau");
        assert!(
            h.state_mut()
                .run_command(
                    "add_layer",
                    serde_json::json!({"type": "image", "logo": "Shell"}),
                )
                .is_err()
        );
        h.state_mut().tab = SideTab::Livery;
        h.state_mut().doc.as_mut().unwrap().edit.selected = band["id"].as_u64().map(|v| v as u32);
        h.state_mut().viewer.frame([1980, 960, 2400, 1400]);
        h.run_steps(4);
        shot(&mut h, "tour_14_style");

        // A text along an arc, then slanted and in perspective, its corners in the view.
        let curved = h
            .state_mut()
            .run_command(
                "add_layer",
                serde_json::json!({"type": "text", "text": "ENDURANCE", "size": 90, "piece": piece,
                    "x": 1000, "y": 900, "color": "#ffffff", "font": "sources/font.ttf",
                    "curve": {"bend": 60}, "name": "Texte courbe"}),
            )
            .unwrap();
        let curved_id = curved["id"].as_u64().unwrap() as u32;
        let text_of = |h: &Harness<'static, EditorApp>| {
            let doc = h.state().doc.as_ref().unwrap();
            doc.project
                .layers
                .iter()
                .find(|l| l.id == curved_id)
                .unwrap()
                .clone()
        };
        match &text_of(&h).kind {
            Kind::Text { curve: Some(c), .. } => assert_eq!(c.bend, 60.0),
            other => panic!("a curved text: {other:?}"),
        }
        h.state_mut().doc.as_mut().unwrap().edit.selected = Some(curved_id);
        h.state_mut().viewer.frame([700, 720, 1300, 1080]);
        h.run_steps(4);
        assert!(h.query_by_label(texts::FOLLOW_PATH).is_some());
        shot(&mut h, "tour_21_curve");
        cmd(
            &mut h,
            "update_layer",
            serde_json::json!({"id": curved_id, "curve": {"bend": 0},
                "warp": {"slant_x": 0.35, "perspective_h": 0.2}}),
        );
        let warped = text_of(&h);
        assert!(matches!(&warped.kind, Kind::Text { curve: None, .. }));
        assert!(!warped.placement().unwrap().warp.is_none());
        h.state_mut()
            .handle_editor_action(layer_editor::EditorAction::ToggleWarp);
        h.run_steps(3);
        assert_eq!(h.state().viewer.path_points.len(), 4, "its four corners");
        shot(&mut h, "tour_22_warp");
        h.state_mut()
            .handle_editor_action(layer_editor::EditorAction::ToggleWarp);
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        h.run_steps(3);

        // A palette made from the livery's colours, kept next to the logos.
        click(&mut h, texts::NEW_PALETTE_HINT);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().palettes.list.len(), 1);
        assert!(!h.state().palettes.list[0].colors.is_empty());
        assert_eq!(
            lmueditor_core::palettes::load(&root.join("Logos")),
            h.state().palettes.list
        );
        shot(&mut h, "tour_23_palettes");

        // Three concepts, as Claude proposes them: one shown at a time, one kept.
        let before = h.state().doc.as_ref().unwrap().project.layers.len();
        for (name, color) in [
            ("A · Héritage", "#0b3d91"),
            ("B · Néon", "#12d6c5"),
            ("C · Furtif", "#202024"),
        ] {
            cmd(
                &mut h,
                "folder",
                serde_json::json!({"action": "create", "name": name, "concept": true}),
            );
            cmd(
                &mut h,
                "add_layer",
                serde_json::json!({"type": "zone", "piece": piece, "x": 1000, "y": 900,
                    "width": 320, "height": 110, "color": color, "folder": name}),
            );
        }
        let concepts = |h: &Harness<'static, EditorApp>| -> Vec<(String, bool, bool)> {
            let doc = h.state().doc.as_ref().unwrap();
            doc.project
                .folders
                .iter()
                .filter(|f| f.name.contains('·'))
                .map(|f| (f.name.clone(), f.concept, f.visible))
                .collect()
        };
        assert_eq!(
            concepts(&h),
            [
                ("A · Héritage".to_owned(), true, false),
                ("B · Néon".to_owned(), true, false),
                ("C · Furtif".to_owned(), true, true),
            ]
        );
        h.run_steps(3);
        shot(&mut h, "tour_24_concepts");
        // The bar shows another one, then keeps it: the others go with their layers.
        h.get_by_role_and_label(egui::Role::RadioButton, "A · Héritage")
            .click();
        h.run_steps(3);
        assert_eq!(
            concepts(&h).iter().map(|c| c.2).collect::<Vec<_>>(),
            [true, false, false]
        );
        click(&mut h, texts::CONCEPT_KEEP);
        h.run_steps(3);
        assert_eq!(concepts(&h), [("A · Héritage".to_owned(), false, true)]);
        assert_eq!(
            h.state().doc.as_ref().unwrap().project.layers.len(),
            before + 1
        );
        assert!(h.query_by_label(texts::CONCEPTS).is_none());

        // A review: Claude's remarks numbered on the plan and listed over the view.
        let review = h
            .state_mut()
            .run_command(
                "add_remarks",
                serde_json::json!({"replace": true, "remarks": [
                    {"x": 1000, "y": 900, "title": "Lisibilité", "layer": curved_id,
                        "text": "Le texte blanc se lit mal sur la bande claire : passe-le en bleu foncé ou ajoute-lui un contour."},
                    {"x": 1180, "y": 1010, "title": "Raccord",
                        "text": "La bande ne se raccorde pas avec l'aile : décale-la de 6 px vers le bas."},
                    {"x": 900, "y": 800, "text": "  "},
                ]}),
            )
            .unwrap();
        assert_eq!(review["added"], serde_json::json!([1, 2]));
        assert_eq!(review["skipped"], 1);
        h.run_steps(3);
        assert_eq!(h.state().viewer.remarks.len(), 2);
        assert_eq!(h.state().review.selected, Some(1));
        shot(&mut h, "tour_25_review");
        // A remark of the list selects the layer it is about; its tick removes it.
        h.state_mut().review.selected = None;
        click(&mut h, &texts::remark_label(1, "Lisibilité"));
        h.run_steps(2);
        assert_eq!(h.state().review.selected, Some(1));
        assert_eq!(
            h.state().doc.as_ref().unwrap().edit.selected,
            Some(curved_id)
        );
        click(&mut h, &texts::remark_done(1));
        h.run_steps(2);
        let left = h
            .state()
            .shared
            .read()
            .unwrap()
            .project
            .as_ref()
            .and_then(|p| p.document.as_ref())
            .map(|d| d.remarks.iter().map(|r| r.id).collect::<Vec<_>>());
        assert_eq!(left, Some(vec![2]), "what Claude reads with list_remarks");
        h.state_mut()
            .run_command("remove_remarks", serde_json::json!({}))
            .unwrap();
        h.run_steps(2);
        assert!(h.query_by_label(texts::REVIEW).is_none());
        h.state_mut().viewer.frame([1980, 960, 2400, 1400]);
        h.state_mut().doc.as_mut().unwrap().edit.selected = None;
        h.state_mut().paint.tool = paint::Tool::Bucket;
        h.state_mut().paint.bucket = paint::BucketMode::Inside;
        h.state_mut().viewer.frame([3060, 1080, 3540, 1480]);
        h.run_steps(4);
        shot(&mut h, "tour_12_paint");
        h.state_mut().paint.tool = paint::Tool::Select;
        h.state_mut().viewer.shown.wire = false;
        // Closed: only the drawing in use is left of those kept for undo.
        let drawings = livery.join("sources/dessins");
        assert!(std::fs::read_dir(&drawings).unwrap().count() > 2);
        h.state_mut().go_home();
        h.run_steps(2);
        let left: Vec<_> = std::fs::read_dir(&drawings).unwrap().flatten().collect();
        // As many as the layers use.
        let used: std::collections::HashSet<String> = library::load(&livery)
            .unwrap()
            .project
            .layers
            .iter()
            .filter_map(|l| match &l.kind {
                Kind::Image { file, .. } if file.starts_with("sources/dessins/") => {
                    Some(file.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(left.len(), used.len(), "{left:?}");
        click(&mut h, "Raccoon Racing");
        wait_until_open(&mut h);
        // A folder closed stays closed once the livery is reopened.
        let sponsors = h
            .state()
            .doc
            .as_ref()
            .unwrap()
            .project
            .folders
            .iter()
            .find(|f| f.name == "Sponsors")
            .unwrap()
            .id;
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .edit
            .closed
            .insert(sponsors);
        h.run_steps(2);
        h.state_mut().go_home();
        h.run_steps(2);
        click(&mut h, "Raccoon Racing");
        wait_until_open(&mut h);
        assert!(
            h.state()
                .doc
                .as_ref()
                .unwrap()
                .edit
                .closed
                .contains(&sponsors)
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
