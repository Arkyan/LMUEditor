#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod layers_panel;
mod settings_window;
mod templates_panel;
mod texts;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use eframe::egui;
use lmueditor_core::{Project, PsdError, Settings};
use settings_window::SettingsChange;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(texts::WINDOW_TITLE)
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        texts::WINDOW_TITLE,
        options,
        Box::new(|_cc| Ok(Box::new(EditorApp::from_args()))),
    )
}

type OpenResult = (PathBuf, Result<Project, PsdError>, f32);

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
    /// Template being opened in the background (the first open decodes every layer).
    loading: Option<Receiver<OpenResult>>,
    layers: layers_panel::LayersPanel,
    status: String,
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
        self.status = texts::opening(&path.display().to_string());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let result = Project::open(&path);
            let _ = tx.send((path, result, t0.elapsed().as_secs_f32()));
        });
        self.loading = Some(rx);
    }

    fn poll_loading(&mut self) {
        let Some(rx) = &self.loading else { return };
        let Ok((path, result, secs)) = rx.try_recv() else {
            return;
        };
        self.loading = None;
        let shown = path.display().to_string();
        match result {
            Ok(p) => {
                tracing::info!(path = %shown, secs, from_cache = p.cache.reused, "template opened");
                self.status = texts::opened(&shown, p.layers().len(), p.cache.reused, secs);
                self.layers = Default::default();
                self.project = Some(p);
                self.tab = SideTab::Layers;
                // The opened template now has a cache: refresh the ⚡ markers.
                self.templates
                    .reload(self.settings.game.templates.as_deref());
            }
            Err(e) => {
                tracing::warn!(path = %shown, error = %e, "open failed");
                self.status = texts::open_error(&shown, &e);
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
}

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_loading();
        if self.loading.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.pick_and_open();
        }
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(texts::MENU_FILE, |ui| {
                    if ui.button(texts::OPEN_PSD).clicked() {
                        ui.close();
                        self.pick_and_open();
                    }
                    if ui.button(texts::MENU_SETTINGS).clicked() {
                        ui.close();
                        self.settings_window.open = true;
                    }
                    ui.separator();
                    if ui.button(texts::QUIT).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if self.loading.is_some() {
                    ui.spinner();
                }
                ui.label(if self.status.is_empty() {
                    texts::NO_PROJECT
                } else {
                    &self.status
                });
            });
        });
        if let SettingsChange::Folders(folders) = self.settings_window.ui(&ctx, &self.settings.game)
        {
            self.settings.game = folders;
            if let Err(e) = self.settings.save() {
                tracing::warn!(error = %e, "settings not saved");
                self.status = format!("{} : {e}", texts::SETTINGS_SAVE_FAILED);
            }
            self.templates
                .reload(self.settings.game.templates.as_deref());
        }
        let mut to_open = None;
        egui::Panel::left("side")
            .resizable(true)
            .default_size(340.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, SideTab::Templates, texts::TAB_TEMPLATES);
                    if self.project.is_some() {
                        ui.selectable_value(&mut self.tab, SideTab::Layers, texts::TAB_LAYERS);
                    }
                });
                ui.separator();
                match (self.tab, &self.project) {
                    (SideTab::Layers, Some(p)) => self.layers.ui(ui, p.layers()),
                    _ => {
                        let current = self.project.as_ref().map(|p| p.psd_path.as_path());
                        to_open = self.templates.ui(ui, current, self.loading.is_some());
                    }
                }
            });
        if let Some(path) = to_open {
            self.open(path);
        }
        egui::CentralPanel::default().show(ui, |ui| match &self.project {
            None => {
                ui.centered_and_justified(|ui| ui.label(texts::NO_PROJECT));
            }
            Some(p) => {
                let with_pixels = p.layers().iter().filter(|l| l.has_pixels).count();
                let summary = texts::project_summary(
                    p.header.width,
                    p.header.height,
                    p.layers().len(),
                    with_pixels,
                );
                ui.centered_and_justified(|ui| ui.label(summary));
            }
        });
    }
}
