//! Small custom-painted widgets shared by the panels: icon buttons, toggles, tabs, tags,
//! section headers and property rows. One look, defined once.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Response, RichText, Role, Sense, Stroke, Vec2,
    WidgetInfo,
};

use crate::theme;

const CONTROL_H: f32 = 26.0;

/// Icon as text (for labels).
pub fn icon(c: char, size: f32, color: Color32) -> RichText {
    RichText::new(c.to_string())
        .font(theme::icons(size))
        .color(color)
}

/// Square icon button with a hover background.
pub fn icon_button(ui: &mut egui::Ui, c: char, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(CONTROL_H), Sense::click());
    let enabled = ui.is_enabled();
    if resp.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    let color = if !enabled {
        theme::TEXT_FAINT
    } else if resp.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_WEAK
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        c,
        theme::icons(15.0),
        color,
    );
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tooltip));
    resp.on_hover_text(tooltip)
}

/// Width of a labelled toggle.
pub fn toggle_width(painter: &egui::Painter, label: &str) -> f32 {
    let galley = painter.layout_no_wrap(label.to_owned(), theme::body(12.5), theme::TEXT);
    10.0 + 16.0 + 7.0 + galley.size().x + 12.0
}

/// One line of text, cut with an ellipsis at `max_width`.
pub fn elided(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
    painter.layout_job(job)
}

/// Toggle with an icon and a label (toolbar): tinted when on.
pub fn toggle(ui: &mut egui::Ui, c: char, label: &str, on: &mut bool, tooltip: &str) -> Response {
    let enabled = ui.is_enabled();
    // No label: a square icon toggle (narrow toolbar).
    let compact = label.is_empty();
    let w = if compact {
        CONTROL_H
    } else {
        toggle_width(ui.painter(), label)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_H), Sense::click());
    if resp.clicked() && enabled {
        *on = !*on;
    }
    let (state, name) = (*on, if compact { tooltip } else { label });
    resp.widget_info(|| WidgetInfo::selected(Role::Button, enabled, state, name));
    let (fill, fg) = match (*on, resp.hovered() && enabled, enabled) {
        (_, _, false) => (Color32::TRANSPARENT, theme::TEXT_FAINT),
        (true, _, _) => (theme::ACCENT_BG, theme::ACCENT),
        (false, true, _) => (theme::SURFACE, theme::TEXT),
        (false, false, _) => (Color32::TRANSPARENT, theme::TEXT_WEAK),
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS, fill);
    if compact {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            c,
            theme::icons(15.0),
            fg,
        );
        return resp.on_hover_text(tooltip);
    }
    p.text(
        egui::pos2(rect.left() + 10.0 + 8.0, rect.center().y),
        Align2::CENTER_CENTER,
        c,
        theme::icons(15.0),
        fg,
    );
    let text_color = if *on && enabled { theme::TEXT } else { fg };
    p.text(
        egui::pos2(rect.left() + 10.0 + 16.0 + 7.0, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        label,
        theme::body(12.5),
        text_color,
    );
    resp.on_hover_text(tooltip)
}

/// A button's box: icon, label.
fn button_box(
    ui: &mut egui::Ui,
    c: Option<char>,
    label: &str,
    font: egui::FontId,
) -> (Rect, Response, f32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::TEXT);
    let icon_w = if c.is_some() { 14.0 + 6.0 } else { 0.0 };
    let w = 10.0 + icon_w + galley.size().x + 10.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_H), Sense::click());
    (rect, resp, icon_w)
}

fn button_content(
    p: &egui::Painter,
    rect: Rect,
    c: Option<char>,
    label: &str,
    font: egui::FontId,
    fg: Color32,
    icon_w: f32,
) {
    let mut x = rect.left() + 10.0;
    if let Some(c) = c {
        p.text(
            egui::pos2(x + 7.0, rect.center().y),
            Align2::CENTER_CENTER,
            c,
            theme::icons(14.0),
            fg,
        );
        x += icon_w;
    }
    p.text(
        egui::pos2(x, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
}

/// Button with an optional icon. `primary`: the main action of its place, filled with the
/// accent colour; the others are quiet, with a hairline.
pub fn button(ui: &mut egui::Ui, c: Option<char>, label: &str, primary: bool) -> Response {
    let enabled = ui.is_enabled();
    let font = if primary {
        theme::semibold(12.5)
    } else {
        theme::body(12.5)
    };
    let (rect, resp, icon_w) = button_box(ui, c, label, font.clone());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let hovered = resp.hovered() && enabled;
    let (fill, fg, line) = match (primary, hovered, enabled) {
        (_, _, false) => (theme::PANEL, theme::TEXT_FAINT, theme::BORDER),
        (true, false, _) => (theme::ACCENT_FILL, theme::ON_ACCENT, theme::ACCENT_FILL),
        (true, true, _) => (theme::ACCENT, theme::ON_ACCENT, theme::ACCENT),
        (false, false, _) => (
            theme::SURFACE,
            theme::TEXT,
            Color32::from_rgb(0x4a, 0x46, 0x41),
        ),
        (false, true, _) => (
            theme::SURFACE_HI,
            theme::TEXT,
            Color32::from_rgb(0x66, 0x60, 0x58),
        ),
    };
    let p = ui.painter();
    p.rect(
        rect,
        theme::RADIUS,
        fill,
        Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
    button_content(p, rect, c, label, font, fg, icon_w);
    resp
}

/// Button of a destructive action: red label, red fill when hovered.
pub fn danger_button(ui: &mut egui::Ui, c: Option<char>, label: &str) -> Response {
    let font = theme::body(12.5);
    let (rect, resp, icon_w) = button_box(ui, c, label, font.clone());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let (fill, fg, line) = if resp.hovered() {
        (theme::DANGER, Color32::WHITE, theme::DANGER)
    } else {
        (
            theme::SURFACE,
            theme::DANGER,
            Color32::from_rgb(0x4a, 0x46, 0x41),
        )
    };
    let p = ui.painter();
    p.rect(
        rect,
        theme::RADIUS,
        fill,
        Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
    button_content(p, rect, c, label, font, fg, icon_w);
    resp
}

/// One tab of a [`tab_bar`].
pub struct Tab<'a> {
    pub label: &'a str,
    /// A number shown with the tab (how many pins).
    pub count: Option<usize>,
}

/// A row of tabs over the whole width: names only, the selected one underlined. They share
/// the width by their length; when they do not fit, they are squeezed (and cut) evenly. Returns
/// the tab clicked.
pub fn tab_bar(ui: &mut egui::Ui, tabs: &[Tab], selected: usize) -> Option<usize> {
    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let id = ui.scope_id().with("tab-bar");
    let text = |t: &Tab| match t.count {
        Some(n) => format!("{} {n}", t.label),
        None => t.label.to_owned(),
    };
    let natural: Vec<f32> = tabs
        .iter()
        .map(|t| {
            ui.painter()
                .layout_no_wrap(text(t), theme::semibold(12.5), theme::TEXT)
                .size()
                .x
        })
        .collect();
    let total: f32 = natural.iter().sum();
    // The room left goes around the names, evenly; none left: the names are squeezed.
    let pad = ((bar.width() - total) / (2.0 * tabs.len().max(1) as f32)).clamp(0.0, 14.0);
    let squeeze = (bar.width() / (total + 2.0 * pad * tabs.len() as f32)).min(1.0);
    let p = ui.painter().clone();
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    let mut clicked = None;
    let mut x = bar.left();
    for (i, (t, w)) in tabs.iter().zip(&natural).enumerate() {
        let w = (w + 2.0 * pad) * squeeze;
        let rect = Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(w, bar.height()));
        x += w;
        let is_selected = i == selected;
        let resp = ui.interact(rect, id.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, is_selected, t.label));
        let fg = if is_selected || resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_WEAK
        };
        let font = if is_selected {
            theme::semibold(12.5)
        } else {
            theme::body(12.5)
        };
        let galley = elided(&p, t.label, font, fg, w - 2.0);
        let count = t
            .count
            .map(|n| p.layout_no_wrap(n.to_string(), theme::body(11.0), theme::TEXT_FAINT));
        let cw = count.as_ref().map_or(0.0, |c| c.size().x + 4.0);
        let cx = (rect.center().x - (galley.size().x + cw) / 2.0).max(rect.left());
        p.galley(
            egui::pos2(cx, rect.center().y - galley.size().y / 2.0 - 0.5),
            galley.clone(),
            fg,
        );
        if let Some(c) = count {
            p.galley(
                egui::pos2(
                    cx + galley.size().x + 4.0,
                    rect.center().y - c.size().y / 2.0,
                ),
                c,
                theme::TEXT_FAINT,
            );
        }
        if is_selected {
            let line = Rect::from_min_max(
                egui::pos2(rect.left() + pad * squeeze, rect.bottom() - 2.0),
                egui::pos2(rect.right() - pad * squeeze, rect.bottom()),
            );
            p.rect_filled(line, CornerRadius::ZERO, theme::ACCENT);
        }
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A section's title in a panel: small capitals over a hairline.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    // A tick of the accent, then the title.
    ui.painter().rect_filled(
        Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - 5.0),
            Vec2::new(3.0, 10.0),
        ),
        1.5,
        theme::ACCENT,
    );
    ui.painter().text(
        rect.left_center() + Vec2::new(9.0, 0.0),
        Align2::LEFT_CENTER,
        title.to_uppercase(),
        theme::semibold(10.5),
        theme::TEXT_WEAK,
    );
    ui.add_space(1.0);
}

/// Paints a tag in a given rectangle (for custom rows).
pub fn paint_tag(painter: &egui::Painter, rect: Rect, text: &str, color: Color32) {
    painter.rect_filled(rect, 4.0, theme::SURFACE);
    painter.text(
        rect.center() - Vec2::new(0.0, 0.5),
        Align2::CENTER_CENTER,
        text,
        theme::body(11.0),
        color,
    );
}

/// Width a tag needs.
pub fn tag_width(painter: &egui::Painter, text: &str) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), theme::body(11.0), theme::TEXT)
        .size()
        .x
        + 12.0
}

/// Hairline across the panel.
pub fn separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::BORDER);
}

/// "Label    value" row with a fixed label column; long values are cut, never wrapped.
pub fn prop(ui: &mut egui::Ui, label: &str, value: RichText) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(96.0, 20.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            theme::body(12.5),
            theme::TEXT_WEAK,
        );
        ui.add(egui::Label::new(value).truncate());
    });
}

/// Search field: a well with a magnifier, the text and a clear button.
pub fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS),
        theme::WELL,
        Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 17.0, rect.center().y),
        Align2::CENTER_CENTER,
        theme::icon::SEARCH,
        theme::icons(13.0),
        theme::TEXT_FAINT,
    );
    let clear_w = if text.is_empty() { 0.0 } else { 26.0 };
    let field = Rect::from_min_max(
        egui::pos2(rect.left() + 32.0, rect.top()),
        egui::pos2(rect.right() - 6.0 - clear_w, rect.bottom()),
    );
    let resp = ui.put(
        field,
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(theme::TEXT_FAINT))
            .frame(egui::Frame::NONE)
            .align(Align2::LEFT_CENTER),
    );
    if !text.is_empty() {
        let r = Rect::from_center_size(
            egui::pos2(rect.right() - 16.0, rect.center().y),
            Vec2::splat(20.0),
        );
        let clear = ui.interact(r, resp.id.with("clear"), Sense::click());
        clear.widget_info(|| WidgetInfo::labeled(Role::Button, true, crate::texts::CLEAR));
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            theme::icon::CLOSE,
            theme::icons(10.0),
            if clear.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_FAINT
            },
        );
        if clear.clicked() {
            text.clear();
        }
    }
    resp
}

/// Row background for list items: accent tint when selected, light when hovered.
pub fn row_background(painter: &egui::Painter, rect: Rect, selected: bool, hovered: bool) {
    if selected {
        painter.rect_filled(rect, theme::RADIUS, theme::ACCENT_BG);
        // A bar of the accent along its left.
        painter.rect_filled(
            Rect::from_min_size(
                rect.min + Vec2::new(0.0, 4.0),
                Vec2::new(3.0, rect.height() - 8.0),
            ),
            1.5,
            theme::ACCENT,
        );
    } else if hovered {
        painter.rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
}
