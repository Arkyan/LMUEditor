//! Borders that follow a piece's edge to the texel: bands of colour at exact distances from
//! the edge (the outer edge, the edges of its openings, or both), so a liseré around a window is
//! as wide everywhere, with no gap against the edge and no join.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::pieces::Pieces;

/// Which edges of a piece a border follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Edges {
    /// Every edge: around the piece and around its openings.
    #[default]
    All,
    /// Around the piece only.
    Outer,
    /// Around its openings only (windows, vents: what is not the piece inside it).
    Holes,
}

/// One band of a border: `width` texels of `color`, after the bands before it (from the edge).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub width: f32,
    pub color: [u8; 3],
}

/// Distance of each texel of a piece to its nearest edge of the kind asked: its box
/// (x0, y0, x1, y1) and, row by row over it, the distance from the texel's centre to the edge
/// (infinite off the piece, or with no such edge).
pub struct Distances {
    pub rect: [u32; 4],
    pub dist: Vec<f32>,
}

/// 1D squared distance transform (Felzenszwalb & Huttenlocher) of `f` into `d`.
fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        if f[q].is_infinite() && f[v[k]].is_infinite() {
            continue;
        }
        loop {
            let p = v[k];
            let s =
                ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // First parabola replaced.
                v[0] = q;
                z[0] = f32::NEG_INFINITY;
                z[1] = f32::INFINITY;
                k = 0;
                break;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    if f[v[0]].is_infinite() && (0..=k).all(|i| f[v[i]].is_infinite()) {
        d.fill(f32::INFINITY);
        return;
    }
    let mut j = 0;
    for (q, out) in d.iter_mut().enumerate().take(n) {
        while z[j + 1] < q as f32 {
            j += 1;
        }
        let p = v[j];
        let dq = q as f32 - p as f32;
        *out = dq * dq + f[p];
    }
}

/// Exact Euclidean distance, in texels, from each cell to the nearest source cell.
pub(crate) fn edt(sources: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut g: Vec<f32> = sources
        .iter()
        .map(|&s| if s { 0.0 } else { f32::INFINITY })
        .collect();
    let m = w.max(h);
    let (mut f, mut d) = (vec![0f32; m], vec![0f32; m]);
    let (mut v, mut z) = (vec![0usize; m], vec![0f32; m + 1]);
    for x in 0..w {
        for y in 0..h {
            f[y] = g[y * w + x];
        }
        edt_1d(&f[..h], &mut d[..h], &mut v, &mut z);
        for y in 0..h {
            g[y * w + x] = d[y];
        }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&g[y * w..(y + 1) * w]);
        edt_1d(&f[..w], &mut d[..w], &mut v, &mut z);
        g[y * w..(y + 1) * w].copy_from_slice(&d[..w]);
    }
    g.iter_mut().for_each(|v| *v = v.sqrt());
    g
}

/// Distances to the edges of a piece.
pub fn distances(pieces: &Pieces, id: u16, edges: Edges) -> Option<Distances> {
    let piece = pieces.piece(id)?;
    let n = pieces.size as i64;
    // One texel around the box: the outside always shows.
    let [bx0, by0, bx1, by1] = piece.bbox.map(|v| v as i64);
    let (x0, y0) = (bx0 - 1, by0 - 1);
    let (w, h) = ((bx1 - bx0 + 2) as usize, (by1 - by0 + 2) as usize);
    let inside = |x: usize, y: usize| {
        let (gx, gy) = (x0 + x as i64, y0 + y as i64);
        gx >= 0 && gy >= 0 && gx < n && gy < n && pieces.labels[(gy * n + gx) as usize] == id
    };
    let mut is_piece = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            is_piece[y * w + x] = inside(x, y);
        }
    }
    // What is not the piece and reaches the box's border is outside; the rest, openings.
    let mut outside = vec![false; w * h];
    if edges != Edges::All {
        let mut queue = VecDeque::new();
        for x in 0..w {
            for y in [0, h - 1] {
                queue.push_back((x, y));
            }
        }
        for y in 0..h {
            for x in [0, w - 1] {
                queue.push_back((x, y));
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let i = y * w + x;
            if is_piece[i] || outside[i] {
                continue;
            }
            outside[i] = true;
            if x > 0 {
                queue.push_back((x - 1, y));
            }
            if x + 1 < w {
                queue.push_back((x + 1, y));
            }
            if y > 0 {
                queue.push_back((x, y - 1));
            }
            if y + 1 < h {
                queue.push_back((x, y + 1));
            }
        }
    }
    let sources: Vec<bool> = (0..w * h)
        .map(|i| {
            !is_piece[i]
                && match edges {
                    Edges::All => true,
                    Edges::Outer => outside[i],
                    Edges::Holes => !outside[i],
                }
        })
        .collect();
    if !sources.iter().any(|&s| s) {
        return None;
    }
    let mut dist = edt(&sources, w, h);
    for (d, p) in dist.iter_mut().zip(&is_piece) {
        if !p {
            *d = f32::INFINITY;
        }
    }
    // Back to the piece's own box.
    let (pw, ph) = ((bx1 - bx0) as usize, (by1 - by0) as usize);
    let mut out = vec![f32::INFINITY; pw * ph];
    for y in 0..ph {
        out[y * pw..(y + 1) * pw].copy_from_slice(&dist[(y + 1) * w + 1..(y + 1) * w + 1 + pw]);
    }
    Some(Distances {
        rect: piece.bbox,
        dist: out,
    })
}

/// The border drawn: straight RGBA over the box of the texels it covers (x0, y0, w, h), or
/// `None` if it covers none. A texel takes each band in the share of it the band covers (so the
/// inner side and the joins between colours are smooth); only the area given is drawn, if one.
pub fn render(
    d: &Distances,
    bands: &[Band],
    area: Option<[u32; 4]>,
) -> Option<(i32, i32, u32, u32, Vec<u8>)> {
    let total: f32 = bands.iter().map(|b| b.width.max(0.0)).sum();
    if total <= 0.0 {
        return None;
    }
    let [rx0, ry0, rx1, ry1] = d.rect;
    let [ax0, ay0, ax1, ay1] = area.unwrap_or(d.rect);
    let (x0, y0) = (rx0.max(ax0), ry0.max(ay0));
    let (x1, y1) = (rx1.min(ax1), ry1.min(ay1));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let rw = (rx1 - rx0) as usize;
    let (w, h) = (x1 - x0, y1 - y0);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let mut any = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let dc = d.dist[(y - ry0) as usize * rw + (x - rx0) as usize];
            // The texel spans [e - 0.5, e + 0.5] in distance from the edge.
            let e = dc - 0.5;
            if !e.is_finite() || e - 0.5 >= total {
                continue;
            }
            let (lo, hi) = ((e - 0.5).max(0.0), e + 0.5);
            let mut start = 0.0;
            let (mut cover, mut rgb) = (0.0f32, [0.0f32; 3]);
            for b in bands {
                let end = start + b.width.max(0.0);
                let part = (hi.min(end) - lo.max(start)).max(0.0);
                if part > 0.0 {
                    cover += part;
                    for (v, c) in rgb.iter_mut().zip(b.color) {
                        *v += c as f32 * part;
                    }
                }
                start = end;
            }
            if cover <= 0.0 {
                continue;
            }
            let span = hi - lo;
            let alpha = (cover / span.max(1e-3)).min(1.0);
            let i = (((y - y0) * w + (x - x0)) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (rgb[k] / cover).round() as u8;
            }
            px[i + 3] = (alpha * 255.0).round() as u8;
            any = true;
        }
    }
    any.then_some((x0 as i32, y0 as i32, w, h, px))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::{MaskSource, Mirror, Piece};

    /// 64 x 64: piece 1 a square (8..56) with a square opening (24..40) in it.
    fn framed() -> Pieces {
        let n = 64usize;
        let mut labels = vec![0u16; n * n];
        for y in 8..56 {
            for x in 8..56 {
                let hole = (24..40).contains(&x) && (24..40).contains(&y);
                if !hole {
                    labels[y * n + x] = 1;
                }
            }
        }
        Pieces {
            size: n as u32,
            source: MaskSource::MaskLayer(0),
            axis2: n as u32,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![Piece {
                id: 1,
                bbox: [8, 8, 56, 56],
                area: 48 * 48 - 16 * 16,
                mirror: Mirror::None,
                mirror_share: 0.0,
                materials: [1.0, 0.0, 0.0, 0.0],
            }],
            labels,
            materials: vec![0; n * n],
        }
    }

    fn at(r: &(i32, i32, u32, u32, Vec<u8>), x: i32, y: i32) -> [u8; 4] {
        let (x0, y0, w, h, px) = r;
        if x < *x0 || y < *y0 || x >= x0 + *w as i32 || y >= y0 + *h as i32 {
            return [0; 4];
        }
        let i = (((y - y0) as u32 * w + (x - x0) as u32) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn distances_are_exact() {
        let mut f = vec![false; 25];
        f[12] = true;
        let d = edt(&f, 5, 5);
        assert_eq!(d[12], 0.0);
        assert!((d[0] - 8f32.sqrt()).abs() < 1e-5);
        assert!((d[14] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn distances_match_brute_force() {
        let mut seed = 7u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for (w, h) in [(17usize, 9usize), (1, 12), (23, 23), (40, 3)] {
            let f: Vec<bool> = (0..w * h).map(|_| rnd() % 9 == 0).collect();
            let d = edt(&f, w, h);
            for y in 0..h {
                for x in 0..w {
                    let best = (0..w * h)
                        .filter(|&i| f[i])
                        .map(|i| {
                            let (sx, sy) = ((i % w) as f32, (i / w) as f32);
                            ((sx - x as f32).powi(2) + (sy - y as f32).powi(2)).sqrt()
                        })
                        .fold(f32::INFINITY, f32::min);
                    let got = d[y * w + x];
                    assert!(
                        (got - best).abs() < 1e-3 || (got.is_infinite() && best.is_infinite()),
                        "{w}x{h} at ({x}, {y}): {got} vs {best}"
                    );
                }
            }
        }
    }

    #[test]
    fn bands_hug_the_openings_with_no_gap() {
        let p = framed();
        let grey = [50, 52, 58];
        let red = [200, 20, 40];
        let bands = [
            Band {
                width: 2.0,
                color: grey,
            },
            Band {
                width: 3.0,
                color: red,
            },
        ];
        let holes = distances(&p, 1, Edges::Holes).unwrap();
        let r = render(&holes, &bands, None).unwrap();
        // Right against the opening (x 24..40): grey, then red, then nothing.
        assert_eq!(at(&r, 32, 23), [50, 52, 58, 255]);
        assert_eq!(at(&r, 32, 22), [50, 52, 58, 255]);
        assert_eq!(at(&r, 32, 21), [200, 20, 40, 255]);
        assert_eq!(at(&r, 32, 19), [200, 20, 40, 255]);
        assert_eq!(at(&r, 32, 18)[3], 0);
        // Same on every side: as wide everywhere.
        assert_eq!(at(&r, 40, 32), [50, 52, 58, 255]);
        assert_eq!(at(&r, 44, 32), [200, 20, 40, 255]);
        assert_eq!(at(&r, 45, 32)[3], 0);
        // Not along the outer edge.
        assert_eq!(at(&r, 8, 32)[3], 0);
        // The outer edge only.
        let outer = distances(&p, 1, Edges::Outer).unwrap();
        let r = render(&outer, &bands, None).unwrap();
        assert_eq!(at(&r, 8, 32), [50, 52, 58, 255]);
        assert_eq!(at(&r, 32, 23)[3], 0);
        // Rounded corner of the band around the opening: in between, partly covered.
        let r = render(&holes, &bands, None).unwrap();
        let corner = at(&r, 19, 19)[3];
        assert!(corner < 255, "{corner}");
        // Only within an area.
        let r = render(&holes, &bands, Some([24, 0, 64, 64])).unwrap();
        assert_eq!(at(&r, 20, 32)[3], 0);
        assert_eq!(at(&r, 41, 32)[3], 255);
        // A piece without opening: no hole edge to follow.
        let mut q = framed();
        q.labels.iter_mut().enumerate().for_each(|(i, l)| {
            let (x, y) = (i % 64, i / 64);
            if (8..56).contains(&x) && (8..56).contains(&y) {
                *l = 1;
            }
        });
        assert!(distances(&q, 1, Edges::Holes).is_none());
    }
}
