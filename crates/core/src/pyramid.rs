//! A square RGBA image with its mip levels, cut into display tiles.

use rayon::prelude::*;

/// Display tiles are this many pixels on a side, at every mip level.
pub const TILE: u32 = 512;

/// A rectangle in texture pixels: (x0, y0, x1, y1), x1 and y1 excluded.
pub type Rect = [u32; 4];

/// RGBA (straight alpha) at full size plus halved levels down to one tile.
pub struct Pyramid {
    pub size: u32,
    /// `levels[k]` is (size >> k)² RGBA pixels.
    pub levels: Vec<Vec<u8>>,
    /// Mip alpha is the strongest of the 4 source pixels instead of their mean: thin lines
    /// stay visible when zoomed out.
    pub keep_lines: bool,
}

impl Pyramid {
    /// Mip levels down to one tile.
    pub fn level_count(size: u32) -> usize {
        let mut n = 1;
        while (size >> (n - 1)) > TILE {
            n += 1;
        }
        n
    }

    /// A transparent pyramid.
    pub fn new(size: u32) -> Self {
        let levels = (0..Self::level_count(size))
            .map(|k| vec![0u8; ((size >> k).max(1) as usize).pow(2) * 4])
            .collect();
        Pyramid {
            size,
            levels,
            keep_lines: false,
        }
    }

    /// Like [`Self::from_rgba`], for line art (outlines) that must not fade out when zoomed out.
    pub fn from_lines(size: u32, pixels: Vec<u8>) -> Self {
        let mut p = Self::new(size);
        p.keep_lines = true;
        p.levels[0] = pixels;
        p.rebuild_mips([0, 0, size, size]);
        p
    }

    /// A pyramid from a full-size RGBA image.
    pub fn from_rgba(size: u32, pixels: Vec<u8>) -> Self {
        let mut p = Self::new(size);
        p.levels[0] = pixels;
        p.rebuild_mips([0, 0, size, size]);
        p
    }

    pub fn level_size(&self, level: usize) -> u32 {
        (self.size >> level).max(1)
    }

    /// Box-filters `rect` (level-0 coordinates) down through the levels, weighting colours by
    /// alpha so thin lines on a transparent background keep their colour.
    pub fn rebuild_mips(&mut self, rect: Rect) {
        let mut r = rect;
        let keep_lines = self.keep_lines;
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
                        let (mut rgb, mut a, mut amax) = ([0u32; 3], 0u32, 0u32);
                        for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                            let p = ((2 * y + dy) * sw + 2 * x + dx) * 4;
                            let pa = src[p + 3] as u32;
                            for c in 0..3 {
                                rgb[c] += src[p + c] as u32 * pa;
                            }
                            a += pa;
                            amax = amax.max(pa);
                        }
                        let o = &mut row[x * 4..x * 4 + 4];
                        match (rgb[0] + a / 2).checked_div(a) {
                            None => o.fill(0),
                            Some(_) => {
                                for c in 0..3 {
                                    o[c] = ((rgb[c] + a / 2) / a) as u8;
                                }
                                o[3] = if keep_lines {
                                    amax as u8
                                } else {
                                    ((a + 2) / 4) as u8
                                };
                            }
                        }
                    }
                });
        }
    }

    /// RGBA at (x, y) of the full-size level.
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

    pub fn all_tiles(&self) -> Vec<(usize, u32, u32)> {
        self.tiles_in([0, 0, self.size, self.size])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_tiles() {
        assert_eq!(Pyramid::level_count(4096), 4); // 4096, 2048, 1024, 512
        assert_eq!(Pyramid::level_count(512), 1);
        let p = Pyramid::new(1024);
        assert_eq!(p.all_tiles().len(), 4 + 1);
        assert_eq!(p.tiles_in([0, 0, 10, 10]), vec![(0, 0, 0), (1, 0, 0)]);
    }

    #[test]
    fn mips_keep_line_colour() {
        // One opaque red pixel among transparent ones stays red (not darkened) one level down.
        let mut px = vec![0u8; 1024 * 1024 * 4];
        px[..4].copy_from_slice(&[255, 0, 0, 255]);
        let p = Pyramid::from_rgba(1024, px);
        assert_eq!(&p.levels[1][..4], &[255, 0, 0, 64]);
    }
}
