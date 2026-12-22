//! Properties of the selected livery layer, in the inspector.

use eframe::egui::{self, Align2, RichText, Sense, Vec2};
use lmueditor_core::edit::{
    Clip, Curve, Edge, EditLayer, Kind, MirrorCopy, Outline, Placement, Shadow, Turn, ZoneShape,
};
use lmueditor_core::pieces::Material;
use lmueditor_core::profile::Profile;
use lmueditor_core::warp::{Move, Warp};

use crate::editing::{Pick, normalize_angle};
use crate::{info_panel, livery_panel, texts, theme, widgets};

pub enum EditorAction {
    None,
    /// Close the inspector: no layer selected.
    Deselect,
    Delete,
    Duplicate,
    /// Make the copy on the other side a layer of its own.
    DetachMirror,
    /// Grow (or shrink) the layer to the largest size that fits its piece.
    Fit,
    /// Choose a piece on the texture.
    Pick(Pick),
    /// Copy the image layer's file into the logo library.
    SaveToLogos,
    /// Centre the layer on its piece: across (`true`), down (`false`).
    Center(bool),
    /// Put the layer's centre on the car's axis.
    OnAxis,
    /// Lay the text along this path layer.
    FollowPath(u32),
    /// Show (or hide) the four corners in the view, to drag them.
    ToggleWarp,
}

/// What the editor needs besides the layer.
pub struct EditorContext<'a> {
    pub profile: Option<&'a Profile>,
    pub fonts: &'a [(&'a str, &'a str)],
    pub picking: Option<Pick>,
    /// Colours already used in the livery, to reuse them in one click.
    pub palette: &'a [[u8; 3]],
    /// The layer has somewhere to be copied on the other side of the car.
    pub mirror_possible: bool,
    /// The livery's path layers (id, name): a text can follow one.
    pub paths: &'a [(u32, String)],
    /// The layer's corners are shown in the view, to drag them.
    pub warping: bool,
    /// The layer's own size (width, height), before its turn: a slant is measured against it.
    pub size: [f32; 2],
}

/// "Label    control" row, with the inspector's label column.
fn field(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 24.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            theme::body(12.0),
            theme::TEXT_WEAK,
        );
        add(ui);
    });
}

/// The button that gives the layer the largest size its piece allows.
fn fit_button(ui: &mut egui::Ui, action: &mut EditorAction) {
    if widgets::icon_button(ui, theme::icon::GROW, texts::FIT_LARGEST).clicked() {
        *action = EditorAction::Fit;
    }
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

/// A colour button, then the livery's colours as swatches to reuse.
pub fn color(ui: &mut egui::Ui, c: &mut [u8; 3], palette: &[[u8; 3]]) {
    ui.color_edit_button_srgb(c)
        .on_hover_text(texts::PICK_COLOR);
    ui.add_space(4.0);
    // The user's own palettes, if they have any.
    crate::palettes_panel::picker(ui, c);
    // As many swatches as the row has room for.
    let room = ((ui.available_width() - 4.0) / 20.0).floor().max(0.0) as usize;
    let others: Vec<[u8; 3]> = palette
        .iter()
        .copied()
        .filter(|p| p != c)
        .take(room.min(7))
        .collect();
    for p in &others {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
        ui.painter()
            .rect_filled(rect, 3.0, egui::Color32::from_rgb(p[0], p[1], p[2]));
        ui.painter().rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(
                1.0,
                if resp.hovered() {
                    theme::TEXT
                } else {
                    theme::BORDER
                },
            ),
            egui::StrokeKind::Outside,
        );
        let label = format!("#{:02X}{:02X}{:02X}", p[0], p[1], p[2]);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if resp.on_hover_text(texts::REUSE_COLOR).clicked() {
            *c = *p;
        }
    }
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
        // The name, cut where the buttons begin (it never runs under them).
        let buttons = if piece.is_some() { 64.0 } else { 34.0 };
        let w = (ui.available_width() - buttons).max(20.0);
        ui.allocate_ui(Vec2::new(w, 26.0), |ui| {
            ui.set_max_width(w);
            ui.add(egui::Label::new(piece_label(profile, piece)).truncate())
                .on_hover_text(piece_label(profile, piece).text());
        });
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

/// A checkbox that switches an optional setting on (with its default) or off.
fn optional<T>(ui: &mut egui::Ui, label: &str, value: &mut Option<T>, default: T) -> bool {
    let mut on = value.is_some();
    let changed = ui
        .checkbox(&mut on, RichText::new(label).size(12.5))
        .changed();
    if changed {
        *value = on.then_some(default);
    }
    value.is_some()
}

fn outline_field(ui: &mut egui::Ui, outline: &mut Option<Outline>, palette: &[[u8; 3]]) {
    field(ui, texts::FIELD_OUTLINE, |ui| {
        optional(
            ui,
            if outline.is_some() {
                ""
            } else {
                texts::ADD_OUTLINE
            },
            outline,
            Outline {
                width: 6.0,
                color: [255, 255, 255],
            },
        );
        if let Some(o) = outline {
            number(ui, &mut o.width, 0.2, " px", (1.0, 200.0));
            color(ui, &mut o.color, palette);
        }
    });
}

fn shadow_field(ui: &mut egui::Ui, shadow: &mut Option<Shadow>) {
    field(ui, texts::FIELD_SHADOW, |ui| {
        optional(
            ui,
            if shadow.is_some() {
                ""
            } else {
                texts::ADD_SHADOW
            },
            shadow,
            Shadow {
                dx: 6.0,
                dy: 6.0,
                color: [0, 0, 0],
                opacity: 0.6,
            },
        );
        if let Some(s) = shadow {
            number(ui, &mut s.dx, 0.5, "", (-400.0, 400.0));
            number(ui, &mut s.dy, 0.5, "", (-400.0, 400.0));
            ui.color_edit_button_srgb(&mut s.color)
                .on_hover_text(texts::PICK_COLOR);
        }
    });
}

/// A text along a line: an arc by its bend, or a path of the livery; then how far from it.
fn curve_fields(
    ui: &mut egui::Ui,
    curve: &mut Option<Curve>,
    cx: &EditorContext,
    action: &mut EditorAction,
) {
    let free = curve.as_ref().is_some_and(|c| c.points.len() >= 2);
    let mut straight = false;
    field(ui, texts::FIELD_CURVE, |ui| {
        if let (true, Some(c)) = (free, curve.as_mut()) {
            ui.label(
                RichText::new(texts::curve_points(c.points.len()))
                    .size(12.5)
                    .color(theme::TEXT_WEAK),
            )
            .on_hover_text(texts::CURVE_POINTS_HINT);
            ui.checkbox(&mut c.smooth, RichText::new(texts::CURVE_SMOOTH).size(12.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_button(ui, theme::icon::CLOSE, texts::CURVE_STRAIGHT).clicked() {
                    straight = true;
                }
            });
            return;
        }
        // An arc: how high its middle is above its ends.
        let mut bend = curve.as_ref().map_or(0.0, |c| c.bend);
        let before = bend;
        ui.add(
            egui::DragValue::new(&mut bend)
                .speed(1.0)
                .range(-2000.0..=2000.0)
                .suffix(" px")
                .max_decimals(0),
        )
        .on_hover_text(texts::CURVE_BEND_HINT);
        if bend != before {
            match curve.as_mut() {
                Some(c) => c.bend = bend,
                None => *curve = Some(Curve::arc(bend)),
            }
        }
        // Or along a path of the livery.
        let follow = ui
            .add(
                egui::Button::new(RichText::new(texts::FOLLOW_PATH).size(11.5))
                    .min_size(Vec2::new(0.0, 22.0)),
            )
            .on_hover_text(texts::FOLLOW_PATH_HINT);
        egui::Popup::menu(&follow).show(|ui| {
            ui.set_width(220.0);
            if cx.paths.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(texts::NO_PATH_TO_FOLLOW)
                            .size(12.0)
                            .color(theme::TEXT_WEAK),
                    )
                    .wrap(),
                );
            }
            for (pid, name) in cx.paths {
                if ui.button(RichText::new(name).size(12.5)).clicked() {
                    *action = EditorAction::FollowPath(*pid);
                }
            }
        });
    });
    if straight {
        *curve = None;
    }
    if let Some(c) = curve.as_mut() {
        field(ui, texts::FIELD_CURVE_OFFSET, |ui| {
            ui.add(
                egui::DragValue::new(&mut c.offset)
                    .speed(0.5)
                    .range(-2000.0..=2000.0)
                    .suffix(" px")
                    .max_decimals(0),
            )
            .on_hover_text(texts::CURVE_OFFSET_HINT);
        });
    }
    if curve.as_ref().is_some_and(|c| c.is_straight()) {
        *curve = None;
    }
}

/// Out of its rectangle: slant, perspective, and the corners to drag in the view.
fn warp_fields(ui: &mut egui::Ui, warp: &mut Warp, cx: &EditorContext, action: &mut EditorAction) {
    let percent = |ui: &mut egui::Ui, warp: &mut Warp, m: Move, hint: &str| {
        let mut v = (warp.get(m, cx.size) * 100.0).round();
        let before = v;
        ui.add(
            egui::DragValue::new(&mut v)
                .speed(0.5)
                .range(-200.0..=200.0)
                .suffix(" %")
                .max_decimals(0),
        )
        .on_hover_text(hint);
        if v != before {
            warp.set(m, v / 100.0, cx.size);
        }
    };
    field(ui, texts::FIELD_SLANT, |ui| {
        percent(ui, warp, Move::SlantX, texts::SLANT_X_HINT);
        percent(ui, warp, Move::SlantY, texts::SLANT_Y_HINT);
    });
    field(ui, texts::FIELD_PERSPECTIVE, |ui| {
        percent(ui, warp, Move::PerspectiveH, texts::PERSPECTIVE_H_HINT);
        percent(ui, warp, Move::PerspectiveV, texts::PERSPECTIVE_V_HINT);
    });
    field(ui, texts::FIELD_CORNERS, |ui| {
        let mut on = cx.warping;
        if widgets::toggle(
            ui,
            theme::icon::CORNERS,
            texts::WARP_CORNERS,
            &mut on,
            texts::WARP_CORNERS_HINT,
        )
        .clicked()
        {
            *action = EditorAction::ToggleWarp;
        }
        if !warp.is_none()
            && widgets::icon_button(ui, theme::icon::UNDO, texts::WARP_RESET).clicked()
        {
            *warp = Warp::default();
        }
    });
}

fn placement(
    ui: &mut egui::Ui,
    p: &mut Placement,
    id: u32,
    cx: &EditorContext,
    action: &mut EditorAction,
    warp: bool,
) {
    widgets::section(ui, texts::SECTION_PLACE);
    field(ui, texts::FIELD_POSITION, |ui| {
        number(ui, &mut p.x, 1.0, "", (-4096.0, 8192.0));
        number(ui, &mut p.y, 1.0, "", (-4096.0, 8192.0));
    });
    field(ui, texts::FIELD_ALIGN, |ui| {
        if widgets::icon_button(ui, theme::icon::ACROSS, texts::CENTER_ACROSS).clicked() {
            *action = EditorAction::Center(true);
        }
        if widgets::icon_button(ui, theme::icon::DOWN, texts::CENTER_DOWN).clicked() {
            *action = EditorAction::Center(false);
        }
        if ui
            .add(
                egui::Button::new(RichText::new(texts::ON_AXIS).size(11.5))
                    .min_size(Vec2::new(0.0, 22.0)),
            )
            .on_hover_text(texts::ON_AXIS_HINT)
            .clicked()
        {
            *action = EditorAction::OnAxis;
        }
    });

    field(ui, texts::FIELD_ROTATION, |ui| {
        number(ui, &mut p.rotation, 0.5, "°", (-360.0, 360.0));
        p.rotation = normalize_angle(p.rotation);
        // A quarter turn either way (logos on the roof read from the front at -90°).
        // A turning arrow and "90°": not read as a second value next to the angle.
        for (icon, a, hint) in [
            (theme::icon::ROTATE_LEFT, -90.0, texts::QUARTER_LEFT),
            (theme::icon::ROTATE_RIGHT, 90.0, texts::QUARTER_RIGHT),
        ] {
            let mut job = egui::text::LayoutJob::default();
            job.append(
                &icon.to_string(),
                0.0,
                egui::TextFormat::simple(theme::icons(11.0), theme::TEXT_WEAK),
            );
            job.append(
                "90°",
                4.0,
                egui::TextFormat::simple(theme::body(11.5), theme::TEXT),
            );
            if ui
                .add(egui::Button::new(job).min_size(Vec2::new(0.0, 22.0)))
                .on_hover_text(hint)
                .clicked()
            {
                p.rotation = normalize_angle(p.rotation + a);
            }
        }
    });
    if warp {
        warp_fields(ui, &mut p.warp, cx, action);
    }
    let piece = match p.clip {
        Clip::Pieces => None,
        Clip::Piece(id) => Some(id),
    };
    let (pick, all) = target(
        ui,
        texts::FIELD_CLIP,
        piece,
        cx.profile,
        cx.picking == Some(Pick::Clip(id)),
    );
    if pick {
        *action = EditorAction::Pick(Pick::Clip(id));
    }
    if all {
        p.clip = Clip::Pieces;
    }
}

/// The copy on the other side of the car: on or off, how an image or a text is turned, and
/// a button to make it a layer of its own.
fn mirror_field(ui: &mut egui::Ui, layer: &mut EditLayer, cx: &EditorContext, action: &mut EditorAction) {
    if matches!(layer.kind, Kind::Fill { piece: None, .. }) {
        return;
    }
    field(ui, texts::FIELD_MIRROR, |ui| {
        let mut on = layer.mirror.is_some();
        if ui
            .checkbox(&mut on, RichText::new(texts::MIRROR_COPY).size(12.5))
            .on_hover_text(texts::MIRROR_HINT)
            .changed()
        {
            layer.mirror = on.then(MirrorCopy::default);
        }
    });
    let Some(m) = layer.mirror.as_mut() else {
        return;
    };
    if !cx.mirror_possible {
        ui.add(
            egui::Label::new(
                RichText::new(texts::MIRROR_NOWHERE)
                    .size(11.5)
                    .color(theme::TEXT_WEAK),
            )
            .wrap(),
        );
        return;
    }
    if matches!(layer.kind, Kind::Image { .. } | Kind::Text { .. }) {
        let name = |t: Turn| match t {
            Turn::Auto => texts::TURN_AUTO,
            Turn::Turned => texts::TURN_TURNED,
            Turn::Same => texts::TURN_SAME,
        };
        field(ui, texts::FIELD_MIRROR_TURN, |ui| {
            egui::ComboBox::from_id_salt(("turn", layer.id))
                .selected_text(RichText::new(name(m.turn)).size(12.5))
                .width(ui.available_width() - 4.0)
                .show_ui(ui, |ui| {
                    for t in [Turn::Auto, Turn::Turned, Turn::Same] {
                        ui.selectable_value(&mut m.turn, t, name(t));
                    }
                })
                .response
                .on_hover_text(texts::TURN_HINT);
        });
    }
    field(ui, "", |ui| {
        if ui
            .button(RichText::new(texts::DETACH_MIRROR).size(12.0))
            .on_hover_text(texts::DETACH_MIRROR_HINT)
            .clicked()
        {
            *action = EditorAction::DetachMirror;
        }
    });
}

/// The main colour of a layer (a gradient starts from it).
fn main_color(kind: &Kind) -> [u8; 3] {
    match kind {
        Kind::Fill { color, .. } | Kind::Zone { color, .. } | Kind::Text { color, .. } => *color,
        Kind::Path { colors, .. } => colors.first().copied().unwrap_or([255, 255, 255]),
        Kind::Border { bands, .. } => bands.first().map_or([255, 255, 255], |b| b.color),
        Kind::Image { recolor, .. } => recolor.unwrap_or([255, 255, 255]),
    }
}

/// A gradient instead of the layer's colours, and its clipping to the layer below.
fn style_fields(ui: &mut egui::Ui, layer: &mut EditLayer, palette: &[[u8; 3]]) {
    use lmueditor_core::edit::{Gradient, GradientKind, Stop};
    if !layer.material_only {
        let base = main_color(&layer.kind);
        let mut on = layer.style.gradient.is_some();
        field(ui, texts::FIELD_GRADIENT, |ui| {
            if ui
                .checkbox(&mut on, texts::GRADIENT_ON)
                .on_hover_text(texts::GRADIENT_HINT)
                .changed()
            {
                layer.style.gradient = on.then(|| Gradient {
                    kind: GradientKind::Linear,
                    angle: 0.0,
                    stops: vec![
                        Stop {
                            at: 0.0,
                            color: base,
                            alpha: 1.0,
                        },
                        Stop {
                            at: 1.0,
                            color: base,
                            alpha: 0.0,
                        },
                    ],
                });
            }
        });
        if let Some(g) = &mut layer.style.gradient {
            field(ui, "", |ui| {
                ui.selectable_value(&mut g.kind, GradientKind::Linear, texts::GRADIENT_LINEAR);
                ui.selectable_value(&mut g.kind, GradientKind::Radial, texts::GRADIENT_RADIAL);
                if g.kind == GradientKind::Linear {
                    ui.add(
                        egui::DragValue::new(&mut g.angle)
                            .speed(1.0)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    )
                    .on_hover_text(texts::GRADIENT_ANGLE_HINT);
                }
            });
            let many = g.stops.len() > 2;
            let mut remove = None;
            for (k, st) in g.stops.iter_mut().enumerate() {
                field(
                    ui,
                    if k == 0 {
                        texts::FIELD_GRADIENT_STOPS
                    } else {
                        ""
                    },
                    |ui| {
                        let mut at = (st.at * 100.0).round();
                        if ui
                            .add(
                                egui::DragValue::new(&mut at)
                                    .range(0.0..=100.0)
                                    .suffix(" %"),
                            )
                            .on_hover_text(texts::GRADIENT_AT_HINT)
                            .changed()
                        {
                            st.at = at / 100.0;
                        }
                        let mut a = (st.alpha * 100.0).round();
                        if ui
                            .add(
                                egui::DragValue::new(&mut a)
                                    .range(0.0..=100.0)
                                    .prefix("α ")
                                    .suffix(" %"),
                            )
                            .on_hover_text(texts::GRADIENT_ALPHA_HINT)
                            .changed()
                        {
                            st.alpha = a / 100.0;
                        }
                        let w = ui.available_width() - if many { 30.0 } else { 0.0 };
                        ui.allocate_ui(Vec2::new(w.max(30.0), 26.0), |ui| {
                            ui.horizontal(|ui| color(ui, &mut st.color, palette));
                        });
                        if many
                            && widgets::icon_button(ui, theme::icon::CLOSE, texts::REMOVE_COLOR)
                                .clicked()
                        {
                            remove = Some(k);
                        }
                    },
                );
            }
            if let Some(k) = remove {
                g.stops.remove(k);
            }
            g.stops.sort_by(|a, b| a.at.total_cmp(&b.at));
            field(ui, "", |ui| {
                if ui
                    .button(RichText::new(texts::ADD_COLOR).size(12.0))
                    .clicked()
                {
                    let last = g.stops.last().copied().unwrap_or(Stop {
                        at: 1.0,
                        color: base,
                        alpha: 1.0,
                    });
                    // Halfway between the last two, the same colour: to change.
                    let before = g.stops.iter().rev().nth(1).map_or(0.0, |s| s.at);
                    g.stops.push(Stop {
                        at: (before + last.at) / 2.0,
                        ..last
                    });
                    g.stops.sort_by(|a, b| a.at.total_cmp(&b.at));
                }
            });
        }
    }
    if !layer.material_only {
        pattern_fields(ui, layer, palette);
        field(ui, texts::FIELD_LAYER_BLEND, |ui| {
            use lmueditor_core::edit::BlendMode;
            egui::ComboBox::from_id_salt(("blend", layer.id))
                .selected_text(RichText::new(texts::layer_blend_name(layer.style.blend)).size(12.5))
                .width(ui.available_width() - 4.0)
                .show_ui(ui, |ui| {
                    for m in BlendMode::ALL {
                        ui.selectable_value(&mut layer.style.blend, m, texts::layer_blend_name(m))
                            .on_hover_text(texts::layer_blend_hint(m));
                    }
                });
        });
    }
    field(ui, "", |ui| {
        ui.checkbox(&mut layer.style.clip_below, texts::CLIP_BELOW)
            .on_hover_text(texts::CLIP_BELOW_HINT);
    });
}

/// A pattern instead of the layer's colours: stripes, checks, chevrons, dots, camouflage.
fn pattern_fields(ui: &mut egui::Ui, layer: &mut EditLayer, palette: &[[u8; 3]]) {
    use lmueditor_core::pattern::{Ink, Pattern, PatternKind};
    let base = main_color(&layer.kind);
    let mut on = layer.style.pattern.is_some();
    field(ui, texts::FIELD_PATTERN, |ui| {
        if ui
            .checkbox(&mut on, texts::PATTERN_ON)
            .on_hover_text(texts::PATTERN_HINT)
            .changed()
        {
            layer.style.pattern = on.then(|| Pattern {
                kind: PatternKind::Stripes,
                size: 40.0,
                angle: 45.0,
                ratio: 0.5,
                inks: vec![
                    Ink {
                        color: base,
                        alpha: 1.0,
                    },
                    Ink {
                        color: [0, 0, 0],
                        alpha: 0.0,
                    },
                ],
                fade: false,
                seed: 0,
            });
        }
    });
    let id = layer.id;
    let Some(p) = &mut layer.style.pattern else {
        return;
    };
    field(ui, "", |ui| {
        egui::ComboBox::from_id_salt(("pattern", id))
            .selected_text(RichText::new(texts::pattern_name(p.kind)).size(12.5))
            .width(ui.available_width() - 4.0)
            .show_ui(ui, |ui| {
                for k in [
                    PatternKind::Stripes,
                    PatternKind::Checker,
                    PatternKind::Chevrons,
                    PatternKind::Dots,
                    PatternKind::Camo,
                ] {
                    if ui
                        .selectable_value(&mut p.kind, k, texts::pattern_name(k))
                        .clicked()
                        && k == PatternKind::Camo
                        && p.inks.len() < 3
                    {
                        // Camouflage: three shades to begin with.
                        p.inks = vec![
                            Ink {
                                color: [52, 64, 40],
                                alpha: 1.0,
                            },
                            Ink {
                                color: [96, 110, 66],
                                alpha: 1.0,
                            },
                            Ink {
                                color: [150, 140, 100],
                                alpha: 1.0,
                            },
                        ];
                    }
                }
            });
    });
    field(ui, texts::FIELD_PATTERN_SIZE, |ui| {
        number(ui, &mut p.size, 0.5, " px", (2.0, 2048.0));
        ui.add(
            egui::DragValue::new(&mut p.angle)
                .speed(1.0)
                .range(-180.0..=180.0)
                .suffix("°"),
        )
        .on_hover_text(texts::PATTERN_ANGLE_HINT);
    });
    if p.kind != PatternKind::Camo {
        field(ui, texts::FIELD_PATTERN_RATIO, |ui| {
            let mut pct = (p.ratio * 100.0).round();
            if ui
                .add(
                    egui::Slider::new(&mut pct, 0.0..=100.0)
                        .suffix(" %")
                        .fixed_decimals(0),
                )
                .on_hover_text(texts::PATTERN_RATIO_HINT)
                .changed()
            {
                p.ratio = pct / 100.0;
            }
        });
        if matches!(p.kind, PatternKind::Stripes | PatternKind::Dots) {
            field(ui, "", |ui| {
                ui.checkbox(&mut p.fade, texts::PATTERN_FADE)
                    .on_hover_text(texts::PATTERN_FADE_HINT);
            });
        }
    }
    let camo = p.kind == PatternKind::Camo;
    let many = camo && p.inks.len() > 2;
    let mut remove = None;
    for (k, ink) in p.inks.iter_mut().enumerate() {
        let label = if k == 0 {
            texts::FIELD_PATTERN_INKS
        } else {
            ""
        };
        field(ui, label, |ui| {
            let mut a = (ink.alpha * 100.0).round();
            if ui
                .add(
                    egui::DragValue::new(&mut a)
                        .range(0.0..=100.0)
                        .prefix("α ")
                        .suffix(" %"),
                )
                .on_hover_text(texts::PATTERN_ALPHA_HINT)
                .changed()
            {
                ink.alpha = a / 100.0;
            }
            let w = ui.available_width() - if many { 30.0 } else { 0.0 };
            ui.allocate_ui(Vec2::new(w.max(30.0), 26.0), |ui| {
                ui.horizontal(|ui| color(ui, &mut ink.color, palette));
            });
            if many && widgets::icon_button(ui, theme::icon::CLOSE, texts::REMOVE_COLOR).clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        p.inks.remove(k);
    }
    if camo {
        field(ui, "", |ui| {
            if ui
                .button(RichText::new(texts::ADD_COLOR).size(12.0))
                .clicked()
                && p.inks.len() < 8
            {
                let last = p.inks.last().copied().unwrap_or(Ink {
                    color: base,
                    alpha: 1.0,
                });
                p.inks.push(last);
            }
            if ui
                .button(RichText::new(texts::PATTERN_RESEED).size(12.0))
                .on_hover_text(texts::PATTERN_RESEED_HINT)
                .clicked()
            {
                p.seed = p.seed.wrapping_add(1);
            }
        });
    }
}

/// Material written into the region map.
fn material_field(ui: &mut egui::Ui, layer: &mut EditLayer) {
    let current = layer.region_material();
    let name = |m: Option<Material>| match m {
        None => texts::MATERIAL_UNCHANGED,
        Some(Material::Paint) => texts::MATERIAL_PAINT,
        Some(Material::Carbon) => texts::MATERIAL_CARBON,
        Some(Material::Other) => texts::MATERIAL_OTHER,
        Some(Material::Sticker) => texts::MATERIAL_STICKER,
    };
    field(ui, texts::FIELD_MATERIAL, |ui| {
        let mut chosen = current;
        egui::ComboBox::from_id_salt(("material", layer.id))
            .selected_text(RichText::new(name(current)).size(12.5))
            .width(ui.available_width() - 4.0)
            .show_ui(ui, |ui| {
                for m in [
                    None,
                    Some(Material::Paint),
                    Some(Material::Carbon),
                    Some(Material::Other),
                    Some(Material::Sticker),
                ] {
                    ui.selectable_value(&mut chosen, m, name(m));
                }
            })
            .response
            .on_hover_text(texts::MATERIAL_HINT);
        if chosen != current {
            layer.set_region_material(chosen);
        }
    });
}

pub fn ui(ui: &mut egui::Ui, layer: &mut EditLayer, cx: &EditorContext) -> EditorAction {
    let mut action = EditorAction::None;
    let id = layer.id;
    let palette = cx.palette;
    ui.spacing_mut().item_spacing.y = 3.0;
    // Its name, and what is done to the whole layer.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.label(widgets::icon(
            livery_panel::kind_icon(&layer.kind),
            15.0,
            theme::TEXT_WEAK,
        ));
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut layer.name)
                .hint_text(texts::LAYER_NAME)
                .margin(egui::Margin::symmetric(6, 3))
                .desired_width(ui.available_width() - 3.0 * 28.0),
        );
        if widgets::icon_button(ui, theme::icon::COPY, texts::DUPLICATE_LAYER).clicked() {
            action = EditorAction::Duplicate;
        }
        if widgets::icon_button(ui, theme::icon::DELETE, texts::DELETE).clicked() {
            action = EditorAction::Delete;
        }
        if widgets::icon_button(ui, theme::icon::CLOSE, texts::DESELECT).clicked() {
            action = EditorAction::Deselect;
        }
    });
    widgets::section(ui, texts::layer_kind_name(&layer.kind));

    // Its material only (a carbon eraser): no colour to set.
    let material_only = layer.material_only;
    match &mut layer.kind {
        Kind::Fill {
            color: c,
            piece,
            area,
        } => {
            if !material_only {
                field(ui, texts::FIELD_COLOR, |ui| color(ui, c, palette));
            }
            let (pick, all) = target(
                ui,
                texts::FIELD_PIECE,
                *piece,
                cx.profile,
                cx.picking == Some(Pick::Fill(id)),
            );
            if pick {
                action = EditorAction::Pick(Pick::Fill(id));
            }
            if all {
                *piece = None;
                *area = None;
            }
            // Named parts of the piece (the roof of a piece that also holds a side).
            let parts: Vec<_> = match (cx.profile, *piece) {
                (Some(p), Some(pc)) => p.parts_of(pc).collect(),
                _ => Vec::new(),
            };
            if !parts.is_empty() {
                let shown = parts
                    .iter()
                    .find(|p| Some(p.area) == *area)
                    .map_or(texts::WHOLE_PIECE, |p| p.name.as_str());
                field(ui, texts::FIELD_PART, |ui| {
                    egui::ComboBox::from_id_salt(("part", id))
                        .selected_text(RichText::new(shown).size(12.5))
                        .width(ui.available_width() - 4.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(area, None, texts::WHOLE_PIECE);
                            for p in &parts {
                                ui.selectable_value(area, Some(p.area), &p.name);
                            }
                        });
                });
            } else if area.is_some() {
                field(ui, texts::FIELD_PART, |ui| {
                    ui.label(RichText::new(texts::CUSTOM_PART).size(12.5));
                    if widgets::icon_button(ui, theme::icon::CLOSE, texts::WHOLE_PIECE).clicked() {
                        *area = None;
                    }
                });
            }
        }
        Kind::Border {
            piece,
            bands,
            edges,
            area,
        } => {
            let (pick, _) = target(
                ui,
                texts::FIELD_PIECE,
                Some(*piece),
                cx.profile,
                cx.picking == Some(Pick::Fill(id)),
            );
            if pick {
                action = EditorAction::Pick(Pick::Fill(id));
            }
            field(ui, texts::FIELD_EDGES, |ui| {
                use lmueditor_core::border::Edges;
                let choices = [
                    (Edges::All, texts::EDGES_ALL, texts::EDGES_ALL_HINT),
                    (Edges::Outer, texts::EDGES_OUTER, texts::EDGES_OUTER_HINT),
                    (Edges::Holes, texts::EDGES_HOLES, texts::EDGES_HOLES_HINT),
                ];
                let shown = choices
                    .iter()
                    .find(|c| c.0 == *edges)
                    .map_or(texts::EDGES_ALL, |c| c.1);
                egui::ComboBox::from_id_salt(("edges", id))
                    .selected_text(RichText::new(shown).size(12.5))
                    .width(ui.available_width() - 4.0)
                    .show_ui(ui, |ui| {
                        for (v, label, hint) in choices {
                            ui.selectable_value(edges, v, label).on_hover_text(hint);
                        }
                    });
            });
            // Its bands, from the edge inwards.
            let mut remove = None;
            let many = bands.len() > 1;
            for (k, b) in bands.iter_mut().enumerate() {
                let label = if k == 0 { texts::FIELD_BANDS } else { "" };
                field(ui, label, |ui| {
                    let w = ui.available_width() - if many { 34.0 } else { 0.0 };
                    ui.allocate_ui(Vec2::new(w.max(40.0), 26.0), |ui| {
                        ui.horizontal(|ui| {
                            number(ui, &mut b.width, 0.5, " px", (0.25, 512.0));
                            if !material_only {
                                color(ui, &mut b.color, palette);
                            }
                        });
                    });
                    if many
                        && widgets::icon_button(ui, theme::icon::CLOSE, texts::REMOVE_BAND)
                            .clicked()
                    {
                        remove = Some(k);
                    }
                });
            }
            if let Some(k) = remove {
                bands.remove(k);
            }
            field(ui, "", |ui| {
                if ui
                    .button(RichText::new(texts::ADD_BORDER_BAND).size(12.0))
                    .on_hover_text(texts::ADD_BORDER_BAND_HINT)
                    .clicked()
                    && bands.len() < 16
                {
                    let last = bands
                        .last()
                        .copied()
                        .unwrap_or(lmueditor_core::border::Band {
                            width: 8.0,
                            color: [245, 245, 245],
                        });
                    bands.push(last);
                }
            });
            if area.is_some() {
                field(ui, texts::FIELD_PART, |ui| {
                    ui.label(RichText::new(texts::CUSTOM_PART).size(12.5));
                    if widgets::icon_button(ui, theme::icon::CLOSE, texts::WHOLE_PIECE).clicked() {
                        *area = None;
                    }
                });
            }
        }
        Kind::Path {
            points,
            width,
            colors,
            smooth,
            closed,
            place,
            fill,
        } => {
            if !material_only {
                field(ui, texts::FIELD_PATH_FILL, |ui| {
                    optional(ui, "", fill, [245, 245, 245]);
                    if let Some(c) = fill {
                        color(ui, c, palette);
                    }
                });
            }
            if !material_only {
                // Its colours, in equal parts along it.
                let mut remove = None;
                let many = colors.len() > 1;
                for (k, c) in colors.iter_mut().enumerate() {
                    let label = if k == 0 { texts::FIELD_COLORS } else { "" };
                    field(ui, label, |ui| {
                        // Room kept for the remove button: the swatches never push it out.
                        let w = ui.available_width() - if many { 34.0 } else { 0.0 };
                        ui.allocate_ui(Vec2::new(w.max(40.0), 26.0), |ui| {
                            ui.horizontal(|ui| color(ui, c, palette));
                        });
                        if many
                            && widgets::icon_button(ui, theme::icon::CLOSE, texts::REMOVE_COLOR)
                                .clicked()
                        {
                            remove = Some(k);
                        }
                    });
                }
                if let Some(k) = remove {
                    colors.remove(k);
                }
                field(ui, "", |ui| {
                    if ui
                        .button(RichText::new(texts::ADD_COLOR).size(12.0))
                        .on_hover_text(texts::ADD_COLOR_HINT)
                        .clicked()
                    {
                        let last = colors.last().copied().unwrap_or([255, 255, 255]);
                        colors.push(last);
                    }
                });
            }
            field(ui, texts::FIELD_THICKNESS, |ui| {
                number(ui, width, 0.5, " px", (0.0, 2048.0));
            });
            field(ui, "", |ui| {
                ui.checkbox(smooth, RichText::new(texts::PATH_SMOOTH).size(12.5));
            });
            field(ui, "", |ui| {
                ui.checkbox(closed, RichText::new(texts::PATH_CLOSED).size(12.5));
            });
            field(ui, texts::FIELD_POINTS, |ui| {
                ui.label(
                    RichText::new(texts::points(points.len()))
                        .size(12.5)
                        .color(theme::TEXT_WEAK),
                )
                .on_hover_text(texts::POINTS_HINT);
            });
            placement(ui, place, id, cx, &mut action, false);
        }
        Kind::Zone {
            color: c,
            width,
            height,
            shape,
            edge,
            place,
        } => {
            if !material_only {
                field(ui, texts::FIELD_COLOR, |ui| color(ui, c, palette));
            }
            field(ui, texts::FIELD_SHAPE, |ui| {
                ui.selectable_value(shape, ZoneShape::Rectangle, texts::SHAPE_RECTANGLE);
                ui.selectable_value(shape, ZoneShape::Ellipse, texts::SHAPE_ELLIPSE);
            });
            field(ui, texts::FIELD_ZONE_SIZE, |ui| {
                number(ui, width, 1.0, "", (1.0, 8192.0));
                ui.label(RichText::new("×").color(theme::TEXT_WEAK));
                number(ui, height, 1.0, "", (1.0, 8192.0));
                fit_button(ui, &mut action);
            });
            field(ui, texts::FIELD_EDGE, |ui| {
                optional(
                    ui,
                    "",
                    edge,
                    Edge {
                        width: 42.0,
                        gap: 18.0,
                        color: [200, 24, 38],
                    },
                );
                if let Some(e) = edge {
                    number(ui, &mut e.width, 0.5, "", (1.0, 1000.0));
                    number(ui, &mut e.gap, 0.5, "", (0.0, 1000.0));
                    color(ui, &mut e.color, palette);
                }
            });
            placement(ui, place, id, cx, &mut action, true);
        }
        Kind::Image {
            file,
            width,
            place,
            remove_background,
            recolor,
            outline,
            shadow,
        } => {
            field(ui, texts::FIELD_FILE, |ui| {
                let name = std::path::Path::new(file.as_str())
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.clone());
                let w = ui.available_width() - 30.0;
                ui.add_sized(
                    Vec2::new(w.max(20.0), 20.0),
                    egui::Label::new(RichText::new(name).size(12.5)).truncate(),
                )
                .on_hover_text(file.as_str());
                if widgets::icon_button(ui, theme::icon::NEW_FOLDER, texts::SAVE_TO_LOGOS_HINT)
                    .clicked()
                {
                    action = EditorAction::SaveToLogos;
                }
            });
            field(ui, texts::FIELD_WIDTH, |ui| {
                number(ui, width, 1.0, " px", (4.0, 8192.0));
                fit_button(ui, &mut action);
            });
            field(ui, texts::FIELD_BACKGROUND, |ui| {
                ui.checkbox(
                    remove_background,
                    RichText::new(texts::REMOVE_BACKGROUND).size(12.5),
                )
                .on_hover_text(texts::REMOVE_BACKGROUND_HINT);
            });
            field(ui, texts::FIELD_RECOLOR, |ui| {
                optional(ui, texts::RECOLOR_ON, recolor, [255, 255, 255]);
                if let Some(c) = recolor {
                    color(ui, c, palette);
                }
            });
            outline_field(ui, outline, palette);
            shadow_field(ui, shadow);
            placement(ui, place, id, cx, &mut action, true);
        }
        Kind::Text {
            text,
            font,
            size,
            color: c,
            place,
            outline,
            shadow,
            curve,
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
                let shown = cx
                    .fonts
                    .iter()
                    .find(|(_, f)| f.eq_ignore_ascii_case(font))
                    .map(|(n, _)| n.to_string())
                    .unwrap_or_else(|| font.clone());
                egui::ComboBox::from_id_salt(("font", id))
                    .selected_text(RichText::new(shown).size(12.5))
                    .width(ui.available_width() - 4.0)
                    .show_ui(ui, |ui| {
                        for (name, file) in cx.fonts {
                            ui.selectable_value(font, file.to_string(), *name);
                        }
                    });
            });
            field(ui, texts::FIELD_FONT_SIZE, |ui| {
                number(ui, size, 1.0, " px", (4.0, 2048.0));
                fit_button(ui, &mut action);
            });
            field(ui, texts::FIELD_COLOR, |ui| color(ui, c, palette));
            outline_field(ui, outline, palette);
            shadow_field(ui, shadow);
            curve_fields(ui, curve, cx, &mut action);
            placement(ui, place, id, cx, &mut action, true);
        }
    }
    widgets::section(ui, texts::SECTION_LOOK);
    field(ui, texts::FIELD_OPACITY, |ui| {
        let mut pct = (layer.opacity * 100.0).round();
        ui.add(
            egui::Slider::new(&mut pct, 0.0..=100.0)
                .suffix(" %")
                .fixed_decimals(0),
        );
        layer.opacity = pct / 100.0;
    });
    style_fields(ui, layer, palette);

    widgets::section(ui, texts::SECTION_MIRROR);
    mirror_field(ui, layer, cx, &mut action);
    material_field(ui, layer);
    // A fill or a zone can set its material without drawing (a carbon eraser).
    if matches!(layer.kind, Kind::Fill { .. } | Kind::Zone { .. }) {
        field(ui, "", |ui| {
            ui.checkbox(&mut layer.material_only, texts::MATERIAL_ONLY)
                .on_hover_text(texts::MATERIAL_ONLY_HINT);
        });
    }
    ui.add_space(8.0);
    action
}

/// Colours used by the livery's layers, most used first.
pub fn palette(layers: &[EditLayer]) -> Vec<[u8; 3]> {
    let mut count: Vec<([u8; 3], usize)> = Vec::new();
    let mut add = |c: [u8; 3]| match count.iter_mut().find(|(k, _)| *k == c) {
        Some(e) => e.1 += 1,
        None => count.push((c, 1)),
    };
    for l in layers.iter().filter(|l| !l.material_only) {
        match &l.kind {
            Kind::Fill { color, .. } => add(*color),
            Kind::Zone { color, edge, .. } => {
                add(*color);
                if let Some(e) = edge {
                    add(e.color);
                }
            }
            Kind::Path { colors, .. } => colors.iter().for_each(|c| add(*c)),
            Kind::Border { bands, .. } => bands.iter().for_each(|b| add(b.color)),
            Kind::Text { color, outline, .. } => {
                add(*color);
                if let Some(o) = outline {
                    add(o.color);
                }
            }
            Kind::Image {
                recolor, outline, ..
            } => {
                if let Some(c) = recolor {
                    add(*c);
                }
                if let Some(o) = outline {
                    add(o.color);
                }
            }
        }
    }
    count.sort_by_key(|c| std::cmp::Reverse(c.1));
    count.into_iter().map(|(c, _)| c).collect()
}
