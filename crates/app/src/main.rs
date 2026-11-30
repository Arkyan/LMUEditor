#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod home;
mod info_panel;
mod layers_panel;
mod pins_panel;
mod settings_window;
mod templates_panel;
mod texts;
mod theme;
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
use lmueditor_core::library::{self, LiveryProject};
use lmueditor_core::livery::{self, Livery};
use lmueditor_core::overlays::{self, Overlay};
use lmueditor_core::pieces::Pieces;
use lmueditor_core::pins::Pins;
use lmueditor_core::profile::{self, LoadedProfile};
use lmueditor_core::{Project, PsdError, Settings};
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
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum SideTab {
    #[default]
    Layers,
    Pins,
}

#[derive(Default)]
struct EditorApp {
    settings: Settings,
    settings_window: settings_window::SettingsWindow,
    templates: templates_panel::TemplatesPanel,
    /// Template browser shown as a dialog (when a template is already open).
    browser_open: bool,
    help_open: bool,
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
    home: home::Home,
    doc: Option<Doc>,
    /// Livery of the library whose template is being opened.
    doc_pending: Option<library::Entry>,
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
    /// Template being opened in the background.
    loading: Option<Receiver<OpenResult>>,
    layers: layers_panel::LayersPanel,
    /// "125 calques · ouvert en 0.02 s"
    info: String,
    error: Option<String>,
    pixel_zoom: f32,
    frames: FrameStats,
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
            ..Self::default()
        };
        let port = lmueditor_mcp::port();
        app.mcp_status = Some(
            lmueditor_mcp::serve_http(app.shared.clone(), port)
                .map(|s| texts::mcp_listening(&s.addr.to_string()))
                .map_err(|e| texts::mcp_error(&e.to_string())),
        );
        app.templates.reload(app.settings.game.templates.as_deref());
        app.home.reload(&app.settings.library_dir());
        // `LMUEditor <template.psd> [livery.tga]`, or `LMUEditor <livery folder>`
        app.open_files(std::env::args_os().skip(1).map(PathBuf::from).collect());
        app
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
                let composite = Composite::new(&project.cache, size, visible)?;
                let pieces = Pieces::load(&project.cache, size).map_err(|e| e.to_string());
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
                if let Some(entry) = self.doc_pending.take() {
                    self.enter_doc(ctx, entry, path.clone());
                }
                self.tab = SideTab::Layers;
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
        self.doc = Some(Doc {
            dir,
            project,
            // A first save gives every livery its thumbnail.
            dirty: moved || !has_thumbnail,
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
        doc.project.livery_hidden = self.livery.as_ref().is_some_and(|l| !l.visible);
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
                tracing::info!(dir = %doc.dir.display(), "livery saved");
                self.info = texts::saved_in(&doc.dir.display().to_string());
            }
            Err(e) => {
                tracing::warn!(dir = %doc.dir.display(), error = %e, "livery not saved");
                self.error = Some(texts::save_error(&e.to_string()));
            }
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
        self.doc = None;
        self.project = None;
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
            home::HomeAction::BrowseTemplates => self.browser_open = true,
            home::HomeAction::Settings => self.settings_window.open = true,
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
            if !p.region_layers.is_empty() || self.livery_materials().is_some() {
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
        let top = TopImage {
            image: Arc::new(loaded.image),
            pieces: self.pieces.clone(),
            visible,
        };
        if let Ok(mut c) = composite.write() {
            if let Err(e) = c.set_top(&project.cache, Some(top)) {
                self.error = Some(e.to_string());
                return;
            }
            let tiles = c.image.all_tiles();
            self.viewer.update(ctx, &c.image, &tiles);
        }
        tracing::info!(path = %shown, region = loaded.region_path.is_some(), "livery shown");
        if let Some(doc) = &mut self.doc
            && let Ok(file) = path.strip_prefix(&doc.dir)
        {
            let file = file.to_string_lossy().into_owned();
            // A new image, or the same file rebuilt: the project and its thumbnail follow.
            if is_reload || doc.project.livery.as_deref() != Some(file.as_str()) {
                doc.project.livery = Some(file);
                doc.dirty = true;
            }
        }
        self.livery = Some(OpenLivery {
            name: livery_name(&path),
            path,
            materials: loaded.materials.map(Arc::new),
            stamp,
            visible,
        });
        self.refresh_available();
    }

    fn set_livery_visible(&mut self, ctx: &egui::Context, visible: bool) {
        if let Some(doc) = &mut self.doc {
            doc.dirty = true;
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

    /// Files dropped on the window: a PSD opens as a template, an image as a livery.
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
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

    fn set_visibility(&mut self, ctx: &egui::Context, visible: Vec<bool>) {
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

    /// Copies what the user is pointing at into the state read by Claude. Skipped for a frame
    /// if a tool is reading (render_region), so the UI never waits for it.
    fn sync_shared(&mut self) {
        let Ok(mut shared) = self.shared.try_write() else {
            return;
        };
        let Some(state) = shared.project.as_mut() else {
            return;
        };
        state.selection = self.selected;
        let shown = self.livery.as_ref().filter(|l| l.visible);
        state.livery = shown.map(|l| l.path.clone());
        state.livery_materials = shown.and_then(|l| l.materials.clone());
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
                (Overlay::Materials, _, Some(p)) => Some(match self.livery_materials() {
                    Some(map) => overlays::materials_from(p.size, &map),
                    None => overlays::materials(p),
                }),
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
    fn toolbar_level(&self, ui: &egui::Ui, name: &str, tags: &[String], clickable: bool) -> u8 {
        if self.project.is_none() {
            return 0;
        }
        let p = ui.painter();
        let toggle = |text: &str| widgets::toggle_width(p, text) + 2.0;
        const ICON: f32 = 32.0;
        const DIVIDER: f32 = 19.0;
        let doc = self.doc.is_some();
        let livery = match (&self.livery, doc) {
            (Some(_), _) => toggle(texts::LIVERY) + ICON,
            (None, true) => toggle(texts::IMPORT_LIVERY),
            (None, false) => toggle(texts::OPEN_LIVERY),
        };
        let overlays = [
            texts::OVERLAY_WIRE,
            texts::OVERLAY_MATERIALS,
            texts::OVERLAY_OUTLINES,
            texts::OVERLAY_PINS,
        ]
        .iter()
        .map(|t| toggle(t))
        .sum::<f32>();
        // Home, name, save state, the two dividers, then the right side: zoom and buttons.
        let right = 3.0 * ICON + 56.0 + DIVIDER + 2.0 * ICON + if doc { ICON } else { 0.0 };
        let fixed = ICON + 4.0 + 2.0 * DIVIDER + right + 12.0;
        let save = if doc { SAVE_W + 8.0 } else { 0.0 };
        let title = title_width(p, name, tags, clickable);
        let available = ui.available_width();
        if fixed + title + save + livery + overlays <= available {
            0
        } else if fixed + title + save + livery + 4.0 * ICON <= available {
            1
        } else {
            2
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let mut go_home = false;
        let mut save = false;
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
        let level = self.toolbar_level(ui, &name, &tags, clickable);
        if level == 2 {
            tags.clear();
        }
        // Labels are dropped (icons keep their tooltips) when the bar is too narrow.
        let label = |text: &'static str, from: u8| if level >= from { "" } else { text };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.project.is_some() {
                go_home = widgets::icon_button(ui, theme::icon::HOME, texts::HOME).clicked();
                ui.add_space(2.0);
            }
            if title_button(ui, icon, &name, &tags, clickable).clicked() {
                self.browser_open = true;
            }
            if let Some(doc) = &self.doc {
                ui.add_space(6.0);
                save = save_control(ui, doc.dirty, level == 2);
            }

            if self.project.is_some() {
                divider(ui);
                let ctx = ui.ctx().clone();
                match self
                    .livery
                    .as_ref()
                    .map(|l| (l.visible, l.path.display().to_string()))
                {
                    None => {
                        let mut off = false;
                        let (text, hint) = if self.doc.is_some() {
                            (texts::IMPORT_LIVERY, texts::IMPORT_LIVERY_HINT)
                        } else {
                            (texts::OPEN_LIVERY, texts::OPEN_LIVERY_HINT)
                        };
                        let text = label(text, 2);
                        if widgets::toggle(ui, theme::icon::IMAGE, text, &mut off, hint).clicked() {
                            self.pick_livery();
                        }
                    }
                    Some((visible, path)) => {
                        let mut on = visible;
                        widgets::toggle(
                            ui,
                            theme::icon::BRUSH,
                            label(texts::LIVERY, 2),
                            &mut on,
                            &texts::livery_tip(&path),
                        );
                        if on != visible {
                            self.set_livery_visible(&ctx, on);
                        }
                        let close = if self.doc.is_some() {
                            texts::REMOVE_LIVERY
                        } else {
                            texts::CLOSE_LIVERY
                        };
                        if widgets::icon_button(ui, theme::icon::CLOSE, close).clicked() {
                            self.close_livery(&ctx);
                        }
                    }
                }
                divider(ui);
                let has = |o: Overlay| self.viewer.available.contains(&o);
                let (wire, materials, outlines) = (
                    has(Overlay::Wire),
                    has(Overlay::Materials),
                    has(Overlay::Pieces),
                );
                let shown = &mut self.viewer.shown;
                ui.add_enabled_ui(wire, |ui| {
                    widgets::toggle(
                        ui,
                        theme::icon::WIRE,
                        label(texts::OVERLAY_WIRE, 1),
                        &mut shown.wire,
                        texts::TIP_WIRE,
                    )
                });
                ui.add_enabled_ui(materials, |ui| {
                    widgets::toggle(
                        ui,
                        theme::icon::MATERIALS,
                        label(texts::OVERLAY_MATERIALS, 1),
                        &mut shown.materials,
                        texts::TIP_MATERIALS,
                    )
                });
                ui.add_enabled_ui(outlines, |ui| {
                    widgets::toggle(
                        ui,
                        theme::icon::OUTLINES,
                        label(texts::OVERLAY_OUTLINES, 1),
                        &mut shown.pieces,
                        texts::TIP_OUTLINES,
                    )
                });
                widgets::toggle(
                    ui,
                    theme::icon::PIN,
                    label(texts::OVERLAY_PINS, 1),
                    &mut shown.pins,
                    texts::TIP_PINS,
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if widgets::icon_button(ui, theme::icon::SETTINGS, texts::MENU_SETTINGS).clicked() {
                    self.settings_window.open = true;
                }
                let help = widgets::icon_button(ui, theme::icon::HELP, texts::HELP);
                self.help_button = Some(help.rect);
                if help.clicked() {
                    self.help_open = !self.help_open;
                }
                if let Some(doc) = &self.doc
                    && widgets::icon_button(ui, theme::icon::FOLDER_OPEN, texts::OPEN_DOC_FOLDER)
                        .clicked()
                {
                    home::reveal(&doc.dir);
                }
                if self.project.is_some() {
                    divider(ui);
                    if widgets::icon_button(ui, theme::icon::FIT, texts::ZOOM_FIT).clicked() {
                        self.viewer.request_fit();
                    }
                    if widgets::icon_button(ui, theme::icon::PLUS, texts::ZOOM_IN).clicked() {
                        self.viewer.zoom_by(1.25);
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::new(52.0, 30.0), Sense::hover());
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        texts::zoom(self.pixel_zoom),
                        theme::body(12.5),
                        theme::TEXT_WEAK,
                    );
                    if widgets::icon_button(ui, theme::icon::MINUS, texts::ZOOM_OUT).clicked() {
                        self.viewer.zoom_by(0.8);
                    }
                }
            });
        });
        if save {
            self.save_doc();
        }
        if go_home {
            self.go_home();
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if let Some(err) = &self.error {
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
                }
                let prof = self.profile.as_ref().map(|lp| &lp.profile);
                if let Some(name) = self
                    .piece_at(x, y)
                    .and_then(|id| info_panel::piece_name(prof, id))
                {
                    ui.label(RichText::new(name).size(12.0).color(theme::TEXT_WEAK));
                }
            } else if self.project.is_some() {
                ui.label(
                    RichText::new(&self.info)
                        .size(12.0)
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
        ui.columns(2, |cols| {
            if widgets::tab(
                &mut cols[0],
                theme::icon::LAYERS,
                texts::TAB_LAYERS,
                None,
                self.tab == SideTab::Layers,
            ) {
                self.tab = SideTab::Layers;
            }
            if widgets::tab(
                &mut cols[1],
                theme::icon::PIN,
                texts::TAB_PINS,
                pin_count.filter(|n| *n > 0),
                self.tab == SideTab::Pins,
            ) {
                self.tab = SideTab::Pins;
            }
        });
        widgets::separator(ui);
        egui::Frame::new()
            .inner_margin(Margin::same(10))
            .show(ui, |ui| match (self.tab, &self.project, &self.composite) {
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
                    let visible = c.read().map(|c| c.visible.clone()).unwrap_or_default();
                    if let LayerAction::SetVisible(v) =
                        self.layers.ui(ui, p.layers(), &visible, prof)
                    {
                        let ctx = ui.ctx().clone();
                        self.set_visibility(&ctx, v);
                    }
                }
                _ => {}
            });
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
            .fixed_pos(egui::pos2(screen.right() - 392.0, 56.0))
            .show(ctx, |ui| {
                theme::popup_frame().show(ui, |ui| {
                    ui.set_width(350.0);
                    ui.label(RichText::new(texts::HELP).font(theme::semibold(13.5)));
                    ui.add_space(6.0);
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
        if (resp.clicked_elsewhere() && !on_button)
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.help_open = false;
        }
    }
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

/// "Enregistrer" while the livery has unsaved changes, "Enregistrée" otherwise. Same width in
/// both states, so the toolbar does not move. Returns true when a save is asked.
fn save_control(ui: &mut egui::Ui, dirty: bool, compact: bool) -> bool {
    let w = if compact { 30.0 } else { SAVE_W };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, 30.0),
        if dirty {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            dirty,
            if dirty { texts::SAVE } else { texts::SAVED },
        )
    });
    let p = ui.painter();
    let (icon, label, icon_color, text_color) = if dirty {
        p.rect_filled(
            rect,
            theme::RADIUS,
            if resp.hovered() {
                theme::SURFACE_HI
            } else {
                theme::SURFACE
            },
        );
        (theme::icon::SAVE, texts::SAVE, theme::ACCENT, theme::TEXT)
    } else {
        (
            theme::icon::CHECK,
            texts::SAVED,
            theme::OK,
            theme::TEXT_FAINT,
        )
    };
    let icon_at = if compact {
        rect.center()
    } else {
        egui::pos2(rect.left() + 12.0 + 8.0, rect.center().y)
    };
    p.text(
        icon_at,
        Align2::CENTER_CENTER,
        icon,
        theme::icons(14.0),
        icon_color,
    );
    if !compact {
        p.text(
            egui::pos2(rect.left() + 12.0 + 16.0 + 7.0, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            label,
            theme::body(13.0),
            text_color,
        );
    }
    let tip = if dirty {
        texts::SAVE_HINT
    } else {
        texts::SAVED
    };
    resp.on_hover_text(tip).clicked() && dirty
}

/// Width of the save control with its label.
const SAVE_W: f32 = 118.0;
/// A long name is cut in the toolbar.
const TITLE_MAX_NAME_W: f32 = 260.0;

fn title_name(painter: &egui::Painter, name: &str) -> Arc<egui::Galley> {
    widgets::elided(
        painter,
        name,
        theme::semibold(14.0),
        theme::TEXT,
        TITLE_MAX_NAME_W,
    )
}

fn title_width(painter: &egui::Painter, name: &str, tags: &[String], clickable: bool) -> f32 {
    let tags_w: f32 = tags
        .iter()
        .map(|t| widgets::tag_width(painter, t) + 4.0)
        .sum();
    let chevron_w = if clickable { 20.0 } else { 0.0 };
    10.0 + 18.0 + 8.0 + title_name(painter, name).size().x + 8.0 + tags_w + chevron_w + 6.0
}

/// The name in the toolbar: the template (a click opens the browser) or the livery.
fn title_button(
    ui: &mut egui::Ui,
    icon: char,
    name: &str,
    tags: &[String],
    clickable: bool,
) -> egui::Response {
    let painter = ui.painter().clone();
    let galley = title_name(&painter, name);
    let w = title_width(&painter, name, tags, clickable);
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, 32.0),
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
    let mut x = rect.left() + 10.0;
    painter.text(
        egui::pos2(x + 9.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(16.0),
        theme::ACCENT,
    );
    x += 18.0 + 8.0;
    painter.galley(
        egui::pos2(x, rect.center().y - galley.size().y / 2.0 - 0.5),
        galley.clone(),
        theme::TEXT,
    );
    x += galley.size().x + 8.0;
    for t in tags {
        let tw = widgets::tag_width(&painter, t);
        let tag = Rect::from_min_size(egui::pos2(x, rect.center().y - 9.0), Vec2::new(tw, 18.0));
        widgets::paint_tag(&painter, tag, t, theme::TEXT_WEAK);
        x += tw + 4.0;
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
    resp
}

impl eframe::App for EditorApp {
    fn on_exit(&mut self) {
        if self.doc.is_some() {
            self.save_doc();
        } else {
            self.save_pins();
        }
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
        self.poll_livery(&ctx);
        self.watch_livery();
        self.handle_dropped_files(&ctx);
        if self.livery.is_some() || self.livery_loading.is_some() {
            // Keep ticking so a rebuilt livery shows up without touching the mouse.
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::L))
            && let Some(visible) = self.livery.as_ref().map(|l| l.visible)
        {
            self.set_livery_visible(&ctx, !visible);
        }

        let bar = |h: i8, v: i8| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(Margin::symmetric(h, v))
        };
        egui::Panel::top("top")
            .frame(bar(10, 0))
            .exact_size(48.0)
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(bar(14, 0))
            .exact_size(26.0)
            .show(ui, |ui| self.status_bar(ui));

        if let SettingsChange::Folders { game, library } =
            self.settings_window.ui(&ctx, &self.settings)
        {
            let library_changed = self.settings.library != library;
            self.settings.game = game;
            self.settings.library = library;
            if library_changed && self.doc.is_none() {
                self.home.reload(&self.settings.library_dir());
            }
            if let Err(e) = self.settings.save() {
                tracing::warn!(error = %e, "settings not saved");
                self.error = Some(format!("{} : {e}", texts::SETTINGS_SAVE_FAILED));
            }
            self.templates
                .reload(self.settings.game.templates.as_deref());
        }
        self.browser_dialog(&ctx);
        self.help_popup(&ctx);

        let opened = self.project.is_some() && self.loading.is_none();
        if opened {
            egui::Panel::left("side")
                .frame(egui::Frame::new().fill(theme::PANEL))
                .resizable(true)
                .default_size(300.0)
                .size_range(250.0..=460.0)
                .show(ui, |ui| self.side_panel(ui));
        }

        let mut info_action = info_panel::InfoAction::None;
        if opened
            && let (Some(c), Some(project)) = (&self.composite, &self.project)
            && let Ok(c) = c.read()
        {
            egui::Panel::right("info")
                .frame(
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .inner_margin(Margin::symmetric(14, 12)),
                )
                // Fixed width: hovering a piece with a long name must not move the texture.
                .resizable(false)
                .exact_size(300.0)
                .show(ui, |ui| {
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
                        },
                    );
                });
        }
        match info_action {
            info_panel::InfoAction::None => {}
            info_panel::InfoAction::Frame(bbox) => self.viewer.frame(bbox),
        }

        let mut clicked = None;
        let mut pin_events = Vec::new();
        let mut home_action = home::HomeAction::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.loading.is_some() {
                    loading_state(ui);
                } else if self.viewer.is_empty() {
                    // Home: the liveries of the library.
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
                    let info = self.viewer.ui(ui, &marks);
                    self.pixel_zoom = info.pixel_zoom;
                    clicked = info.clicked;
                    self.hovered_pin = info.hovered_pin;
                    pin_events = info.pin_events;
                }
            });
        self.handle_home(home_action);
        let dialog_action = self.home.dialogs(&ctx, &mut self.templates);
        self.handle_home(dialog_action);
        if let Some((x, y)) = clicked {
            let id = self.pieces.as_ref().and_then(|p| p.piece_at(x, y));
            tracing::debug!(x, y, piece = ?id, "click");
            self.select(&ctx, id);
            self.selected_pin = None;
        }
        self.handle_pin_events(pin_events);
        self.pin_popup(&ctx);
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

        // Piece under the cursor: its name next to the pointer.
        if let (Some((x, y)), Some(p)) = (self.viewer.hover, &self.pieces)
            && self.hovered_pin.is_none()
            && self.editing_pin.is_none()
            && !self.browser_open
            && !self.settings_window.open
            && let Some(id) = p.piece_at(x, y)
            && !ctx.input(|i| i.pointer.any_down())
            && let Some(at) = ctx.pointer_hover_pos()
        {
            info_panel::piece_tooltip(&ctx, at, self.profile.as_ref(), id);
        }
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

        let settings = Settings {
            game: GameFolders {
                templates: Some(templates.clone()),
                liveries: None,
            },
            library: Some(lib.clone()),
        };
        let mut h = Harness::builder()
            .with_size(egui::vec2(1400.0, 900.0))
            .allow_missing_glyphs()
            // The editor's canvas and layer rows have no accessible name yet.
            .with_accessibility_check(false)
            .with_context_setup(theme::apply)
            .build_eframe(|_| {
                let mut app = EditorApp {
                    settings,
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
            Some(dir.join("customskin.png"))
        );
        assert!(dir.join("customskin_region.png").is_file());
        assert!(app.livery_materials().is_some());

        // Ctrl+S writes the project and its thumbnail.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        h.run_steps(2);
        assert!(h.state().doc.as_ref().is_some_and(|d| !d.dirty));
        let saved = library::load(&dir).unwrap();
        assert_eq!(saved.project.pins.len(), 1);
        assert_eq!(saved.project.livery.as_deref(), Some("customskin.png"));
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
        assert!(app.doc.as_ref().is_some_and(|d| !d.dirty));
        assert!(app.error.is_none(), "{:?}", app.error);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
