//! Look of the interface: design tokens (colours, type, spacing), Windows fonts (Segoe UI,
//! Segoe Fluent Icons, Consolas) and the egui style built from them.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Vec2,
};

// ---- Colours: neutral greys, one blue accent. Amber is kept for pins only.
/// Canvas behind the texture.
pub const BG: Color32 = Color32::from_rgb(0x13, 0x14, 0x17);
/// Panels and bars.
pub const PANEL: Color32 = Color32::from_rgb(0x1c, 0x1d, 0x21);
/// Fields and wells, darker than the panel.
pub const WELL: Color32 = Color32::from_rgb(0x15, 0x16, 0x19);
/// Raised controls: buttons, hovered rows.
pub const SURFACE: Color32 = Color32::from_rgb(0x27, 0x29, 0x2e);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x32, 0x35, 0x3c);
/// Hairlines between regions.
pub const BORDER: Color32 = Color32::from_rgb(0x2c, 0x2e, 0x34);
pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xe9, 0xeb);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0xa1, 0xa6, 0xae);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x69, 0x6f, 0x79);
pub const ACCENT: Color32 = Color32::from_rgb(0x5b, 0x9b, 0xff);
/// Accent tint for selected rows and active toggles.
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x1f, 0x30, 0x52);
pub const DANGER: Color32 = Color32::from_rgb(0xf0, 0x63, 0x5a);
pub const OK: Color32 = Color32::from_rgb(0x3e, 0xcf, 0x8e);
/// Pins on the texture.
pub const PIN: Color32 = Color32::from_rgb(0xff, 0xb0, 0x20);
/// The user's strokes for Claude.
pub const NOTE: Color32 = Color32::from_rgb(0xff, 0x28, 0xc8);

/// Selected piece, as RGB for its highlight texture.
pub const SELECTION_RGB: [u8; 3] = [0x5b, 0x9b, 0xff];

pub const RADIUS: u8 = 6;

const SEMIBOLD: &str = "semibold";
const ICONS: &str = "icons";

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

/// Glyphs of Segoe Fluent Icons (same code points in Segoe MDL2 Assets on Windows 10).
pub mod icon {
    pub const EYE: char = '\u{E890}';
    pub const EYE_OFF: char = '\u{ED1A}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FOLDER_OPEN: char = '\u{E838}';
    pub const NEW_FOLDER: char = '\u{E8F4}';
    pub const IMAGE: char = '\u{E8B9}';
    pub const ADJUST: char = '\u{E9E9}';
    pub const LAYERS: char = '\u{E81E}';
    pub const PIN: char = '\u{E718}';
    pub const SEARCH: char = '\u{E721}';
    pub const SETTINGS: char = '\u{E713}';
    pub const DELETE: char = '\u{E74D}';
    pub const CLOSE: char = '\u{E711}';
    pub const PLUS: char = '\u{E710}';
    pub const MINUS: char = '\u{E738}';
    pub const FIT: char = '\u{E9A6}';
    pub const WARNING: char = '\u{E7BA}';
    pub const OPEN_FILE: char = '\u{E8E5}';
    pub const CAR: char = '\u{E804}';
    pub const TARGET: char = '\u{E81D}';
    pub const BRUSH: char = '\u{E771}';
    pub const HOME: char = '\u{E80F}';
    pub const SAVE: char = '\u{E74E}';
    pub const MORE: char = '\u{E712}';
    pub const RENAME: char = '\u{E8AC}';
    pub const COPY: char = '\u{E8C8}';
    pub const CHECK: char = '\u{E73E}';
    pub const FILL: char = '\u{E790}';
    pub const FONT: char = '\u{E8D2}';
    pub const UP: char = '\u{E70E}';
    pub const UNDO: char = '\u{E7A7}';
    /// Segoe "History".
    pub const HISTORY: char = '\u{E81C}';
    pub const REDO: char = '\u{E7A6}';
    pub const GAME: char = '\u{E7FC}';
    pub const CHAT: char = '\u{E8BD}';
    pub const ATTACH: char = '\u{E723}';
    pub const ERASER: char = '\u{E75C}';
    /// Segoe Fluent "Pen".
    pub const PATH: char = '\u{EDC6}';
    pub const ZONE: char = '\u{E739}';
    /// Segoe "SelectAll": a dashed frame.
    pub const BORDER: char = '\u{E8B3}';
    pub const ELLIPSE: char = '\u{EA3A}';
    pub const BAND: char = '\u{F16E}';
    pub const GROW: char = '\u{E740}';
}

/// Installs fonts and style. Missing Windows fonts fall back to egui's own.
pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let load = |file: &str| std::fs::read(format!("C:/Windows/Fonts/{file}")).ok();
    let mut add = |name: &str, files: &[&str], family: FontFamily, first: bool| {
        if let Some(bytes) = files.iter().find_map(|f| load(f)) {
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
    add("segoe", &["segoeui.ttf"], FontFamily::Proportional, true);
    add("consolas", &["consola.ttf"], FontFamily::Monospace, true);
    add(
        "segoe-symbol",
        &["seguisym.ttf"],
        FontFamily::Proportional,
        false,
    );
    add(
        "segoe-sb",
        &["seguisb.ttf", "segoeuib.ttf"],
        FontFamily::Name(SEMIBOLD.into()),
        true,
    );
    add(
        "segoe-icons",
        &["SegoeIcons.ttf", "segmdl2.ttf"],
        FontFamily::Name(ICONS.into()),
        true,
    );
    // Fallbacks, so a missing font never leaves a family empty.
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    for family in [SEMIBOLD, ICONS] {
        fonts
            .families
            .entry(FontFamily::Name(family.into()))
            .or_default()
            .extend(proportional.clone());
    }
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, body(11.5)),
            (TextStyle::Body, body(13.0)),
            (TextStyle::Button, body(13.0)),
            (TextStyle::Heading, semibold(15.0)),
            (TextStyle::Monospace, mono(12.0)),
        ]
        .into();

        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(8.0, 6.0);
        s.button_padding = Vec2::new(12.0, 5.0);
        s.interact_size = Vec2::new(28.0, 28.0);
        s.window_margin = Margin::same(20);
        s.menu_margin = Margin::same(6);
        s.indent = 16.0;
        s.scroll = egui::style::ScrollStyle::thin();

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_shadow = Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(150),
        };
        v.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(130),
        };
        v.extreme_bg_color = WELL;
        v.text_edit_bg_color = Some(WELL);
        v.faint_bg_color = SURFACE;
        v.code_bg_color = SURFACE;
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = PIN;
        v.error_fg_color = DANGER;
        v.selection.bg_fill = Color32::from_rgb(0x2a, 0x45, 0x7a);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.striped = false;
        v.indent_has_left_vline = false;

        let r = CornerRadius::same(RADIUS);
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
        w.active.bg_stroke = Stroke::NONE;
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;
        w.open = w.active;
    });
}

/// Frame of floating surfaces (popups, tooltips, modals).
pub fn popup_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .shadow(Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(150),
        })
}
