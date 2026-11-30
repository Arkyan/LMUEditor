//! Texture viewer: the composite drawn as 512 px GPU tiles, with the mip level picked from the
//! zoom. Wheel = zoom around the cursor, drag = move, double-click or F = fit, 1 = 100 %.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureOptions, Vec2};
use lmueditor_core::compose::{Composite, TILE};

use crate::theme;

const MAX_ZOOM: f32 = 64.0; // screen pixels per texel
const TEX_OPTIONS: TextureOptions = TextureOptions {
    magnification: egui::TextureFilter::Nearest, // crisp pixels when zoomed in
    minification: egui::TextureFilter::Linear,
    wrap_mode: egui::TextureWrapMode::ClampToEdge,
    mipmap_mode: None,
};

#[derive(Default)]
pub struct Viewer {
    size: u32,
    /// `tiles[level][ty * n + tx]`
    tiles: Vec<Vec<Option<egui::TextureHandle>>>,
    /// Texture coordinate at the centre of the view.
    center: Vec2,
    /// Points per texel (0 = not placed yet: fit on next frame).
    zoom: f32,
    /// Texel under the cursor.
    pub hover: Option<(u32, u32)>,
    /// Size of the view when it was last fitted, while the user has not zoomed or moved:
    /// the view re-fits when the window is resized.
    fitted_to: Option<Vec2>,
}

/// What the view shows, for the status bar.
pub struct ViewInfo {
    /// Physical screen pixels per texel.
    pub pixel_zoom: f32,
}

impl Viewer {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Uploads every tile of a new composite and resets the view.
    pub fn load(&mut self, ctx: &egui::Context, c: &Composite) {
        self.size = c.size;
        self.tiles = (0..c.levels.len())
            .map(|k| {
                let n = (c.level_size(k) / TILE.min(c.level_size(k))) as usize;
                vec![None; n * n]
            })
            .collect();
        self.update(ctx, c, &c.tiles_in([0, 0, c.size, c.size]));
        self.zoom = 0.0;
    }

    /// Re-uploads the given tiles (after a visibility change).
    pub fn update(&mut self, ctx: &egui::Context, c: &Composite, tiles: &[(usize, u32, u32)]) {
        for &(level, tx, ty) in tiles {
            let (t, bytes) = c.tile(level, tx, ty);
            let image = egui::ColorImage::from_rgba_unmultiplied([t as usize, t as usize], &bytes);
            let n = (c.level_size(level) / t) as usize;
            let slot = &mut self.tiles[level][ty as usize * n + tx as usize];
            match slot {
                Some(h) => h.set(image, TEX_OPTIONS),
                None => {
                    *slot = Some(ctx.load_texture(
                        format!("tile-{level}-{tx}-{ty}"),
                        image,
                        TEX_OPTIONS,
                    ))
                }
            }
        }
    }

    fn fit(&mut self, rect: Rect) {
        self.fitted_to = Some(rect.size());
        let s = self.size as f32;
        self.zoom = (rect.width().min(rect.height()) / s) * 0.96;
        self.center = Vec2::splat(s / 2.0);
    }

    fn to_screen(&self, rect: Rect, tex: Vec2) -> Pos2 {
        rect.center() + (tex - self.center) * self.zoom
    }

    fn to_texture(&self, rect: Rect, screen: Pos2) -> Vec2 {
        self.center + (screen - rect.center()) / self.zoom
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> ViewInfo {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::BG);
        let ppp = ui.ctx().pixels_per_point();
        if self.tiles.is_empty() {
            return ViewInfo { pixel_zoom: 0.0 };
        }
        if self.zoom == 0.0 || self.fitted_to.is_some_and(|s| s != rect.size()) {
            self.fit(rect);
        }
        let fit_zoom = (rect.width().min(rect.height()) / self.size as f32) * 0.96;

        // Zoom around the cursor; drag to move; double-click / F to fit; 1 for 100 %.
        if resp.hovered() {
            let (scroll, cursor) = ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos()));
            if scroll != 0.0
                && let Some(cursor) = cursor
            {
                let before = self.to_texture(rect, cursor);
                let z = (self.zoom * (scroll * 0.0025).exp()).clamp(fit_zoom * 0.5, MAX_ZOOM / ppp);
                self.zoom = z;
                self.center = before - (cursor - rect.center()) / z;
                self.fitted_to = None;
            }
            if ui.input(|i| i.key_pressed(egui::Key::F)) {
                self.fit(rect);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Num1))
                && let Some(cursor) = cursor
            {
                let before = self.to_texture(rect, cursor);
                self.zoom = 1.0 / ppp;
                self.center = before - (cursor - rect.center()) / self.zoom;
                self.fitted_to = None;
            }
        }
        if resp.dragged() && resp.drag_delta() != Vec2::ZERO {
            self.center -= resp.drag_delta() / self.zoom;
            self.fitted_to = None;
        }
        if resp.double_clicked() {
            self.fit(rect);
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        // Mip level: about one texel per physical pixel.
        let pixel_zoom = self.zoom * ppp;
        let level = ((1.0 / pixel_zoom).log2().floor().max(0.0) as usize).min(self.tiles.len() - 1);
        let level_size = (self.size >> level).max(1);
        let t = TILE.min(level_size);
        let n = level_size / t;
        let texels_per_tile = (t << level) as f32;

        // Texture frame and shadow-like border.
        let tex_rect = Rect::from_min_max(
            self.to_screen(rect, Vec2::ZERO),
            self.to_screen(rect, Vec2::splat(self.size as f32)),
        );
        painter.rect_stroke(
            tex_rect.expand(1.0),
            0.0,
            Stroke::new(1.0, theme::BORDER),
            egui::StrokeKind::Outside,
        );
        for ty in 0..n {
            for tx in 0..n {
                let min = Vec2::new(tx as f32, ty as f32) * texels_per_tile;
                let r = Rect::from_min_max(
                    self.to_screen(rect, min),
                    self.to_screen(rect, min + Vec2::splat(texels_per_tile)),
                );
                if !r.intersects(rect) {
                    continue;
                }
                if let Some(h) = &self.tiles[level][(ty * n + tx) as usize] {
                    painter.image(
                        h.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
        }

        // Pixel grid when a texel is big enough to aim at.
        if pixel_zoom >= 16.0 {
            let a = self.to_texture(rect, rect.min);
            let b = self.to_texture(rect, rect.max);
            let stroke = Stroke::new(1.0, Color32::from_black_alpha(60));
            for x in (a.x.floor().max(0.0) as u32)..=(b.x.ceil().min(self.size as f32) as u32) {
                let sx = self.to_screen(rect, Vec2::new(x as f32, 0.0)).x;
                painter.vline(sx, rect.y_range(), stroke);
            }
            for y in (a.y.floor().max(0.0) as u32)..=(b.y.ceil().min(self.size as f32) as u32) {
                let sy = self.to_screen(rect, Vec2::new(0.0, y as f32)).y;
                painter.hline(rect.x_range(), sy, stroke);
            }
        }

        self.hover = resp.hover_pos().and_then(|p| {
            let t = self.to_texture(rect, p);
            (t.x >= 0.0 && t.y >= 0.0 && t.x < self.size as f32 && t.y < self.size as f32)
                .then_some((t.x as u32, t.y as u32))
        });
        // Outline of the texel under the cursor when zoomed in.
        if let Some((x, y)) = self.hover
            && pixel_zoom >= 6.0
        {
            let r = Rect::from_min_max(
                self.to_screen(rect, Vec2::new(x as f32, y as f32)),
                self.to_screen(rect, Vec2::new(x as f32 + 1.0, y as f32 + 1.0)),
            );
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.5, theme::ACCENT),
                egui::StrokeKind::Middle,
            );
        }
        ViewInfo { pixel_zoom }
    }
}
