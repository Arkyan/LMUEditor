//! Texture viewer: the composite drawn as 512 px GPU tiles, with the mip level picked from the
//! zoom, plus overlays (wireframe, materials, piece outlines, pins) and the highlight of the
//! selected piece. The overlay switches live in the app's toolbar.
//! Wheel = zoom around the cursor, drag = move, click = select a piece, right-click = pin,
//! double-click or F = fit, 1 = 100 %, W / M / P / E = overlays.

use std::collections::HashMap;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureOptions, Vec2};
use lmueditor_core::overlays::Overlay;
use lmueditor_core::pyramid::{Pyramid, Rect as TexRect, TILE};

use crate::theme;

const MAX_ZOOM: f32 = 64.0; // screen pixels per texel
const TEX_OPTIONS: TextureOptions = TextureOptions {
    magnification: egui::TextureFilter::Nearest, // crisp pixels when zoomed in
    minification: egui::TextureFilter::Linear,
    wrap_mode: egui::TextureWrapMode::ClampToEdge,
    mipmap_mode: None,
};
/// A piece highlight to show: box, width, height, RGBA.
pub type HighlightItem = ([u32; 4], u32, u32, Vec<u8>);

/// GPU tiles of one pyramid: `tiles[level][ty * n + tx]`.
struct TileSet {
    tiles: Vec<Vec<Option<egui::TextureHandle>>>,
    name: &'static str,
}

impl TileSet {
    fn new(ctx: &egui::Context, p: &Pyramid, name: &'static str) -> Self {
        let mut s = TileSet {
            tiles: (0..p.levels.len())
                .map(|k| {
                    let n = (p.level_size(k) / TILE.min(p.level_size(k))) as usize;
                    vec![None; n * n]
                })
                .collect(),
            name,
        };
        s.upload(ctx, p, &p.all_tiles());
        s
    }

    /// Sends the part of `rect` (level-0 texels) of every level: only the texels that changed,
    /// not whole tiles (a logo being dragged touches a few hundred texels of each).
    fn upload_rect(&mut self, ctx: &egui::Context, p: &Pyramid, rect: TexRect) {
        for level in 0..p.levels.len() {
            let ls = p.level_size(level);
            let t = TILE.min(ls);
            let f = 1u32 << level;
            // Each texel of a level comes from 2^level texels of level 0.
            let [x0, y0, x1, y1] = [
                rect[0] / f,
                rect[1] / f,
                rect[2].div_ceil(f).min(ls),
                rect[3].div_ceil(f).min(ls),
            ];
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let n = (ls / t) as usize;
            for ty in y0 / t..y1.div_ceil(t) {
                for tx in x0 / t..x1.div_ceil(t) {
                    let slot = &mut self.tiles[level][ty as usize * n + tx as usize];
                    let (sx0, sy0) = (x0.max(tx * t), y0.max(ty * t));
                    let (sx1, sy1) = (x1.min((tx + 1) * t), y1.min((ty + 1) * t));
                    let whole =
                        (sx0, sy0, sx1, sy1) == (tx * t, ty * t, (tx + 1) * t, (ty + 1) * t);
                    let Some(h) = slot.as_mut().filter(|_| !whole) else {
                        self.upload(ctx, p, &[(level, tx, ty)]);
                        continue;
                    };
                    let (w, hh) = ((sx1 - sx0) as usize, (sy1 - sy0) as usize);
                    let mut bytes = Vec::with_capacity(w * hh * 4);
                    let src = &p.levels[level];
                    for y in sy0..sy1 {
                        let o = (y as usize * ls as usize + sx0 as usize) * 4;
                        bytes.extend_from_slice(&src[o..o + w * 4]);
                    }
                    let image = egui::ColorImage::from_rgba_unmultiplied([w, hh], &bytes);
                    h.set_partial(
                        [(sx0 - tx * t) as usize, (sy0 - ty * t) as usize],
                        image,
                        TEX_OPTIONS,
                    );
                }
            }
        }
    }

    fn upload(&mut self, ctx: &egui::Context, p: &Pyramid, tiles: &[(usize, u32, u32)]) {
        for &(level, tx, ty) in tiles {
            let (t, bytes) = p.tile(level, tx, ty);
            let image = egui::ColorImage::from_rgba_unmultiplied([t as usize, t as usize], &bytes);
            let n = (p.level_size(level) / t) as usize;
            let slot = &mut self.tiles[level][ty as usize * n + tx as usize];
            match slot {
                Some(h) => h.set(image, TEX_OPTIONS),
                None => {
                    *slot = Some(ctx.load_texture(
                        format!("{}-{level}-{tx}-{ty}", self.name),
                        image,
                        TEX_OPTIONS,
                    ))
                }
            }
        }
    }
}

/// A piece highlight: RGBA over the piece's box.
struct Highlight {
    bbox: [u32; 4],
    texture: egui::TextureHandle,
}

/// Which overlays are on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub wire: bool,
    pub materials: bool,
    pub pieces: bool,
    pub pins: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Shown {
            wire: false,
            materials: false,
            pieces: false,
            pins: true,
        }
    }
}

/// A pin to draw: its tip is on texel (x, y).
pub struct PinMark {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub selected: bool,
}

/// What the user did with pins this frame.
pub enum PinEvent {
    /// Right-click on the texture: new pin there.
    Add(u32, u32),
    /// Click on a pin.
    Clicked(String),
    /// Pin being dragged: its tip is now on this texel.
    Moved(String, u32, u32),
    /// Drag finished.
    Dropped(String),
}

/// Handles around the selected image or text: its centre and size in texels (before
/// rotation), its clockwise rotation in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gizmo {
    pub center: Vec2,
    pub size: Vec2,
    pub rotation: f32,
    /// Handles on the sides too, to stretch it in one direction (a zone).
    pub stretch: bool,
}

/// A drag of the handles. Values are relative to where the drag began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GizmoEvent {
    Begin,
    /// Moved by this many texels.
    Move(Vec2),
    /// Scaled by this factor.
    Scale(f32),
    /// Turned by this many degrees, clockwise.
    Rotate(f32),
    /// Stretched by these factors along its own width and height.
    Stretch(f32, f32),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    Body,
    Corner,
    Rotate,
    /// A side handle: 0 = left / right (width), 1 = top / bottom (height).
    Side(u8),
}

/// Distance of the rotation handle above the box, in points.
const ROTATE_HANDLE: f32 = 26.0;

/// Pin head: a disc this far above the tip.
const PIN_STEM: f32 = 16.0;
const PIN_HEAD: f32 = 8.0;

impl Shown {
    pub fn get(&self, o: Overlay) -> bool {
        match o {
            Overlay::Wire => self.wire,
            Overlay::Materials => self.materials,
            Overlay::Pieces => self.pieces,
        }
    }
}

#[derive(Default)]
pub struct Viewer {
    size: u32,
    base: Option<TileSet>,
    overlays: HashMap<Overlay, TileSet>,
    pub shown: Shown,
    /// Overlays that exist for this template (no wireframe layer: no "Lignes" button).
    pub available: Vec<Overlay>,
    highlights: Vec<Highlight>,
    /// Texture coordinate at the centre of the view.
    center: Vec2,
    /// Points per texel (0 = not placed yet: fit on next frame).
    zoom: f32,
    /// Texel under the cursor.
    pub hover: Option<(u32, u32)>,
    /// Size of the view when it was last fitted, while the user has not zoomed or moved:
    /// the view re-fits when the window is resized.
    fitted_to: Option<Vec2>,
    /// Box to frame on the next frame.
    frame_request: Option<[u32; 4]>,
    /// Pin being dragged, and where the pointer grabbed it relative to its tip.
    dragging_pin: Option<(String, Vec2)>,
    /// Screen rectangle of the view in the last frame (to place popups over pins).
    last_rect: Option<Rect>,
    /// Handles to show this frame (the selected image or text).
    pub gizmo: Option<Gizmo>,
    /// Handle being dragged, where the drag began, and the handles then.
    gizmo_drag: Option<(Grip, Pos2, Gizmo)>,
    /// A drawing tool's cursor (set each frame by the app).
    pub brush: Option<Brush>,
    /// The user's strokes for Claude (id, texture points), shown with the pins.
    pub notes: Vec<(u32, Vec<[f32; 2]>)>,
    /// The one being drawn.
    pub note_live: Option<Vec<[f32; 2]>>,
    /// The remarks of the review: (number, texture point, the one looked at).
    pub remarks: Vec<(u32, [f32; 2], bool)>,
    /// Lines a layer being moved snapped to: (vertical, texel).
    pub guides: Vec<(bool, f32)>,
    /// The points of the selected path (texels), with handles to drag them; `closed`: its
    /// last point joins its first.
    pub path_points: Vec<Vec2>,
    pub path_closed: bool,
    /// The point being dragged.
    path_drag: Option<usize>,
    /// The pen's line being drawn (texels).
    pub pen_live: Option<Vec<[f32; 2]>>,
    /// The lasso being drawn (texels).
    pub lasso_live: Option<Vec<[f32; 2]>>,
    /// What is selected: a tint and a dashed edge, over its box (texels).
    selection: Option<([i32; 4], egui::TextureHandle)>,
    /// The left button is down painting; where it was last.
    painting: Option<Vec2>,
}

/// The cursor of a drawing tool: when the view has one, the left button paints (the view
/// moves with the middle button, or Space and drag).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brush {
    /// Texels across (0: a point, the bucket and the picker).
    pub size: f32,
    /// A disc; else whole texels, a square.
    pub round: bool,
}

/// The left button with a drawing tool, at a point of the texture (texels, fractions kept).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaintEvent {
    Down(Vec2),
    Drag(Vec2),
    Up(Vec2),
}

/// A drag of a point of the selected path, or a point added or removed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathEvent {
    Begin,
    /// Point `i` is now there (texels).
    Move(usize, Vec2),
    /// A point inserted at index `i` (a double-click, or Alt + click, on the line).
    Insert(usize, Vec2),
    /// Point `i` removed (a right-click on it).
    Remove(usize),
    End,
}

/// What happened in the view this frame.
pub struct ViewInfo {
    /// Physical screen pixels per texel.
    pub pixel_zoom: f32,
    /// Texel clicked (a click, not the end of a drag).
    pub clicked: Option<(u32, u32)>,
    pub pin_events: Vec<PinEvent>,
    /// Pin under the pointer.
    pub hovered_pin: Option<String>,
    pub gizmo_events: Vec<GizmoEvent>,
    pub paint: Vec<PaintEvent>,
    pub path_events: Vec<PathEvent>,
}

impl Viewer {
    pub fn is_empty(&self) -> bool {
        self.base.is_none()
    }

    /// New template: uploads the composite, drops overlays and highlights, resets the view.
    pub fn load(&mut self, ctx: &egui::Context, image: &Pyramid) {
        self.size = image.size;
        self.base = Some(TileSet::new(ctx, image, "base"));
        self.overlays.clear();
        self.highlights.clear();
        self.zoom = 0.0;
    }

    /// Re-uploads tiles of the composite (after a visibility change).
    pub fn update(&mut self, ctx: &egui::Context, image: &Pyramid, tiles: &[(usize, u32, u32)]) {
        if let Some(b) = &mut self.base {
            b.upload(ctx, image, tiles);
        }
    }

    /// Sends the texels of `rect` (level 0, and the same area of the smaller levels) again.
    pub fn update_rect(&mut self, ctx: &egui::Context, image: &Pyramid, rect: TexRect) {
        if let Some(b) = &mut self.base {
            b.upload_rect(ctx, image, rect);
        }
    }

    pub fn has_overlay(&self, o: Overlay) -> bool {
        self.overlays.contains_key(&o)
    }

    /// Forgets an overlay: it is rebuilt the next time it is shown (its source changed).
    pub fn drop_overlay(&mut self, o: Overlay) {
        self.overlays.remove(&o);
    }

    pub fn set_overlay(&mut self, ctx: &egui::Context, o: Overlay, p: &Pyramid) {
        let name = match o {
            Overlay::Wire => "wire",
            Overlay::Materials => "materials",
            Overlay::Pieces => "pieces",
        };
        self.overlays.insert(o, TileSet::new(ctx, p, name));
    }

    /// Replaces the highlights: (box, width, height, RGBA).
    pub fn set_highlights(&mut self, ctx: &egui::Context, items: Vec<HighlightItem>) {
        self.highlights = items
            .into_iter()
            .enumerate()
            .map(|(i, (bbox, w, h, rgba))| Highlight {
                bbox,
                texture: ctx.load_texture(
                    format!("highlight-{i}"),
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba),
                    TEX_OPTIONS,
                ),
            })
            .collect();
    }

    /// Shows the selection (`None`: nothing selected).
    pub fn set_selection(&mut self, ctx: &egui::Context, sel: Option<&lmueditor_core::fill::Area>) {
        self.selection = sel.map(|(r, cover)| {
            let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
            let at = |x: i64, y: i64| -> u8 {
                if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                    0
                } else {
                    cover[y as usize * w + x as usize]
                }
            };
            let mut rgba = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let v = cover[y * w + x];
                    if v == 0 {
                        continue;
                    }
                    let (xi, yi) = (x as i64, y as i64);
                    let edge = v < 255
                        || at(xi - 1, yi) == 0
                        || at(xi + 1, yi) == 0
                        || at(xi, yi - 1) == 0
                        || at(xi, yi + 1) == 0;
                    let p = &mut rgba[(y * w + x) * 4..][..4];
                    if edge {
                        // Dashes of black and white along the edge.
                        let c = if ((x + y) / 3) % 2 == 0 { 255 } else { 0 };
                        p.copy_from_slice(&[c, c, c, 255]);
                    } else {
                        p.copy_from_slice(&[91, 155, 255, 46]);
                    }
                }
            }
            let tex = ctx.load_texture(
                "selection",
                egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
                TEX_OPTIONS,
            );
            (*r, tex)
        });
    }

    /// The whole texture in small, the part on screen framed: a click or a drag moves the view
    /// there.
    pub fn navigator(&mut self, ui: &mut egui::Ui) {
        let side = ui.available_width().min(270.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, theme::BG);
        let Some(base) = &self.base else { return };
        // The first level that is one tile.
        let level = (0..base.tiles.len())
            .find(|&k| base.tiles[k].len() == 1)
            .unwrap_or(base.tiles.len() - 1);
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        if let Some(Some(h)) = base.tiles[level].first() {
            p.image(h.id(), rect, uv, Color32::WHITE);
        }
        let k = side / self.size.max(1) as f32;
        if let Some([x0, y0, x1, y1]) = self.visible_texture_rect()
            && (x1 - x0 < self.size || y1 - y0 < self.size)
        {
            let r = Rect::from_min_max(
                rect.min + Vec2::new(x0 as f32, y0 as f32) * k,
                rect.min + Vec2::new(x1 as f32, y1 as f32) * k,
            );
            // What is off screen, dimmed.
            for part in [
                Rect::from_min_max(rect.min, Pos2::new(rect.right(), r.top())),
                Rect::from_min_max(Pos2::new(rect.left(), r.bottom()), rect.max),
                Rect::from_min_max(
                    Pos2::new(rect.left(), r.top()),
                    Pos2::new(r.left(), r.bottom()),
                ),
                Rect::from_min_max(
                    Pos2::new(r.right(), r.top()),
                    Pos2::new(rect.right(), r.bottom()),
                ),
            ] {
                p.rect_filled(part, 0.0, Color32::from_black_alpha(110));
            }
            p.rect_stroke(
                r,
                1.0,
                Stroke::new(1.5, theme::ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        p.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, theme::BORDER),
            egui::StrokeKind::Inside,
        );
        if (resp.clicked() || resp.dragged())
            && let Some(pos) = resp.interact_pointer_pos()
            && self.zoom > 0.0
        {
            let t = (pos - rect.min) / k;
            let s = self.size as f32;
            self.center = Vec2::new(t.x.clamp(0.0, s), t.y.clamp(0.0, s));
            self.fitted_to = None;
        }
        resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    }

    /// Frames a texture box on the next frame.
    pub fn frame(&mut self, bbox: [u32; 4]) {
        self.frame_request = Some(bbox);
    }

    fn fit(&mut self, rect: Rect) {
        self.fitted_to = Some(rect.size());
        let s = self.size as f32;
        self.zoom = (rect.width().min(rect.height()) / s) * 0.94;
        self.center = Vec2::splat(s / 2.0);
    }

    /// Fits the whole texture in the view on the next frame.
    pub fn request_fit(&mut self) {
        self.zoom = 0.0;
    }

    /// Zooms in or out around the centre of the view (toolbar buttons).
    pub fn zoom_by(&mut self, factor: f32) {
        if self.zoom > 0.0 {
            self.zoom = (self.zoom * factor).clamp(0.02, MAX_ZOOM);
            self.fitted_to = None;
        }
    }

    /// Screen position of a texel's centre in the last frame.
    pub fn screen_pos(&self, x: u32, y: u32) -> Pos2 {
        self.to_screen(
            self.last_rect.unwrap_or(Rect::ZERO),
            Vec2::new(x as f32 + 0.5, y as f32 + 0.5),
        )
    }

    /// Texture area visible in the view (x0, y0, x1, y1), clamped to the texture.
    pub fn visible_texture_rect(&self) -> Option<[u32; 4]> {
        let rect = self.last_rect?;
        if self.base.is_none() || self.zoom <= 0.0 {
            return None;
        }
        let a = self.to_texture(rect, rect.min);
        let b = self.to_texture(rect, rect.max);
        let s = self.size as f32;
        let c = |v: f32| v.clamp(0.0, s) as u32;
        Some([c(a.x), c(a.y), c(b.x.ceil()), c(b.y.ceil())])
    }

    /// Frames a point with some room around it.
    pub fn frame_point(&mut self, x: u32, y: u32) {
        let r = 160;
        self.frame([x.saturating_sub(r), y.saturating_sub(r), x + r, y + r]);
    }

    fn to_screen(&self, rect: Rect, tex: Vec2) -> Pos2 {
        rect.center() + (tex - self.center) * self.zoom
    }

    fn to_texture(&self, rect: Rect, screen: Pos2) -> Vec2 {
        self.center + (screen - rect.center()) / self.zoom
    }

    /// Screen corners of the handles' box, the rotation handle, and the box's top middle.
    fn gizmo_points(&self, rect: Rect, g: &Gizmo) -> ([Pos2; 4], Pos2, Pos2) {
        let (s, c) = g.rotation.to_radians().sin_cos();
        let rot = |v: Vec2| Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c);
        let center = self.to_screen(rect, g.center);
        let half = g.size * 0.5 * self.zoom;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(a, b)| center + rot(Vec2::new(a * half.x, b * half.y)));
        let top = center + rot(Vec2::new(0.0, -half.y));
        (corners, top + rot(Vec2::new(0.0, -ROTATE_HANDLE)), top)
    }

    /// Middles of the sides: right, bottom, left, top.
    fn gizmo_sides(&self, rect: Rect, g: &Gizmo) -> [Pos2; 4] {
        let (c, _, _) = self.gizmo_points(rect, g);
        [
            c[1].lerp(c[2], 0.5),
            c[2].lerp(c[3], 0.5),
            c[3].lerp(c[0], 0.5),
            c[0].lerp(c[1], 0.5),
        ]
    }

    fn grip_at(&self, rect: Rect, g: &Gizmo, p: Pos2) -> Option<Grip> {
        let (corners, handle, _) = self.gizmo_points(rect, g);
        if handle.distance(p) <= 9.0 {
            return Some(Grip::Rotate);
        }
        if corners.iter().any(|c| c.distance(p) <= 8.0) {
            return Some(Grip::Corner);
        }
        if g.stretch
            && let Some(i) = self
                .gizmo_sides(rect, g)
                .iter()
                .position(|c| c.distance(p) <= 8.0)
        {
            return Some(Grip::Side((i % 2) as u8));
        }
        let (s, c) = g.rotation.to_radians().sin_cos();
        let d = p - self.to_screen(rect, g.center);
        let local = Vec2::new(d.x * c + d.y * s, -d.x * s + d.y * c);
        let half = g.size * 0.5 * self.zoom;
        (local.x.abs() <= half.x.max(6.0) && local.y.abs() <= half.y.max(6.0)).then_some(Grip::Body)
    }

    fn draw_tiles(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        set: &TileSet,
        level: usize,
        tint: Color32,
    ) {
        let level = level.min(set.tiles.len() - 1);
        let level_size = (self.size >> level).max(1);
        let t = TILE.min(level_size);
        let n = level_size / t;
        let texels_per_tile = (t << level) as f32;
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
                if let Some(h) = &set.tiles[level][(ty * n + tx) as usize] {
                    painter.image(
                        h.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        tint,
                    );
                }
            }
        }
    }

    /// The texture, its overlays, the selected piece, the pixel grid and the texel under the
    /// cursor.
    fn draw_texture(&self, painter: &egui::Painter, rect: Rect, pixel_zoom: f32) {
        // Mip level: about one texel per physical pixel.
        let level = (1.0 / pixel_zoom).log2().floor().max(0.0) as usize;

        let tex_rect = Rect::from_min_max(
            self.to_screen(rect, Vec2::ZERO),
            self.to_screen(rect, Vec2::splat(self.size as f32)),
        );
        for (grow, alpha) in [(6.0, 18), (3.0, 30), (1.0, 50)] {
            painter.rect_filled(tex_rect.expand(grow), 2.0, Color32::from_black_alpha(alpha));
        }
        if let Some(base) = &self.base {
            self.draw_tiles(painter, rect, base, level, Color32::WHITE);
        }
        for o in [Overlay::Materials, Overlay::Wire, Overlay::Pieces] {
            if self.shown.get(o)
                && let Some(set) = self.overlays.get(&o)
            {
                self.draw_tiles(painter, rect, set, level, Color32::WHITE);
            }
        }

        // Selected piece.
        for h in &self.highlights {
            let [x0, y0, x1, y1] = h.bbox;
            let r = Rect::from_min_max(
                self.to_screen(rect, Vec2::new(x0 as f32, y0 as f32)),
                self.to_screen(rect, Vec2::new(x1 as f32, y1 as f32)),
            );
            painter.image(
                h.texture.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if let Some((r, tex)) = &self.selection {
            let s = Rect::from_min_max(
                self.to_screen(rect, Vec2::new(r[0] as f32, r[1] as f32)),
                self.to_screen(rect, Vec2::new(r[2] as f32, r[3] as f32)),
            );
            painter.image(
                tex.id(),
                s,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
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
    }

    /// The user's strokes for Claude: thick, with a dark edge and their number.
    fn draw_notes(&self, painter: &egui::Painter, rect: Rect) {
        let notes = self
            .notes
            .iter()
            .map(|(id, p)| (Some(*id), p))
            .chain(self.note_live.iter().map(|p| (None, p)));
        for (id, pts) in notes {
            let screen: Vec<Pos2> = pts
                .iter()
                .map(|p| self.to_screen(rect, Vec2::new(p[0], p[1])))
                .collect();
            let Some(&first) = screen.first() else {
                continue;
            };
            if screen.len() == 1 {
                painter.circle(first, 4.0, theme::NOTE, Stroke::new(2.0, theme::BG));
            } else {
                painter.add(egui::Shape::line(
                    screen.clone(),
                    Stroke::new(5.0, theme::BG),
                ));
                painter.add(egui::Shape::line(screen, Stroke::new(3.0, theme::NOTE)));
            }
            if let Some(id) = id {
                let galley =
                    painter.layout_no_wrap(format!("T{id}"), theme::semibold(11.0), theme::BG);
                let pill = Rect::from_center_size(
                    first - Vec2::new(0.0, 14.0),
                    galley.size() + Vec2::new(8.0, 3.0),
                );
                painter.rect_filled(pill, 4.0, theme::NOTE);
                painter.galley(pill.min + Vec2::new(4.0, 1.5), galley, theme::BG);
            }
        }
    }

    /// The review's remarks: a numbered disc where each one is, ringed when looked at.
    fn draw_remarks(&self, painter: &egui::Painter, rect: Rect) {
        for (id, at, selected) in &self.remarks {
            let c = self.to_screen(rect, Vec2::new(at[0], at[1]));
            if !rect.expand(20.0).contains(c) {
                continue;
            }
            if *selected {
                painter.circle_stroke(c, 15.0, Stroke::new(2.0, theme::REMARK));
            }
            painter.circle(c, 11.0, theme::REMARK, Stroke::new(2.0, theme::BG));
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                id,
                theme::semibold(11.5),
                theme::BG,
            );
        }
    }

    /// The remark under a point of the screen, if any.
    pub fn remark_at(&self, screen: Pos2) -> Option<u32> {
        let rect = self.last_rect?;
        self.remarks
            .iter()
            .rev()
            .find(|(_, at, _)| {
                self.to_screen(rect, Vec2::new(at[0], at[1]))
                    .distance(screen)
                    <= 13.0
            })
            .map(|r| r.0)
    }

    fn draw_pins(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        pins: &[PinMark],
        pin_under: Option<&str>,
    ) {
        self.draw_remarks(painter, rect);
        if self.shown.pins {
            self.draw_notes(painter, rect);
            for p in pins {
                let tip = self.to_screen(rect, Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5));
                if !rect.expand(40.0).contains(tip) {
                    continue;
                }
                let head = tip - Vec2::new(0.0, PIN_STEM);
                let hot = p.selected || pin_under == Some(p.id.as_str());
                let r = if hot { PIN_HEAD + 1.5 } else { PIN_HEAD };
                painter.line_segment([head, tip], Stroke::new(2.0, theme::BG));
                painter.line_segment([head, tip], Stroke::new(1.2, theme::TEXT));
                painter.circle_filled(tip, 2.0, theme::TEXT);
                painter.circle(head, r, theme::PIN, Stroke::new(2.0, theme::BG));
                if p.selected {
                    painter.circle_stroke(head, r + 3.0, Stroke::new(1.5, theme::TEXT));
                }
                let galley =
                    painter.layout_no_wrap(p.id.clone(), theme::semibold(11.5), theme::TEXT);
                let pill = Rect::from_min_size(
                    head + Vec2::new(r + 5.0, -galley.size().y / 2.0 - 2.0),
                    galley.size() + Vec2::new(8.0, 4.0),
                );
                painter.rect_filled(pill, 4.0, theme::PANEL.gamma_multiply(0.9));
                painter.galley(pill.min + Vec2::new(4.0, 2.0), galley, theme::TEXT);
            }
        }
    }

    /// The view with a drawing tool: no handles.
    fn paint_view(
        &self,
        _ui: &egui::Ui,
        painter: &egui::Painter,
        rect: Rect,
        pins: &[PinMark],
        pixel_zoom: f32,
    ) {
        self.draw_texture(painter, rect, pixel_zoom);
        self.draw_pen(painter, rect, _ui.input(|i| i.pointer.hover_pos()));
        self.draw_pins(painter, rect, pins, None);
    }

    /// Squares on the points of the selected path, the one under the pointer bigger.
    fn draw_path_handles(&self, painter: &egui::Painter, rect: Rect, pointer: Option<Pos2>) {
        for (i, q) in self.path_points.iter().enumerate() {
            let c = self.to_screen(rect, *q);
            let hot = self.path_drag == Some(i) || pointer.is_some_and(|p| p.distance(c) <= 7.0);
            let r = Rect::from_center_size(c, Vec2::splat(if hot { 10.0 } else { 7.0 }));
            painter.rect(
                r,
                1.0,
                if hot { theme::ACCENT } else { theme::TEXT },
                Stroke::new(1.5, theme::ACCENT),
                egui::StrokeKind::Middle,
            );
        }
    }

    /// The pen's line being drawn: its points, and a line to the pointer.
    fn draw_pen(&self, painter: &egui::Painter, rect: Rect, pointer: Option<Pos2>) {
        if let Some(pts) = &self.lasso_live {
            let mut screen: Vec<Pos2> = pts
                .iter()
                .map(|p| self.to_screen(rect, Vec2::new(p[0], p[1])))
                .collect();
            if let Some(f) = screen.first().copied() {
                screen.push(f);
            }
            painter.add(egui::Shape::line(
                screen.clone(),
                Stroke::new(3.0, theme::BG),
            ));
            painter.add(egui::Shape::dashed_line(
                &screen,
                Stroke::new(1.5, Color32::WHITE),
                5.0,
                4.0,
            ));
        }
        let Some(pts) = &self.pen_live else { return };
        let screen: Vec<Pos2> = pts
            .iter()
            .map(|p| self.to_screen(rect, Vec2::new(p[0], p[1])))
            .collect();
        if screen.len() > 1 {
            painter.add(egui::Shape::line(
                screen.clone(),
                Stroke::new(3.0, theme::BG),
            ));
            painter.add(egui::Shape::line(
                screen.clone(),
                Stroke::new(1.5, theme::ACCENT),
            ));
        }
        if let (Some(last), Some(p)) = (screen.last(), pointer) {
            painter.add(egui::Shape::dashed_line(
                &[*last, p],
                Stroke::new(1.5, theme::ACCENT),
                5.0,
                4.0,
            ));
        }
        for (i, c) in screen.iter().enumerate() {
            // The first point: a click on it closes the shape.
            let close =
                i == 0 && screen.len() > 2 && pointer.is_some_and(|p| p.distance(*c) <= 8.0);
            let r = Rect::from_center_size(*c, Vec2::splat(if close { 12.0 } else { 7.0 }));
            painter.rect(
                r,
                1.0,
                if i == 0 { theme::ACCENT } else { theme::TEXT },
                Stroke::new(1.5, theme::BG),
                egui::StrokeKind::Middle,
            );
        }
    }

    /// The tool's outline under the cursor: its size on the texture, and a cross at its point.
    fn draw_brush(&self, painter: &egui::Painter, rect: Rect, b: Brush, p: Pos2) {
        let t = self.to_texture(rect, p);
        let dark = Stroke::new(3.0, Color32::from_black_alpha(140));
        let light = Stroke::new(1.2, Color32::WHITE);
        if b.size > 0.0 {
            let shape = |stroke| {
                if b.round {
                    egui::Shape::circle_stroke(p, (b.size / 2.0 * self.zoom).max(2.0), stroke)
                } else {
                    // Whole texels: the square the pencil fills, on the texel grid.
                    let n = b.size.round().max(1.0);
                    let back = ((n - 1.0) / 2.0).floor();
                    let min = Vec2::new(t.x.floor() - back, t.y.floor() - back);
                    egui::Shape::rect_stroke(
                        Rect::from_min_max(
                            self.to_screen(rect, min),
                            self.to_screen(rect, min + Vec2::splat(n)),
                        )
                        .expand(0.5),
                        0.0,
                        stroke,
                        egui::StrokeKind::Middle,
                    )
                }
            };
            painter.add(shape(dark));
            painter.add(shape(light));
        }
        for (s, w) in [(dark, 5.0), (light, 4.0)] {
            painter.line_segment([p - Vec2::new(w, 0.0), p + Vec2::new(w, 0.0)], s);
            painter.line_segment([p - Vec2::new(0.0, w), p + Vec2::new(0.0, w)], s);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, pins: &[PinMark]) -> ViewInfo {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.last_rect = Some(rect);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::BG);
        let ppp = ui.ctx().pixels_per_point();
        let mut info = ViewInfo {
            pixel_zoom: 0.0,
            clicked: None,
            pin_events: Vec::new(),
            hovered_pin: None,
            gizmo_events: Vec::new(),
            paint: Vec::new(),
            path_events: Vec::new(),
        };
        if self.base.is_none() {
            return info;
        }
        if self.zoom == 0.0 || self.fitted_to.is_some_and(|s| s != rect.size()) {
            self.fit(rect);
        }
        let fit_zoom = (rect.width().min(rect.height()) / self.size as f32) * 0.96;
        if let Some([x0, y0, x1, y1]) = self.frame_request.take() {
            let (w, h) = ((x1 - x0).max(16) as f32, (y1 - y0).max(16) as f32);
            self.zoom = (rect.width() / w).min(rect.height() / h) * 0.7;
            self.zoom = self.zoom.clamp(fit_zoom * 0.5, MAX_ZOOM / ppp);
            self.center = Vec2::new((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
            self.fitted_to = None;
        }

        // Zoom around the cursor; drag to move; double-click / F to fit; 1 for 100 %.
        let typing = ui.ctx().egui_wants_keyboard_input();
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
            if !typing {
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
        }
        if !typing {
            ui.input(|i| {
                if i.key_pressed(egui::Key::W) && self.available.contains(&Overlay::Wire) {
                    self.shown.wire ^= true;
                }
                if i.key_pressed(egui::Key::M) && self.available.contains(&Overlay::Materials) {
                    self.shown.materials ^= true;
                }
                if i.key_pressed(egui::Key::P) && self.available.contains(&Overlay::Pieces) {
                    self.shown.pieces ^= true;
                }
                if i.key_pressed(egui::Key::E) {
                    self.shown.pins ^= true;
                }
            });
        }

        // A drawing tool: the left button paints; the middle one, or Space, moves the view.
        let pointer = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let space = !typing && ui.input(|i| i.key_down(egui::Key::Space));
        let middle = resp.dragged_by(egui::PointerButton::Middle);
        if middle || (space && resp.dragged_by(egui::PointerButton::Primary)) {
            self.center -= resp.drag_delta() / self.zoom;
            self.fitted_to = None;
        }
        if self.brush.is_some() || self.painting.is_some() {
            let (down, pressed) =
                ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed()));
            match (self.painting, pointer) {
                (None, Some(p)) if pressed && resp.hovered() && !space => {
                    let t = self.to_texture(rect, p);
                    info.paint.push(PaintEvent::Down(t));
                    self.painting = Some(t);
                }
                (Some(last), p) => {
                    let t = p.map_or(last, |p| self.to_texture(rect, p));
                    if !down {
                        info.paint.push(PaintEvent::Up(t));
                        self.painting = None;
                    } else if t != last {
                        info.paint.push(PaintEvent::Drag(t));
                        self.painting = Some(t);
                    }
                }
                _ => {}
            }
            let (center, zoom, size) = (self.center, self.zoom, self.size as f32);
            self.hover = resp.hover_pos().and_then(|p| {
                let t = center + (p - rect.center()) / zoom;
                (t.x >= 0.0 && t.y >= 0.0 && t.x < size && t.y < size)
                    .then_some((t.x as u32, t.y as u32))
            });
            if resp.double_clicked() && space {
                self.fit(rect);
            }
            if resp.secondary_clicked()
                && let Some((x, y)) = self.hover
            {
                info.pin_events.push(PinEvent::Add(x, y));
                self.shown.pins = true;
            }
            let painting = self.painting.is_some();
            if space || middle {
                ui.ctx().set_cursor_icon(if resp.dragged() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
            } else if resp.hovered() || painting {
                ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            }
            info.pixel_zoom = self.zoom * ppp;
            self.paint_view(ui, &painter, rect, pins, info.pixel_zoom);
            if resp.hovered()
                && !space
                && !middle
                && let (Some(b), Some(p)) = (self.brush, resp.hover_pos())
            {
                self.draw_brush(&painter, rect, b, p);
            }
            return info;
        }

        // Pins: the topmost head under the pointer can be clicked or dragged.
        let head_of = |p: &PinMark| {
            self.to_screen(rect, Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5))
                - Vec2::new(0.0, PIN_STEM)
        };
        let pin_under = if self.shown.pins {
            pointer.and_then(|ptr| {
                pins.iter()
                    .rev()
                    .find(|p| head_of(p).distance(ptr) <= PIN_HEAD + 3.0)
                    .map(|p| p.id.clone())
            })
        } else {
            None
        };
        // Points of the selected path: dragged, added (double-click on the line), removed
        // (right-click).
        let handles: Vec<Pos2> = self
            .path_points
            .iter()
            .map(|q| self.to_screen(rect, *q))
            .collect();
        let handle_at = |p: Pos2| handles.iter().position(|q| q.distance(p) <= 7.0);
        let press = ui.input(|i| i.pointer.press_origin());
        if resp.drag_started_by(egui::PointerButton::Primary)
            && pin_under.is_none()
            && let Some(i) = press.and_then(handle_at)
        {
            self.path_drag = Some(i);
            info.path_events.push(PathEvent::Begin);
        }
        let path_dragging = self.path_drag.is_some();
        if let Some(i) = self.path_drag {
            if let Some(p) = pointer {
                info.path_events
                    .push(PathEvent::Move(i, self.to_texture(rect, p)));
            }
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                info.path_events.push(PathEvent::End);
                self.path_drag = None;
            }
        }
        let mut on_path_line = false;
        if !self.path_points.is_empty()
            && let Some(p) = resp.interact_pointer_pos().or(pointer)
        {
            if resp.secondary_clicked()
                && let Some(i) = handle_at(p)
            {
                info.path_events.push(PathEvent::Remove(i));
                on_path_line = true;
            } else if (resp.double_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt)))
                && handle_at(p).is_none()
            {
                // The nearest segment, if the click is on it.
                let pts = &handles;
                let n = pts.len();
                let segs = if self.path_closed {
                    n
                } else {
                    n.saturating_sub(1)
                };
                let mut best: Option<(usize, f32)> = None;
                for s in 0..segs {
                    let (a, b) = (pts[s], pts[(s + 1) % n]);
                    let ab = b - a;
                    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-3)).clamp(0.0, 1.0);
                    let d = (a + ab * t).distance(p);
                    if d <= 8.0 && best.is_none_or(|bb| d < bb.1) {
                        best = Some((s, d));
                    }
                }
                if let Some((s, _)) = best {
                    info.path_events
                        .push(PathEvent::Insert(s + 1, self.to_texture(rect, p)));
                    on_path_line = true;
                }
            }
        }
        // Handles of the selected image or text (under the pins).
        if resp.drag_started()
            && pin_under.is_none()
            && !path_dragging
            && let (Some(g), Some(start)) = (self.gizmo, press)
            && let Some(grip) = self.grip_at(rect, &g, start)
        {
            self.gizmo_drag = Some((grip, start, g));
            info.gizmo_events.push(GizmoEvent::Begin);
        }
        let gizmo_dragging = self.gizmo_drag.is_some() || path_dragging;
        if let Some((grip, start, g0)) = self.gizmo_drag {
            if let Some(ptr) = pointer {
                let c0 = self.to_screen(rect, g0.center);
                info.gizmo_events.push(match grip {
                    Grip::Body => GizmoEvent::Move((ptr - start) / self.zoom),
                    Grip::Corner => {
                        GizmoEvent::Scale((ptr - c0).length() / (start - c0).length().max(1.0))
                    }
                    Grip::Side(axis) => {
                        // Distance from the centre along the box's own axis, before / now.
                        let (sin, cos) = g0.rotation.to_radians().sin_cos();
                        let along = |v: Vec2| {
                            if axis == 0 {
                                (v.x * cos + v.y * sin).abs()
                            } else {
                                (-v.x * sin + v.y * cos).abs()
                            }
                        };
                        let f = along(ptr - c0) / along(start - c0).max(1.0);
                        if axis == 0 {
                            GizmoEvent::Stretch(f, 1.0)
                        } else {
                            GizmoEvent::Stretch(1.0, f)
                        }
                    }
                    Grip::Rotate => {
                        let angle = |v: Vec2| v.y.atan2(v.x).to_degrees();
                        let mut a = angle(ptr - c0) - angle(start - c0);
                        // Shift: by steps of 15 degrees.
                        if ui.input(|i| i.modifiers.shift) {
                            a = ((g0.rotation + a) / 15.0).round() * 15.0 - g0.rotation;
                        }
                        GizmoEvent::Rotate(a)
                    }
                });
            }
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                info.gizmo_events.push(GizmoEvent::End);
                self.gizmo_drag = None;
            }
        }
        if resp.drag_started()
            && !gizmo_dragging
            && let (Some(id), Some(ptr)) = (&pin_under, pointer)
            && let Some(p) = pins.iter().find(|p| &p.id == id)
        {
            let tip = self.to_screen(rect, Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5));
            self.dragging_pin = Some((id.clone(), ptr - tip));
        }
        let dragging_pin = self.dragging_pin.is_some();
        if let Some((id, grab)) = self.dragging_pin.clone() {
            if let Some(ptr) = pointer {
                let t = self.to_texture(rect, ptr - grab);
                let s = self.size as f32 - 1.0;
                info.pin_events.push(PinEvent::Moved(
                    id.clone(),
                    t.x.clamp(0.0, s) as u32,
                    t.y.clamp(0.0, s) as u32,
                ));
            }
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                info.pin_events.push(PinEvent::Dropped(id));
                self.dragging_pin = None;
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if gizmo_dragging {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.dragged_by(egui::PointerButton::Primary)
            && !space
            && resp.drag_delta() != Vec2::ZERO
        {
            self.center -= resp.drag_delta() / self.zoom;
            self.fitted_to = None;
        }
        let grip_under = match (self.gizmo, pointer, &pin_under) {
            (Some(g), Some(p), None) if resp.hovered() => self.grip_at(rect, &g, p),
            _ => None,
        };
        info.hovered_pin = pin_under.clone();
        if resp.double_clicked() && !on_path_line {
            self.fit(rect);
        }
        if dragging_pin || gizmo_dragging {
            // cursor set above
        } else if let Some(grip) = grip_under {
            ui.ctx().set_cursor_icon(match grip {
                Grip::Body => egui::CursorIcon::Move,
                Grip::Corner => egui::CursorIcon::ResizeNwSe,
                Grip::Side(0) => egui::CursorIcon::ResizeHorizontal,
                Grip::Side(_) => egui::CursorIcon::ResizeVertical,
                Grip::Rotate => egui::CursorIcon::Grab,
            });
        } else if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if pin_under.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        let (center, zoom, size) = (self.center, self.zoom, self.size as f32);
        let to_tex = |p: Pos2| {
            let t = center + (p - rect.center()) / zoom;
            (t.x >= 0.0 && t.y >= 0.0 && t.x < size && t.y < size)
                .then_some((t.x as u32, t.y as u32))
        };
        self.hover = resp.hover_pos().and_then(to_tex);
        if resp.clicked() && !resp.double_clicked() {
            match &pin_under {
                Some(id) => info.pin_events.push(PinEvent::Clicked(id.clone())),
                None => info.clicked = resp.interact_pointer_pos().and_then(to_tex),
            }
        }
        if resp.secondary_clicked()
            && !on_path_line
            && let Some((x, y)) = resp.interact_pointer_pos().and_then(to_tex)
        {
            info.pin_events.push(PinEvent::Add(x, y));
            self.shown.pins = true;
        }

        let pixel_zoom = self.zoom * ppp;
        info.pixel_zoom = pixel_zoom;
        self.draw_texture(&painter, rect, pixel_zoom);
        // Where the layer being moved snapped.
        for &(vertical, at) in &self.guides {
            let p = self.to_screen(rect, Vec2::splat(at));
            let (a, b) = if vertical {
                (Pos2::new(p.x, rect.top()), Pos2::new(p.x, rect.bottom()))
            } else {
                (Pos2::new(rect.left(), p.y), Pos2::new(rect.right(), p.y))
            };
            painter.add(egui::Shape::dashed_line(
                &[a, b],
                Stroke::new(1.5, theme::NOTE),
                6.0,
                4.0,
            ));
        }
        if let Some(g) = self.gizmo {
            let (corners, handle, top) = self.gizmo_points(rect, &g);
            let outline =
                |w: f32, c: Color32| egui::Shape::closed_line(corners.to_vec(), Stroke::new(w, c));
            painter.add(outline(3.0, Color32::from_black_alpha(120)));
            painter.add(outline(1.5, theme::ACCENT));
            painter.line_segment([top, handle], Stroke::new(1.5, theme::ACCENT));
            painter.circle(handle, 5.0, theme::TEXT, Stroke::new(1.5, theme::ACCENT));
            for c in corners {
                painter.circle(c, 4.5, theme::TEXT, Stroke::new(1.5, theme::ACCENT));
            }
            if g.stretch {
                for c in self.gizmo_sides(rect, &g) {
                    let r = Rect::from_center_size(c, Vec2::splat(7.0));
                    painter.rect(
                        r,
                        1.5,
                        theme::TEXT,
                        Stroke::new(1.5, theme::ACCENT),
                        egui::StrokeKind::Middle,
                    );
                }
            }
        }

        self.draw_path_handles(&painter, rect, pointer);
        self.draw_pins(&painter, rect, pins, pin_under.as_deref());

        info
    }
}
