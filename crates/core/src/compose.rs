//! Composition of the visible layers into one RGBA texture, plus a mip pyramid for display.
//!
//! v0 composes every layer in "normal" mode (straight-alpha "over"), bottom to top, with the
//! same integer arithmetic as Pillow's `alpha_composite`, so a Python composite of the
//! reference layers can be compared with it. Only the area that changed is recomposed.

use std::collections::HashMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::cache::LayerCache;
use crate::psd::{LayerInfo, PsdError, RgbaImage};

/// Display tiles are this many pixels on a side, at every mip level.
pub const TILE: u32 = 512;

/// A rectangle in texture pixels: (x0, y0, x1, y1), x1 and y1 excluded.
pub type Rect = [u32; 4];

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

/// The composite texture and its mip levels (level k is size >> k).
pub struct Composite {
    pub size: u32,
    pub visible: Vec<bool>,
    /// RGBA, straight alpha. `levels[0]` is full size.
    pub levels: Vec<Vec<u8>>,
    decoded: HashMap<usize, Arc<RgbaImage>>,
}

impl Composite {
    /// Mip levels down to one tile.
    pub fn level_count(size: u32) -> usize {
        let mut n = 1;
        while (size >> (n - 1)) > TILE {
            n += 1;
        }
        n
    }

    pub fn level_size(&self, level: usize) -> u32 {
        (self.size >> level).max(1)
    }

    /// Composes the layers marked visible, from scratch.
    pub fn new(cache: &LayerCache, size: u32, visible: Vec<bool>) -> Result<Self, PsdError> {
        let levels = (0..Self::level_count(size))
            .map(|k| vec![0u8; ((size >> k).max(1) as usize).pow(2) * 4])
            .collect();
        let mut c = Composite {
            size,
            visible,
            levels,
            decoded: HashMap::new(),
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
        self.levels[0]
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
            });
        self.rebuild_mips(rect);
        Ok(())
    }

    /// Box-filters `rect` (level-0 coordinates) down through the pyramid.
    fn rebuild_mips(&mut self, rect: Rect) {
        let mut r = rect;
        for k in 1..self.levels.len() {
            r = [r[0] / 2, r[1] / 2, r[2].div_ceil(2), r[3].div_ceil(2)];
            let (src_levels, dst_levels) = self.levels.split_at_mut(k);
            let src = &src_levels[k - 1];
            let dst = &mut dst_levels[0];
            let sw = (self.size >> (k - 1)) as usize;
            let dw = (self.size >> k) as usize;
            let [x0, y0, x1, y1] = r.map(|v| v as usize);
            dst.par_chunks_mut(dw * 4)
                .enumerate()
                .skip(y0)
                .take(y1 - y0)
                .for_each(|(y, row)| {
                    for x in x0..x1 {
                        let mut acc = [0u32; 4];
                        for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                            let p = ((2 * y + dy) * sw + 2 * x + dx) * 4;
                            for c in 0..4 {
                                acc[c] += src[p + c] as u32;
                            }
                        }
                        for c in 0..4 {
                            row[x * 4 + c] = ((acc[c] + 2) / 4) as u8;
                        }
                    }
                });
        }
    }

    /// RGBA of the composite at (x, y).
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        (x < self.size && y < self.size).then(|| {
            let p = ((y * self.size + x) * 4) as usize;
            self.levels[0][p..p + 4].try_into().unwrap()
        })
    }

    /// Copies one display tile of a level (TILE × TILE, or smaller for the last levels).
    pub fn tile(&self, level: usize, tx: u32, ty: u32) -> (u32, Vec<u8>) {
        let ls = self.level_size(level);
        let t = TILE.min(ls);
        let mut out = Vec::with_capacity((t * t * 4) as usize);
        for y in ty * t..(ty + 1) * t {
            let p = ((y * ls + tx * t) * 4) as usize;
            out.extend_from_slice(&self.levels[level][p..p + (t * 4) as usize]);
        }
        (t, out)
    }

    /// Tiles (level, tx, ty) touched by a level-0 rectangle, at every level.
    pub fn tiles_in(&self, rect: Rect) -> Vec<(usize, u32, u32)> {
        let mut v = Vec::new();
        for level in 0..self.levels.len() {
            let t = TILE.min(self.level_size(level));
            let f = 1u32 << level;
            let (x0, y0) = (rect[0] / f / t, rect[1] / f / t);
            let (x1, y1) = (
                rect[2].div_ceil(f).div_ceil(t),
                rect[3].div_ceil(f).div_ceil(t),
            );
            for ty in y0..y1 {
                for tx in x0..x1 {
                    v.push((level, tx, ty));
                }
            }
        }
        v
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

    #[test]
    fn levels_and_tiles() {
        assert_eq!(Composite::level_count(4096), 4); // 4096, 2048, 1024, 512
        assert_eq!(Composite::level_count(512), 1);
    }
}
