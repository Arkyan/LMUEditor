//! Inspector (right-hand panel): what is under the cursor, the selected piece and the template;
//! plus the name shown next to the cursor over a piece.
//! Pieces are shown by name: their numbers stay internal (Claude and the car sheets use them).

use eframe::egui::{self, Pos2, RichText, Vec2};
use lmueditor_core::LayerInfo;
use lmueditor_core::compose::Composite;
use lmueditor_core::pieces::{Material, Pieces};
use lmueditor_core::profile::{LoadedProfile, Profile};

use crate::{texts, theme, widgets};

pub enum InfoAction {
    None,
    /// Frame this box in the view.
    Frame([u32; 4]),
}

/// What the panel shows.
pub struct InfoContext<'a> {
    pub pieces: Option<&'a Pieces>,
    pub pieces_error: Option<&'a str>,
    pub profile: Option<&'a LoadedProfile>,
    pub profile_error: Option<&'a str>,
    pub composite: &'a Composite,
    /// Livery shown over the template: file name, and its region map if it has one.
    pub livery: Option<(&'a str, Option<&'a [u8]>)>,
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
        match (piece, material_at(cx, x, y)) {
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
    // Inside a piece the livery is what is seen, over the template's layers.
    let livery = (cx.livery.is_some() && piece.is_some()).then(|| texts::LIVERY.to_owned());
    let here: Vec<String> = livery
        .into_iter()
        .chain(
            cx.composite
                .layers_at(cx.layers, x, y)
                .into_iter()
                .map(|(i, _)| cx.layers[i].name.clone()),
        )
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
    match piece_name(prof, piece.id).as_deref() {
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
    ui.add_space(10.0);
    ui.label(
        RichText::new(texts::MATERIALS)
            .font(theme::body(12.5))
            .color(theme::TEXT_WEAK),
    );
    ui.add_space(2.0);
    // With a livery that has a region map, the materials are the livery's.
    let shares = cx
        .livery
        .and_then(|(_, map)| p.shares_in(piece.id, map?))
        .unwrap_or(piece.materials);
    for m in Material::ALL {
        let share = shares[m as usize];
        if share >= 0.0005 {
            material_bar(ui, m, share);
        }
    }

    ui.add_space(10.0);
    if widgets::button(ui, Some(theme::icon::FIT), texts::FRAME_PIECE, false).clicked() {
        *action = InfoAction::Frame(piece.bbox);
    }
}

/// Material under a point: the livery's region map when there is one, else the template's.
fn material_at(cx: &InfoContext, x: u32, y: u32) -> Option<Material> {
    let pieces = cx.pieces?;
    match cx.livery.and_then(|(_, map)| map) {
        Some(map) => map
            .get((y * pieces.size + x) as usize)
            .map(|&m| Material::from_u8(m)),
        None => pieces.material_at(x, y),
    }
}

fn template(ui: &mut egui::Ui, cx: &InfoContext, prof: Option<&Profile>) {
    if let Some((name, map)) = cx.livery {
        widgets::prop(
            ui,
            texts::FIELD_LIVERY,
            RichText::new(name).color(theme::ACCENT),
        );
        widgets::prop(
            ui,
            texts::FIELD_LIVERY_REGION,
            RichText::new(if map.is_some() {
                texts::LIVERY_REGION_FOUND
            } else {
                texts::LIVERY_REGION_MISSING
            })
            .color(theme::TEXT_WEAK),
        );
    }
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
}

/// Name of the piece under the cursor, next to the pointer (pieces named in the profile only).
pub fn piece_tooltip(ctx: &egui::Context, at: Pos2, profile: Option<&LoadedProfile>, id: u16) {
    let Some(name) = piece_name(profile.map(|p| &p.profile), id) else {
        return;
    };
    egui::Area::new(egui::Id::unique("piece-tooltip"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at + Vec2::new(18.0, 18.0))
        .interactable(false)
        .constrain(true)
        .show(ctx, |ui| {
            theme::popup_frame()
                .corner_radius(theme::RADIUS)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    // Never wrapped: the area has no width of its own on its first frame.
                    ui.add(
                        egui::Label::new(RichText::new(name).size(12.5))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                });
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
