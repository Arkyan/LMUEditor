#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
use lmueditor_core::livery::{self, Livery, LiveryError};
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

type LiveryResult = (PathBuf, livery::Stamp, Result<Livery, LiveryError>);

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
        // `LMUEditor <template.psd> [livery.tga]`
        app.open_files(std::env::args_os().skip(1).map(PathBuf::from).collect());
        app
    }

    fn open(&mut self, path: PathBuf) {
        if self.loading.is_some() {
            return;
        }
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
                    });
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
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let stamp = livery::stamp(&path);
            let result = Livery::load(&path, size);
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
                self.error = Some(texts::livery_error(&shown, &e.to_string()));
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
        let visible = self
            .livery
            .as_ref()
            .filter(|l| l.path == path)
            .is_none_or(|l| l.visible);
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
    }

    fn save_pins(&mut self) {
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

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let described = self
                .project
                .as_ref()
                .map(|p| templates_panel::TemplatesPanel::describe(&p.psd_path));
            if template_button(ui, described.as_ref()).clicked() && self.project.is_some() {
                self.browser_open = true;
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
                        if widgets::toggle(
                            ui,
                            theme::icon::BRUSH,
                            texts::OPEN_LIVERY,
                            &mut off,
                            texts::OPEN_LIVERY_HINT,
                        )
                        .clicked()
                        {
                            self.pick_livery();
                        }
                    }
                    Some((visible, path)) => {
                        let mut on = visible;
                        widgets::toggle(
                            ui,
                            theme::icon::BRUSH,
                            texts::LIVERY,
                            &mut on,
                            &texts::livery_tip(&path),
                        );
                        if on != visible {
                            self.set_livery_visible(&ctx, on);
                        }
                        if widgets::icon_button(ui, theme::icon::CLOSE, texts::CLOSE_LIVERY)
                            .clicked()
                        {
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
                        texts::OVERLAY_WIRE,
                        &mut shown.wire,
                        texts::TIP_WIRE,
                    )
                });
                ui.add_enabled_ui(materials, |ui| {
                    widgets::toggle(
                        ui,
                        theme::icon::MATERIALS,
                        texts::OVERLAY_MATERIALS,
                        &mut shown.materials,
                        texts::TIP_MATERIALS,
                    )
                });
                ui.add_enabled_ui(outlines, |ui| {
                    widgets::toggle(
                        ui,
                        theme::icon::OUTLINES,
                        texts::OVERLAY_OUTLINES,
                        &mut shown.pieces,
                        texts::TIP_OUTLINES,
                    )
                });
                widgets::toggle(
                    ui,
                    theme::icon::PIN,
                    texts::OVERLAY_PINS,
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

/// The template name in the toolbar; opens the browser.
fn template_button(ui: &mut egui::Ui, described: Option<&(String, Vec<String>)>) -> egui::Response {
    let painter = ui.painter().clone();
    let name = described.map_or(texts::APP_NAME, |d| d.0.as_str());
    let tags: &[String] = described.map_or(&[], |d| d.1.as_slice());
    let galley = painter.layout_no_wrap(name.to_owned(), theme::semibold(14.0), theme::TEXT);
    let tags_w: f32 = tags
        .iter()
        .map(|t| widgets::tag_width(&painter, t) + 4.0)
        .sum();
    let chevron_w = if described.is_some() { 20.0 } else { 0.0 };
    let w = 10.0 + 18.0 + 8.0 + galley.size().x + 8.0 + tags_w + chevron_w + 6.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
    if resp.hovered() && described.is_some() {
        painter.rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    let mut x = rect.left() + 10.0;
    painter.text(
        egui::pos2(x + 9.0, rect.center().y),
        Align2::CENTER_CENTER,
        theme::icon::CAR,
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
    if described.is_some() {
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
        self.save_pins();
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

        if let SettingsChange::Folders(folders) = self.settings_window.ui(&ctx, &self.settings.game)
        {
            self.settings.game = folders;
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
        let mut browser_action = BrowserAction::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.loading.is_some() {
                    loading_state(ui);
                } else if self.viewer.is_empty() {
                    // Start screen: the template browser, centred.
                    let area = ui.available_rect_before_wrap();
                    let width = (area.width() - 48.0).min(660.0);
                    let column = Rect::from_min_max(
                        egui::pos2(area.center().x - width / 2.0, area.top() + 40.0),
                        egui::pos2(area.center().x + width / 2.0, area.bottom() - 24.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                        browser_action = self.templates.ui(ui, None, false);
                    });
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
        self.handle_browser(browser_action);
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
