//! Right-hand panel: what is under the cursor, and the selected piece.

use eframe::egui::{self, RichText, Vec2};
use lmueditor_core::compose::Composite;
use lmueditor_core::pieces::{Material, Mirror, Pieces};

use crate::{texts, theme};

pub enum InfoAction {
    None,
    /// Frame this box in the view.
    Frame([u32; 4]),
    /// Select this piece (and frame it).
    Select(u16),
}

pub fn ui(
    ui: &mut egui::Ui,
    pieces: Option<&Pieces>,
    pieces_error: Option<&str>,
    composite: &Composite,
    hover: Option<(u32, u32)>,
    selected: Option<u16>,
) -> InfoAction {
    let mut action = InfoAction::None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            section(ui, texts::UNDER_CURSOR);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Always the same five rows, so the cards below never move when the cursor
                // leaves the texture (the buttons stay where the hand is going).
                let dash = || RichText::new(texts::NONE).color(theme::TEXT_FAINT);
                let mono = |s: String| RichText::new(s).font(theme::mono(12.5));
                grid(ui, "hover", |row| {
                    let Some((x, y)) = hover else {
                        row(
                            texts::FIELD_POSITION,
                            RichText::new(texts::MOVE_OVER_TEXTURE).color(theme::TEXT_WEAK),
                        );
                        for k in [
                            texts::FIELD_COLOR,
                            texts::FIELD_PIECE,
                            texts::FIELD_MATERIAL,
                            texts::FIELD_MIRROR_POINT,
                        ] {
                            row(k, dash());
                        }
                        return;
                    };
                    row(texts::FIELD_POSITION, mono(format!("{x}, {y}")));
                    row(
                        texts::FIELD_COLOR,
                        match composite.image.pixel(x, y) {
                            Some([r, g, b, _]) => mono(format!("#{r:02X}{g:02X}{b:02X}")),
                            None => dash(),
                        },
                    );
                    let piece = pieces.and_then(|p| p.piece_at(x, y));
                    row(
                        texts::FIELD_PIECE,
                        match (pieces, piece) {
                            (_, Some(id)) => {
                                RichText::new(id.to_string()).font(theme::semibold(13.5))
                            }
                            (Some(_), None) => {
                                RichText::new(texts::OUTSIDE_PIECES).color(theme::TEXT_WEAK)
                            }
                            (None, None) => dash(),
                        },
                    );
                    row(
                        texts::FIELD_MATERIAL,
                        match (piece, pieces.and_then(|p| p.material_at(x, y))) {
                            (Some(_), Some(m)) => RichText::new(texts::material(m)),
                            _ => dash(),
                        },
                    );
                    row(
                        texts::FIELD_MIRROR_POINT,
                        match pieces.and_then(|p| p.mirror_point(x, y)) {
                            Some((mx, my)) => mono(format!("{mx}, {my}")),
                            None => dash(),
                        },
                    );
                });
            });

            ui.add_space(14.0);
            section(ui, texts::SELECTED_PIECE);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let Some(p) = pieces else {
                    ui.label(
                        RichText::new(pieces_error.unwrap_or(texts::PIECES_LOADING))
                            .color(theme::TEXT_WEAK),
                    );
                    return;
                };
                let Some(piece) = selected.and_then(|id| p.piece(id)) else {
                    ui.label(RichText::new(texts::CLICK_A_PIECE).color(theme::TEXT_WEAK));
                    return;
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(texts::piece_title(piece.id)).font(theme::semibold(18.0)),
                    );
                });
                ui.add_space(4.0);
                grid(ui, "piece", |row| {
                    let [x0, y0, x1, y1] = piece.bbox;
                    row(
                        texts::FIELD_BOX,
                        RichText::new(format!("{x0}, {y0} → {x1}, {y1}")).font(theme::mono(12.0)),
                    );
                    row(
                        texts::FIELD_SIZE,
                        RichText::new(texts::size(x1 - x0, y1 - y0)),
                    );
                    row(texts::FIELD_AREA, RichText::new(texts::pixels(piece.area)));
                    let mirror = match piece.mirror {
                        Mirror::Centered => RichText::new(texts::MIRROR_CENTERED),
                        Mirror::Pair(m) => RichText::new(texts::mirror_pair(m, piece.mirror_share))
                            .color(egui::Color32::from_rgb(96, 168, 255)),
                        Mirror::PartOf(m) => {
                            RichText::new(texts::mirror_part_of(m, piece.mirror_share))
                        }
                        Mirror::None => RichText::new(texts::MIRROR_NONE).color(theme::TEXT_WEAK),
                    };
                    row(texts::FIELD_MIRROR, mirror);
                });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(texts::MATERIALS)
                        .small()
                        .color(theme::TEXT_WEAK),
                );
                for m in Material::ALL {
                    let share = piece.materials[m as usize];
                    if share < 0.0005 {
                        continue;
                    }
                    material_bar(ui, m, share);
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let button = |label: String| egui::Button::new(label).fill(theme::SURFACE_HI);
                    if ui.add(button(texts::FRAME_PIECE.to_owned())).clicked() {
                        action = InfoAction::Frame(piece.bbox);
                    }
                    if let Mirror::Pair(m) | Mirror::PartOf(m) = piece.mirror
                        && ui.add(button(texts::go_to_mirror(m))).clicked()
                    {
                        action = InfoAction::Select(m);
                    }
                });
            });

            if let Some(p) = pieces {
                ui.add_space(14.0);
                section(ui, texts::TEMPLATE);
                theme::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    grid(ui, "template", |row| {
                        row(
                            texts::FIELD_PIECES,
                            RichText::new(p.pieces.len().to_string()),
                        );
                        row(
                            texts::FIELD_AXIS,
                            RichText::new(texts::axis_value(p.axis2, p.axis_score))
                                .font(theme::mono(12.0)),
                        );
                        row(
                            texts::FIELD_PIECES_FROM,
                            RichText::new(texts::mask_source(&p.source)),
                        );
                    });
                });
            }
        });
    action
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::semibold(11.0))
            .color(theme::TEXT_FAINT),
    );
    ui.add_space(2.0);
}

fn grid(ui: &mut egui::Ui, id: &str, body: impl FnOnce(&mut dyn FnMut(&str, RichText))) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            let mut row = |k: &str, v: RichText| {
                ui.label(RichText::new(k).color(theme::TEXT_WEAK));
                ui.label(v);
                ui.end_row();
            };
            body(&mut row);
        });
}

fn material_bar(ui: &mut egui::Ui, m: Material, share: f32) {
    let [r, g, b, _] = lmueditor_core::overlays::material_color(m);
    let color = if m == Material::Paint {
        theme::TEXT_WEAK
    } else {
        egui::Color32::from_rgb(r, g, b)
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(texts::material(m)).size(12.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.0} %", share * 100.0)).font(theme::mono(12.0)));
        });
    });
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, theme::SURFACE_HI);
    let mut fill = rect;
    fill.set_width(rect.width() * share.clamp(0.0, 1.0));
    ui.painter().rect_filled(fill, 2.0, color);
    ui.add_space(4.0);
}
