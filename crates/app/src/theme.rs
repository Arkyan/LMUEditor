//! Look of the interface: Windows fonts (Segoe UI, Consolas), a dark neutral palette with one
//! amber accent, and small painted icons instead of emoji.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect,
    Shadow, Stroke, TextStyle, Vec2,
};

pub const BG: Color32 = Color32::from_rgb(0x0f, 0x10, 0x12); // viewer background
pub const PANEL: Color32 = Color32::from_rgb(0x17, 0x18, 0x1b);
pub const SURFACE: Color32 = Color32::from_rgb(0x1f, 0x21, 0x25);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x29, 0x2c, 0x31);
pub const BORDER: Color32 = Color32::from_rgb(0x2a, 0x2d, 0x33);
pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe6, 0xe9);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0x8a, 0x90, 0x99);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x5c, 0x61, 0x6a);
pub const ACCENT: Color32 = Color32::from_rgb(0xf2, 0xa9, 0x3b);
pub const ACCENT_BG: Color32 = Color32::from_rgba_premultiplied(0x3a, 0x29, 0x0e, 0xff);
pub const DANGER: Color32 = Color32::from_rgb(0xe5, 0x5d, 0x50);

pub const SEMIBOLD: &str = "semibold";

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Installs fonts and style. Missing Windows fonts fall back to egui's own.
pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let load = |file: &str| std::fs::read(format!("C:/Windows/Fonts/{file}")).ok();
    let mut add = |name: &str, file: &str, family: FontFamily, first: bool| {
        if let Some(bytes) = load(file) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            let list = fonts.families.entry(family).or_default();
            if first {
                list.insert(0, name.into());
            } else {
                list.push(name.into());
            }
        }
    };
    add("segoe", "segoeui.ttf", FontFamily::Proportional, true);
    add("consolas", "consola.ttf", FontFamily::Monospace, true);
    add(
        "segoe-symbol",
        "seguisym.ttf",
        FontFamily::Proportional,
        false,
    );
    add(
        "segoe-sb",
        "seguisb.ttf",
        FontFamily::Name(SEMIBOLD.into()),
        true,
    );
    // Fallbacks for the semibold family (glyphs Segoe UI Semibold lacks).
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .entry(FontFamily::Name(SEMIBOLD.into()))
        .or_default()
        .extend(proportional);
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Heading, semibold(15.0)),
            (TextStyle::Monospace, mono(12.5)),
        ]
        .into();

        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(8.0, 6.0);
        s.button_padding = Vec2::new(10.0, 5.0);
        s.interact_size = Vec2::new(24.0, 26.0);
        s.window_margin = Margin::same(16);
        s.menu_margin = Margin::same(6);
        s.indent = 16.0;

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        v.extreme_bg_color = Color32::from_rgb(0x12, 0x13, 0x15);
        v.text_edit_bg_color = Some(Color32::from_rgb(0x12, 0x13, 0x15));
        v.faint_bg_color = SURFACE;
        v.code_bg_color = SURFACE;
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = ACCENT;
        v.error_fg_color = DANGER;
        v.selection.bg_fill = ACCENT_BG;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.striped = false;
        v.indent_has_left_vline = false;

        let r = CornerRadius::same(6);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = PANEL;
        w.noninteractive.weak_bg_fill = PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = SURFACE;
        w.inactive.weak_bg_fill = SURFACE;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = SURFACE_HI;
        w.hovered.weak_bg_fill = SURFACE_HI;
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = SURFACE_HI;
        w.active.weak_bg_fill = SURFACE_HI;
        w.active.bg_stroke = Stroke::new(1.0, ACCENT);
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;
        w.open = w.active;
    });
}

/// Eye icon: open when visible, dimmed and struck through when hidden.
pub fn paint_eye(painter: &egui::Painter, center: Pos2, visible: bool, hovered: bool) {
    let color = match (visible, hovered) {
        (true, _) => TEXT,
        (false, true) => TEXT_WEAK,
        (false, false) => TEXT_FAINT,
    };
    let (w, h) = (7.0, 4.2);
    let n = 16;
    let lid = |sign: f32| -> Vec<Pos2> {
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32 * std::f32::consts::PI;
                Pos2::new(center.x - w * t.cos(), center.y + sign * h * t.sin())
            })
            .collect()
    };
    let stroke = Stroke::new(1.3, color);
    painter.add(egui::Shape::line(lid(1.0), stroke));
    painter.add(egui::Shape::line(lid(-1.0), stroke));
    if visible {
        painter.circle_filled(center, 2.2, color);
    } else {
        painter.line_segment(
            [center + Vec2::new(-6.0, 5.0), center + Vec2::new(6.0, -5.0)],
            stroke,
        );
    }
}

/// Disclosure chevron, pointing right (closed) or down (open).
pub fn paint_chevron(painter: &egui::Painter, center: Pos2, open: bool, color: Color32) {
    let s = 3.5;
    let pts = if open {
        vec![
            center + Vec2::new(-s, -s * 0.5),
            center + Vec2::new(0.0, s * 0.6),
            center + Vec2::new(s, -s * 0.5),
        ]
    } else {
        vec![
            center + Vec2::new(-s * 0.5, -s),
            center + Vec2::new(s * 0.6, 0.0),
            center + Vec2::new(-s * 0.5, s),
        ]
    };
    painter.add(egui::Shape::line(pts, Stroke::new(1.5, color)));
}

/// Small folder outline for layer groups.
pub fn paint_folder(painter: &egui::Painter, center: Pos2, color: Color32) {
    let body = Rect::from_center_size(center + Vec2::new(0.0, 1.0), Vec2::new(13.0, 9.0));
    let tab = Rect::from_min_size(body.min + Vec2::new(0.0, -2.5), Vec2::new(5.5, 3.0));
    painter.rect_filled(tab, CornerRadius::same(1), color);
    painter.rect_filled(body, CornerRadius::same(2), color);
}

/// Thin frame for cards inside panels.
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}
