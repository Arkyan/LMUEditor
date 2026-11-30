//! "Dossiers du jeu" window: the game's templates folder and its Liveries folder.

use std::path::PathBuf;

use eframe::egui;
use lmueditor_core::game::{self, GameFolders};

use crate::{texts, theme};

/// What the window asks the app to do after this frame.
pub enum SettingsChange {
    None,
    /// Folders changed: save the settings and reload the template list.
    Folders(GameFolders),
}

#[derive(Default)]
pub struct SettingsWindow {
    pub open: bool,
    detect_result: Option<String>,
}

impl SettingsWindow {
    pub fn ui(&mut self, ctx: &egui::Context, current: &GameFolders) -> SettingsChange {
        let mut change = SettingsChange::None;
        let mut open = self.open;
        egui::Window::new(texts::SETTINGS_TITLE)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(620.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let mut folders = current.clone();
                let mut edited = false;

                ui.label(egui::RichText::new(texts::TEMPLATES_DIR).font(theme::semibold(13.5)));
                ui.label(
                    egui::RichText::new(texts::TEMPLATES_DIR_HELP)
                        .small()
                        .color(theme::TEXT_WEAK),
                );
                edited |= folder_row(ui, "templates", &mut folders.templates);
                ui.label(templates_state(folders.templates.as_ref()));
                ui.add_space(10.0);

                ui.label(egui::RichText::new(texts::LIVERIES_DIR).font(theme::semibold(13.5)));
                ui.label(
                    egui::RichText::new(texts::LIVERIES_DIR_HELP)
                        .small()
                        .color(theme::TEXT_WEAK),
                );
                edited |= folder_row(ui, "liveries", &mut folders.liveries);
                ui.label(liveries_state(folders.liveries.as_ref()));
                ui.add_space(10.0);

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(texts::DETECT_GAME).clicked() {
                        let found = game::detect();
                        if found == GameFolders::default() {
                            self.detect_result = Some(texts::GAME_NOT_FOUND.to_owned());
                        } else {
                            self.detect_result = Some(texts::GAME_FOUND.to_owned());
                            folders.templates = found.templates.or(folders.templates.take());
                            folders.liveries = found.liveries.or(folders.liveries.take());
                            edited = true;
                        }
                    }
                    if let Some(r) = &self.detect_result {
                        ui.label(r);
                    }
                });

                if edited {
                    change = SettingsChange::Folders(folders);
                }
            });
        self.open = open;
        change
    }
}

/// Path field + "Parcourir…" + "Effacer". Returns true if the folder changed.
fn folder_row(ui: &mut egui::Ui, id: &str, folder: &mut Option<PathBuf>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut text = folder
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let field = ui.add(
            egui::TextEdit::singleline(&mut text)
                .id_salt(id)
                .hint_text(texts::NOT_SET)
                .desired_width(420.0),
        );
        if field.changed() {
            *folder = (!text.trim().is_empty()).then(|| PathBuf::from(text.trim()));
            changed = true;
        }
        if ui.button(texts::BROWSE).clicked() {
            let mut dialog = rfd::FileDialog::new();
            if let Some(dir) = folder.as_ref().filter(|d| d.is_dir()) {
                dialog = dialog.set_directory(dir);
            }
            if let Some(dir) = dialog.pick_folder() {
                *folder = Some(dir);
                changed = true;
            }
        }
        if folder.is_some() && ui.button(texts::CLEAR).clicked() {
            *folder = None;
            changed = true;
        }
    });
    changed
}

fn templates_state(dir: Option<&PathBuf>) -> egui::RichText {
    match dir {
        None => egui::RichText::new(texts::NOT_SET).weak(),
        Some(d) => match game::list_templates(d) {
            Ok(v) if !v.is_empty() => {
                egui::RichText::new(texts::templates_found(v.len())).color(theme::TEXT_WEAK)
            }
            Ok(_) => egui::RichText::new(texts::NO_TEMPLATE_IN_DIR).color(theme::ACCENT),
            Err(_) => egui::RichText::new(texts::DIR_MISSING).color(theme::DANGER),
        },
    }
}

fn liveries_state(dir: Option<&PathBuf>) -> egui::RichText {
    match dir {
        None => egui::RichText::new(texts::NOT_SET).weak(),
        Some(d) if d.is_dir() => {
            let n = std::fs::read_dir(d).map(|r| r.count()).unwrap_or(0);
            egui::RichText::new(texts::liveries_found(n)).color(theme::TEXT_WEAK)
        }
        // Normal before the first custom livery: the game creates it.
        Some(_) => egui::RichText::new(texts::LIVERIES_NOT_CREATED).weak(),
    }
}
