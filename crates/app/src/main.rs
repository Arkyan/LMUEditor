#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod info_panel;
mod layers_panel;
mod pins_panel;
mod settings_window;
mod templates_panel;
mod texts;
mod theme;
mod viewer;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use eframe::egui::{self, Align, Layout, Margin, RichText, Vec2};
use eframe::{egui_wgpu, wgpu};
use layers_panel::LayerAction;
use lmueditor_core::compose::{Composite, default_visibility};
use lmueditor_core::game::TemplateEntry;
use lmueditor_core::overlays::{self, Overlay};
use lmueditor_core::pieces::{Mirror, Pieces};
use lmueditor_core::pins::Pins;
use lmueditor_core::profile::{self, LoadedProfile};
use lmueditor_core::{Project, PsdError, Settings};
use settings_window::SettingsChange;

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
            .with_min_inner_size([900.0, 560.0]),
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

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum SideTab {
    #[default]
    Templates,
    Layers,
    Pins,
}

#[derive(Default)]
struct EditorApp {
    settings: Settings,
    settings_window: settings_window::SettingsWindow,
    templates: templates_panel::TemplatesPanel,
    tab: SideTab,
    project: Option<Project>,
    composite: Option<Arc<RwLock<Composite>>>,
    pieces: Option<Arc<Pieces>>,
    /// State read by the MCP server (Claude).
    shared: lmueditor_mcp::Shared,
    /// "Claude (MCP) : 127.0.0.1:47821", or why it could not start.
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
        if let Some(path) = std::env::args_os().nth(1) {
            app.open(PathBuf::from(path));
        }
        app
    }

    fn open(&mut self, path: PathBuf) {
        if self.loading.is_some() {
            return;
        }
        self.error = None;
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
                self.viewer.axis_y = pieces.as_ref().map(|p| p.axis2 as f32 / 2.0);
                self.viewer.shown = Default::default();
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
                    });
                }
                self.tab = SideTab::Layers;
                // The opened template now has a cache: refresh the markers.
                self.templates
                    .reload(self.settings.game.templates.as_deref());
            }
            Err(e) => {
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

    /// Selects a piece (or nothing) and highlights it with its mirror.
    fn select(&mut self, ctx: &egui::Context, id: Option<u16>) {
        self.selected = id;
        let mut items = Vec::new();
        if let (Some(p), Some(id)) = (&self.pieces, id) {
            if let Some((bbox, w, h, rgba)) = overlays::highlight(p, id, [242, 169, 59]) {
                items.push((bbox, w, h, rgba, id.to_string(), [242, 169, 59]));
            }
            let prof = self.profile.as_ref().map(|lp| &lp.profile);
            if let Some((Mirror::Pair(m), _)) = profile::mirror_of(p, prof, id)
                && let Some((bbox, w, h, rgba)) = overlays::highlight(p, m, viewer::MIRROR_COLOR)
            {
                items.push((bbox, w, h, rgba, m.to_string(), viewer::MIRROR_COLOR));
            }
        }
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
                (Overlay::Materials, _, Some(p)) => Some(overlays::materials(p)),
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

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            let (logo, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
            ui.painter().rect_filled(logo, 4.0, theme::ACCENT);
            ui.painter().text(
                logo.center(),
                egui::Align2::CENTER_CENTER,
                "L",
                theme::semibold(12.0),
                theme::BG,
            );
            ui.label(RichText::new("LMUEditor").font(theme::semibold(14.5)));
            if let Some(p) = &self.project {
                ui.label(RichText::new("/").color(theme::TEXT_FAINT));
                let entry = TemplateEntry::from_path(p.psd_path.clone(), 0);
                ui.label(RichText::new(entry.car).font(theme::semibold(14.0)));
                ui.label(
                    RichText::new(
                        p.psd_path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    )
                    .small()
                    .color(theme::TEXT_WEAK),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(self.loading.is_none(), egui::Button::new(texts::OPEN_PSD))
                    .on_hover_text(texts::OPEN_PSD_HINT)
                    .clicked()
                {
                    self.pick_and_open();
                }
                if ui.button(texts::MENU_SETTINGS).clicked() {
                    self.settings_window.open = true;
                }
            });
        });
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            if let Some(err) = &self.error {
                ui.label(RichText::new(err).color(theme::DANGER));
                return;
            }
            if let (Some((x, y)), Some(c)) = (
                self.viewer.hover,
                self.composite.as_ref().and_then(|c| c.read().ok()),
            ) {
                ui.label(RichText::new(format!("x {x:>4}   y {y:>4}")).font(theme::mono(12.0)));
                if let Some(id) = self.pieces.as_ref().and_then(|p| p.piece_at(x, y)) {
                    ui.label(RichText::new(texts::piece_short(id)).font(theme::semibold(12.5)));
                }
                if let Some([r, g, b, a]) = c.image.pixel(x, y) {
                    let (sw, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(sw, 3.0, egui::Color32::from_rgb(r, g, b));
                    ui.painter().rect_stroke(
                        sw,
                        3.0,
                        egui::Stroke::new(1.0, theme::BORDER),
                        egui::StrokeKind::Outside,
                    );
                    ui.label(
                        RichText::new(format!("#{r:02X}{g:02X}{b:02X}  α {a}"))
                            .font(theme::mono(12.0))
                            .color(theme::TEXT_WEAK),
                    );
                }
                ui.add_space(12.0);
            }
            if self.project.is_some() {
                ui.label(RichText::new(&self.info).small().color(theme::TEXT_WEAK));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match &self.mcp_status {
                    Some(Ok(s)) => {
                        ui.label(RichText::new(s).small().color(theme::TEXT_FAINT));
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(e).small().color(theme::DANGER));
                    }
                    None => {}
                }
                ui.add_space(10.0);
                if self.project.is_some() {
                    ui.label(RichText::new(texts::zoom(self.pixel_zoom)).font(theme::mono(12.0)));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(texts::VIEW_HELP)
                            .small()
                            .color(theme::TEXT_FAINT),
                    );
                }
            });
        });
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut to_open = None;
        theme::card().inner_margin(Margin::same(3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(3, |cols| {
                tab(
                    &mut cols[0],
                    &mut self.tab,
                    SideTab::Templates,
                    texts::TAB_TEMPLATES,
                    true,
                );
                tab(
                    &mut cols[1],
                    &mut self.tab,
                    SideTab::Layers,
                    texts::TAB_LAYERS,
                    self.project.is_some(),
                );
                tab(
                    &mut cols[2],
                    &mut self.tab,
                    SideTab::Pins,
                    texts::TAB_PINS,
                    self.pins.is_some(),
                );
            });
        });
        ui.add_space(8.0);
        match (self.tab, &self.project, &self.composite) {
            (SideTab::Layers, Some(p), Some(c)) => {
                let prof = self.profile.as_ref().map(|lp| &lp.profile);
                let visible = c.read().map(|c| c.visible.clone()).unwrap_or_default();
                if let LayerAction::SetVisible(v) = self.layers.ui(ui, p.layers(), &visible, prof) {
                    let ctx = ui.ctx().clone();
                    self.set_visibility(&ctx, v);
                }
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
            _ => {
                let current = self.project.as_ref().map(|p| p.psd_path.as_path());
                to_open = self.templates.ui(ui, current, self.loading.is_some());
            }
        }
        to_open
    }
}

/// One half of the Templates / Calques switch.
fn tab(ui: &mut egui::Ui, current: &mut SideTab, value: SideTab, label: &str, enabled: bool) {
    let selected = *current == value;
    let text = RichText::new(label).font(if selected {
        theme::semibold(13.0)
    } else {
        egui::FontId::proportional(13.0)
    });
    let button = egui::Button::new(text)
        .fill(if selected {
            theme::SURFACE_HI
        } else {
            egui::Color32::TRANSPARENT
        })
        .min_size(Vec2::new(ui.available_width(), 28.0));
    if ui.add_enabled(enabled, button).clicked() {
        *current = value;
    }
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

        let bar = |m: i8| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(Margin::symmetric(14, m))
        };
        egui::Panel::top("top")
            .frame(bar(8))
            .exact_size(44.0)
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(bar(4))
            .exact_size(28.0)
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

        let mut to_open = None;
        egui::Panel::left("side")
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(Margin::same(10)),
            )
            .resizable(true)
            .default_size(320.0)
            .size_range(240.0..=520.0)
            .show(ui, |ui| to_open = self.side_panel(ui));
        if let Some(path) = to_open {
            self.open(path);
        }

        let mut info_action = info_panel::InfoAction::None;
        if self.loading.is_none()
            && let (Some(c), Some(project)) = (&self.composite, &self.project)
            && let Ok(c) = c.read()
        {
            egui::Panel::right("info")
                .frame(
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .inner_margin(Margin::same(10)),
                )
                // Fixed width: hovering a piece with a long name must not move the texture.
                .resizable(false)
                .exact_size(320.0)
                .show(ui, |ui| {
                    info_action = info_panel::ui(
                        ui,
                        &info_panel::InfoContext {
                            pieces: self.pieces.as_deref(),
                            pieces_error: self.pieces_error.as_deref(),
                            profile: self.profile.as_ref(),
                            profile_error: self.profile_error.as_deref(),
                            composite: &c,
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
            info_panel::InfoAction::Select(id) => {
                self.select(&ctx, Some(id));
                if let Some(pc) = self.pieces.as_ref().and_then(|p| p.piece(id)) {
                    self.viewer.frame(pc.bbox);
                }
            }
        }

        let mut clicked = None;
        let mut pin_events = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.loading.is_some() {
                    empty_state(ui, true);
                } else if self.viewer.is_empty() {
                    empty_state(ui, false);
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

        // Piece under the cursor: number, name and traps next to the pointer.
        if let (Some((x, y)), Some(p)) = (self.viewer.hover, &self.pieces)
            && self.hovered_pin.is_none()
            && self.editing_pin.is_none()
            && let Some(id) = p.piece_at(x, y)
            && !ctx.input(|i| i.pointer.any_down())
            && let Some(at) = ctx.pointer_hover_pos()
        {
            info_panel::piece_tooltip(&ctx, at, self.profile.as_ref(), id);
        }
    }
}

fn empty_state(ui: &mut egui::Ui, loading: bool) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(ui.available_height() * 0.38);
        if loading {
            ui.add(egui::Spinner::new().size(22.0).color(theme::ACCENT));
            ui.add_space(10.0);
            ui.label(RichText::new(texts::LOADING).font(theme::semibold(15.0)));
            ui.label(RichText::new(texts::LOADING_FIRST).color(theme::TEXT_WEAK));
        } else {
            ui.label(RichText::new(texts::NO_PROJECT_TITLE).font(theme::semibold(16.0)));
            ui.add_space(2.0);
            ui.label(RichText::new(texts::NO_PROJECT_HELP).color(theme::TEXT_WEAK));
        }
    });
}
