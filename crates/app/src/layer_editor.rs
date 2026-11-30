//! Properties of the selected livery layer, in the inspector.

use eframe::egui::{self, Align2, RichText, Sense, Vec2};
use lmueditor_core::edit::{Clip, EditLayer, Kind, Placement};
use lmueditor_core::profile::Profile;

use crate::editing::{Pick, normalize_angle};
use crate::{info_panel, livery_panel, texts, theme, widgets};

pub enum EditorAction {
    None,
    Delete,
    Duplicate,
    Up,
    Down,
    /// Choose a piece on the texture.
    Pick(Pick),
}

/// "Label    control" row, with the inspector's label column.
fn field(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(92.0, 26.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            theme::body(12.5),
            theme::TEXT_WEAK,
        );
        add(ui);
    });
}

fn number(ui: &mut egui::Ui, v: &mut f32, speed: f64, suffix: &str, range: (f32, f32)) {
    ui.add(
        egui::DragValue::new(v)
            .speed(speed)
            .range(range.0..=range.1)
            .suffix(suffix)
            .max_decimals(0),
    );
}

fn color(ui: &mut egui::Ui, c: &mut [u8; 3]) {
    ui.color_edit_button_srgb(c)
        .on_hover_text(texts::PICK_COLOR);
}

fn piece_label(profile: Option<&Profile>, piece: Option<u16>) -> RichText {
    match piece {
        None => RichText::new(texts::ALL_PIECES).size(12.5),
        Some(id) => match info_panel::piece_name(profile, id) {
            Some(n) => RichText::new(n).size(12.5),
            None => RichText::new(texts::UNNAMED_PIECE)
                .size(12.5)
                .color(theme::TEXT_WEAK),
        },
    }
}

/// Piece target: its name, a button to choose it on the texture, one to take every piece.
fn target(
    ui: &mut egui::Ui,
    label: &str,
    piece: Option<u16>,
    profile: Option<&Profile>,
    picking: bool,
) -> (bool, bool) {
    let (mut pick, mut all) = (false, false);
    field(ui, label, |ui| {
        ui.add(egui::Label::new(piece_label(profile, piece)).truncate());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if piece.is_some()
                && widgets::icon_button(ui, theme::icon::CLOSE, texts::ALL_PIECES).clicked()
            {
                all = true;
            }
            let mut on = picking;
            if widgets::toggle(ui, theme::icon::TARGET, "", &mut on, texts::PICK_PIECE).clicked() {
                pick = true;
            }
        });
    });
    (pick, all)
}

fn placement(
    ui: &mut egui::Ui,
    p: &mut Placement,
    id: u32,
    profile: Option<&Profile>,
    picking: Option<Pick>,
    action: &mut EditorAction,
) {
    field(ui, texts::FIELD_POSITION, |ui| {
        number(ui, &mut p.x, 1.0, "", (-4096.0, 8192.0));
        number(ui, &mut p.y, 1.0, "", (-4096.0, 8192.0));
    });
    field(ui, texts::FIELD_ROTATION, |ui| {
        number(ui, &mut p.rotation, 0.5, "°", (-360.0, 360.0));
        p.rotation = normalize_angle(p.rotation);
        // A quarter turn either way (logos on the roof read from the front at -90°).
        for (label, a) in [("-90°", -90.0), ("+90°", 90.0)] {
            if ui
                .add(
                    egui::Button::new(RichText::new(label).size(11.5))
                        .min_size(Vec2::new(0.0, 22.0)),
                )
                .on_hover_text(texts::QUARTER_TURN)
                .clicked()
            {
                p.rotation = normalize_angle(p.rotation + a);
            }
        }
    });
    let piece = match p.clip {
        Clip::Pieces => None,
        Clip::Piece(id) => Some(id),
    };
    let (pick, all) = target(
        ui,
        texts::FIELD_CLIP,
        piece,
        profile,
        picking == Some(Pick::Clip(id)),
    );
    if pick {
        *action = EditorAction::Pick(Pick::Clip(id));
    }
    if all {
        p.clip = Clip::Pieces;
    }
    field(ui, texts::FIELD_MATERIAL, |ui| {
        ui.checkbox(&mut p.sticker, RichText::new(texts::STICKER).size(12.5))
            .on_hover_text(texts::STICKER_HINT);
    });
}

pub fn ui(
    ui: &mut egui::Ui,
    layer: &mut EditLayer,
    profile: Option<&Profile>,
    fonts: &[(&str, &str)],
    picking: Option<Pick>,
    can_move: (bool, bool),
) -> EditorAction {
    let mut action = EditorAction::None;
    let id = layer.id;
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(widgets::icon(
            livery_panel::kind_icon(&layer.kind),
            15.0,
            theme::ACCENT,
        ));
        ui.add(
            egui::TextEdit::singleline(&mut layer.name)
                .hint_text(texts::LAYER_NAME)
                .margin(egui::Margin::symmetric(6, 4))
                .desired_width(f32::INFINITY),
        );
    });
    ui.add_space(4.0);

    match &mut layer.kind {
        Kind::Fill { color: c, piece } => {
            field(ui, texts::FIELD_COLOR, |ui| color(ui, c));
            let (pick, all) = target(
                ui,
                texts::FIELD_PIECE,
                *piece,
                profile,
                picking == Some(Pick::Fill(id)),
            );
            if pick {
                action = EditorAction::Pick(Pick::Fill(id));
            }
            if all {
                *piece = None;
            }
        }
        Kind::Image { file, width, place } => {
            field(ui, texts::FIELD_FILE, |ui| {
                let name = std::path::Path::new(file.as_str())
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.clone());
                ui.add(egui::Label::new(RichText::new(name).size(12.5)).truncate())
                    .on_hover_text(file.as_str());
            });
            field(ui, texts::FIELD_WIDTH, |ui| {
                number(ui, width, 1.0, " px", (4.0, 8192.0));
            });
            placement(ui, place, id, profile, picking, &mut action);
        }
        Kind::Text {
            text,
            font,
            size,
            color: c,
            place,
        } => {
            field(ui, texts::FIELD_TEXT, |ui| {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .desired_rows(1)
                        .margin(egui::Margin::symmetric(6, 4))
                        .desired_width(f32::INFINITY),
                );
            });
            field(ui, texts::FIELD_FONT, |ui| {
                let shown = fonts
                    .iter()
                    .find(|(_, f)| f.eq_ignore_ascii_case(font))
                    .map(|(n, _)| n.to_string())
                    .unwrap_or_else(|| font.clone());
                egui::ComboBox::from_id_salt(("font", id))
                    .selected_text(RichText::new(shown).size(12.5))
                    .width(ui.available_width() - 4.0)
                    .show_ui(ui, |ui| {
                        for (name, file) in fonts {
                            ui.selectable_value(font, file.to_string(), *name);
                        }
                    });
            });
            field(ui, texts::FIELD_FONT_SIZE, |ui| {
                number(ui, size, 1.0, " px", (4.0, 2048.0));
            });
            field(ui, texts::FIELD_COLOR, |ui| color(ui, c));
            placement(ui, place, id, profile, picking, &mut action);
        }
    }
    field(ui, texts::FIELD_OPACITY, |ui| {
        let mut pct = (layer.opacity * 100.0).round();
        ui.add(
            egui::Slider::new(&mut pct, 0.0..=100.0)
                .suffix(" %")
                .fixed_decimals(0),
        );
        layer.opacity = pct / 100.0;
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_enabled_ui(can_move.0, |ui| {
            if widgets::icon_button(ui, theme::icon::UP, texts::LAYER_UP).clicked() {
                action = EditorAction::Up;
            }
        });
        ui.add_enabled_ui(can_move.1, |ui| {
            if widgets::icon_button(ui, theme::icon::CHEVRON_DOWN, texts::LAYER_DOWN).clicked() {
                action = EditorAction::Down;
            }
        });
        if widgets::icon_button(ui, theme::icon::COPY, texts::DUPLICATE_LAYER).clicked() {
            action = EditorAction::Duplicate;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::danger_button(ui, Some(theme::icon::DELETE), texts::DELETE).clicked() {
                action = EditorAction::Delete;
            }
        });
    });
    action
}
