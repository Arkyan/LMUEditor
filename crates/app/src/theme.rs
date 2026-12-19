//! Look of the interface: design tokens (colours, type, spacing), fonts (Segoe UI and Consolas
//! from Windows, the bundled Phosphor icons) and the egui style built from them.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Vec2,
};

// ---- Colours: warm greys and one warm accent, the orange of a racing livery, for what is
// selected and the main action. Amber is kept for pins, magenta for the strokes drawn for
// Claude, a few soft tints tell the kinds of layers apart.
/// Canvas behind the texture.
pub const BG: Color32 = Color32::from_rgb(0x17, 0x16, 0x15);
/// Panels and bars.
pub const PANEL: Color32 = Color32::from_rgb(0x26, 0x24, 0x22);
/// Fields and wells, darker than the panel.
pub const WELL: Color32 = Color32::from_rgb(0x1b, 0x1a, 0x18);
/// Raised controls: buttons, hovered rows.
pub const SURFACE: Color32 = Color32::from_rgb(0x34, 0x31, 0x2e);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x44, 0x40, 0x3c);
/// Hairlines between regions.
pub const BORDER: Color32 = Color32::from_rgb(0x3c, 0x39, 0x35);
pub const TEXT: Color32 = Color32::from_rgb(0xec, 0xe7, 0xe0);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0xad, 0xa6, 0x9c);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x7a, 0x74, 0x6c);
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0x8a, 0x3c);
/// The main action's fill.
pub const ACCENT_FILL: Color32 = Color32::from_rgb(0xff, 0x7a, 0x26);
/// Text and icons on the accent.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x1c, 0x12, 0x0a);
/// Accent tint for selected rows and active toggles.
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x4b, 0x30, 0x1c);
pub const DANGER: Color32 = Color32::from_rgb(0xf0, 0x5d, 0x52);
pub const OK: Color32 = Color32::from_rgb(0x4c, 0xc3, 0x86);
/// Pins on the texture.
pub const PIN: Color32 = Color32::from_rgb(0xff, 0xc4, 0x2e);
/// The user's strokes for Claude.
pub const NOTE: Color32 = Color32::from_rgb(0xff, 0x28, 0xc8);
/// A remark of the review, on the plan and in its list.
pub const REMARK: Color32 = Color32::from_rgb(0x4d, 0xc4, 0xff);
/// Tints of the layer kinds in the list.
pub const TINT_IMAGE: Color32 = Color32::from_rgb(0x6f, 0xcf, 0x97);
pub const TINT_TEXT: Color32 = Color32::from_rgb(0x6c, 0xb2, 0xff);
pub const TINT_PATH: Color32 = Color32::from_rgb(0xb9, 0x9a, 0xff);
pub const TINT_BORDER: Color32 = Color32::from_rgb(0x55, 0xd6, 0xc8);

/// Selected piece, as RGB for its highlight texture.
pub const SELECTION_RGB: [u8; 3] = [0xff, 0x8a, 0x3c];

pub const RADIUS: u8 = 5;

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

/// Glyphs of the Phosphor icon font (regular), bundled with the editor: the same icons on
/// every machine.
pub mod icon {
    pub const EYE: char = '\u{E220}';
    pub const EYE_OFF: char = '\u{E224}';
    pub const CHEVRON_RIGHT: char = '\u{E13A}';
    pub const CHEVRON_DOWN: char = '\u{E136}';
    pub const FOLDER: char = '\u{E24A}';
    pub const FOLDER_OPEN: char = '\u{E256}';
    pub const NEW_FOLDER: char = '\u{E258}';
    pub const IMAGE: char = '\u{E2CA}';
    pub const ADJUST: char = '\u{E434}';
    pub const LAYERS: char = '\u{E466}';
    pub const PIN: char = '\u{E316}';
    pub const SEARCH: char = '\u{E30C}';
    pub const SETTINGS: char = '\u{E270}';
    pub const DELETE: char = '\u{E4A6}';
    pub const CLOSE: char = '\u{E4F6}';
    pub const PLUS: char = '\u{E3D4}';
    pub const FIT: char = '\u{E1D0}';
    pub const WARNING: char = '\u{E4E0}';
    pub const OPEN_FILE: char = '\u{E256}';
    pub const CAR: char = '\u{E112}';
    pub const TARGET: char = '\u{E1D6}';
    pub const BRUSH: char = '\u{E6F0}';
    pub const HOME: char = '\u{E2C2}';
    pub const MORE: char = '\u{E1FE}';
    pub const RENAME: char = '\u{E3B4}';
    pub const COPY: char = '\u{E1CA}';
    pub const CHECK: char = '\u{E182}';
    pub const FILL: char = '\u{E392}';
    pub const FONT: char = '\u{E48A}';
    pub const UP: char = '\u{E08E}';
    pub const UNDO: char = '\u{E08A}';
    pub const HISTORY: char = '\u{E1A0}';
    pub const REDO: char = '\u{E08C}';
    pub const GAME: char = '\u{EA38}';
    pub const CHAT: char = '\u{E168}';
    pub const ATTACH: char = '\u{E39A}';
    pub const ERASER: char = '\u{E21E}';
    pub const PATH: char = '\u{EB00}';
    pub const ZONE: char = '\u{E3F0}';
    pub const BORDER: char = '\u{E3F2}';
    pub const ELLIPSE: char = '\u{E18A}';
    pub const BAND: char = '\u{E5A2}';
    pub const GROW: char = '\u{E0A6}';
    // The tools.
    pub const CURSOR: char = '\u{E1DC}';
    pub const PENCIL: char = '\u{E3AE}';
    pub const BUCKET: char = '\u{E392}';
    pub const PICKER: char = '\u{E568}';
    pub const LASSO: char = '\u{EDC6}';
    pub const WAND: char = '\u{E6B6}';
    pub const PEN: char = '\u{E3AC}';
    pub const ANNOTATE: char = '\u{E17A}';
    pub const ACROSS: char = '\u{EB06}';
    pub const DOWN: char = '\u{EB04}';
    pub const ZOOM_IN: char = '\u{E310}';
    pub const ZOOM_OUT: char = '\u{E30E}';
    pub const SEND: char = '\u{E396}';
    pub const ROTATE_LEFT: char = '\u{E038}';
    pub const ROTATE_RIGHT: char = '\u{E036}';
    pub const CORNERS: char = '\u{EBE6}';
    pub const SWATCHES: char = '\u{E5B8}';
    pub const IDEA: char = '\u{E2DC}';
    pub const REVIEW: char = '\u{EBE0}';
    pub const DONE: char = '\u{E184}';
    pub const STAR: char = '\u{E46A}';
    pub const MOON: char = '\u{E330}';
    pub const SPONSOR: char = '\u{E582}';
    pub const QUICK: char = '\u{E2DE}';
}

/// The app's logo, 256 px (drawn from `assets/logo.svg`).
const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

fn logo_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(LOGO_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

/// The window's icon (title bar, task bar).
pub fn window_icon() -> egui::IconData {
    match logo_rgba() {
        Some((rgba, width, height)) => egui::IconData {
            rgba,
            width,
            height,
        },
        None => egui::IconData::default(),
    }
}

/// Paints the logo in `rect` (its texture is made once).
pub fn paint_logo(ui: &egui::Ui, rect: egui::Rect) {
    let id = egui::Id::unique("app-logo");
    let ctx = ui.ctx();
    let tex: Option<egui::TextureHandle> = ctx.data(|d| d.get_temp(id));
    let tex = match tex {
        Some(t) => t,
        None => {
            let Some((rgba, w, h)) = logo_rgba() else {
                return;
            };
            let t = ctx.load_texture(
                "app-logo",
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba),
                egui::TextureOptions::LINEAR,
            );
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    ui.painter().image(
        tex.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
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
    // The icons: bundled, the same everywhere.
    fonts.font_data.insert(
        "phosphor".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/Phosphor.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Name(ICONS.into()))
        .or_default()
        .insert(0, "phosphor".into());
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
            (TextStyle::Small, body(11.0)),
            (TextStyle::Body, body(12.5)),
            (TextStyle::Button, body(12.5)),
            (TextStyle::Heading, semibold(14.0)),
            (TextStyle::Monospace, mono(12.0)),
        ]
        .into();

        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(6.0, 5.0);
        s.button_padding = Vec2::new(9.0, 4.0);
        s.interact_size = Vec2::new(24.0, 24.0);
        s.window_margin = Margin::same(20);
        s.menu_margin = Margin::same(4);
        s.indent = 16.0;
        s.scroll = egui::style::ScrollStyle::thin();

        // Names of icon buttons show quickly.
        style.interaction.tooltip_delay = 0.25;

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(9);
        v.menu_corner_radius = CornerRadius::same(7);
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
        v.selection.bg_fill = ACCENT_BG;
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
        w.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x4a, 0x46, 0x41));
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = SURFACE_HI;
        w.hovered.weak_bg_fill = SURFACE_HI;
        w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x66, 0x60, 0x58));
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

/// Frame of floating surfaces (popups, tooltips, modals).
pub fn popup_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .shadow(Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(150),
        })
}
