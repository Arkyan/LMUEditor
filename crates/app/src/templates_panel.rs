//! Template browser: the PSDs of the game's templates folder, by class, one click to open.

use std::path::{Path, PathBuf};

use eframe::egui;
use lmueditor_core::cache;
use lmueditor_core::game::{self, CarClass, TemplateEntry};

use crate::texts;

#[derive(Default)]
pub struct TemplatesPanel {
    dir: Option<PathBuf>,
    entries: Vec<(TemplateEntry, bool)>, // (template, cache ready)
    error: bool,
    filter: String,
}

impl TemplatesPanel {
    /// Re-reads the folder (after a settings change, or to refresh cache markers).
    pub fn reload(&mut self, dir: Option<&Path>) {
        self.dir = dir.map(Path::to_path_buf);
        self.error = false;
        self.entries = match dir {
            None => Vec::new(),
            Some(d) => match game::list_templates(d) {
                Ok(v) => v
                    .into_iter()
                    .map(|e| {
                        let fresh = cache::is_fresh(&e.path);
                        (e, fresh)
                    })
                    .collect(),
                Err(_) => {
                    self.error = true;
                    Vec::new()
                }
            },
        };
    }

    /// Returns the template to open, if one was clicked.
    pub fn ui(&mut self, ui: &mut egui::Ui, current: Option<&Path>, busy: bool) -> Option<PathBuf> {
        let mut clicked = None;
        let Some(dir) = &self.dir else {
            ui.weak(texts::TEMPLATES_NOT_SET);
            return None;
        };
        if self.error {
            ui.colored_label(egui::Color32::from_rgb(230, 90, 80), texts::DIR_MISSING);
            ui.weak(dir.display().to_string());
            return None;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text(texts::SEARCH_CAR_HINT)
                .desired_width(f32::INFINITY),
        );
        ui.separator();
        let needle = self.filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut class = None;
                for (e, fresh) in &self.entries {
                    if !needle.is_empty() && !e.car.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if class != Some(e.class) {
                        class = Some(e.class);
                        ui.add_space(4.0);
                        ui.strong(class_name(e.class));
                    }
                    let mut label =
                        format!("{}   {:.0} Mo", e.car, e.size_bytes as f64 / 1_048_576.0);
                    if *fresh {
                        label.push_str("  ⚡");
                    }
                    let selected = current == Some(e.path.as_path());
                    let resp = ui
                        .add_enabled(!busy, egui::Button::selectable(selected, label))
                        .on_hover_text(texts::template_hover(
                            &e.path.display().to_string(),
                            *fresh,
                        ));
                    if resp.clicked() {
                        clicked = Some(e.path.clone());
                    }
                }
            });
        clicked
    }
}

fn class_name(c: CarClass) -> &'static str {
    match c {
        CarClass::Hypercar => texts::CLASS_HYPERCAR,
        CarClass::Lmp2 => texts::CLASS_LMP2,
        CarClass::Lmp3 => texts::CLASS_LMP3,
        CarClass::Gte => texts::CLASS_GTE,
        CarClass::Gt3 => texts::CLASS_GT3,
        CarClass::Other => texts::CLASS_OTHER,
    }
}
