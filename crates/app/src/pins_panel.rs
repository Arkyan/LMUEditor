//! Pins: the list (left-panel tab) and the comment popup next to a pin in the view.

use eframe::egui::{self, Pos2, RichText, Vec2};
use lmueditor_core::pins::Pins;
use lmueditor_core::profile::Profile;

use crate::{texts, theme};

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

fn piece_label(piece: Option<u16>, profile: Option<&Profile>) -> String {
    match piece {
        None => texts::OUTSIDE_PIECES.to_owned(),
        Some(id) => match profile.and_then(|p| p.piece(id)?.name.clone()) {
            Some(name) => format!("{} · {name}", texts::piece_short(id)),
            None => texts::piece_short(id),
        },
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
    ui.horizontal(|ui| {
        ui.label(RichText::new(texts::PINS).font(theme::semibold(13.5)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(pins.pins.len().to_string())
                    .small()
                    .color(theme::TEXT_WEAK),
            );
        });
    });
    ui.label(
        RichText::new(texts::PINS_HELP)
            .small()
            .color(theme::TEXT_WEAK),
    );
    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height((ui.available_height() - 40.0).max(60.0))
        .show(ui, |ui| {
            if pins.pins.is_empty() {
                ui.label(RichText::new(texts::NO_PINS).color(theme::TEXT_FAINT));
            }
            for pin in &mut pins.pins {
                let is_selected = selected == Some(pin.id.as_str());
                let frame = theme::card().stroke(if is_selected {
                    egui::Stroke::new(1.0, theme::ACCENT)
                } else {
                    egui::Stroke::NONE
                });
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&pin.id)
                                .font(theme::semibold(13.0))
                                .color(theme::ACCENT),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(piece_label(pin.piece, profile))
                                    .size(12.5)
                                    .color(theme::TEXT_WEAK),
                            )
                            .truncate(),
                        );
                    });
                    let edit = ui.add(
                        egui::TextEdit::multiline(&mut pin.comment)
                            .id_salt(("pin-comment", pin.id.as_str()))
                            .hint_text(texts::PIN_COMMENT_HINT)
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                    if edit.lost_focus() {
                        action = PinAction::Edited;
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}, {}", pin.x, pin.y))
                                .font(theme::mono(11.5))
                                .color(theme::TEXT_FAINT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let small = |t: &str| {
                                egui::Button::new(RichText::new(t).size(12.0))
                                    .fill(theme::SURFACE_HI)
                            };
                            if ui.add(small(texts::DELETE)).clicked() {
                                action = PinAction::Delete(pin.id.clone());
                            }
                            if ui.add(small(texts::SHOW)).clicked() {
                                action = PinAction::Show(pin.id.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    ui.add_space(4.0);
    let file_name = pins
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ui.add(
        egui::Label::new(
            RichText::new(texts::pins_file(&file_name))
                .small()
                .color(theme::TEXT_FAINT),
        )
        .truncate(),
    )
    .on_hover_text(pins.path.display().to_string());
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
        .fixed_pos(at + Vec2::new(22.0, -34.0))
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::ACCENT))
                .corner_radius(8)
                .inner_margin(egui::Margin::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                })
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(texts::pin_title(&editing.id))
                                .font(theme::semibold(13.5)),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(piece_label(piece, profile))
                                    .size(12.5)
                                    .color(theme::TEXT_WEAK),
                            )
                            .truncate(),
                        );
                    });
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut editing.text)
                            .id_salt("pin-popup-text")
                            .hint_text(texts::PIN_COMMENT_HINT)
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
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(texts::OK).fill(theme::ACCENT_BG))
                            .clicked()
                        {
                            result = PopupResult::Commit(editing.text.clone());
                        }
                        if ui
                            .add(egui::Button::new(texts::DELETE).fill(theme::SURFACE_HI))
                            .clicked()
                        {
                            result = PopupResult::Delete;
                        }
                        ui.label(
                            RichText::new(texts::PIN_KEYS)
                                .small()
                                .color(theme::TEXT_FAINT),
                        );
                    });
                });
        });
    result
}
