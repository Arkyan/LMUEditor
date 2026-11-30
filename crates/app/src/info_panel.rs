//! Right-hand panel: what is under the cursor, the selected piece (with its name and traps from
//! the car profile), and the template; plus the tooltip shown on a piece in the view.

use eframe::egui::{self, Pos2, RichText, Vec2};
use lmueditor_core::LayerInfo;
use lmueditor_core::compose::Composite;
use lmueditor_core::pieces::{Material, Mirror, Pieces};
use lmueditor_core::profile::{self, LoadedProfile};

use crate::{texts, theme};

pub enum InfoAction {
    None,
    /// Frame this box in the view.
    Frame([u32; 4]),
    /// Select this piece (and frame it).
    Select(u16),
}

/// What the panel shows.
pub struct InfoContext<'a> {
    pub pieces: Option<&'a Pieces>,
    pub pieces_error: Option<&'a str>,
    pub profile: Option<&'a LoadedProfile>,
    pub profile_error: Option<&'a str>,
    pub composite: &'a Composite,
    pub layers: &'a [LayerInfo],
    pub hover: Option<(u32, u32)>,
    pub selected: Option<u16>,
}

pub fn ui(ui: &mut egui::Ui, cx: &InfoContext) -> InfoAction {
    let mut action = InfoAction::None;
    let prof = cx.profile.map(|p| &p.profile);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            section(ui, texts::UNDER_CURSOR);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Always the same rows, so the cards below never move when the cursor leaves
                // the texture (the buttons stay where the hand is going).
                let dash = || RichText::new(texts::NONE).color(theme::TEXT_FAINT);
                let mono = |s: String| RichText::new(s).font(theme::mono(12.5));
                grid(ui, "hover", |row| {
                    let Some((x, y)) = cx.hover else {
                        row(
                            texts::FIELD_POSITION,
                            RichText::new(texts::MOVE_OVER_TEXTURE).color(theme::TEXT_WEAK),
                        );
                        for k in [
                            texts::FIELD_PIECE,
                            texts::FIELD_NAME,
                            texts::FIELD_MATERIAL,
                            texts::FIELD_COLOR,
                            texts::FIELD_LAYERS_HERE,
                            texts::FIELD_MIRROR_POINT,
                        ] {
                            row(k, dash());
                        }
                        return;
                    };
                    row(texts::FIELD_POSITION, mono(format!("{x}, {y}")));
                    let piece = cx.pieces.and_then(|p| p.piece_at(x, y));
                    row(
                        texts::FIELD_PIECE,
                        match (cx.pieces, piece) {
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
                        texts::FIELD_NAME,
                        match piece.and_then(|id| prof?.piece(id)?.name.clone()) {
                            Some(n) => RichText::new(n),
                            None => dash(),
                        },
                    );
                    row(
                        texts::FIELD_MATERIAL,
                        match (piece, cx.pieces.and_then(|p| p.material_at(x, y))) {
                            (Some(_), Some(m)) => RichText::new(texts::material(m)),
                            _ => dash(),
                        },
                    );
                    row(
                        texts::FIELD_COLOR,
                        match cx.composite.image.pixel(x, y) {
                            Some([r, g, b, _]) => mono(format!("#{r:02X}{g:02X}{b:02X}")),
                            None => dash(),
                        },
                    );
                    let here: Vec<String> = cx
                        .composite
                        .layers_at(cx.layers, x, y)
                        .into_iter()
                        .map(|(i, _)| cx.layers[i].name.clone())
                        .collect();
                    row(
                        texts::FIELD_LAYERS_HERE,
                        if here.is_empty() {
                            dash()
                        } else {
                            RichText::new(here.join(" › "))
                        },
                    );
                    row(
                        texts::FIELD_MIRROR_POINT,
                        match cx.pieces.and_then(|p| p.mirror_point(x, y)) {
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
                let Some(p) = cx.pieces else {
                    ui.label(
                        RichText::new(cx.pieces_error.unwrap_or(texts::PIECES_LOADING))
                            .color(theme::TEXT_WEAK),
                    );
                    return;
                };
                let Some(piece) = cx.selected.and_then(|id| p.piece(id)) else {
                    ui.label(RichText::new(texts::CLICK_A_PIECE).color(theme::TEXT_WEAK));
                    return;
                };
                let entry = prof.and_then(|pr| pr.piece(piece.id));
                ui.label(RichText::new(texts::piece_title(piece.id)).font(theme::semibold(18.0)));
                if let Some(name) = entry.and_then(|e| e.name.as_deref()) {
                    ui.label(RichText::new(name).size(13.5));
                }
                ui.add_space(4.0);
                let (mirror, declared) =
                    profile::mirror_of(p, prof, piece.id).unwrap_or((Mirror::None, false));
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
                    let text = match mirror {
                        Mirror::Centered => RichText::new(texts::MIRROR_CENTERED),
                        Mirror::Pair(m) if declared => RichText::new(texts::mirror_declared(m))
                            .color(egui::Color32::from_rgb(96, 168, 255)),
                        Mirror::Pair(m) => RichText::new(texts::mirror_pair(m, piece.mirror_share))
                            .color(egui::Color32::from_rgb(96, 168, 255)),
                        Mirror::PartOf(m) => {
                            RichText::new(texts::mirror_part_of(m, piece.mirror_share))
                        }
                        Mirror::None => RichText::new(texts::MIRROR_NONE).color(theme::TEXT_WEAK),
                    };
                    row(texts::FIELD_MIRROR, text);
                });

                if let Some(e) = entry
                    && !e.notes.is_empty()
                {
                    ui.add_space(8.0);
                    ui.label(RichText::new(texts::TRAPS).small().color(theme::TEXT_WEAK));
                    for note in &e.notes {
                        note_line(ui, note);
                    }
                }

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
                    if let Mirror::Pair(m) | Mirror::PartOf(m) = mirror
                        && ui.add(button(texts::go_to_mirror(m))).clicked()
                    {
                        action = InfoAction::Select(m);
                    }
                });
            });

            ui.add_space(14.0);
            section(ui, texts::TEMPLATE);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                grid(ui, "template", |row| {
                    row(
                        texts::FIELD_PROFILE,
                        match (cx.profile, cx.profile_error) {
                            (_, Some(err)) => RichText::new(err).color(theme::DANGER),
                            (Some(lp), None) => RichText::new(&lp.profile.car),
                            (None, None) => {
                                RichText::new(texts::NO_PROFILE).color(theme::TEXT_WEAK)
                            }
                        },
                    );
                    if let Some(lp) = cx.profile {
                        row(
                            texts::FIELD_PROFILE_FILE,
                            RichText::new(texts::profile_source(&lp.file_name, lp.path.as_deref()))
                                .small()
                                .color(theme::TEXT_WEAK),
                        );
                    }
                    if let Some(p) = cx.pieces {
                        row(
                            texts::FIELD_PIECES,
                            RichText::new(texts::pieces_named(
                                p.pieces.len(),
                                prof.map_or(0, |pr| pr.pieces.len()),
                            )),
                        );
                        row(
                            texts::FIELD_AXIS,
                            RichText::new(texts::axis_value(p.axis2, p.axis_score))
                                .font(theme::mono(12.0)),
                        );
                        if let Some(expected) = prof.and_then(|pr| pr.axis2) {
                            row(
                                texts::FIELD_AXIS_CHECK,
                                if expected == p.axis2 {
                                    RichText::new(texts::AXIS_MATCHES).color(theme::TEXT_WEAK)
                                } else {
                                    RichText::new(texts::axis_mismatch(expected, p.axis2))
                                        .color(theme::DANGER)
                                },
                            );
                        }
                        row(
                            texts::FIELD_PIECES_FROM,
                            RichText::new(texts::mask_source(&p.source)),
                        );
                    }
                });
            });
        });
    action
}

/// Tooltip next to the cursor over a piece: number, name and traps from the profile.
pub fn piece_tooltip(ctx: &egui::Context, at: Pos2, profile: Option<&LoadedProfile>, id: u16) {
    let entry = profile.and_then(|p| p.profile.piece(id));
    egui::Area::new(egui::Id::unique("piece-tooltip"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at + Vec2::new(18.0, 18.0))
        .interactable(false)
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 12,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(120),
                })
                .show(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(texts::piece_title(id)).font(theme::semibold(13.5)));
                        if let Some(name) = entry.and_then(|e| e.name.as_deref()) {
                            ui.label(RichText::new(name).color(theme::TEXT_WEAK));
                        }
                    });
                    if let Some(e) = entry {
                        for note in &e.notes {
                            note_line(ui, note);
                        }
                    }
                    if entry.is_none() && profile.is_some() {
                        ui.label(
                            RichText::new(texts::NOT_IN_PROFILE)
                                .small()
                                .color(theme::TEXT_FAINT),
                        );
                    }
                });
        });
}

/// One trap / note: an amber marker and wrapped text.
fn note_line(ui: &mut egui::Ui, note: &str) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(r.center() + Vec2::new(0.0, 1.0), 2.5, theme::ACCENT);
        ui.add(egui::Label::new(RichText::new(note).size(12.5)).wrap());
    });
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
                // One line per value: long names are cut, so rows keep their height.
                ui.add(egui::Label::new(v).truncate());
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
