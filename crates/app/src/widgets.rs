//! Small custom-painted widgets shared by the panels: icon buttons, toggles, tabs, tags,
//! section headers and property rows. One look, defined once.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Response, RichText, Role, Sense, Stroke, Vec2,
    WidgetInfo,
};

use crate::theme;

const CONTROL_H: f32 = 30.0;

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
        theme::icons(16.0),
        color,
    );
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tooltip));
    resp.on_hover_text(tooltip)
}

/// Width of a labelled toggle.
pub fn toggle_width(painter: &egui::Painter, label: &str) -> f32 {
    let galley = painter.layout_no_wrap(label.to_owned(), theme::body(13.0), theme::TEXT);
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
        theme::body(13.0),
        text_color,
    );
    resp.on_hover_text(tooltip)
}

/// Width of a [`button`].
pub fn button_width(painter: &egui::Painter, icon: bool, label: &str) -> f32 {
    let galley = painter.layout_no_wrap(label.to_owned(), theme::body(13.0), theme::TEXT);
    12.0 + if icon { 16.0 + 7.0 } else { 0.0 } + galley.size().x + 12.0
}

/// Button with an optional icon. `primary` fills it with the accent colour.
pub fn button(ui: &mut egui::Ui, c: Option<char>, label: &str, primary: bool) -> Response {
    let enabled = ui.is_enabled();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::body(13.0), theme::TEXT);
    let icon_w = if c.is_some() { 16.0 + 7.0 } else { 0.0 };
    let w = 12.0 + icon_w + galley.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_H), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let hovered = resp.hovered() && enabled;
    let (fill, fg) = match (primary, hovered, enabled) {
        (_, _, false) => (theme::SURFACE, theme::TEXT_FAINT),
        (true, false, _) => (theme::ACCENT, theme::BG),
        (true, true, _) => (theme::ACCENT.gamma_multiply(1.12), theme::BG),
        (false, false, _) => (theme::SURFACE, theme::TEXT),
        (false, true, _) => (theme::SURFACE_HI, theme::TEXT),
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS, fill);
    let mut x = rect.left() + 12.0;
    if let Some(c) = c {
        p.text(
            egui::pos2(x + 8.0, rect.center().y),
            Align2::CENTER_CENTER,
            c,
            theme::icons(15.0),
            fg,
        );
        x += icon_w;
    }
    let font = if primary {
        theme::semibold(13.0)
    } else {
        theme::body(13.0)
    };
    p.text(
        egui::pos2(x, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    resp
}

/// Button of a destructive action: red label, red tint when hovered.
pub fn danger_button(ui: &mut egui::Ui, c: Option<char>, label: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::body(13.0), theme::TEXT);
    let icon_w = if c.is_some() { 16.0 + 7.0 } else { 0.0 };
    let w = 12.0 + icon_w + galley.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_H), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let (fill, fg) = if resp.hovered() {
        (theme::DANGER, theme::BG)
    } else {
        (theme::SURFACE, theme::DANGER)
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS, fill);
    let mut x = rect.left() + 12.0;
    if let Some(c) = c {
        p.text(
            egui::pos2(x + 8.0, rect.center().y),
            Align2::CENTER_CENTER,
            c,
            theme::icons(15.0),
            fg,
        );
        x += icon_w;
    }
    p.text(
        egui::pos2(x, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        label,
        theme::semibold(13.0),
        fg,
    );
    resp
}

/// One tab of a [`tab_bar`].
pub struct Tab<'a> {
    pub icon: char,
    pub label: &'a str,
    /// A number shown with the tab (how many pins).
    pub count: Option<usize>,
}

/// Width of a tab reduced to its icon.
const TAB_ICON_W: f32 = 42.0;
/// Space on each side of a tab's content.
const TAB_PAD: f32 = 10.0;

/// A row of tabs over the whole width. Each tab shows its name when they all fit; otherwise
/// only the selected one does and the others are reduced to their icon (their name in a
/// tooltip), so names never run into each other. Returns the tab clicked.
pub fn tab_bar(ui: &mut egui::Ui, tabs: &[Tab], selected: usize) -> Option<usize> {
    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
    let id = ui.scope_id().with("tab-bar");
    let label_w = |t: &Tab| {
        ui.painter()
            .layout_no_wrap(t.label.to_owned(), theme::semibold(13.0), theme::TEXT)
            .size()
            .x
    };
    let count_w = |t: &Tab| {
        t.count.map_or(0.0, |n| {
            ui.painter()
                .layout_no_wrap(n.to_string(), theme::body(11.5), theme::TEXT)
                .size()
                .x
                + 14.0
        })
    };
    // Icon, gap, name, and the count in its pill.
    let content = |t: &Tab| {
        16.0 + 7.0
            + label_w(t)
            + if t.count.is_some() {
                6.0 + count_w(t)
            } else {
                0.0
            }
    };
    let natural: Vec<f32> = tabs.iter().map(|t| content(t) + 2.0 * TAB_PAD).collect();
    let all_named = natural.iter().sum::<f32>() <= bar.width();
    let widths: Vec<f32> = if all_named {
        let slack = (bar.width() - natural.iter().sum::<f32>()) / tabs.len().max(1) as f32;
        natural.iter().map(|w| w + slack).collect()
    } else {
        let icons = TAB_ICON_W * tabs.len().saturating_sub(1) as f32;
        (0..tabs.len())
            .map(|i| {
                if i == selected {
                    (bar.width() - icons).max(TAB_ICON_W)
                } else {
                    TAB_ICON_W
                }
            })
            .collect()
    };
    let mut clicked = None;
    let mut x = bar.left();
    for (i, (t, w)) in tabs.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(w, bar.height()));
        x += w;
        let is_selected = i == selected;
        let named = all_named || is_selected;
        let resp = ui.interact(rect, id.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, is_selected, t.label));
        let fg = if is_selected || resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_WEAK
        };
        let p = ui.painter();
        if resp.hovered() && !is_selected {
            p.rect_filled(
                rect.shrink2(Vec2::new(3.0, 5.0)),
                theme::RADIUS,
                theme::SURFACE,
            );
        }
        let icon_color = if is_selected { theme::ACCENT } else { fg };
        if named {
            let font = if is_selected {
                theme::semibold(13.0)
            } else {
                theme::body(13.0)
            };
            let galley = p.layout_no_wrap(t.label.to_owned(), font, fg);
            let total = 16.0
                + 7.0
                + galley.size().x
                + if t.count.is_some() {
                    6.0 + count_w(t)
                } else {
                    0.0
                };
            let mut cx = (rect.center().x - total / 2.0).max(rect.left() + 4.0);
            p.text(
                egui::pos2(cx + 8.0, rect.center().y),
                Align2::CENTER_CENTER,
                t.icon,
                theme::icons(15.0),
                icon_color,
            );
            cx += 16.0 + 7.0;
            p.galley(
                egui::pos2(cx, rect.center().y - galley.size().y / 2.0 - 0.5),
                galley.clone(),
                fg,
            );
            cx += galley.size().x + 6.0;
            if let Some(n) = t.count {
                let pill = Rect::from_min_size(
                    egui::pos2(cx, rect.center().y - 9.0),
                    Vec2::new(count_w(t), 18.0),
                );
                p.rect_filled(pill, 9.0, theme::SURFACE);
                p.text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    n.to_string(),
                    theme::body(11.5),
                    theme::TEXT_WEAK,
                );
            }
        } else {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                t.icon,
                theme::icons(16.0),
                icon_color,
            );
            // The count as a small badge on the icon's corner.
            if let Some(n) = t.count {
                let text = n.to_string();
                let galley = p.layout_no_wrap(text, theme::body(9.5), theme::TEXT);
                let badge = Rect::from_center_size(
                    rect.center() + Vec2::new(10.0, -8.0),
                    Vec2::new((galley.size().x + 7.0).max(14.0), 14.0),
                );
                p.rect_filled(badge, 7.0, theme::SURFACE_HI);
                p.galley(
                    badge.center() - galley.size() / 2.0,
                    galley.clone(),
                    theme::TEXT,
                );
            }
        }
        if is_selected {
            let line = Rect::from_min_max(
                egui::pos2(rect.left() + 8.0, rect.bottom() - 2.0),
                egui::pos2(rect.right() - 8.0, rect.bottom()),
            );
            p.rect_filled(line, CornerRadius::same(1), theme::ACCENT);
        }
        let resp = if named {
            resp
        } else {
            resp.on_hover_text(t.label)
        };
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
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

/// Title of a panel section.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(title)
            .font(theme::semibold(12.5))
            .color(theme::TEXT),
    );
    ui.add_space(4.0);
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
    } else if hovered {
        painter.rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
}
