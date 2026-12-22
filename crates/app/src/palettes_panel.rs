//! The user's colour palettes: kept for all their liveries, shown in the side panel and
//! offered wherever a colour is chosen.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};
use lmueditor_core::palettes::{self, Palette, Swatch};

use crate::{texts, theme, widgets};

/// Where the palettes are shared with the colour choosers of a frame.
fn shared_id() -> egui::Id {
    egui::Id::unique("lmueditor_palettes")
}

#[derive(Default)]
pub struct Palettes {
    pub list: Vec<Palette>,
    /// The one shown in the side panel.
    pub selected: usize,
    dir: PathBuf,
    /// The file as last read: read again when it changes (Claude saved a palette).
    seen: Option<SystemTime>,
    checked: f64,
    /// The name being typed for the selected palette.
    renaming: Option<String>,
    /// Asked once to delete the selected palette: the next click does it.
    confirm_delete: bool,
    pub error: Option<String>,
}

fn modified(dir: &Path) -> Option<SystemTime> {
    std::fs::metadata(palettes::file(dir))
        .and_then(|m| m.modified())
        .ok()
}

/// One swatch: its colour, a frame brighter when chosen or under the pointer.
fn swatch(ui: &mut egui::Ui, c: [u8; 3], size: f32, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    ui.painter()
        .rect_filled(r, 4.0, Color32::from_rgb(c[0], c[1], c[2]));
    ui.painter().rect_stroke(
        r,
        4.0,
        Stroke::new(
            if on { 2.0 } else { 1.0 },
            if on || resp.hovered() {
                theme::TEXT
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Outside,
    );
    let label = palettes::hex(c);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    resp
}

/// What a swatch says under the pointer: its name if it has one, and its code.
fn swatch_hint(s: &Swatch) -> String {
    if s.name.is_empty() {
        palettes::hex(s.color)
    } else {
        format!("{} · {}", s.name, palettes::hex(s.color))
    }
}

impl Palettes {
    /// Reads the palettes of the library folder: at first, when the folder changes, and
    /// when the file changed since (looked at once a second).
    pub fn refresh(&mut self, dir: &Path, now: f64) {
        let moved = self.dir != dir;
        if !moved && now - self.checked < 1.0 {
            return;
        }
        self.checked = now;
        let m = modified(dir);
        if moved || m != self.seen {
            self.dir = dir.to_path_buf();
            self.seen = m;
            self.list = palettes::load(dir);
            self.selected = self.selected.min(self.list.len().saturating_sub(1));
            self.renaming = None;
            self.confirm_delete = false;
        }
    }

    fn save(&mut self) {
        match palettes::save(&self.dir, &self.list) {
            Ok(()) => {
                self.seen = modified(&self.dir);
                self.error = None;
            }
            Err(e) => self.error = Some(texts::palette_not_saved(&e.to_string())),
        }
    }

    /// Makes the palettes known to the colour choosers drawn this frame.
    pub fn share(&self, ctx: &egui::Context) {
        let list = Arc::new(self.list.clone());
        ctx.data_mut(|d| d.insert_temp(shared_id(), list));
    }

    /// A new palette from colours (the livery's), selected, its name ready to be typed.
    pub fn create(&mut self, colors: &[[u8; 3]]) {
        let name = palettes::free_name(&self.list, texts::NEW_PALETTE);
        let colors = colors
            .iter()
            .take(palettes::MAX_COLORS)
            .map(|c| Swatch {
                color: *c,
                name: String::new(),
            })
            .collect();
        self.selected = palettes::put(
            &mut self.list,
            Palette {
                name: name.clone(),
                colors,
            },
        );
        self.renaming = Some(name);
        self.save();
    }

    /// The palettes in the side panel: the one chosen, its colours (a click takes one as
    /// the drawing colour), and what is done to it. `livery`: the livery's own colours.
    pub fn section(&mut self, ui: &mut egui::Ui, color: &mut [u8; 3], livery: &[[u8; 3]]) {
        widgets::section(ui, texts::PALETTES);
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let buttons = if self.list.is_empty() {
                28.0
            } else {
                3.0 * 28.0
            };
            let w = (ui.available_width() - buttons - 4.0).max(60.0);
            if let (Some(name), Some(p)) =
                (self.renaming.as_mut(), self.list.get_mut(self.selected))
            {
                let resp = ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text(texts::PALETTE_NAME)
                        .margin(egui::Margin::symmetric(6, 3))
                        .desired_width(w - 12.0),
                );
                if !resp.has_focus() && !resp.lost_focus() {
                    resp.request_focus();
                }
                if resp.lost_focus() {
                    let typed = name.trim().to_owned();
                    // Its own name, or one no other palette has.
                    if !typed.is_empty() && typed != p.name {
                        let others: Vec<Palette> = self
                            .list
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != self.selected)
                            .map(|(_, p)| p.clone())
                            .collect();
                        self.list[self.selected].name = palettes::free_name(&others, &typed);
                        changed = true;
                    }
                    self.renaming = None;
                }
            } else if self.list.is_empty() {
                ui.add_sized(
                    Vec2::new(w, 22.0),
                    egui::Label::new(
                        RichText::new(texts::NO_PALETTE)
                            .size(12.0)
                            .color(theme::TEXT_WEAK),
                    )
                    .truncate(),
                );
            } else {
                let shown = self.list[self.selected].name.clone();
                egui::ComboBox::from_id_salt("palette")
                    .selected_text(RichText::new(shown).size(12.5))
                    .width(w)
                    .show_ui(ui, |ui| {
                        for (i, p) in self.list.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    i == self.selected,
                                    RichText::new(&p.name).size(12.5),
                                )
                                .clicked()
                            {
                                self.selected = i;
                                self.confirm_delete = false;
                            }
                        }
                    });
            }
            if widgets::icon_button(ui, theme::icon::PLUS, texts::NEW_PALETTE_HINT).clicked() {
                self.create(livery);
                self.confirm_delete = false;
            }
            if !self.list.is_empty() {
                if widgets::icon_button(ui, theme::icon::RENAME, texts::RENAME_PALETTE).clicked() {
                    self.renaming = Some(self.list[self.selected].name.clone());
                    self.confirm_delete = false;
                }
                let (icon, hint) = if self.confirm_delete {
                    (theme::icon::CHECK, texts::DELETE_PALETTE_CONFIRM)
                } else {
                    (theme::icon::DELETE, texts::DELETE_PALETTE)
                };
                if widgets::icon_button(ui, icon, hint).clicked() {
                    if self.confirm_delete {
                        self.list.remove(self.selected);
                        self.selected = self.selected.min(self.list.len().saturating_sub(1));
                        self.renaming = None;
                        changed = true;
                    }
                    self.confirm_delete = !self.confirm_delete;
                }
            }
        });
        if let Some(p) = self.list.get_mut(self.selected) {
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for (k, s) in p.colors.iter_mut().enumerate() {
                    let resp = swatch(ui, s.color, 20.0, *color == s.color)
                        .on_hover_text(texts::palette_swatch_hint(&swatch_hint(s)));
                    if resp.clicked() {
                        *color = s.color;
                    }
                    egui::Popup::context_menu(&resp).show(|ui| {
                        ui.set_width(180.0);
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut s.name)
                                .hint_text(texts::SWATCH_NAME)
                                .desired_width(f32::INFINITY),
                        );
                        if name.changed() {
                            changed = true;
                        }
                        if ui.button(texts::REMOVE_SWATCH).clicked() {
                            remove = Some(k);
                        }
                    });
                }
                // The drawing colour joins the palette.
                let has = p.colors.iter().any(|s| s.color == *color);
                if !has && p.colors.len() < palettes::MAX_COLORS {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                    ui.painter().rect_stroke(
                        r,
                        4.0,
                        Stroke::new(
                            1.0,
                            if resp.hovered() {
                                theme::TEXT
                            } else {
                                theme::BORDER
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        theme::icon::PLUS,
                        theme::icons(11.0),
                        theme::TEXT_WEAK,
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, texts::ADD_SWATCH)
                    });
                    if resp
                        .on_hover_text(texts::add_swatch_hint(&palettes::hex(*color)))
                        .clicked()
                    {
                        changed |= p.add(*color);
                    }
                }
            });
            if let Some(k) = remove {
                p.colors.remove(k);
                changed = true;
            }
        } else {
            ui.add(
                egui::Label::new(
                    RichText::new(texts::PALETTES_EMPTY)
                        .size(11.5)
                        .color(theme::TEXT_WEAK),
                )
                .wrap(),
            );
        }
        if let Some(e) = &self.error {
            ui.add(egui::Label::new(RichText::new(e).size(11.5).color(theme::DANGER)).wrap());
        }
        if changed {
            self.save();
        }
    }
}

/// The user's palettes, as shared with the colour choosers of this frame.
pub fn shared(ui: &egui::Ui) -> Option<Arc<Vec<Palette>>> {
    ui.data(|d| d.get_temp::<Arc<Vec<Palette>>>(shared_id()))
}

/// A button next to a colour that opens the user's palettes: a click on a swatch takes it.
/// Nothing when they have none. Returns true when the colour changed.
pub fn picker(ui: &mut egui::Ui, c: &mut [u8; 3]) -> bool {
    let Some(list) = shared(ui) else {
        return false;
    };
    if list.iter().all(|p| p.colors.is_empty()) {
        return false;
    }
    let mut changed = false;
    let button = widgets::icon_button(ui, theme::icon::SWATCHES, texts::PALETTES_PICK);
    egui::Popup::menu(&button).show(|ui| {
        ui.set_width(236.0);
        for p in list.iter().filter(|p| !p.colors.is_empty()) {
            ui.label(
                RichText::new(&p.name)
                    .font(theme::semibold(11.5))
                    .color(theme::TEXT_WEAK),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for s in &p.colors {
                    if swatch(ui, s.color, 18.0, *c == s.color)
                        .on_hover_text(swatch_hint(s))
                        .clicked()
                    {
                        *c = s.color;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct State {
        palettes: Palettes,
        color: [u8; 3],
        picked: [u8; 3],
    }

    #[test]
    fn palettes_are_made_used_and_kept() {
        let dir =
            std::env::temp_dir().join(format!("lmueditor-palettes-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut palettes = Palettes::default();
        palettes.refresh(&dir, 0.0);
        let livery = [[200u8, 30, 40], [250, 250, 250]];
        let mut h = Harness::builder()
            .with_size(Vec2::new(300.0, 260.0))
            // A combo box has no accessible name of its own.
            .with_accessibility_check(false)
            .build_ui_state(
                move |ui, s: &mut State| {
                    crate::theme::apply(ui.ctx());
                    s.palettes.share(ui.ctx());
                    s.palettes.section(ui, &mut s.color, &livery);
                    ui.horizontal(|ui| picker(ui, &mut s.picked));
                },
                State {
                    palettes,
                    color: [10, 20, 30],
                    picked: [0, 0, 0],
                },
            );
        h.run();
        // None yet: it says so, and there is nothing to pick from.
        assert!(h.query_by_label(texts::NO_PALETTE).is_some());
        assert!(h.query_by_label(texts::PALETTES_PICK).is_none());
        // "+" makes one from the livery's colours, its name ready to type.
        h.get_by_label(texts::NEW_PALETTE_HINT).click();
        h.run();
        assert_eq!(h.state().palettes.list.len(), 1);
        assert_eq!(h.state().palettes.list[0].colors.len(), 2);
        assert!(h.state().palettes.renaming.is_some());
        h.state_mut().palettes.renaming = None;
        h.run();
        // A swatch gives the drawing colour; "+" adds the drawing colour to the palette.
        h.get_by_label("#C81E28").click();
        h.run();
        assert_eq!(h.state().color, [200, 30, 40]);
        h.state_mut().color = [0, 85, 164];
        h.run();
        h.get_by_label(texts::ADD_SWATCH).click();
        h.run();
        assert_eq!(h.state().palettes.list[0].colors.len(), 3);
        assert!(
            h.query_by_label(texts::ADD_SWATCH).is_none(),
            "already in it"
        );
        // Kept in the library folder: read back by another session.
        assert_eq!(
            lmueditor_core::palettes::load(&dir),
            h.state().palettes.list
        );
        // Saved by someone else (Claude): seen within a second.
        let mut other = lmueditor_core::palettes::load(&dir);
        lmueditor_core::palettes::put(
            &mut other,
            Palette {
                name: "Sponsor".into(),
                colors: vec![Swatch {
                    color: [255, 200, 0],
                    name: "Jaune".into(),
                }],
            },
        );
        lmueditor_core::palettes::save(&dir, &other).unwrap();
        h.state_mut().palettes.seen = None;
        h.state_mut().palettes.refresh(&dir, 5.0);
        h.run();
        assert_eq!(h.state().palettes.list.len(), 2);
        // The chooser next to a colour offers them all.
        h.get_by_label(texts::PALETTES_PICK).click();
        h.run();
        h.get_by_label("#FFC800").click();
        h.run();
        assert_eq!(h.state().picked, [255, 200, 0]);
        // Deleting asks twice.
        h.state_mut().palettes.selected = 1;
        h.run();
        h.get_by_label(texts::DELETE_PALETTE).click();
        h.run();
        assert_eq!(h.state().palettes.list.len(), 2);
        h.get_by_label(texts::DELETE_PALETTE_CONFIRM).click();
        h.run();
        assert_eq!(h.state().palettes.list.len(), 1);
        assert_eq!(lmueditor_core::palettes::load(&dir).len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
