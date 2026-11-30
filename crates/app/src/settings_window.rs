//! "Dossiers" dialog: the library of liveries, the game's templates folder and its Liveries
//! folder.

use std::path::PathBuf;

use eframe::egui::{self, RichText};
use lmueditor_core::Settings;
use lmueditor_core::game::{self, GameFolders};

use crate::{texts, theme, widgets};

/// What the dialog asks the app to do after this frame.
pub enum SettingsChange {
    None,
    /// Folders changed: save the settings, reload the template list and the library.
    Folders {
        game: GameFolders,
        library: Option<PathBuf>,
    },
}

#[derive(Default)]
pub struct SettingsWindow {
    pub open: bool,
    detect_result: Option<(bool, String)>,
}

impl SettingsWindow {
    pub fn ui(&mut self, ctx: &egui::Context, current: &Settings) -> SettingsChange {
        let mut change = SettingsChange::None;
        if !self.open {
            return change;
        }
        let modal = egui::Modal::new(egui::Id::unique("settings-modal"))
            .frame(theme::popup_frame().inner_margin(egui::Margin::same(20)))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(600.0);
                let mut folders = current.game.clone();
                let mut library = current.library.clone();
                let mut edited = false;
                let mut close = false;

                ui.horizontal(|ui| {
                    ui.label(RichText::new(texts::SETTINGS_TITLE).font(theme::semibold(16.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(ui, theme::icon::CLOSE, texts::CLOSE).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(10.0);

                field_title(ui, texts::LIBRARY_DIR, texts::LIBRARY_DIR_HELP);
                edited |= folder_row(ui, "library", &mut library);
                state_line(ui, library_state(library.as_ref()));
                ui.add_space(16.0);

                field_title(ui, texts::TEMPLATES_DIR, texts::TEMPLATES_DIR_HELP);
                edited |= folder_row(ui, "templates", &mut folders.templates);
                state_line(ui, templates_state(folders.templates.as_ref()));
                ui.add_space(16.0);

                field_title(ui, texts::LIVERIES_DIR, texts::LIVERIES_DIR_HELP);
                edited |= folder_row(ui, "liveries", &mut folders.liveries);
                state_line(ui, liveries_state(folders.liveries.as_ref()));
                ui.add_space(16.0);

                widgets::separator(ui);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, Some(theme::icon::SEARCH), texts::DETECT_GAME, false)
                        .clicked()
                    {
                        let found = game::detect();
                        if found == GameFolders::default() {
                            self.detect_result = Some((false, texts::GAME_NOT_FOUND.to_owned()));
                        } else {
                            self.detect_result = Some((true, texts::GAME_FOUND.to_owned()));
                            folders.templates = found.templates.or(folders.templates.take());
                            folders.liveries = found.liveries.or(folders.liveries.take());
                            edited = true;
                        }
                    }
                    if let Some((ok, text)) = &self.detect_result {
                        ui.label(RichText::new(text).size(12.5).color(if *ok {
                            theme::OK
                        } else {
                            theme::TEXT_WEAK
                        }));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, None, texts::DONE, true).clicked() {
                            close = true;
                        }
                    });
                });

                if edited {
                    change = SettingsChange::Folders {
                        game: folders,
                        library,
                    };
                }
                close
            });
        if modal.inner || modal.should_close() {
            self.open = false;
        }
        change
    }
}

fn field_title(ui: &mut egui::Ui, title: &str, help: &str) {
    ui.label(RichText::new(title).font(theme::semibold(13.0)));
    ui.label(RichText::new(help).size(12.0).color(theme::TEXT_WEAK));
    ui.add_space(4.0);
}

/// Path field + "Parcourir…" + clear. Returns true if the folder changed.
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
                .hint_text(RichText::new(texts::NOT_SET).color(theme::TEXT_FAINT))
                .margin(egui::Margin::symmetric(8, 6))
                .desired_width(ui.available_width() - 150.0),
        );
        if field.changed() {
            *folder = (!text.trim().is_empty()).then(|| PathBuf::from(text.trim()));
            changed = true;
        }
        if widgets::button(ui, Some(theme::icon::FOLDER_OPEN), texts::BROWSE, false).clicked() {
            let mut dialog = rfd::FileDialog::new();
            if let Some(dir) = folder.as_ref().filter(|d| d.is_dir()) {
                dialog = dialog.set_directory(dir);
            }
            if let Some(dir) = dialog.pick_folder() {
                *folder = Some(dir);
                changed = true;
            }
        }
        if folder.is_some() && widgets::icon_button(ui, theme::icon::CLOSE, texts::CLEAR).clicked()
        {
            *folder = None;
            changed = true;
        }
    });
    changed
}

/// (colour of the dot, text)
fn state_line(ui: &mut egui::Ui, (color, text): (egui::Color32, String)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (r, _) = ui.allocate_exact_size(egui::Vec2::new(8.0, 16.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 3.0, color);
        ui.label(RichText::new(text).size(12.0).color(theme::TEXT_WEAK));
    });
}

fn library_state(dir: Option<&PathBuf>) -> (egui::Color32, String) {
    let folder = dir
        .cloned()
        .unwrap_or_else(lmueditor_core::library::default_dir);
    let n = lmueditor_core::library::list(&folder).len();
    match dir {
        None => (
            theme::OK,
            texts::library_default(&folder.display().to_string(), n),
        ),
        Some(_) => (theme::OK, texts::livery_count(n)),
    }
}

fn templates_state(dir: Option<&PathBuf>) -> (egui::Color32, String) {
    match dir {
        None => (theme::TEXT_FAINT, texts::NOT_SET.to_owned()),
        Some(d) => match game::list_templates(d) {
            Ok(v) if !v.is_empty() => (theme::OK, texts::templates_found(v.len())),
            Ok(_) => (theme::PIN, texts::NO_TEMPLATE_IN_DIR.to_owned()),
            Err(_) => (theme::DANGER, texts::DIR_MISSING.to_owned()),
        },
    }
}

fn liveries_state(dir: Option<&PathBuf>) -> (egui::Color32, String) {
    match dir {
        None => (theme::TEXT_FAINT, texts::NOT_SET.to_owned()),
        Some(d) if d.is_dir() => {
            let n = std::fs::read_dir(d).map(|r| r.count()).unwrap_or(0);
            (theme::OK, texts::liveries_found(n))
        }
        // Normal before the first custom livery: the game creates it.
        Some(_) => (theme::TEXT_FAINT, texts::LIVERIES_NOT_CREATED.to_owned()),
    }
}
