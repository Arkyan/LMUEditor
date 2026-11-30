//! Pins: the list (left-panel tab) and the comment popup next to a pin in the view.

use eframe::egui::{self, Pos2, RichText, Vec2};
use lmueditor_core::pins::Pins;
use lmueditor_core::profile::Profile;

use crate::{info_panel, texts, theme, widgets};

/// What the user asked for.
pub enum PinAction {
    None,
    /// Select and show this pin in the view.
    Show(String),
    Delete(String),
    /// A comment was edited (save the file).
    Edited,
}

/// Pin whose comment is being typed in the popup.
pub struct Editing {
    pub id: String,
    pub text: String,
    /// Just created: Escape with no text removes it.
    pub new: bool,
    focus_requested: bool,
}

impl Editing {
    pub fn new(id: String, text: String, new: bool) -> Self {
        Editing {
            id,
            text,
            new,
            focus_requested: false,
        }
    }
}

/// Result of the popup this frame.
pub enum PopupResult {
    Open,
    /// Keep this comment.
    Commit(String),
    /// Close without changing (a new empty pin is removed by the caller).
    Cancel,
    Delete,
}

/// Where a pin sits, in words: the piece's name, or nothing if it has none.
fn place(piece: Option<u16>, profile: Option<&Profile>) -> Option<String> {
    match piece {
        None => Some(texts::OUTSIDE_PIECES.to_owned()),
        Some(id) => info_panel::piece_name(profile, id),
    }
}

/// The list of pins.
pub fn list(
    ui: &mut egui::Ui,
    pins: &mut Pins,
    selected: Option<&str>,
    profile: Option<&Profile>,
) -> PinAction {
    let mut action = PinAction::None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height((ui.available_height() - 30.0).max(60.0))
        .show(ui, |ui| {
            if pins.pins.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(widgets::icon(theme::icon::PIN, 22.0, theme::TEXT_FAINT));
                    ui.add_space(6.0);
                    ui.label(RichText::new(texts::NO_PINS).color(theme::TEXT_WEAK));
                    ui.label(
                        RichText::new(texts::PINS_HELP)
                            .size(12.0)
                            .color(theme::TEXT_FAINT),
                    );
                });
            }
            let count = pins.pins.len();
            for (n, pin) in pins.pins.iter_mut().enumerate() {
                let is_selected = selected == Some(pin.id.as_str());
                let frame = egui::Frame::new()
                    .fill(if is_selected {
                        theme::ACCENT_BG
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .corner_radius(theme::RADIUS)
                    .inner_margin(egui::Margin::symmetric(8, 8));
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(widgets::icon(theme::icon::PIN, 13.0, theme::PIN));
                        ui.label(RichText::new(&pin.id).font(theme::semibold(13.0)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if widgets::icon_button(ui, theme::icon::DELETE, texts::DELETE)
                                .clicked()
                            {
                                action = PinAction::Delete(pin.id.clone());
                            }
                            if widgets::icon_button(ui, theme::icon::TARGET, texts::SHOW).clicked()
                            {
                                action = PinAction::Show(pin.id.clone());
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if let Some(where_) = place(pin.piece, profile) {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(where_)
                                                    .size(12.5)
                                                    .color(theme::TEXT_WEAK),
                                            )
                                            .truncate(),
                                        );
                                    }
                                },
                            );
                        });
                    });
                    let edit = ui.add(
                        egui::TextEdit::multiline(&mut pin.comment)
                            .id_salt(("pin-comment", pin.id.as_str()))
                            .hint_text(
                                RichText::new(texts::PIN_COMMENT_HINT).color(theme::TEXT_FAINT),
                            )
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                    if edit.lost_focus() {
                        action = PinAction::Edited;
                    }
                    ui.label(
                        RichText::new(format!("x {}   y {}", pin.x, pin.y))
                            .font(theme::mono(11.0))
                            .color(theme::TEXT_FAINT),
                    );
                });
                if n + 1 < count {
                    ui.add_space(2.0);
                }
            }
        });
    if !pins.pins.is_empty() {
        let file_name = pins
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                RichText::new(texts::pins_file(&file_name))
                    .size(11.5)
                    .color(theme::TEXT_FAINT),
            )
            .truncate(),
        )
        .on_hover_text(pins.path.display().to_string());
    }
    action
}

/// Comment popup anchored next to a pin's head.
pub fn popup(
    ctx: &egui::Context,
    at: Pos2,
    editing: &mut Editing,
    piece: Option<u16>,
    profile: Option<&Profile>,
) -> PopupResult {
    let mut result = PopupResult::Open;
    egui::Area::new(egui::Id::unique("pin-popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(at + Vec2::new(24.0, -34.0))
        .constrain(true)
        .show(ctx, |ui| {
            theme::popup_frame().show(ui, |ui| {
                ui.set_width(320.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(widgets::icon(theme::icon::PIN, 13.0, theme::PIN));
                    ui.label(
                        RichText::new(texts::pin_title(&editing.id)).font(theme::semibold(13.0)),
                    );
                    if let Some(where_) = place(piece, profile) {
                        ui.add(
                            egui::Label::new(
                                RichText::new(where_).size(12.5).color(theme::TEXT_WEAK),
                            )
                            .truncate(),
                        );
                    }
                });
                ui.add_space(2.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut editing.text)
                        .id_salt("pin-popup-text")
                        .hint_text(RichText::new(texts::PIN_COMMENT_HINT).color(theme::TEXT_FAINT))
                        .desired_width(f32::INFINITY),
                );
                if !editing.focus_requested {
                    edit.request_focus();
                    editing.focus_requested = true;
                }
                let (enter, escape) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Enter),
                        i.key_pressed(egui::Key::Escape),
                    )
                });
                if escape {
                    result = PopupResult::Cancel;
                } else if enter && edit.lost_focus() {
                    result = PopupResult::Commit(editing.text.clone());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if widgets::button(ui, None, texts::OK, true).clicked() {
                        result = PopupResult::Commit(editing.text.clone());
                    }
                    if widgets::icon_button(ui, theme::icon::DELETE, texts::DELETE).clicked() {
                        result = PopupResult::Delete;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(texts::PIN_KEYS)
                                .size(11.5)
                                .color(theme::TEXT_FAINT),
                        );
                    });
                });
            });
        });
    result
}
