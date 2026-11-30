//! Composition of the visible layers into one RGBA texture (with its mip pyramid for display).
//!
//! v0 composes every layer in "normal" mode (straight-alpha "over"), bottom to top, with the
//! same integer arithmetic as Pillow's `alpha_composite`, so a Python composite of the
//! reference layers can be compared with it. Only the area that changed is recomposed.

use std::collections::HashMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::cache::LayerCache;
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
        let stack: Vec<(&LayerInfo, &RgbaImage)> = (0..self.visible.len())
            .filter(|&i| self.visible[i])
            .filter_map(|i| Some((&cache.layers[i], self.decoded.get(&i)?.as_ref())))
            .collect();
        let size = self.size as usize;
        let [x0, y0, x1, y1] = rect.map(|v| v as usize);
        let top = self.top.as_ref().filter(|t| t.visible);
        self.image.levels[0]
            .par_chunks_mut(size * 4)
            .enumerate()
            .skip(y0)
            .take(y1 - y0)
            .for_each(|(y, row)| {
                let row = &mut row[x0 * 4..x1 * 4];
                row.fill(0);
                for (info, img) in &stack {
                    blend_row(row, x0 as i32, y as i32, info, img);
                }
                if let Some(t) = top {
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
            });
        self.image.rebuild_mips(rect);
        Ok(())
    }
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
    fn over_on_empty_keeps_source() {
        let mut d = [0, 0, 0, 0];
        over(&mut d, &[200, 100, 50, 77]);
        assert_eq!(d, [200, 100, 50, 77]);
    }
}
