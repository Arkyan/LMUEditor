#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod texts;

use std::path::PathBuf;

use eframe::egui;
use lmueditor_core::Project;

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

#[derive(Default)]
struct EditorApp {
    project: Option<Project>,
    status: String,
}

impl EditorApp {
    /// A PSD path given on the command line is opened at start-up.
    fn from_args() -> Self {
        let mut app = Self::default();
        if let Some(path) = std::env::args_os().nth(1) {
            app.open(PathBuf::from(path));
        }
        app
    }

    fn open(&mut self, path: PathBuf) {
        let shown = path.display().to_string();
        match Project::open(&path) {
            Ok(p) => {
                tracing::info!(path = %shown, "template opened");
                self.status = texts::opened(&shown, p.header.width, p.header.height);
                self.project = Some(p);
            }
            Err(e) => {
                tracing::warn!(path = %shown, error = %e, "open failed");
                self.status = texts::open_error(&shown, &e);
            }
        }
    }

    fn pick_and_open(&mut self) {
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
                    if ui.button(texts::QUIT).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(if self.status.is_empty() { texts::NO_PROJECT } else { &self.status });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if self.project.is_none() {
                ui.centered_and_justified(|ui| ui.label(texts::NO_PROJECT));
            }
        });
    }
}
