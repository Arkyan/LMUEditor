//! Inspector (right-hand panel): what is under the cursor, the selected piece and the template;
//! plus the name shown next to the cursor over a piece.
//! Pieces are shown by name: their numbers stay internal (Claude and the car sheets use them).

use eframe::egui::{self, RichText, Vec2};
use lmueditor_core::LayerInfo;
use lmueditor_core::compose::Composite;
use lmueditor_core::pieces::{Material, Pieces};
use lmueditor_core::profile::{LoadedProfile, Profile};

use crate::{texts, theme, widgets};

pub enum InfoAction {
    None,
    /// Frame this box in the view.
    Frame([u32; 4]),
    /// Turn the template's carbon of this piece into paint (an invisible fill set to paint).
    RemoveCarbon(u16),
    /// A fill of this piece, to choose its colour.
    PaintPiece(u16),
    /// A line all round this piece's edge, just inside it.
    TraceEdge(u16),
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
    /// The livery's own region map, as its export writes it (a livery of the library).
    pub materials: Option<&'a [u8]>,
    /// A livery of the library is open: its pieces can lose their carbon.
    pub editable: bool,
}

impl InfoContext<'_> {
    /// The material map in force: the livery's (its layers included), else its image's.
    fn map(&self) -> Option<&[u8]> {
        self.materials.or(self.livery.and_then(|(_, m)| m))
    }
}

/// Name of a piece in the profile.
pub fn piece_name(profile: Option<&Profile>, id: u16) -> Option<String> {
    profile?.piece(id)?.name.clone()
}

/// The inspector without a selected layer: the selected piece and what can be done with it, else
/// what to click; the template's details at the bottom. (What is under the cursor is in the
/// status bar.)
pub fn ui(ui: &mut egui::Ui, cx: &InfoContext) -> InfoAction {
    let mut action = InfoAction::None;
    let prof = cx.profile.map(|p| &p.profile);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            selected_piece(ui, cx, &mut action);
            block_gap(ui);
            egui::CollapsingHeader::new(
                RichText::new(texts::TEMPLATE)
                    .size(12.5)
                    .color(theme::TEXT_WEAK),
            )
            .id_salt("template-details")
            .default_open(false)
            .show(ui, |ui| template(ui, cx, prof));
        });
    action
}

/// What is under the cursor, in one line (for the status bar): material, piece, layers.
pub fn under_cursor_line(cx: &InfoContext) -> Option<String> {
    let (x, y) = cx.hover?;
    let prof = cx.profile.map(|p| &p.profile);
    let piece = cx.pieces.and_then(|p| p.piece_at(x, y));
    let mut parts = Vec::new();
    if let Some(id) = piece {
        parts.push(piece_name(prof, id).unwrap_or_else(|| texts::piece_number(id)));
        if let Some(m) = material_at(cx, x, y) {
            parts.push(texts::material(m).to_owned());
        }
    }
    let here: Vec<String> = cx
        .composite
        .layers_at(cx.layers, x, y)
        .into_iter()
        .take(2)
        .map(|(i, _)| crate::layer_names::label(&cx.layers[i].name))
        .collect();
    if !here.is_empty() {
        parts.push(here.join(" › "));
    }
    Some(parts.join("  ·  "))
}

fn block_gap(ui: &mut egui::Ui) {
    ui.add_space(12.0);
    widgets::separator(ui);
    ui.add_space(12.0);
}

fn selected_piece(ui: &mut egui::Ui, cx: &InfoContext, action: &mut InfoAction) {
    let Some(p) = cx.pieces else {
        ui.label(
            RichText::new(cx.pieces_error.unwrap_or(texts::PIECES_LOADING)).color(theme::TEXT_WEAK),
        );
        return;
    };
    let Some(piece) = cx.selected.and_then(|id| p.piece(id)) else {
        // Nothing selected: what to click.
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(widgets::icon(theme::icon::TARGET, 24.0, theme::TEXT_FAINT));
            ui.add_space(6.0);
            ui.label(RichText::new(texts::NOTHING_SELECTED).font(theme::semibold(13.5)));
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(texts::NOTHING_SELECTED_HELP)
                        .size(12.5)
                        .color(theme::TEXT_FAINT),
                )
                .wrap(),
            );
        });
        return;
    };
    let prof = cx.profile.map(|pr| &pr.profile);
    let name = piece_name(prof, piece.id).unwrap_or_else(|| texts::piece_number(piece.id));
    ui.label(
        RichText::new(texts::SELECTED_PIECE)
            .size(12.0)
            .color(theme::TEXT_FAINT),
    );
    ui.label(RichText::new(name).font(theme::semibold(15.0)));
    ui.add_space(8.0);
    // With a livery that has a region map, the materials are the livery's.
    let shares = cx
        .map()
        .and_then(|map| p.shares_in(piece.id, map))
        .unwrap_or(piece.materials);
    // What can be done with it, first.
    if cx.editable {
        if widgets::button(ui, Some(theme::icon::FILL), texts::PAINT_PIECE, true)
            .on_hover_text(texts::PAINT_PIECE_HINT)
            .clicked()
        {
            *action = InfoAction::PaintPiece(piece.id);
        }
        // Carbon of the template left on it: it can become paint.
        if shares[Material::Carbon as usize] >= 0.0005
            && widgets::button(ui, Some(theme::icon::ERASER), texts::REMOVE_CARBON, false)
                .on_hover_text(texts::REMOVE_CARBON_HINT)
                .clicked()
        {
            *action = InfoAction::RemoveCarbon(piece.id);
        }
    }
    if cx.editable
        && widgets::button(ui, Some(theme::icon::PATH), texts::TRACE_EDGE, false)
            .on_hover_text(texts::TRACE_EDGE_HINT)
            .clicked()
    {
        *action = InfoAction::TraceEdge(piece.id);
    }
    if widgets::button(ui, Some(theme::icon::FIT), texts::FRAME_PIECE, false).clicked() {
        *action = InfoAction::Frame(piece.bbox);
    }
    ui.add_space(12.0);
    ui.label(
        RichText::new(texts::MATERIALS)
            .size(12.5)
            .color(theme::TEXT_WEAK),
    );
    for m in Material::ALL {
        let share = shares[m as usize];
        if share >= 0.0005 {
            material_bar(ui, m, share);
        }
    }
    ui.add_space(10.0);
    let [x0, y0, x1, y1] = piece.bbox;
    ui.label(
        RichText::new(texts::piece_facts(
            x0,
            y0,
            &texts::size(x1 - x0, y1 - y0),
            &texts::pixels(piece.area),
        ))
        .size(11.5)
        .color(theme::TEXT_FAINT),
    );
}

/// Material under a point: the livery's region map when there is one, else the template's.
fn material_at(cx: &InfoContext, x: u32, y: u32) -> Option<Material> {
    let pieces = cx.pieces?;
    match cx.map() {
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
