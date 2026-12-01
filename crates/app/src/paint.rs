//! The drawing tools of the texture view: selection, pencil, brush, eraser, paint bucket and
//! colour picker, in a strip along the view, with their settings in a bar above it. What they
//! paint goes into a drawing layer (an image of the livery's `sources/dessins`, placed 1:1).

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use lmueditor_core::draw::{Cover, Tip};
use lmueditor_core::edit::Clip;
use lmueditor_core::fill::Bounds;

use crate::texts;
use crate::theme;
use crate::viewer::Brush;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pencil,
    Brush,
    Eraser,
    Bucket,
    Picker,
    /// Strokes for Claude, over the texture, never in the livery.
    Annotate,
    /// Lines and shapes point by point, edited afterwards by their points.
    Pen,
    /// A selection drawn by hand.
    Lasso,
    /// A selection of the area clicked (a face of the mesh, a colour, a piece).
    Wand,
}

/// What to do with the selection (asked from the settings bar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionAction {
    /// Paint it in the paint colour.
    Fill,
    /// Erase it from the selected drawing.
    Erase,
    /// What the texture shows there, as a drawing layer of its own.
    Copy,
    Clear,
}

impl Tool {
    pub const ALL: [Tool; 10] = [
        Tool::Select,
        Tool::Pencil,
        Tool::Brush,
        Tool::Eraser,
        Tool::Bucket,
        Tool::Picker,
        Tool::Lasso,
        Tool::Wand,
        Tool::Pen,
        Tool::Annotate,
    ];

    fn key(self) -> egui::Key {
        match self {
            Tool::Select => egui::Key::V,
            Tool::Pencil => egui::Key::N,
            Tool::Brush => egui::Key::B,
            Tool::Eraser => egui::Key::X,
            Tool::Bucket => egui::Key::G,
            Tool::Picker => egui::Key::I,
            Tool::Annotate => egui::Key::A,
            Tool::Pen => egui::Key::C,
            Tool::Lasso => egui::Key::Q,
            Tool::Wand => egui::Key::J,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => texts::TOOL_SELECT,
            Tool::Pencil => texts::TOOL_PENCIL,
            Tool::Brush => texts::TOOL_BRUSH,
            Tool::Eraser => texts::TOOL_ERASER,
            Tool::Bucket => texts::TOOL_BUCKET,
            Tool::Picker => texts::TOOL_PICKER,
            Tool::Annotate => texts::TOOL_ANNOTATE,
            Tool::Pen => texts::TOOL_PEN,
            Tool::Lasso => texts::TOOL_LASSO,
            Tool::Wand => texts::TOOL_WAND,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Tool::Select => texts::TOOL_SELECT_HINT,
            Tool::Pencil => texts::TOOL_PENCIL_HINT,
            Tool::Brush => texts::TOOL_BRUSH_HINT,
            Tool::Eraser => texts::TOOL_ERASER_HINT,
            Tool::Bucket => texts::TOOL_BUCKET_HINT,
            Tool::Picker => texts::TOOL_PICKER_HINT,
            Tool::Annotate => texts::TOOL_ANNOTATE_HINT,
            Tool::Pen => texts::TOOL_PEN_HINT,
            Tool::Lasso => texts::TOOL_LASSO_HINT,
            Tool::Wand => texts::TOOL_WAND_HINT,
        }
    }
}

/// What stops the bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BucketMode {
    /// Inside the mesh lines.
    Inside,
    /// The area and the lines around it.
    WithLines,
    /// About the colour clicked.
    Color,
    /// The whole piece.
    Piece,
}

impl BucketMode {
    pub fn bounds(self, tolerance: u8) -> Bounds {
        match self {
            BucketMode::Inside => Bounds::Wire { lines: false },
            BucketMode::WithLines => Bounds::Wire { lines: true },
            BucketMode::Color => Bounds::Color { tolerance },
            BucketMode::Piece => Bounds::Piece,
        }
    }
}

/// A stroke of the pencil, the brush or the eraser, being painted.
pub struct PaintStroke {
    /// The drawing layer painted on (`None`: a new one, made when the stroke ends).
    pub target: Option<u32>,
    /// A new drawing layer goes above this one (the selected layer).
    pub above: Option<u32>,
    pub cover: Cover,
    /// Where it began (a straight line goes from there).
    pub start: [f32; 2],
    /// A straight line from `start`, as with a ruler.
    pub ruler: bool,
    pub last: [f32; 2],
    /// The piece it stays in.
    pub piece: Option<u16>,
    pub erase: bool,
    pub tip: Tip,
    pub size: f32,
    /// What the preview is cut to, and the layer's opacity.
    pub clip: Clip,
    pub layer_opacity: f32,
}

pub struct Paint {
    pub tool: Tool,
    pub color: [u8; 3],
    /// 0 to 1.
    pub opacity: f32,
    pub pencil: f32,
    pub brush: f32,
    pub eraser: f32,
    pub bucket: BucketMode,
    pub tolerance: u8,
    /// The eraser's edge smoothed (else it erases whole texels, nothing left half erased).
    pub eraser_soft: bool,
    /// The bucket's edges smoothed (a gradient instead of a staircase of texels).
    pub soft_bucket: bool,
    /// Strokes stay in the piece where they start.
    pub in_piece: bool,
    pub stroke: Option<PaintStroke>,
    /// The annotation being drawn.
    pub note: Option<Vec<[f32; 2]>>,
    /// What is selected: painting stays in it.
    pub selection: Option<lmueditor_core::fill::Area>,
    /// Changes each time the selection does (to show it again).
    pub selection_gen: u64,
    /// The lasso being drawn, and how it goes with the selection.
    pub lasso: Option<(Vec<[f32; 2]>, lmueditor_core::fill::Combine)>,
    /// Asked from the settings bar.
    pub selection_action: Option<SelectionAction>,
    /// The points of the line being drawn with the pen.
    pub pen: Option<Vec<[f32; 2]>>,
    /// The pen's line width (0: none, a shape alone).
    pub pen_width: f32,
    /// The pen's shapes filled, in `pen_fill_color`.
    pub pen_fill: bool,
    pub pen_fill_color: [u8; 3],
    /// The pen's lines smooth through their points (else straight from point to point).
    pub pen_smooth: bool,
    /// Annotations drawn by hand; else straight lines, as with a ruler.
    pub note_freehand: bool,
    /// Pencil and brush draw straight lines, as with a ruler.
    pub ruler: bool,
    /// Asked from the settings bar: remove the annotations (all, or the last).
    pub clear_notes: Option<bool>,
    /// Where the last stroke ended (Shift + click: a straight line from there).
    pub last: Option<[f32; 2]>,
}

impl Default for Paint {
    fn default() -> Self {
        Paint {
            tool: Tool::Select,
            color: [208, 16, 16],
            opacity: 1.0,
            pencil: 1.0,
            brush: 12.0,
            eraser: 16.0,
            bucket: BucketMode::Inside,
            tolerance: 24,
            soft_bucket: true,
            eraser_soft: false,
            in_piece: true,
            stroke: None,
            note: None,
            selection: None,
            selection_gen: 0,
            lasso: None,
            selection_action: None,
            pen: None,
            pen_width: 6.0,
            pen_fill: false,
            pen_fill_color: [245, 245, 245],
            pen_smooth: true,
            note_freehand: false,
            ruler: false,
            clear_notes: None,
            last: None,
        }
    }
}

impl Paint {
    /// The cursor the view shows (`None`: selection, the view works as before).
    pub fn cursor(&self) -> Option<Brush> {
        match self.tool {
            Tool::Select => None,
            Tool::Pencil => Some(Brush {
                size: self.pencil,
                round: false,
            }),
            Tool::Brush => Some(Brush {
                size: self.brush,
                round: true,
            }),
            Tool::Eraser => Some(Brush {
                size: self.eraser,
                round: true,
            }),
            Tool::Bucket | Tool::Picker | Tool::Annotate | Tool::Pen | Tool::Lasso | Tool::Wand => {
                Some(Brush {
                    size: 0.0,
                    round: true,
                })
            }
        }
    }

    /// The size of the tool, and its range.
    fn size_mut(&mut self) -> Option<(&mut f32, f32)> {
        match self.tool {
            Tool::Pencil => Some((&mut self.pencil, 64.0)),
            Tool::Brush => Some((&mut self.brush, 512.0)),
            Tool::Eraser => Some((&mut self.eraser, 512.0)),
            _ => None,
        }
    }

    /// The tip and size of a stroke of the current tool.
    pub fn tip(&self) -> Option<(Tip, f32, bool)> {
        match self.tool {
            Tool::Pencil => Some((Tip::Square, self.pencil, false)),
            Tool::Brush => Some((Tip::Round, self.brush, false)),
            Tool::Eraser => Some((
                if self.eraser_soft {
                    Tip::Round
                } else {
                    Tip::Disc
                },
                self.eraser,
                true,
            )),
            _ => None,
        }
    }

    /// Shortcuts: a letter per tool, [ and ] for the size.
    pub fn keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input()
            || self.stroke.is_some()
            || self.note.is_some()
            || self.pen.is_some()
            || self.lasso.is_some()
        {
            return;
        }
        ctx.input(|i| {
            if !i.modifiers.is_none() {
                return;
            }
            for t in Tool::ALL {
                if i.key_pressed(t.key()) {
                    self.tool = t;
                }
            }
        });
        let (smaller, bigger) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::OpenBracket),
                i.key_pressed(egui::Key::CloseBracket),
            )
        });
        if let Some((s, max)) = self.size_mut() {
            if bigger {
                *s = (*s * 1.25).max(*s + 1.0).round().min(max);
            }
            if smaller {
                *s = (*s / 1.25).min(*s - 1.0).round().max(1.0);
            }
        }
    }

    /// The strip of tools, along the left of the view.
    pub fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        for t in Tool::ALL {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
            let on = self.tool == t;
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, t.name()));
            let bg = if on {
                theme::ACCENT_BG
            } else if resp.hovered() {
                theme::SURFACE
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, theme::RADIUS, bg);
            let fg = if on { theme::ACCENT } else { theme::TEXT };
            icon(ui.painter(), rect.shrink(8.0), t, fg);
            if resp.clicked() {
                self.tool = t;
            }
            resp.on_hover_text(format!("{} ({})\n{}", t.name(), t.key().name(), t.hint()));
        }
        ui.add_space(6.0);
        // The colour painted with, as a big swatch.
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
        let sw = rect.shrink(5.0);
        ui.painter().rect_filled(
            sw,
            4.0,
            Color32::from_rgb(self.color[0], self.color[1], self.color[2]),
        );
        ui.painter().rect_stroke(
            sw,
            4.0,
            Stroke::new(1.0, theme::TEXT_WEAK),
            egui::StrokeKind::Outside,
        );
        let popup =
            egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        popup.show(|ui| {
            let mut c = self.color32();
            if egui::color_picker::color_picker_color32(
                ui,
                &mut c,
                egui::color_picker::Alpha::Opaque,
            ) {
                self.color = [c.r(), c.g(), c.b()];
            }
        });
        resp.on_hover_text(texts::PAINT_COLOR);
    }

    /// What stops the bucket and the magic wand.
    fn bucket_limit(&mut self, ui: &mut egui::Ui, has_wire: bool) {
        ui.label(RichText::new(texts::BUCKET_STOP).color(theme::TEXT_WEAK));
        let modes = [
            (
                BucketMode::Inside,
                texts::BUCKET_INSIDE,
                texts::BUCKET_INSIDE_HINT,
                has_wire,
            ),
            (
                BucketMode::WithLines,
                texts::BUCKET_WITH_LINES,
                texts::BUCKET_WITH_LINES_HINT,
                has_wire,
            ),
            (
                BucketMode::Color,
                texts::BUCKET_COLOR,
                texts::BUCKET_COLOR_HINT,
                true,
            ),
            (
                BucketMode::Piece,
                texts::BUCKET_PIECE,
                texts::BUCKET_PIECE_HINT,
                true,
            ),
        ];
        let shown = modes
            .iter()
            .find(|m| m.0 == self.bucket)
            .map_or(texts::BUCKET_INSIDE, |m| m.1);
        egui::ComboBox::from_id_salt("bucket-bounds")
            .selected_text(shown)
            .width(150.0)
            .show_ui(ui, |ui| {
                for (m, label, hint, on) in modes {
                    ui.add_enabled_ui(on, |ui| {
                        ui.selectable_value(&mut self.bucket, m, label)
                            .on_hover_text(hint)
                            .on_disabled_hover_text(texts::BUCKET_NO_WIRE);
                    });
                }
            });
        if self.bucket == BucketMode::Color {
            ui.label(RichText::new(texts::BUCKET_TOLERANCE).color(theme::TEXT_WEAK));
            ui.add(egui::DragValue::new(&mut self.tolerance).range(0..=255));
        }
    }

    fn color32(&self) -> Color32 {
        Color32::from_rgb(self.color[0], self.color[1], self.color[2])
    }

    /// The settings of the tool, in a bar above the view. `palette`: the livery's colours.
    pub fn options(
        &mut self,
        ui: &mut egui::Ui,
        palette: &[[u8; 3]],
        has_wire: bool,
        notes: usize,
    ) {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(self.tool.name()).font(theme::semibold(13.0)));
        ui.add_space(6.0);
        if matches!(self.tool, Tool::Pencil | Tool::Brush | Tool::Bucket) {
            ui.color_edit_button_srgb(&mut self.color)
                .on_hover_text(texts::PAINT_COLOR);
            let current = self.color;
            for p in palette.iter().filter(|p| **p != current).take(6) {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                ui.painter()
                    .rect_filled(rect, 3.0, Color32::from_rgb(p[0], p[1], p[2]));
                ui.painter().rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(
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
                if resp.on_hover_text(&label).clicked() {
                    self.color = *p;
                }
            }
            ui.add_space(6.0);
        }
        if let Some((size, max)) = self.size_mut() {
            ui.label(RichText::new(texts::PAINT_SIZE).color(theme::TEXT_WEAK));
            ui.add(
                egui::DragValue::new(size)
                    .range(1.0..=max)
                    .speed(0.25)
                    .suffix(" px"),
            )
            .on_hover_text(texts::PAINT_SIZE_HINT);
        }
        if matches!(self.tool, Tool::Pencil | Tool::Brush | Tool::Bucket) {
            ui.label(RichText::new(texts::PAINT_OPACITY).color(theme::TEXT_WEAK));
            let mut pct = self.opacity * 100.0;
            if ui
                .add(
                    egui::DragValue::new(&mut pct)
                        .range(1.0..=100.0)
                        .suffix(" %"),
                )
                .changed()
            {
                self.opacity = pct / 100.0;
            }
        }
        if matches!(self.tool, Tool::Pencil | Tool::Brush | Tool::Eraser) {
            ui.checkbox(&mut self.in_piece, texts::PAINT_IN_PIECE)
                .on_hover_text(texts::PAINT_IN_PIECE_HINT);
        }
        if matches!(self.tool, Tool::Lasso | Tool::Wand) {
            if self.tool == Tool::Wand {
                self.bucket_limit(ui, has_wire);
            }
            if self.selection.is_none() {
                ui.label(
                    RichText::new(texts::SEL_NONE)
                        .size(12.0)
                        .color(theme::TEXT_FAINT),
                );
            }
            if self.selection.is_some() {
                ui.color_edit_button_srgb(&mut self.color)
                    .on_hover_text(texts::PAINT_COLOR);
                for (a, label, hint) in [
                    (SelectionAction::Fill, texts::SEL_FILL, texts::SEL_FILL_HINT),
                    (
                        SelectionAction::Erase,
                        texts::SEL_ERASE,
                        texts::SEL_ERASE_HINT,
                    ),
                    (SelectionAction::Copy, texts::SEL_COPY, texts::SEL_COPY_HINT),
                    (
                        SelectionAction::Clear,
                        texts::SEL_CLEAR,
                        texts::SEL_CLEAR_HINT,
                    ),
                ] {
                    if ui.button(label).on_hover_text(hint).clicked() {
                        self.selection_action = Some(a);
                    }
                }
            }
        }
        if self.tool == Tool::Pen {
            ui.label(RichText::new(texts::PEN_LINE).color(theme::TEXT_WEAK));
            ui.color_edit_button_srgb(&mut self.color)
                .on_hover_text(texts::PAINT_COLOR);
            ui.add(
                egui::DragValue::new(&mut self.pen_width)
                    .range(0.0..=512.0)
                    .speed(0.25)
                    .suffix(" px"),
            )
            .on_hover_text(texts::PEN_WIDTH_HINT);
            ui.checkbox(&mut self.pen_fill, texts::PEN_FILL)
                .on_hover_text(texts::PEN_FILL_HINT);
            if self.pen_fill {
                ui.color_edit_button_srgb(&mut self.pen_fill_color);
            }
            ui.checkbox(&mut self.pen_smooth, texts::PEN_SMOOTH)
                .on_hover_text(texts::PEN_SMOOTH_HINT);
        }
        if matches!(self.tool, Tool::Pencil | Tool::Brush) {
            ui.checkbox(&mut self.ruler, texts::PAINT_RULER)
                .on_hover_text(texts::PAINT_RULER_HINT);
        }
        if self.tool == Tool::Annotate {
            ui.checkbox(&mut self.note_freehand, texts::ANNOTATE_FREEHAND)
                .on_hover_text(texts::ANNOTATE_FREEHAND_HINT);
            ui.label(RichText::new(texts::annotations(notes)).color(theme::TEXT_WEAK));
            if notes > 0 {
                if ui.button(texts::ANNOTATION_UNDO).clicked() {
                    self.clear_notes = Some(false);
                }
                if ui.button(texts::ANNOTATIONS_CLEAR).clicked() {
                    self.clear_notes = Some(true);
                }
            }
        }
        if self.tool == Tool::Eraser {
            ui.checkbox(&mut self.eraser_soft, texts::ERASER_SOFT)
                .on_hover_text(texts::ERASER_SOFT_HINT);
        }
        if self.tool == Tool::Bucket {
            self.bucket_limit(ui, has_wire);
            ui.checkbox(&mut self.soft_bucket, texts::BUCKET_SOFT)
                .on_hover_text(texts::BUCKET_SOFT_HINT);
        }
    }
}

/// A tool's icon, drawn in `r`.
fn icon(painter: &egui::Painter, r: Rect, tool: Tool, c: Color32) {
    let s = r.width();
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * s, r.top() + y * s);
    let line = Stroke::new(1.6, c);
    match tool {
        Tool::Select => {
            let pts = vec![
                at(0.22, 0.05),
                at(0.22, 0.85),
                at(0.42, 0.66),
                at(0.56, 0.96),
                at(0.68, 0.90),
                at(0.55, 0.61),
                at(0.82, 0.61),
            ];
            painter.add(Shape::convex_polygon(
                pts.clone(),
                Color32::TRANSPARENT,
                line,
            ));
            painter.add(Shape::closed_line(pts, line));
        }
        Tool::Pencil => {
            // Body from the top right to the tip at the bottom left.
            let body = vec![
                at(0.70, 0.05),
                at(0.95, 0.30),
                at(0.32, 0.93),
                at(0.07, 0.68),
            ];
            painter.add(Shape::closed_line(body, line));
            painter.add(Shape::convex_polygon(
                vec![at(0.07, 0.68), at(0.32, 0.93), at(0.02, 0.98)],
                c,
                Stroke::NONE,
            ));
            painter.line_segment([at(0.58, 0.17), at(0.83, 0.42)], line);
        }
        Tool::Brush => {
            painter.line_segment([at(0.95, 0.05), at(0.48, 0.52)], Stroke::new(2.2, c));
            painter.add(Shape::convex_polygon(
                vec![
                    at(0.42, 0.46),
                    at(0.54, 0.58),
                    at(0.40, 0.80),
                    at(0.10, 0.95),
                    at(0.20, 0.62),
                ],
                c,
                Stroke::NONE,
            ));
        }
        Tool::Eraser => {
            let body = vec![
                at(0.55, 0.08),
                at(0.95, 0.48),
                at(0.48, 0.95),
                at(0.08, 0.55),
            ];
            painter.add(Shape::closed_line(body, line));
            painter.add(Shape::convex_polygon(
                vec![
                    at(0.30, 0.33),
                    at(0.70, 0.73),
                    at(0.48, 0.95),
                    at(0.08, 0.55),
                ],
                c,
                Stroke::NONE,
            ));
        }
        Tool::Bucket => {
            // A tipped can and a drop.
            let can = vec![
                at(0.40, 0.10),
                at(0.78, 0.48),
                at(0.45, 0.82),
                at(0.07, 0.44),
            ];
            painter.add(Shape::closed_line(can, line));
            painter.line_segment([at(0.07, 0.44), at(0.78, 0.48)], line);
            painter.circle_filled(at(0.86, 0.80), s * 0.10, c);
            painter.add(Shape::convex_polygon(
                vec![at(0.86, 0.56), at(0.94, 0.76), at(0.78, 0.76)],
                c,
                Stroke::NONE,
            ));
        }
        Tool::Annotate => {
            // A squiggle and a speech mark: a note for Claude.
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    at(
                        0.05 + 0.9 * t,
                        0.70 - 0.16 * (t * std::f32::consts::TAU).sin(),
                    )
                })
                .collect();
            painter.add(Shape::line(pts, Stroke::new(2.0, c)));
            painter.add(Shape::convex_polygon(
                vec![
                    at(0.55, 0.05),
                    at(0.95, 0.05),
                    at(0.95, 0.32),
                    at(0.72, 0.32),
                    at(0.62, 0.42),
                    at(0.62, 0.32),
                    at(0.55, 0.32),
                ],
                Color32::TRANSPARENT,
                line,
            ));
            painter.add(Shape::closed_line(
                vec![
                    at(0.55, 0.05),
                    at(0.95, 0.05),
                    at(0.95, 0.32),
                    at(0.72, 0.32),
                    at(0.62, 0.42),
                    at(0.62, 0.32),
                    at(0.55, 0.32),
                ],
                Stroke::new(1.4, c),
            ));
        }
        Tool::Lasso => {
            // A loop with its tail.
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = i as f32 / 20.0 * std::f32::consts::TAU;
                    at(0.55 + 0.38 * a.cos(), 0.38 + 0.26 * a.sin())
                })
                .collect();
            painter.add(Shape::line(pts, Stroke::new(1.6, c)));
            painter.add(Shape::line(
                vec![at(0.3, 0.58), at(0.22, 0.78), at(0.32, 0.95)],
                Stroke::new(1.6, c),
            ));
        }
        Tool::Wand => {
            painter.line_segment([at(0.08, 0.92), at(0.6, 0.4)], Stroke::new(2.2, c));
            // A star at its tip.
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4 * 2.0 + 0.4;
                let (sn, cs) = a.sin_cos();
                painter.line_segment(
                    [
                        at(0.74 - 0.2 * cs, 0.26 - 0.2 * sn),
                        at(0.74 + 0.2 * cs, 0.26 + 0.2 * sn),
                    ],
                    Stroke::new(1.4, c),
                );
            }
        }
        Tool::Pen => {
            // A nib.
            let nib = vec![
                at(0.5, 0.05),
                at(0.82, 0.45),
                at(0.62, 0.95),
                at(0.38, 0.95),
                at(0.18, 0.45),
            ];
            painter.add(Shape::closed_line(nib, line));
            painter.line_segment([at(0.5, 0.42), at(0.5, 0.95)], line);
            painter.circle_stroke(at(0.5, 0.42), s * 0.07, line);
        }
        Tool::Picker => {
            painter.line_segment([at(0.08, 0.92), at(0.62, 0.38)], Stroke::new(2.0, c));
            painter.circle_filled(at(0.08, 0.92), s * 0.06, c);
            painter.add(Shape::convex_polygon(
                vec![
                    at(0.52, 0.30),
                    at(0.70, 0.48),
                    at(0.62, 0.56),
                    at(0.44, 0.38),
                ],
                c,
                Stroke::NONE,
            ));
            painter.circle_filled(at(0.78, 0.22), s * 0.17, c);
        }
    }
}

/// `p` with the line from `from` turned to the nearest 15° (Shift held).
pub fn snap(from: [f32; 2], p: [f32; 2]) -> [f32; 2] {
    let (dx, dy) = (p[0] - from[0], p[1] - from[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return p;
    }
    let step = 15f32.to_radians();
    let a = (dy.atan2(dx) / step).round() * step;
    [from[0] + len * a.cos(), from[1] + len * a.sin()]
}
