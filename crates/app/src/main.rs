#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod layers_panel;
mod settings_window;
mod templates_panel;
mod texts;
mod theme;
mod viewer;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use eframe::egui::{self, Align, Layout, Margin, RichText, Vec2};
use eframe::{egui_wgpu, wgpu};
use layers_panel::LayerAction;
use lmueditor_core::compose::{Composite, default_visibility};
use lmueditor_core::game::TemplateEntry;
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

/// A template opened in the background: layers decoded (or read from cache) and composed.
struct Opened {
    project: Project,
    composite: Composite,
    secs: f32,
}

type OpenResult = (PathBuf, Result<Opened, PsdError>);

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum SideTab {
    #[default]
    Templates,
    Layers,
}

#[derive(Default)]
struct EditorApp {
    settings: Settings,
    settings_window: settings_window::SettingsWindow,
    templates: templates_panel::TemplatesPanel,
    tab: SideTab,
    project: Option<Project>,
    composite: Option<Composite>,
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
                Ok(Opened {
                    project,
                    composite,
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
                self.viewer.load(ctx, &o.composite);
                self.layers = Default::default();
                self.project = Some(o.project);
                self.composite = Some(o.composite);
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
        let (Some(p), Some(c)) = (&self.project, &mut self.composite) else {
            return;
        };
        match c.set_all_visible(&p.cache, visible) {
            Ok(Some(rect)) => {
                let tiles = c.tiles_in(rect);
                self.viewer.update(ctx, c, &tiles);
            }
            Ok(None) => {}
            Err(e) => self.error = Some(e.to_string()),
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
            if let (Some((x, y)), Some(c)) = (self.viewer.hover, &self.composite) {
                ui.label(RichText::new(format!("x {x:>4}   y {y:>4}")).font(theme::mono(12.0)));
                if let Some([r, g, b, a]) = c.pixel(x, y) {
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
            ui.columns(2, |cols| {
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
            });
        });
        ui.add_space(8.0);
        match (self.tab, &self.project, &self.composite) {
            (SideTab::Layers, Some(p), Some(c)) => {
                if let LayerAction::SetVisible(v) = self.layers.ui(ui, p.layers(), &c.visible) {
                    let ctx = ui.ctx().clone();
                    self.set_visibility(&ctx, v);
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

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.loading.is_some() {
                    empty_state(ui, true);
                } else if self.viewer.is_empty() {
                    empty_state(ui, false);
                } else {
                    self.pixel_zoom = self.viewer.ui(ui).pixel_zoom;
                }
            });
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
