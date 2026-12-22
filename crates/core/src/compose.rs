//! Composition of the visible layers into one RGBA texture (with its mip pyramid for display).
//!
//! v0 composes every layer in "normal" mode (straight-alpha "over"), bottom to top, with the
//! same integer arithmetic as Pillow's `alpha_composite`, so a Python composite of the
//! reference layers can be compared with it. Only the area that changed is recomposed.
//!
//! With a livery, the order is the skill's: the template's full-size paint layers (base),
//! the livery's base image, the livery's own layers, then the template's other layers in
//! their order: stickers, carbon, and the mask that blacks out what lies outside the pieces
//! (template shapes often spill out of their piece, the mask hides it).

use std::collections::HashMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::cache::LayerCache;
use crate::edit::Raster;
use crate::pieces::Pieces;
use crate::psd::{LayerInfo, PsdError, RgbaImage};
pub use crate::pyramid::{Pyramid, Rect, TILE};

/// Layers a viewer composes by default: the PSD's own visibility, minus the wireframe
/// (shown as an overlay later, not mixed into the texture).
pub fn default_visibility(layers: &[LayerInfo]) -> Vec<bool> {
    layers
        .iter()
        .map(|l| l.has_pixels && !l.hidden && !is_wire(l))
        .collect()
}

/// Template layers that only guide the painter and stay out of an exported livery
/// (the skill's list): wireframe, `Levels`, `Mask…`, `Region…`.
pub fn is_guide(l: &LayerInfo) -> bool {
    let n = l.name.trim().to_ascii_lowercase();
    is_wire(l) || n.starts_with("levels") || n.starts_with("mask") || n.starts_with("region")
}

/// A layer covering the whole texture: it goes under the livery (base paint, mask).
pub fn is_full_size(l: &LayerInfo, size: u32) -> bool {
    let s = size as i32;
    l.bbox[0] <= 0 && l.bbox[1] <= 0 && l.bbox[2] >= s && l.bbox[3] >= s
}

/// The template's UV wireframe layer (`Wire`, `Wireframe`, `UVW`).
pub fn is_wire(l: &LayerInfo) -> bool {
    let n = l.name.trim().to_ascii_lowercase();
    n == "wire" || n == "wireframe" || n == "uvw"
}

/// The composite texture of the visible layers.
pub struct Composite {
    pub size: u32,
    pub visible: Vec<bool>,
    /// RGBA, straight alpha, with mip levels.
    pub image: Pyramid,
    decoded: HashMap<usize, Arc<RgbaImage>>,
    top: Option<TopImage>,
    /// The livery's layers, bottom to top.
    edits: Vec<Arc<Raster>>,
    /// Pieces, for the fills among `edits`.
    pieces: Option<Arc<Pieces>>,
}

/// What a composite is made of, without the lock: enough to export it from another thread.
#[derive(Clone)]
pub struct Frozen {
    pub size: u32,
    pub visible: Vec<bool>,
    decoded: HashMap<usize, Arc<RgbaImage>>,
    top: Option<TopImage>,
    edits: Vec<Arc<Raster>>,
    pieces: Option<Arc<Pieces>>,
}

/// The parts of one composition, in drawing order.
struct Parts<'a> {
    size: usize,
    under: Stack<'a>,
    top: Option<&'a TopImage>,
    edits: &'a [Arc<Raster>],
    over: Stack<'a>,
    labels: Option<&'a [u16]>,
    /// With a livery: guide layers (the mask) are drawn outside the pieces only, so they
    /// black out what spills there without shading the livery (they are not exported).
    guides_outside: bool,
}

impl Parts<'_> {
    /// Composes row `y` from texture x = `x0` into `row` (cleared first).
    fn row(&self, row: &mut [u8], x0: usize, y: usize) {
        let size = self.size;
        let x1 = x0 + row.len() / 4;
        row.fill(0);
        for (info, img) in &self.under {
            blend_row(row, x0 as i32, y as i32, info, img);
        }
        if let Some(t) = self.top {
            let src = &t.image.pixels[(y * size + x0) * 4..(y * size + x1) * 4];
            let labels = t
                .pieces
                .as_ref()
                .map(|p| &p.labels[y * size + x0..y * size + x1]);
            for (i, (d, s)) in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<4>().0)
                .enumerate()
            {
                if labels.is_none_or(|l| l[i] != 0) {
                    over(d, s);
                }
            }
        }
        for r in self.edits {
            blend_raster(row, x0, y, r, self.labels, size);
        }
        for (info, img) in &self.over {
            if self.guides_outside
                && is_guide(info)
                && let Some(labels) = self.labels
            {
                let mut masked = row.to_vec();
                blend_row(&mut masked, x0 as i32, y as i32, info, img);
                let line = &labels[y * size + x0..y * size + x1];
                for (i, (d, m)) in row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(masked.as_chunks::<4>().0)
                    .enumerate()
                {
                    if line[i] == 0 {
                        *d = *m;
                    }
                }
                continue;
            }
            blend_row(row, x0 as i32, y as i32, info, img);
        }
    }
}

/// Blends one row of a livery layer.
fn blend_raster(
    row: &mut [u8],
    x0: usize,
    y: usize,
    r: &Raster,
    labels: Option<&[u16]>,
    size: usize,
) {
    blend_raster_as(row, x0, y, r, labels, size, crate::edit::BlendMode::Normal);
}

/// Source over, its colour first mixed with what is under it in `mode`.
fn over_as(d: &mut [u8], s: &[u8], mode: crate::edit::BlendMode) {
    if mode.is_normal() {
        over(d, s);
        return;
    }
    let mixed = [
        mode.mix(d[0], s[0]),
        mode.mix(d[1], s[1]),
        mode.mix(d[2], s[2]),
        s[3],
    ];
    over(d, &mixed);
}

fn blend_raster_as(
    row: &mut [u8],
    x0: usize,
    y: usize,
    r: &Raster,
    labels: Option<&[u16]>,
    size: usize,
    mode: crate::edit::BlendMode,
) {
    let x1 = x0 + row.len() / 4;
    match r {
        Raster::Pixels {
            x0: rx,
            y0: ry,
            w,
            h,
            pixels,
        } => {
            let (yi, rx, ry) = (y as i32, *rx, *ry);
            if yi < ry || yi >= ry + *h as i32 {
                return;
            }
            let sx = rx.max(x0 as i32);
            let ex = (rx + *w as i32).min(x1 as i32);
            let line = (yi - ry) as usize * *w as usize;
            for x in sx..ex {
                let s = &pixels[(line + (x - rx) as usize) * 4..][..4];
                over_as(&mut row[(x as usize - x0) * 4..][..4], s, mode);
            }
        }
        // Its material only: nothing on the texture.
        Raster::Material(_) => {}
        Raster::Blend(m, inner) => blend_raster_as(row, x0, y, inner, labels, size, *m),
        Raster::Fill { rgba, rect, piece } => {
            let Some(labels) = labels else { return };
            if y < rect[1] as usize || y >= rect[3] as usize {
                return;
            }
            let sx = (rect[0] as usize).max(x0);
            let ex = (rect[2] as usize).min(x1);
            for x in sx..ex {
                let l = labels[y * size + x];
                if piece.map_or(l != 0, |p| l == p) {
                    over_as(&mut row[(x - x0) * 4..][..4], rgba, mode);
                }
            }
        }
    }
}

/// Template layers to blend, with their pixels.
type Stack<'a> = Vec<(&'a LayerInfo, &'a RgbaImage)>;

/// Splits the visible layers into what goes under the livery and its stickers on top.
/// Without a livery everything is "under", in the PSD's order (v0's composite).
fn split<'a>(
    layers: &'a [LayerInfo],
    decoded: &'a HashMap<usize, Arc<RgbaImage>>,
    visible: impl Fn(usize) -> bool,
    size: u32,
    livery: bool,
) -> (Stack<'a>, Stack<'a>) {
    let mut under = Vec::new();
    let mut over = Vec::new();
    for (i, l) in layers.iter().enumerate() {
        if !visible(i) {
            continue;
        }
        let Some(img) = decoded.get(&i) else { continue };
        if !livery || (is_full_size(l, size) && !is_guide(l)) {
            under.push((l, img.as_ref()));
        } else {
            over.push((l, img.as_ref()));
        }
    }
    (under, over)
}

impl Frozen {
    /// The livery as the game gets it: RGB, `size` × `size`, without the guide layers.
    pub fn export_rgb(&self, layers: &[LayerInfo]) -> Vec<u8> {
        let size = self.size as usize;
        let (under, over) = split(
            layers,
            &self.decoded,
            |i| self.visible[i] && !is_guide(&layers[i]),
            self.size,
            true,
        );
        let parts = Parts {
            size,
            under,
            top: self.top.as_ref().filter(|t| t.visible),
            edits: &self.edits,
            over,
            labels: self.pieces.as_ref().map(|p| p.labels.as_slice()),
            guides_outside: true,
        };
        let mut rgb = vec![0u8; size * size * 3];
        rgb.par_chunks_mut(size * 3).enumerate().for_each_init(
            || vec![0u8; size * 4],
            |rgba, (y, out)| {
                parts.row(rgba, 0, y);
                for (o, p) in out
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(rgba.as_chunks::<4>().0)
                {
                    o.copy_from_slice(&p[..3]);
                }
            },
        );
        rgb
    }

    /// The same composite with these livery layers, the base image shown: what is exported
    /// even while the livery is hidden on screen.
    pub fn with_livery(mut self, edits: Vec<Arc<Raster>>) -> Self {
        self.edits = edits;
        if let Some(t) = &mut self.top {
            t.visible = true;
        }
        self
    }

    /// The livery's own layers.
    pub fn edits(&self) -> &[Arc<Raster>] {
        &self.edits
    }
}

/// An image drawn over the layers: a livery on its template.
#[derive(Clone)]
pub struct TopImage {
    /// Same size as the composite.
    pub image: Arc<RgbaImage>,
    /// When given, the image is drawn inside the pieces only (outside stays the template's).
    pub pieces: Option<Arc<Pieces>>,
    pub visible: bool,
}

impl Composite {
    /// Composes the layers marked visible, from scratch.
    pub fn new(cache: &LayerCache, size: u32, visible: Vec<bool>) -> Result<Self, PsdError> {
        let mut c = Composite {
            size,
            visible,
            image: Pyramid::new(size),
            decoded: HashMap::new(),
            top: None,
            edits: Vec::new(),
            pieces: None,
        };
        c.recompose(cache, [0, 0, size, size])?;
        Ok(c)
    }

    /// Shows or hides a layer; returns the area that changed (already recomposed).
    pub fn set_visible(
        &mut self,
        cache: &LayerCache,
        index: usize,
        visible: bool,
    ) -> Result<Option<Rect>, PsdError> {
        if self.visible[index] == visible || !cache.layers[index].has_pixels {
            self.visible[index] = visible;
            return Ok(None);
        }
        self.visible[index] = visible;
        let Some(rect) = self.clip(cache.layers[index].bbox) else {
            return Ok(None);
        };
        self.recompose(cache, rect)?;
        Ok(Some(rect))
    }

    /// Replaces the whole visibility list; returns the area that changed.
    pub fn set_all_visible(
        &mut self,
        cache: &LayerCache,
        visible: Vec<bool>,
    ) -> Result<Option<Rect>, PsdError> {
        let mut dirty: Option<Rect> = None;
        for (i, (&old, &new)) in self.visible.iter().zip(&visible).enumerate() {
            if old != new
                && let Some(r) = self.clip(cache.layers[i].bbox)
            {
                dirty = Some(dirty.map_or(r, |d| union(d, r)));
            }
        }
        self.visible = visible;
        if let Some(r) = dirty {
            self.recompose(cache, r)?;
        }
        Ok(dirty)
    }

    fn clip(&self, b: [i32; 4]) -> Option<Rect> {
        let s = self.size as i32;
        let r = [
            b[0].clamp(0, s),
            b[1].clamp(0, s),
            b[2].clamp(0, s),
            b[3].clamp(0, s),
        ];
        (r[2] > r[0] && r[3] > r[1]).then(|| r.map(|v| v as u32))
    }

    /// Sets or removes the image drawn over the layers, and recomposes everything.
    pub fn set_top(&mut self, cache: &LayerCache, top: Option<TopImage>) -> Result<(), PsdError> {
        debug_assert!(top.as_ref().is_none_or(|t| t.image.width == self.size));
        self.top = top;
        self.recompose(cache, [0, 0, self.size, self.size])
    }

    /// Shows or hides the top image; returns true if something changed.
    pub fn set_top_visible(&mut self, cache: &LayerCache, visible: bool) -> Result<bool, PsdError> {
        match &mut self.top {
            Some(t) if t.visible != visible => {
                t.visible = visible;
                self.recompose(cache, [0, 0, self.size, self.size])?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Replaces the livery's layers and recomposes what they changed; returns that area.
    pub fn set_edits(
        &mut self,
        cache: &LayerCache,
        edits: Vec<Arc<Raster>>,
        pieces: Option<Arc<Pieces>>,
    ) -> Result<Option<Rect>, PsdError> {
        // A texel is composed from the layers over it alone: it changes only under a layer that
        // changed (where it was, where it is now). The layers above that stay as they were
        // don't widen the area: dragging a logo under a fill of a whole piece redraws the logo's
        // box, not the piece.
        let same = |a: &Arc<Raster>, b: &Arc<Raster>| Arc::ptr_eq(a, b) || a == b;
        let prefix = self
            .edits
            .iter()
            .zip(&edits)
            .take_while(|(a, b)| same(a, b))
            .count();
        let suffix = self.edits[prefix..]
            .iter()
            .rev()
            .zip(edits[prefix..].iter().rev())
            .take_while(|(a, b)| same(a, b))
            .count();
        let (old_mid, new_mid) = (
            &self.edits[prefix..self.edits.len() - suffix],
            &edits[prefix..edits.len() - suffix],
        );
        let mut dirty: Option<Rect> = None;
        let size = self.size;
        let mut grow = |b: Rect| dirty = Some(dirty.map_or(b, |d| union(d, b)));
        if old_mid.len() == new_mid.len() {
            // The same layers, some changed: only those, where they changed (a stroke being
            // painted grows near the brush only).
            for (a, b) in old_mid.iter().zip(new_mid) {
                if same(a, b) {
                    continue;
                }
                match changed_box(a, b, size) {
                    Some(r) => r.into_iter().for_each(&mut grow),
                    None => a
                        .bbox(size)
                        .into_iter()
                        .chain(b.bbox(size))
                        .for_each(&mut grow),
                }
            }
        } else {
            // Layers added or removed: all of those between the ones that stayed.
            old_mid
                .iter()
                .chain(new_mid)
                .filter_map(|r| r.bbox(size))
                .for_each(grow);
        }
        // Livery layers move the template's stickers above them: all of it changes.
        if self.edits.is_empty() != edits.is_empty() && self.top.is_none() {
            dirty = Some([0, 0, self.size, self.size]);
        }
        self.edits = edits;
        self.pieces = pieces;
        if let Some(r) = dirty {
            self.recompose(cache, r)?;
        }
        Ok(dirty)
    }

    /// Template stickers a finished livery image leaves out or recolours: shown layers (not
    /// full-size, not guides) whose opaque texels mostly differ from the image. The skill's
    /// scripts exclude such layers; drawn over the image they would come back.
    /// An image that has most of them missing is a design without its stickers (they go on
    /// top of it): then none is reported.
    pub fn stickers_missing_from(&self, cache: &LayerCache, image: &RgbaImage) -> Vec<usize> {
        let size = self.size as i32;
        let checked: Vec<(usize, bool)> = (0..self.visible.len())
            .into_par_iter()
            .filter_map(|i| {
                let l = &cache.layers[i];
                if !self.visible[i] || is_guide(l) || is_full_size(l, self.size) {
                    return None;
                }
                let img = self.decoded.get(&i)?;
                let [x0, y0, ..] = l.bbox;
                let (mut seen, mut differ) = (0u32, 0u32);
                for (k, p) in img.pixels.as_chunks::<4>().0.iter().enumerate().step_by(3) {
                    if p[3] < 255 {
                        continue;
                    }
                    let (x, y) = (
                        x0 + (k as u32 % img.width) as i32,
                        y0 + (k as u32 / img.width) as i32,
                    );
                    if x < 0 || y < 0 || x >= size || y >= size {
                        continue;
                    }
                    let q = &image.pixels[(y as usize * size as usize + x as usize) * 4..][..3];
                    seen += 1;
                    if p[..3].iter().zip(q).any(|(a, b)| a.abs_diff(*b) > 24) {
                        differ += 1;
                    }
                }
                (seen >= 20).then_some((i, differ * 4 > seen))
            })
            .collect();
        let mut missing: Vec<usize> = checked.iter().filter(|c| c.1).map(|c| c.0).collect();
        if missing.len() * 2 > checked.len() {
            return Vec::new();
        }
        missing.sort_unstable();
        missing
    }

    /// Texels the template covers over the livery: its shown stickers and shapes (not
    /// full-size, not guides), where they are nearly opaque. A layer under them is hidden.
    pub fn covered(&self, layers: &[LayerInfo]) -> Vec<bool> {
        self.template_over(layers, 200)
    }

    /// Texels where the template's shown stickers and shapes (not full-size, not guides) are
    /// drawn over the livery with at least `min_alpha`.
    pub fn template_over(&self, layers: &[LayerInfo], min_alpha: u8) -> Vec<bool> {
        let size = self.size as usize;
        let mut out = vec![false; size * size];
        for (i, l) in layers.iter().enumerate() {
            if !self.visible.get(i).copied().unwrap_or(false)
                || is_guide(l)
                || is_full_size(l, self.size)
            {
                continue;
            }
            let Some(img) = self.decoded.get(&i) else {
                continue;
            };
            let [x0, y0, ..] = l.bbox;
            for (k, p) in img.pixels.as_chunks::<4>().0.iter().enumerate() {
                if p[3] < min_alpha {
                    continue;
                }
                let x = x0 + (k as u32 % img.width) as i32;
                let y = y0 + (k as u32 / img.width) as i32;
                if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                    out[y as usize * size + x as usize] = true;
                }
            }
        }
        out
    }

    /// Everything needed to export, detached from the lock.
    pub fn freeze(&self) -> Frozen {
        Frozen {
            size: self.size,
            visible: self.visible.clone(),
            decoded: self.decoded.clone(),
            top: self.top.clone(),
            edits: self.edits.clone(),
            pieces: self.pieces.clone(),
        }
    }

    /// The top image is set and shown.
    pub fn top_visible(&self) -> bool {
        self.top.as_ref().is_some_and(|t| t.visible)
    }

    /// Visible layers drawing something at (x, y), top to bottom, with their alpha there.
    pub fn layers_at(&self, layers: &[LayerInfo], x: u32, y: u32) -> Vec<(usize, u8)> {
        let (x, y) = (x as i32, y as i32);
        (0..self.visible.len())
            .rev()
            .filter(|&i| self.visible[i])
            .filter_map(|i| {
                let [l, t, r, b] = layers[i].bbox;
                if x < l || x >= r || y < t || y >= b {
                    return None;
                }
                let img = self.decoded.get(&i)?;
                let a =
                    img.pixels[((y - t) as usize * img.width as usize + (x - l) as usize) * 4 + 3];
                (a > 0).then_some((i, a))
            })
            .collect()
    }

    /// Keeps decoded only the visible layers (the rest stays compressed in the disk cache).
    fn sync_decoded(&mut self, cache: &LayerCache) -> Result<(), PsdError> {
        self.decoded.retain(|i, _| self.visible[*i]);
        let missing: Vec<usize> = (0..self.visible.len())
            .filter(|&i| self.visible[i] && !self.decoded.contains_key(&i))
            .collect();
        let loaded: Vec<(usize, Option<RgbaImage>)> = missing
            .par_iter()
            .map(|&i| cache.layer_image(i).map(|img| (i, img)))
            .collect::<Result<_, _>>()?;
        for (i, img) in loaded {
            if let Some(img) = img {
                self.decoded.insert(i, Arc::new(img));
            }
        }
        Ok(())
    }

    /// Recomposes `rect` of level 0, then the matching area of every mip level.
    pub fn recompose(&mut self, cache: &LayerCache, rect: Rect) -> Result<(), PsdError> {
        self.sync_decoded(cache)?;
        let size = self.size as usize;
        let [x0, y0, x1, y1] = rect.map(|v| v as usize);
        let top = self.top.as_ref().filter(|t| t.visible);
        let livery = top.is_some() || !self.edits.is_empty();
        let (under, over) = split(
            &cache.layers,
            &self.decoded,
            |i| self.visible[i],
            self.size,
            livery,
        );
        let parts = Parts {
            size,
            under,
            top,
            edits: &self.edits,
            over,
            labels: self
                .pieces
                .as_ref()
                .or(top.and_then(|t| t.pieces.as_ref()))
                .map(|p| p.labels.as_slice()),
            guides_outside: livery,
        };
        self.image.levels[0]
            .par_chunks_mut(size * 4)
            .enumerate()
            .skip(y0)
            .take(y1 - y0)
            .for_each(|(y, row)| parts.row(&mut row[x0 * 4..x1 * 4], x0, y));
        self.image.rebuild_mips(rect);
        Ok(())
    }
}

/// Where two rasters of pixels differ (`Some(None)`: nowhere); `None` for other rasters.
/// Compares row by row, the part both cover with whole slices.
fn changed_box(a: &Raster, b: &Raster, size: u32) -> Option<Option<Rect>> {
    let (
        Raster::Pixels {
            x0: ax,
            y0: ay,
            w: aw,
            h: ah,
            pixels: ap,
        },
        Raster::Pixels {
            x0: bx,
            y0: by,
            w: bw,
            h: bh,
            pixels: bp,
        },
    ) = (a, b)
    else {
        return None;
    };
    let n = size as i32;
    let clamp = |v: i32| v.clamp(0, n);
    let (ux0, ux1) = (
        clamp((*ax).min(*bx)),
        clamp((ax + *aw as i32).max(bx + *bw as i32)),
    );
    let (uy0, uy1) = (
        clamp((*ay).min(*by)),
        clamp((ay + *ah as i32).max(by + *bh as i32)),
    );
    // The row of a raster at texture row y, clamped to the texture: (x0, pixels).
    fn row(n: i32, x0: i32, y0: i32, w: u32, h: u32, px: &[u8], y: i32) -> Option<(i32, &[u8])> {
        if y < y0 || y >= y0 + h as i32 {
            return None;
        }
        let (s, e) = (x0.clamp(0, n) - x0, (x0 + w as i32).clamp(0, n) - x0);
        let line = &px[(y - y0) as usize * w as usize * 4..][..w as usize * 4];
        (s < e).then(|| (x0 + s, &line[s as usize * 4..e as usize * 4]))
    }
    let transparent = |p: &[u8]| p[3] == 0;
    let mut out: Option<Rect> = None;
    for y in uy0..uy1 {
        let ra = row(n, *ax, *ay, *aw, *ah, ap, y);
        let rb = row(n, *bx, *by, *bw, *bh, bp, y);
        // The texel x of a row, transparent outside it.
        let at = |r: Option<(i32, &[u8])>, x: i32| -> [u8; 4] {
            match r {
                Some((x0, line)) if x >= x0 && ((x - x0) as usize) < line.len() / 4 => {
                    line[(x - x0) as usize * 4..][..4].try_into().unwrap()
                }
                _ => [0; 4],
            }
        };
        let differs = |x: i32| {
            let (p, q) = (at(ra, x), at(rb, x));
            p != q && !(transparent(&p) && transparent(&q))
        };
        // The same row in both: one comparison.
        if let (Some((xa, la)), Some((xb, lb))) = (ra, rb)
            && xa == xb
            && la == lb
        {
            continue;
        }
        let Some(first) = (ux0..ux1).find(|&x| differs(x)) else {
            continue;
        };
        let last = (first..ux1).rev().find(|&x| differs(x)).unwrap_or(first);
        let r = [first as u32, y as u32, last as u32 + 1, y as u32 + 1];
        out = Some(out.map_or(r, |o| union(o, r)));
    }
    Some(out)
}

fn union(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Blends one row of a layer over `row` (which starts at texture x = `x0`).
fn blend_row(row: &mut [u8], x0: i32, y: i32, info: &LayerInfo, img: &RgbaImage) {
    let [l, t, r, b] = info.bbox;
    if y < t || y >= b {
        return;
    }
    let x1 = x0 + (row.len() / 4) as i32;
    let (sx, ex) = (l.max(x0), r.min(x1));
    if sx >= ex {
        return;
    }
    let src_row = (y - t) as usize * img.width as usize;
    for x in sx..ex {
        let s = &img.pixels[(src_row + (x - l) as usize) * 4..][..4];
        let d = &mut row[(x - x0) as usize * 4..][..4];
        over(d, s);
    }
}

const PRECISION_BITS: u32 = 7;

#[inline]
fn shift_div255(a: u32) -> u32 {
    ((a >> 8) + a) >> 8
}

/// Straight-alpha "over", Pillow's `ImagingAlphaComposite` arithmetic.
#[inline]
fn over(d: &mut [u8], s: &[u8]) {
    let sa = s[3] as u32;
    if sa == 0 {
        return;
    }
    if sa == 255 {
        d.copy_from_slice(s);
        return;
    }
    let da = d[3] as u32;
    let blend = da * (255 - sa);
    let outa255 = sa * 255 + blend;
    let coef1 = sa * 255 * 255 * (1 << PRECISION_BITS) / outa255;
    let coef2 = 255 * (1 << PRECISION_BITS) - coef1;
    for c in 0..3 {
        let tmp = s[c] as u32 * coef1 + d[c] as u32 * coef2;
        d[c] = (shift_div255(tmp + (0x80 << PRECISION_BITS)) >> PRECISION_BITS) as u8;
    }
    d[3] = shift_div255(outa255 + 0x80) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blended_raster_mixes_with_what_is_under_it() {
        let grey = |m| {
            Raster::Blend(
                m,
                Box::new(Raster::Pixels {
                    x0: 0,
                    y0: 0,
                    w: 2,
                    h: 1,
                    pixels: vec![128, 128, 128, 255, 128, 128, 128, 255],
                }),
            )
        };
        let mut row = vec![255u8, 255, 255, 255, 200, 0, 0, 255];
        blend_raster(
            &mut row,
            0,
            0,
            &grey(crate::edit::BlendMode::Multiply),
            None,
            2,
        );
        assert_eq!(row, [128, 128, 128, 255, 100, 0, 0, 255]);
        let mut row = vec![0u8, 0, 0, 255, 200, 0, 0, 255];
        blend_raster(
            &mut row,
            0,
            0,
            &grey(crate::edit::BlendMode::Screen),
            None,
            2,
        );
        assert_eq!(row, [128, 128, 128, 255, 228, 128, 128, 255]);
    }

    #[test]
    fn a_material_raster_draws_nothing() {
        let r = Raster::Material(Box::new(Raster::Pixels {
            x0: 0,
            y0: 0,
            w: 2,
            h: 1,
            pixels: vec![255, 0, 0, 255, 255, 0, 0, 255],
        }));
        let mut row = vec![10u8, 20, 30, 255, 10, 20, 30, 255];
        blend_raster(&mut row, 0, 0, &r, None, 2);
        assert_eq!(row, [10, 20, 30, 255, 10, 20, 30, 255]);
    }

    #[test]
    fn over_opaque_and_transparent() {
        let mut d = [10, 20, 30, 255];
        over(&mut d, &[200, 100, 50, 0]);
        assert_eq!(d, [10, 20, 30, 255]);
        over(&mut d, &[200, 100, 50, 255]);
        assert_eq!(d, [200, 100, 50, 255]);
    }

    #[test]
    fn over_half_on_opaque() {
        let mut d = [0, 0, 0, 255];
        over(&mut d, &[255, 255, 255, 128]);
        assert!((127..=129).contains(&d[0]), "{d:?}");
        assert_eq!(d[3], 255);
    }

    #[test]
    fn moving_a_layer_under_others_redraws_only_where_it_was_and_is() {
        let n = 64;
        let cache = LayerCache {
            dir: std::env::temp_dir(),
            header: crate::PsdHeader {
                channels: 4,
                width: n,
                height: n,
            },
            layers: Vec::new(),
            reused: true,
        };
        let square = |x0| {
            Arc::new(Raster::Pixels {
                x0,
                y0: 10,
                w: 4,
                h: 4,
                pixels: vec![200; 4 * 4 * 4],
            })
        };
        // Half transparent over the whole texture, above the square.
        let veil = Arc::new(Raster::Pixels {
            x0: 0,
            y0: 0,
            w: n,
            h: n,
            pixels: [0, 0, 255, 100].repeat((n * n) as usize),
        });
        let mut c = Composite::new(&cache, n, Vec::new()).unwrap();
        c.set_edits(&cache, vec![square(5), veil.clone()], None)
            .unwrap();
        let dirty = c
            .set_edits(&cache, vec![square(20), veil.clone()], None)
            .unwrap();
        assert_eq!(dirty, Some([5, 10, 24, 14]));
        // The same as composed from scratch.
        let mut fresh = Composite::new(&cache, n, Vec::new()).unwrap();
        fresh
            .set_edits(&cache, vec![square(20), veil.clone()], None)
            .unwrap();
        assert!(c.image.levels == fresh.image.levels);
        // A layer added: from it up.
        let dirty = c
            .set_edits(&cache, vec![square(20), square(40), veil], None)
            .unwrap();
        assert_eq!(dirty, Some([40, 10, 44, 14]));
    }

    #[test]
    fn a_stroke_that_grows_changes_only_where_it_grew() {
        let stroke = |w: u32, dots: &[(u32, u32)]| {
            let mut pixels = vec![0u8; (w * 8 * 4) as usize];
            for &(x, y) in dots {
                pixels[((y * w + x) * 4) as usize..][..4].copy_from_slice(&[9, 9, 9, 255]);
            }
            Raster::Pixels {
                x0: 2,
                y0: 2,
                w,
                h: 8,
                pixels,
            }
        };
        let a = stroke(8, &[(1, 1)]);
        let b = stroke(10, &[(1, 1), (9, 3)]);
        assert_eq!(changed_box(&a, &b, 64), Some(Some([11, 5, 12, 6])));
        assert_eq!(changed_box(&a, &stroke(10, &[(1, 1)]), 64), Some(None));
    }

    #[test]
    fn over_on_empty_keeps_source() {
        let mut d = [0, 0, 0, 0];
        over(&mut d, &[200, 100, 50, 77]);
        assert_eq!(d, [200, 100, 50, 77]);
    }
}
