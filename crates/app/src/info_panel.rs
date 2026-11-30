//! Inspector (right-hand panel): what is under the cursor, the selected piece with its name and
//! traps from the car profile, and the template; plus the tooltip shown on a piece in the view.
//! Pieces are shown by name: their numbers stay internal (Claude and the car sheets use them).

use eframe::egui::{self, Pos2, RichText, Vec2};
use lmueditor_core::LayerInfo;
use lmueditor_core::compose::Composite;
use lmueditor_core::pieces::{Material, Mirror, Pieces};
use lmueditor_core::profile::{self, LoadedProfile, Profile};

use crate::{texts, theme, widgets};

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

/// Name of a piece in the profile.
pub fn piece_name(profile: Option<&Profile>, id: u16) -> Option<String> {
    profile?.piece(id)?.name.clone()
}

pub fn ui(ui: &mut egui::Ui, cx: &InfoContext) -> InfoAction {
    let mut action = InfoAction::None;
    let prof = cx.profile.map(|p| &p.profile);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            under_cursor(ui, cx, prof);

            block_gap(ui);
            widgets::section(ui, texts::SELECTED_PIECE);
            selected_piece(ui, cx, prof, &mut action);

            block_gap(ui);
            widgets::section(ui, texts::TEMPLATE);
            template(ui, cx, prof);
        });
    action
}

fn block_gap(ui: &mut egui::Ui) {
    ui.add_space(12.0);
    widgets::separator(ui);
    ui.add_space(12.0);
}

fn dash() -> RichText {
    RichText::new(texts::NONE).color(theme::TEXT_FAINT)
}

fn mono(s: String) -> RichText {
    RichText::new(s).font(theme::mono(12.0))
}

/// Always the same rows, so the sections below never move when the cursor leaves the texture.
fn under_cursor(ui: &mut egui::Ui, cx: &InfoContext, prof: Option<&Profile>) {
    widgets::section(ui, texts::UNDER_CURSOR);
    let Some((x, y)) = cx.hover else {
        for k in [
            texts::FIELD_POSITION,
            texts::FIELD_PIECE,
            texts::FIELD_MATERIAL,
            texts::FIELD_COLOR,
            texts::FIELD_LAYERS_HERE,
            texts::FIELD_MIRROR_POINT,
        ] {
            widgets::prop(ui, k, dash());
        }
        return;
    };
    widgets::prop(ui, texts::FIELD_POSITION, mono(format!("{x}, {y}")));
    let piece = cx.pieces.and_then(|p| p.piece_at(x, y));
    widgets::prop(
        ui,
        texts::FIELD_PIECE,
        match (cx.pieces, piece) {
            (_, Some(id)) => match piece_name(prof, id) {
                Some(name) => RichText::new(name),
                None => RichText::new(texts::UNNAMED_PIECE).color(theme::TEXT_WEAK),
            },
            (Some(_), None) => RichText::new(texts::OUTSIDE_PIECES).color(theme::TEXT_WEAK),
            (None, None) => dash(),
        },
    );
    widgets::prop(
        ui,
        texts::FIELD_MATERIAL,
        match (piece, cx.pieces.and_then(|p| p.material_at(x, y))) {
            (Some(_), Some(m)) => RichText::new(texts::material(m)),
            _ => dash(),
        },
    );
    match cx.composite.image.pixel(x, y) {
        Some([r, g, b, _]) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (label, _) =
                    ui.allocate_exact_size(Vec2::new(96.0, 20.0), egui::Sense::hover());
                ui.painter().text(
                    label.left_center(),
                    egui::Align2::LEFT_CENTER,
                    texts::FIELD_COLOR,
                    theme::body(12.5),
                    theme::TEXT_WEAK,
                );
                let (sw, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(sw, 3.0, egui::Color32::from_rgb(r, g, b));
                ui.painter().rect_stroke(
                    sw,
                    3.0,
                    egui::Stroke::new(1.0, theme::BORDER),
                    egui::StrokeKind::Outside,
                );
                ui.add_space(7.0);
                ui.label(mono(format!("#{r:02X}{g:02X}{b:02X}")));
            });
        }
        None => widgets::prop(ui, texts::FIELD_COLOR, dash()),
    }
    let here: Vec<String> = cx
        .composite
        .layers_at(cx.layers, x, y)
        .into_iter()
        .map(|(i, _)| cx.layers[i].name.clone())
        .collect();
    widgets::prop(
        ui,
        texts::FIELD_LAYERS_HERE,
        if here.is_empty() {
            dash()
        } else {
            RichText::new(here.join("  ›  "))
        },
    );
    widgets::prop(
        ui,
        texts::FIELD_MIRROR_POINT,
        match cx.pieces.and_then(|p| p.mirror_point(x, y)) {
            Some((mx, my)) => mono(format!("{mx}, {my}")),
            None => dash(),
        },
    );
}

fn selected_piece(
    ui: &mut egui::Ui,
    cx: &InfoContext,
    prof: Option<&Profile>,
    action: &mut InfoAction,
) {
    let Some(p) = cx.pieces else {
        ui.label(
            RichText::new(cx.pieces_error.unwrap_or(texts::PIECES_LOADING)).color(theme::TEXT_WEAK),
        );
        return;
    };
    let Some(piece) = cx.selected.and_then(|id| p.piece(id)) else {
        ui.label(RichText::new(texts::CLICK_A_PIECE).color(theme::TEXT_FAINT));
        return;
    };
    let entry = prof.and_then(|pr| pr.piece(piece.id));
    match entry.and_then(|e| e.name.as_deref()) {
        Some(name) => ui.label(RichText::new(name).font(theme::semibold(14.5))),
        None => ui.label(
            RichText::new(texts::UNNAMED_PIECE)
                .font(theme::semibold(14.5))
                .color(theme::TEXT_WEAK),
        ),
    };
    ui.add_space(6.0);

    let [x0, y0, x1, y1] = piece.bbox;
    widgets::prop(ui, texts::FIELD_POSITION, mono(format!("{x0}, {y0}")));
    widgets::prop(
        ui,
        texts::FIELD_SIZE,
        RichText::new(texts::size(x1 - x0, y1 - y0)),
    );
    widgets::prop(
        ui,
        texts::FIELD_AREA,
        RichText::new(texts::pixels(piece.area)),
    );
    let (mirror, declared) = profile::mirror_of(p, prof, piece.id).unwrap_or((Mirror::None, false));
    let mirror_color = egui::Color32::from_rgb(
        theme::MIRROR_RGB[0],
        theme::MIRROR_RGB[1],
        theme::MIRROR_RGB[2],
    );
    let text = match mirror {
        Mirror::Centered => RichText::new(texts::MIRROR_CENTERED),
        Mirror::Pair(m) => RichText::new(texts::mirror_pair(
            piece_name(prof, m).as_deref(),
            (!declared).then_some(piece.mirror_share),
        ))
        .color(mirror_color),
        Mirror::PartOf(m) => RichText::new(texts::mirror_part_of(piece_name(prof, m).as_deref())),
        Mirror::None => RichText::new(texts::MIRROR_NONE).color(theme::TEXT_WEAK),
    };
    widgets::prop(ui, texts::FIELD_MIRROR, text);

    if let Some(e) = entry
        && !e.notes.is_empty()
    {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(widgets::icon(theme::icon::WARNING, 12.0, theme::PIN));
            ui.label(
                RichText::new(texts::TRAPS)
                    .font(theme::body(12.5))
                    .color(theme::TEXT_WEAK),
            );
        });
        ui.add_space(2.0);
        for note in &e.notes {
            note_line(ui, note);
        }
    }

    ui.add_space(10.0);
    ui.label(
        RichText::new(texts::MATERIALS)
            .font(theme::body(12.5))
            .color(theme::TEXT_WEAK),
    );
    ui.add_space(2.0);
    for m in Material::ALL {
        let share = piece.materials[m as usize];
        if share >= 0.0005 {
            material_bar(ui, m, share);
        }
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if widgets::button(ui, Some(theme::icon::FIT), texts::FRAME_PIECE, false).clicked() {
            *action = InfoAction::Frame(piece.bbox);
        }
        if let Mirror::Pair(m) | Mirror::PartOf(m) = mirror
            && widgets::button(ui, Some(theme::icon::AXIS), texts::GO_TO_MIRROR, false).clicked()
        {
            *action = InfoAction::Select(m);
        }
    });
}

fn template(ui: &mut egui::Ui, cx: &InfoContext, prof: Option<&Profile>) {
    widgets::prop(
        ui,
        texts::FIELD_PROFILE,
        match (cx.profile, cx.profile_error) {
            (_, Some(err)) => RichText::new(err).color(theme::DANGER),
            (Some(lp), None) => RichText::new(&lp.profile.car),
            (None, None) => RichText::new(texts::NO_PROFILE).color(theme::TEXT_WEAK),
        },
    );
    if let Some(lp) = cx.profile {
        widgets::prop(
            ui,
            texts::FIELD_PROFILE_FILE,
            RichText::new(texts::profile_source(&lp.file_name, lp.path.as_deref()))
                .color(theme::TEXT_WEAK),
        );
    }
    let Some(p) = cx.pieces else { return };
    widgets::prop(
        ui,
        texts::FIELD_PIECES,
        RichText::new(texts::pieces_named(
            p.pieces.len(),
            prof.map_or(0, |pr| pr.pieces.len()),
        )),
    );
    widgets::prop(
        ui,
        texts::FIELD_AXIS,
        RichText::new(texts::axis_value(p.axis2, p.axis_score)),
    );
    if let Some(expected) = prof.and_then(|pr| pr.axis2)
        && expected != p.axis2
    {
        widgets::prop(
            ui,
            texts::FIELD_AXIS_CHECK,
            RichText::new(texts::axis_mismatch(expected, p.axis2)).color(theme::DANGER),
        );
    }
}

/// Tooltip next to the cursor over a piece described in the profile: its name and traps.
pub fn piece_tooltip(ctx: &egui::Context, at: Pos2, profile: Option<&LoadedProfile>, id: u16) {
    let Some(entry) = profile.and_then(|p| p.profile.piece(id)) else {
        return;
    };
    if entry.name.is_none() && entry.notes.is_empty() {
        return;
    }
    egui::Area::new(egui::Id::unique("piece-tooltip"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at + Vec2::new(18.0, 18.0))
        .interactable(false)
        .constrain(true)
        .show(ctx, |ui| {
            theme::popup_frame()
                .inner_margin(egui::Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_max_width(340.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if let Some(name) = &entry.name {
                        ui.label(RichText::new(name).font(theme::semibold(13.0)));
                    }
                    for note in &entry.notes {
                        note_line(ui, note);
                    }
                });
        });
}

/// One trap: an amber dot and wrapped text.
fn note_line(ui: &mut egui::Ui, note: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 17.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 2.5, theme::PIN);
        ui.add(egui::Label::new(RichText::new(note).size(12.5).color(theme::TEXT)).wrap());
    });
}

fn material_bar(ui: &mut egui::Ui, m: Material, share: f32) {
    let [r, g, b, _] = lmueditor_core::overlays::material_color(m);
    let color = if m == Material::Paint {
        theme::TEXT_FAINT
    } else {
        egui::Color32::from_rgb(r, g, b)
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (label, _) = ui.allocate_exact_size(Vec2::new(96.0, 18.0), egui::Sense::hover());
        ui.painter().text(
            label.left_center(),
            egui::Align2::LEFT_CENTER,
            texts::material(m),
            theme::body(12.5),
            theme::TEXT,
        );
        let pct_w = 40.0;
        let (bar, _) = ui.allocate_exact_size(
            Vec2::new((ui.available_width() - pct_w).max(20.0), 18.0),
            egui::Sense::hover(),
        );
        let track = egui::Rect::from_center_size(bar.center(), Vec2::new(bar.width(), 4.0));
        ui.painter().rect_filled(track, 2.0, theme::SURFACE);
        let mut fill = track;
        fill.set_width((track.width() * share.clamp(0.0, 1.0)).max(2.0));
        ui.painter().rect_filled(fill, 2.0, color);
        let (pct, _) = ui.allocate_exact_size(Vec2::new(pct_w, 18.0), egui::Sense::hover());
        ui.painter().text(
            pct.right_center(),
            egui::Align2::RIGHT_CENTER,
            format!("{:.0} %", share * 100.0),
            theme::mono(11.5),
            theme::TEXT_WEAK,
        );
    });
}
