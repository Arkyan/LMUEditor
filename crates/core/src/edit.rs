//! Layers the user (or Claude) adds to a livery: a colour fill of a piece, an image (a logo)
//! or a line of text. They are kept in the livery's project file and drawn over its base
//! image, under the template's stickers, as the skill does.
//!
//! Coordinates are texture pixels; an image or a text is placed by its centre, rotated
//! clockwise in degrees, and drawn inside the pieces only (or inside one piece).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::pieces::Pieces;
use crate::pyramid::Rect;

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("i/o error on {0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("unreadable image {0}: {1}")]
    Image(PathBuf, String),
    #[error("font not found: {0}")]
    FontMissing(String),
    #[error("unreadable font {0}")]
    Font(PathBuf),
    #[error("no piece {0}")]
    NoPiece(u16),
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

/// Where an image or a text may draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Clip {
    /// Inside any piece.
    #[default]
    Pieces,
    /// Inside this piece only.
    Piece(u16),
}

/// Position of an image or a text: its centre, its clockwise rotation in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub clip: Clip,
    /// Counted as sticker material in the region map (logos and lettering are).
    #[serde(default = "yes")]
    pub sticker: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    /// A plain colour over one piece, or over every piece (`piece: null`: the base colour).
    Fill {
        color: [u8; 3],
        #[serde(default)]
        piece: Option<u16>,
    },
    /// An image file of the livery folder (`sources/logo.png`), `width` texture pixels wide.
    Image {
        file: String,
        width: f32,
        place: Placement,
    },
    /// A line (or lines) of text. `font` is a file name of the Windows fonts folder
    /// (`ariblk.ttf`) or a font file of the livery folder; `size` is the font size in pixels.
    Text {
        text: String,
        font: String,
        size: f32,
        color: [u8; 3],
        place: Placement,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditLayer {
    pub id: u32,
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    /// 0 to 1.
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(flatten)]
    pub kind: Kind,
}

impl EditLayer {
    pub fn placement(&self) -> Option<&Placement> {
        match &self.kind {
            Kind::Fill { .. } => None,
            Kind::Image { place, .. } | Kind::Text { place, .. } => Some(place),
        }
    }

    pub fn placement_mut(&mut self) -> Option<&mut Placement> {
        match &mut self.kind {
            Kind::Fill { .. } => None,
            Kind::Image { place, .. } | Kind::Text { place, .. } => Some(place),
        }
    }

    /// Counted as sticker material in the region map.
    pub fn is_sticker(&self) -> bool {
        self.placement().is_some_and(|p| p.sticker)
    }
}

/// Id for a new layer.
pub fn next_id(layers: &[EditLayer]) -> u32 {
    layers.iter().map(|l| l.id).max().unwrap_or(0) + 1
}

/// A layer ready to compose.
#[derive(Debug, Clone, PartialEq)]
pub enum Raster {
    /// Straight-alpha RGBA, `w` × `h`, its top-left corner on texel (`x0`, `y0`); the clip
    /// and the opacity are already in the alpha.
    Pixels {
        x0: i32,
        y0: i32,
        w: u32,
        h: u32,
        pixels: Vec<u8>,
    },
    /// One colour over the pixels of a piece (`None`: of every piece), within `rect`.
    Fill {
        rgba: [u8; 4],
        rect: Rect,
        piece: Option<u16>,
    },
}

impl Raster {
    /// Texels it may change, clamped to the texture.
    pub fn bbox(&self, size: u32) -> Option<Rect> {
        let r = match self {
            Raster::Pixels { x0, y0, w, h, .. } => [
                (*x0).clamp(0, size as i32) as u32,
                (*y0).clamp(0, size as i32) as u32,
                (x0 + *w as i32).clamp(0, size as i32) as u32,
                (y0 + *h as i32).clamp(0, size as i32) as u32,
            ],
            Raster::Fill { rect, .. } => rect.map(|v| v.min(size)),
        };
        (r[2] > r[0] && r[3] > r[1]).then_some(r)
    }

    /// Alpha at a texel (`labels` decide where a fill is).
    pub fn alpha_at(&self, x: u32, y: u32, labels: &[u16], size: u32) -> u8 {
        match self {
            Raster::Pixels {
                x0,
                y0,
                w,
                h,
                pixels,
            } => {
                let (dx, dy) = (x as i32 - x0, y as i32 - y0);
                if dx < 0 || dy < 0 || dx >= *w as i32 || dy >= *h as i32 {
                    return 0;
                }
                pixels[(dy as usize * *w as usize + dx as usize) * 4 + 3]
            }
            Raster::Fill { rgba, rect, piece } => {
                if x < rect[0] || y < rect[1] || x >= rect[2] || y >= rect[3] {
                    return 0;
                }
                let l = labels[(y * size + x) as usize];
                if piece.map_or(l != 0, |p| l == p) {
                    rgba[3]
                } else {
                    0
                }
            }
        }
    }
}

/// Decoded images and fonts of a livery, kept between frames.
#[derive(Default)]
pub struct Assets {
    /// The livery folder: relative file names are read there.
    pub dir: PathBuf,
    images: HashMap<PathBuf, (Option<SystemTime>, Arc<image::RgbaImage>)>,
    /// Images scaled to a size: (file, width, height).
    scaled: HashMap<(PathBuf, u32, u32), Arc<image::RgbaImage>>,
    fonts: HashMap<PathBuf, Arc<FontVec>>,
}

/// Folders searched for a font given by file name.
pub fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        dirs.push(PathBuf::from(windir).join("Fonts"));
    } else {
        dirs.push(PathBuf::from("C:/Windows/Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
    }
    dirs
}

/// Fonts offered for text, as (name shown, file), when present on this machine.
pub fn common_fonts() -> Vec<(&'static str, &'static str)> {
    const FONTS: &[(&str, &str)] = &[
        ("Arial Black", "ariblk.ttf"),
        ("Arial Gras", "arialbd.ttf"),
        ("Arial Gras italique", "arialbi.ttf"),
        ("Bahnschrift", "bahnschrift.ttf"),
        ("Impact", "impact.ttf"),
        ("Segoe UI Black", "seguibl.ttf"),
        ("Segoe UI Gras", "segoeuib.ttf"),
        ("Segoe UI Gras italique", "segoeuiz.ttf"),
        ("Franklin Gothic", "framd.ttf"),
        ("Trebuchet Gras", "trebucbd.ttf"),
        ("Verdana Gras", "verdanab.ttf"),
        ("Tahoma Gras", "tahomabd.ttf"),
        ("Consolas Gras", "consolab.ttf"),
        ("Georgia Gras", "georgiab.ttf"),
    ];
    let dirs = font_dirs();
    FONTS
        .iter()
        .copied()
        .filter(|(_, f)| dirs.iter().any(|d| d.join(f).is_file()))
        .collect()
}

impl Assets {
    pub fn new(dir: &Path) -> Self {
        Assets {
            dir: dir.to_path_buf(),
            ..Default::default()
        }
    }

    fn path(&self, file: &str) -> PathBuf {
        let p = Path::new(file);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        }
    }

    /// An image of the livery folder, decoded once (again when the file changes).
    pub fn image(&mut self, file: &str) -> Result<Arc<image::RgbaImage>, EditError> {
        let path = self.path(file);
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some((s, img)) = self.images.get(&path)
            && *s == stamp
        {
            return Ok(img.clone());
        }
        let img = image::ImageReader::open(&path)
            .map_err(|e| EditError::Io(path.clone(), e))?
            .with_guessed_format()
            .map_err(|e| EditError::Io(path.clone(), e))?
            .decode()
            .map_err(|e| EditError::Image(path.clone(), e.to_string()))?
            .into_rgba8();
        let img = Arc::new(img);
        self.scaled.retain(|k, _| k.0 != path);
        self.images.insert(path, (stamp, img.clone()));
        Ok(img)
    }

    /// The image scaled to `w` × `h` (Lanczos, as the skill does), cached.
    fn scaled(&mut self, file: &str, w: u32, h: u32) -> Result<Arc<image::RgbaImage>, EditError> {
        let src = self.image(file)?;
        let key = (self.path(file), w, h);
        if let Some(img) = self.scaled.get(&key) {
            return Ok(img.clone());
        }
        let img = if src.dimensions() == (w, h) {
            src
        } else {
            Arc::new(resize_premultiplied(&src, w, h))
        };
        // A handful of sizes is enough: the ones of the layers on screen.
        if self.scaled.len() > 24 {
            self.scaled.clear();
        }
        self.scaled.insert(key, img.clone());
        Ok(img)
    }

    /// A font by file name (Windows fonts) or by a path in the livery folder.
    pub fn font(&mut self, name: &str) -> Result<Arc<FontVec>, EditError> {
        let p = Path::new(name);
        let path = if p.components().count() > 1 || p.is_absolute() {
            self.path(name)
        } else {
            font_dirs()
                .into_iter()
                .map(|d| d.join(name))
                .chain(std::iter::once(self.path(name)))
                .find(|p| p.is_file())
                .ok_or_else(|| EditError::FontMissing(name.to_owned()))?
        };
        if let Some(f) = self.fonts.get(&path) {
            return Ok(f.clone());
        }
        let bytes = std::fs::read(&path).map_err(|e| EditError::Io(path.clone(), e))?;
        let font = FontVec::try_from_vec(bytes).map_err(|_| EditError::Font(path.clone()))?;
        let font = Arc::new(font);
        self.fonts.insert(path, font.clone());
        Ok(font)
    }
}

/// Lanczos resize on premultiplied alpha: no dark or light fringe around a logo's edges.
fn resize_premultiplied(src: &image::RgbaImage, w: u32, h: u32) -> image::RgbaImage {
    let mut pre = src.clone();
    for p in pre.pixels_mut() {
        let a = p.0[3] as u32;
        for c in 0..3 {
            p.0[c] = ((p.0[c] as u32 * a + 127) / 255) as u8;
        }
    }
    let mut out = image::imageops::resize(
        &pre,
        w.max(1),
        h.max(1),
        image::imageops::FilterType::Lanczos3,
    );
    for p in out.pixels_mut() {
        let a = p.0[3] as u32;
        for c in 0..3 {
            p.0[c] = (p.0[c] as u32 * 255 + a / 2)
                .checked_div(a)
                .map_or(0, |v| v.min(255) as u8);
        }
    }
    out
}

/// Size of an image layer: `width` wide, height from the image's proportions.
pub fn image_size(img: &image::RgbaImage, width: f32) -> (u32, u32) {
    let w = width.round().max(1.0);
    let h = (w * img.height() as f32 / img.width().max(1) as f32)
        .round()
        .max(1.0);
    (w as u32, h as u32)
}

/// Draws a text in white on a transparent image, lines centred. Alpha = coverage.
fn render_text(font: &FontVec, text: &str, size: f32) -> Option<image::RgbaImage> {
    let scaled = font.as_scaled(PxScale::from(size.max(1.0)));
    let line_h = scaled.height() + scaled.line_gap();
    let lines: Vec<&str> = text.lines().collect();
    if lines.iter().all(|l| l.trim().is_empty()) {
        return None;
    }
    // Glyphs of each line, positioned on its baseline.
    let mut glyphs = Vec::new();
    let mut widths = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let mut x = 0.0f32;
        let mut prev = None;
        let start = glyphs.len();
        for c in line.chars() {
            let id = font.glyph_id(c);
            if let Some(p) = prev {
                x += scaled.kern(p, id);
            }
            glyphs.push(id.with_scale_and_position(
                scaled.scale(),
                ab_glyph::point(x, scaled.ascent() + n as f32 * line_h),
            ));
            x += scaled.h_advance(id);
            prev = Some(id);
        }
        widths.push((start, glyphs.len(), x));
    }
    let width = widths.iter().map(|w| w.2).fold(0.0, f32::max).ceil() as u32 + 2;
    let height = (line_h * lines.len() as f32).ceil() as u32 + 2;
    // Centre each line.
    for &(a, b, w) in &widths {
        let shift = (width as f32 - 2.0 - w) / 2.0 + 1.0;
        for g in &mut glyphs[a..b] {
            g.position.x += shift;
            g.position.y += 1.0;
        }
    }
    let mut img = image::RgbaImage::new(width, height);
    for g in glyphs {
        if let Some(outline) = font.outline_glyph(g) {
            let b = outline.px_bounds();
            outline.draw(|x, y, cov| {
                let (px, py) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
                if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                    let p = img.get_pixel_mut(px as u32, py as u32);
                    let a = (p.0[3] as f32 + cov * 255.0).round().min(255.0) as u8;
                    *p = image::Rgba([255, 255, 255, a]);
                }
            });
        }
    }
    Some(img)
}

/// Draws `src` centred on (`cx`, `cy`), rotated clockwise by `degrees`: bilinear on
/// premultiplied alpha. Without rotation it is pasted as is (rounded to whole texels).
fn place(src: &image::RgbaImage, cx: f32, cy: f32, degrees: f32) -> (i32, i32, u32, u32, Vec<u8>) {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let degrees = degrees.rem_euclid(360.0);
    if degrees.abs() < 1e-3 || (360.0 - degrees).abs() < 1e-3 {
        let x0 = (cx - w / 2.0).round() as i32;
        let y0 = (cy - h / 2.0).round() as i32;
        return (x0, y0, src.width(), src.height(), src.as_raw().clone());
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let corners = [
        (-w / 2.0, -h / 2.0),
        (w / 2.0, -h / 2.0),
        (w / 2.0, h / 2.0),
        (-w / 2.0, h / 2.0),
    ]
    .map(|(x, y)| (cx + x * cos - y * sin, cy + x * sin + y * cos));
    let min_x = corners.iter().map(|c| c.0).fold(f32::MAX, f32::min).floor() as i32;
    let min_y = corners.iter().map(|c| c.1).fold(f32::MAX, f32::min).floor() as i32;
    let max_x = corners.iter().map(|c| c.0).fold(f32::MIN, f32::max).ceil() as i32;
    let max_y = corners.iter().map(|c| c.1).fold(f32::MIN, f32::max).ceil() as i32;
    let (ow, oh) = ((max_x - min_x).max(1) as u32, (max_y - min_y).max(1) as u32);
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let raw = src.as_raw();
    // Premultiplied sample of a source texel (transparent outside).
    let texel = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= sw || y >= sh {
            return [0.0; 4];
        }
        let p = &raw[(y as usize * sw as usize + x as usize) * 4..][..4];
        let a = p[3] as f32 / 255.0;
        [
            p[0] as f32 * a,
            p[1] as f32 * a,
            p[2] as f32 * a,
            p[3] as f32,
        ]
    };
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    out.par_chunks_mut(ow as usize * 4)
        .enumerate()
        .for_each(|(row, line)| {
            let py = min_y as f32 + row as f32 + 0.5 - cy;
            for col in 0..ow as usize {
                let px = min_x as f32 + col as f32 + 0.5 - cx;
                // Inverse rotation, into source pixel centres.
                let u = px * cos + py * sin + w / 2.0 - 0.5;
                let v = -px * sin + py * cos + h / 2.0 - 0.5;
                if u < -1.0 || v < -1.0 || u > w || v > h {
                    continue;
                }
                let (x0, y0) = (u.floor() as i32, v.floor() as i32);
                let (fx, fy) = (u - x0 as f32, v - y0 as f32);
                let (a, b, c, d) = (
                    texel(x0, y0),
                    texel(x0 + 1, y0),
                    texel(x0, y0 + 1),
                    texel(x0 + 1, y0 + 1),
                );
                let mut s = [0f32; 4];
                for k in 0..4 {
                    s[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy)
                        + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
                }
                if s[3] < 0.5 {
                    continue;
                }
                let o = &mut line[col * 4..col * 4 + 4];
                let alpha = s[3] / 255.0;
                for k in 0..3 {
                    o[k] = (s[k] / alpha).round().clamp(0.0, 255.0) as u8;
                }
                o[3] = s[3].round().clamp(0.0, 255.0) as u8;
            }
        });
    (min_x, min_y, ow, oh, out)
}

/// Applies the clip (pieces) and the opacity to placed pixels.
fn clip(
    (x0, y0, w, h, mut pixels): (i32, i32, u32, u32, Vec<u8>),
    clip: Clip,
    opacity: f32,
    tint: Option<[u8; 3]>,
    pieces: &Pieces,
) -> Raster {
    let n = pieces.size as i32;
    let opacity = opacity.clamp(0.0, 1.0);
    pixels
        .par_chunks_mut(w as usize * 4)
        .enumerate()
        .for_each(|(row, line)| {
            let y = y0 + row as i32;
            for (col, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = x0 + col as i32;
                let inside = x >= 0 && y >= 0 && x < n && y < n && {
                    let l = pieces.labels[(y * n + x) as usize];
                    match clip {
                        Clip::Pieces => l != 0,
                        Clip::Piece(id) => l == id,
                    }
                };
                if !inside {
                    p[3] = 0;
                    continue;
                }
                if let Some(c) = tint {
                    p[..3].copy_from_slice(&c);
                }
                p[3] = (p[3] as f32 * opacity).round() as u8;
            }
        });
    Raster::Pixels {
        x0,
        y0,
        w,
        h,
        pixels,
    }
}

/// The raster of a layer (`None` when hidden or empty).
pub fn rasterize(
    layer: &EditLayer,
    pieces: &Pieces,
    assets: &mut Assets,
) -> Result<Option<Raster>, EditError> {
    if !layer.visible || layer.opacity <= 0.0 {
        return Ok(None);
    }
    let alpha = (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    Ok(Some(match &layer.kind {
        Kind::Fill { color, piece } => {
            let rect = match piece {
                Some(id) => pieces.piece(*id).ok_or(EditError::NoPiece(*id))?.bbox,
                None => [0, 0, pieces.size, pieces.size],
            };
            Raster::Fill {
                rgba: [color[0], color[1], color[2], alpha],
                rect,
                piece: *piece,
            }
        }
        Kind::Image { file, width, place } => {
            let src = assets.image(file)?;
            let (w, h) = image_size(&src, *width);
            let scaled = assets.scaled(file, w, h)?;
            let placed = self::place(&scaled, place.x, place.y, place.rotation);
            clip(placed, place.clip, layer.opacity, None, pieces)
        }
        Kind::Text {
            text,
            font,
            size,
            color,
            place,
        } => {
            let f = assets.font(font)?;
            let Some(img) = render_text(&f, text, *size) else {
                return Ok(None);
            };
            let placed = self::place(&img, place.x, place.y, place.rotation);
            clip(placed, place.clip, layer.opacity, Some(*color), pieces)
        }
    }))
}

/// Size of an image or text layer before rotation (texture pixels), for handles on screen.
pub fn natural_size(layer: &EditLayer, assets: &mut Assets) -> Option<(f32, f32)> {
    match &layer.kind {
        Kind::Fill { .. } => None,
        Kind::Image { file, width, .. } => {
            let img = assets.image(file).ok()?;
            let (w, h) = image_size(&img, *width);
            Some((w as f32, h as f32))
        }
        Kind::Text {
            text, font, size, ..
        } => {
            let f = assets.font(font).ok()?;
            let img = render_text(&f, text, *size)?;
            Some((img.width() as f32, img.height() as f32))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::{MaskSource, Material, Mirror, Piece};

    /// 16 × 16 texture: piece 1 on the left half, piece 2 on the right half, a frame of
    /// 2 texels outside any piece.
    fn pieces() -> Pieces {
        let n = 16u32;
        let mut labels = vec![0u16; (n * n) as usize];
        for y in 2..14 {
            for x in 2..14 {
                labels[(y * n + x) as usize] = if x < 8 { 1 } else { 2 };
            }
        }
        let piece = |id, bbox| Piece {
            id,
            bbox,
            area: 72,
            mirror: Mirror::None,
            mirror_share: 0.0,
            materials: [1.0, 0.0, 0.0, 0.0],
        };
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: n,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![piece(1, [2, 2, 8, 14]), piece(2, [8, 2, 14, 14])],
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lmueditor-edit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sources")).unwrap();
        d
    }

    fn layer(kind: Kind) -> EditLayer {
        EditLayer {
            id: 1,
            name: "x".into(),
            visible: true,
            opacity: 1.0,
            kind,
        }
    }

    #[test]
    fn fill_covers_its_piece() {
        let p = pieces();
        let mut assets = Assets::default();
        let l = layer(Kind::Fill {
            color: [200, 10, 20],
            piece: Some(2),
        });
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.bbox(16), Some([8, 2, 14, 14]));
        assert_eq!(r.alpha_at(10, 5, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(5, 5, &p.labels, 16), 0);
        let all = layer(Kind::Fill {
            color: [1, 2, 3],
            piece: None,
        });
        let r = rasterize(&all, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.alpha_at(5, 5, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(0, 0, &p.labels, 16), 0);
        // Hidden or transparent: nothing to draw; unknown piece: an error.
        let mut hidden = l.clone();
        hidden.visible = false;
        assert!(rasterize(&hidden, &p, &mut assets).unwrap().is_none());
        let bad = layer(Kind::Fill {
            color: [0; 3],
            piece: Some(9),
        });
        assert!(matches!(
            rasterize(&bad, &p, &mut assets),
            Err(EditError::NoPiece(9))
        ));
    }

    #[test]
    fn image_is_placed_scaled_and_clipped() {
        let dir = temp("image");
        // 4 × 2 red logo.
        image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255]))
            .save(dir.join("sources/logo.png"))
            .unwrap();
        let p = pieces();
        let mut assets = Assets::new(&dir);
        let place = Placement {
            x: 8.0,
            y: 8.0,
            rotation: 0.0,
            clip: Clip::Pieces,
            sticker: true,
        };
        let mut l = layer(Kind::Image {
            file: "sources/logo.png".into(),
            width: 8.0,
            place,
        });
        // 8 × 4 once scaled, centred on (8, 8).
        let Raster::Pixels {
            x0,
            y0,
            w,
            h,
            pixels,
        } = rasterize(&l, &p, &mut assets).unwrap().unwrap()
        else {
            panic!("pixels expected");
        };
        assert_eq!((x0, y0, w, h), (4, 6, 8, 4));
        assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
        assert_eq!(natural_size(&l, &mut assets), Some((8.0, 4.0)));
        // Clipped to piece 1: the right half is gone.
        if let Kind::Image { place, .. } = &mut l.kind {
            place.clip = Clip::Piece(1);
        }
        l.opacity = 0.5;
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.alpha_at(5, 7, &p.labels, 16), 128);
        assert_eq!(r.alpha_at(9, 7, &p.labels, 16), 0);
        // Rotated a quarter turn: 4 wide, 8 tall.
        if let Kind::Image { place, .. } = &mut l.kind {
            place.rotation = 90.0;
            place.clip = Clip::Pieces;
        }
        l.opacity = 1.0;
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.bbox(16), Some([6, 4, 10, 12]));
        assert_eq!(r.alpha_at(8, 5, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(5, 8, &p.labels, 16), 0);
        // A missing file is an error, not a panic.
        if let Kind::Image { file, .. } = &mut l.kind {
            *file = "sources/none.png".into();
        }
        assert!(rasterize(&l, &p, &mut assets).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn text_is_drawn_in_its_colour() {
        let p = pieces();
        let mut assets = Assets::default();
        let Some((_, font)) = common_fonts().into_iter().next() else {
            eprintln!("no Windows font: skipped");
            return;
        };
        let l = layer(Kind::Text {
            text: "I".into(),
            font: font.into(),
            size: 12.0,
            color: [0, 0, 255],
            place: Placement {
                x: 5.0,
                y: 8.0,
                rotation: 0.0,
                clip: Clip::Pieces,
                sticker: true,
            },
        });
        let Raster::Pixels { pixels, .. } = rasterize(&l, &p, &mut assets).unwrap().unwrap() else {
            panic!("pixels expected");
        };
        // Anti-aliased: the stem is not on whole texels at this size.
        let drawn: Vec<&[u8]> = pixels.chunks(4).filter(|p| p[3] > 0).collect();
        assert!(drawn.iter().map(|p| p[3]).max().unwrap() > 200);
        assert!(drawn.iter().all(|p| p[..3] == [0, 0, 255]));
        assert!(matches!(
            assets.font("pas-une-police.ttf"),
            Err(EditError::FontMissing(_))
        ));
    }

    #[test]
    fn layers_round_trip_through_json() {
        let layers = vec![
            layer(Kind::Fill {
                color: [1, 2, 3],
                piece: None,
            }),
            layer(Kind::Text {
                text: "RACCOON".into(),
                font: "ariblk.ttf".into(),
                size: 90.0,
                color: [255, 255, 255],
                place: Placement {
                    x: 100.0,
                    y: 200.0,
                    rotation: -90.0,
                    clip: Clip::Piece(38),
                    sticker: true,
                },
            }),
        ];
        let json = serde_json::to_string(&layers).unwrap();
        assert!(json.contains(r#""type":"fill""#) && json.contains(r#""clip":{"piece":38}"#));
        let back: Vec<EditLayer> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, layers);
        // Optional fields take their defaults.
        let l: EditLayer = serde_json::from_str(
            r#"{"id":3,"name":"a","type":"image","file":"sources/a.png","width":10,
                "place":{"x":1,"y":2}}"#,
        )
        .unwrap();
        assert!(l.visible && l.opacity == 1.0 && l.is_sticker());
        assert_eq!(next_id(&[l]), 4);
    }
}
