//! Template browser: the PSDs of the game's templates folder, by class, one click to open.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Rect, Sense, Vec2};
use lmueditor_core::cache;
use lmueditor_core::game::{self, CarClass, TemplateEntry};

use crate::{texts, theme};

const ROW_H: f32 = 28.0;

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
        let Some(dir) = &self.dir else {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(texts::TEMPLATES_NOT_SET).color(theme::TEXT_WEAK));
            return None;
        };
        if self.error {
            ui.add_space(8.0);
            ui.colored_label(theme::DANGER, texts::DIR_MISSING);
            ui.label(
                egui::RichText::new(dir.display().to_string())
                    .small()
                    .color(theme::TEXT_WEAK),
            );
            return None;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text(texts::SEARCH_CAR_HINT)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        let needle = self.filter.trim().to_lowercase();
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut class = None;
                for (e, fresh) in &self.entries {
                    if !needle.is_empty() && !e.car.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if class != Some(e.class) {
                        class = Some(e.class);
                        ui.add_space(if class.is_some() { 10.0 } else { 2.0 });
                        ui.label(
                            egui::RichText::new(class_name(e.class))
                                .font(theme::semibold(11.0))
                                .color(theme::TEXT_FAINT),
                        );
                        ui.add_space(2.0);
                    }
                    let selected = current == Some(e.path.as_path());
                    if row(ui, e, *fresh, selected, busy) {
                        clicked = Some(e.path.clone());
                    }
                }
            });
        clicked
    }
}

fn row(ui: &mut egui::Ui, e: &TemplateEntry, cached: bool, selected: bool, busy: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_H),
        if busy { Sense::hover() } else { Sense::click() },
    );
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 5.0, theme::ACCENT_BG);
    } else if resp.hovered() && !busy {
        painter.rect_filled(rect, 5.0, theme::SURFACE);
    }
    let size = format!("{:.0} Mo", e.size_bytes as f64 / 1_048_576.0);
    painter.text(
        egui::pos2(rect.max.x - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        size,
        theme::mono(11.0),
        theme::TEXT_FAINT,
    );
    if cached {
        painter.circle_filled(
            egui::pos2(rect.max.x - 62.0, rect.center().y),
            2.5,
            theme::ACCENT,
        );
    }
    let name_rect = Rect::from_min_max(rect.min, egui::pos2(rect.max.x - 72.0, rect.max.y));
    let color = theme::TEXT;
    let galley = painter.layout_no_wrap(e.car.clone(), egui::FontId::proportional(13.0), color);
    painter.with_clip_rect(name_rect).galley(
        egui::pos2(rect.min.x + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    let resp = resp.on_hover_text(texts::template_hover(&e.path.display().to_string(), cached));
    resp.clicked()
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
