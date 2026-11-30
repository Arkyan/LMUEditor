//! Template browser: the cars of the game's templates folder, filtered by class and name.
//! Shown as the start screen and, once a template is open, in a dialog from the toolbar.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Rect, RichText, Sense, Vec2};
use lmueditor_core::game::{self, CarClass, TemplateEntry};

use crate::{texts, theme, widgets};

const ROW_H: f32 = 34.0;

/// What the user asked for in the browser.
pub enum BrowserAction {
    None,
    Open(PathBuf),
    /// Pick any PSD with the file dialog.
    BrowseFile,
    /// Open the game folders dialog.
    Settings,
}

#[derive(Default)]
pub struct TemplatesPanel {
    dir: Option<PathBuf>,
    entries: Vec<TemplateEntry>,
    error: bool,
    filter: String,
    class: Option<CarClass>,
}

impl TemplatesPanel {
    /// Re-reads the folder (after a settings change).
    pub fn reload(&mut self, dir: Option<&Path>) {
        self.dir = dir.map(Path::to_path_buf);
        self.error = false;
        self.entries = match dir {
            None => Vec::new(),
            Some(d) => match game::list_templates(d) {
                Ok(v) => v,
                Err(_) => {
                    self.error = true;
                    Vec::new()
                }
            },
        };
    }

    /// Every template of the folder.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.entries.iter().map(|e| e.path.clone()).collect()
    }

    /// Readable name and tags of a template path (for the toolbar).
    pub fn describe(path: &Path) -> (String, Vec<String>) {
        let e = TemplateEntry::from_path(path.to_path_buf(), 0);
        (e.name, e.tags)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, current: Option<&Path>, busy: bool) -> BrowserAction {
        let mut action = BrowserAction::None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(texts::BROWSER_TITLE).font(theme::semibold(18.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, Some(theme::icon::SETTINGS), texts::MENU_SETTINGS, false)
                    .clicked()
                {
                    action = BrowserAction::Settings;
                }
                if widgets::button(ui, Some(theme::icon::OPEN_FILE), texts::OPEN_PSD, false)
                    .on_hover_text(texts::OPEN_PSD_HINT)
                    .clicked()
                {
                    action = BrowserAction::BrowseFile;
                }
            });
        });
        ui.add_space(10.0);
        match self.list(ui, current, busy) {
            BrowserAction::None => action,
            chosen => chosen,
        }
    }

    /// Search field, class filter and the list of cars. A click returns `Open`.
    pub fn list(&mut self, ui: &mut egui::Ui, current: Option<&Path>, busy: bool) -> BrowserAction {
        let mut action = BrowserAction::None;
        if self.dir.is_none() || self.error {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(widgets::icon(
                    theme::icon::FOLDER_OPEN,
                    30.0,
                    theme::TEXT_FAINT,
                ));
                ui.add_space(8.0);
                ui.label(
                    RichText::new(if self.error {
                        texts::DIR_MISSING
                    } else {
                        texts::TEMPLATES_NOT_SET
                    })
                    .font(theme::semibold(14.0)),
                );
                ui.label(RichText::new(texts::TEMPLATES_NOT_SET_HELP).color(theme::TEXT_WEAK));
                ui.add_space(12.0);
                if widgets::button(ui, Some(theme::icon::SETTINGS), texts::CHOOSE_FOLDER, true)
                    .clicked()
                {
                    action = BrowserAction::Settings;
                }
            });
            return action;
        }

        widgets::search_field(ui, &mut self.filter, texts::SEARCH_CAR_HINT);
        ui.add_space(8.0);
        let present: Vec<CarClass> = [
            CarClass::Hypercar,
            CarClass::Lmp2,
            CarClass::Lmp3,
            CarClass::Gte,
            CarClass::Gt3,
        ]
        .into_iter()
        .filter(|c| self.entries.iter().any(|e| e.class == *c))
        .collect();
        let mut chosen = self.class;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut chip = |ui: &mut egui::Ui, label: &str, value: Option<CarClass>| {
                let on = chosen == value;
                let text = RichText::new(label).size(12.5).color(if on {
                    theme::TEXT
                } else {
                    theme::TEXT_WEAK
                });
                let b = egui::Button::new(text)
                    .fill(if on { theme::ACCENT_BG } else { theme::SURFACE })
                    .corner_radius(13)
                    .min_size(Vec2::new(0.0, 26.0));
                if ui.add(b).clicked() {
                    chosen = value;
                }
            };
            chip(ui, texts::CLASS_ALL, None);
            for c in present {
                chip(ui, class_name(c), Some(c));
            }
        });
        self.class = chosen;
        ui.add_space(8.0);
        widgets::separator(ui);

        let needle = self.filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(4.0);
                let mut class = None;
                let mut any = false;
                for e in &self.entries {
                    if self.class.is_some_and(|c| c != e.class) {
                        continue;
                    }
                    if !needle.is_empty()
                        && !e.name.to_lowercase().contains(&needle)
                        && !e.car.to_lowercase().contains(&needle)
                    {
                        continue;
                    }
                    any = true;
                    if self.class.is_none() && class != Some(e.class) {
                        if class.is_some() {
                            ui.add_space(10.0);
                        }
                        class = Some(e.class);
                        ui.label(
                            RichText::new(class_name(e.class))
                                .font(theme::semibold(12.0))
                                .color(theme::TEXT_FAINT),
                        );
                        ui.add_space(2.0);
                    }
                    let selected = current == Some(e.path.as_path());
                    if row(ui, e, selected, busy) {
                        action = BrowserAction::Open(e.path.clone());
                    }
                }
                if !any {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(texts::NO_CAR_MATCH).color(theme::TEXT_FAINT));
                    });
                }
                ui.add_space(4.0);
            });
        action
    }
}

fn row(ui: &mut egui::Ui, e: &TemplateEntry, selected: bool, busy: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_H),
        if busy { Sense::hover() } else { Sense::click() },
    );
    resp.widget_info(|| {
        let label = std::iter::once(e.name.as_str())
            .chain(e.tags.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        egui::WidgetInfo::selected(egui::Role::Button, !busy, selected, label)
    });
    let painter = ui.painter_at(rect);
    widgets::row_background(&painter, rect, selected, resp.hovered() && !busy);

    // Name, then the variant tags.
    let galley = painter.layout_no_wrap(e.name.clone(), theme::body(13.5), theme::TEXT);
    let mut x = rect.min.x + 12.0;
    painter.galley(
        egui::pos2(x, rect.center().y - galley.size().y / 2.0 - 0.5),
        galley.clone(),
        theme::TEXT,
    );
    x += galley.size().x + 10.0;
    for t in &e.tags {
        let w = widgets::tag_width(&painter, t);
        let tag = Rect::from_min_size(egui::pos2(x, rect.center().y - 9.0), Vec2::new(w, 18.0));
        widgets::paint_tag(&painter, tag, t, theme::TEXT_WEAK);
        x += w + 4.0;
    }

    // Right: the file size.
    painter.text(
        egui::pos2(rect.max.x - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{:.0} Mo", e.size_bytes as f64 / 1_048_576.0),
        theme::body(12.0),
        theme::TEXT_FAINT,
    );
    resp.clicked()
}

pub fn class_name(c: CarClass) -> &'static str {
    match c {
        CarClass::Hypercar => texts::CLASS_HYPERCAR,
        CarClass::Lmp2 => texts::CLASS_LMP2,
        CarClass::Lmp3 => texts::CLASS_LMP3,
        CarClass::Gte => texts::CLASS_GTE,
        CarClass::Gt3 => texts::CLASS_GT3,
        CarClass::Other => texts::CLASS_OTHER,
    }
}
