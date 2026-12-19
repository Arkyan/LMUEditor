//! Images out of their rectangle: four corners moved (a perspective, a slant), or a text laid
//! along a line.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Placed pixels: x0, y0, width, height, straight-alpha RGBA.
pub type Placed = (i32, i32, u32, u32, Vec<u8>);

/// How far each corner of an image, a text or a zone is moved from its place, in parts of its
/// width (x) and of its height (y): top left, top right, bottom right, bottom left. All zero:
/// as it is.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Warp(pub [[f32; 2]; 4]);

/// The simple moves of a warp, each a setting of its own: they add up, and to the corners
/// moved one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// The top slides right, the bottom left (an italic): 1 leans it by its own height.
    SlantX,
    /// The right side slides down, the left one up: 1 drops it by its own width.
    SlantY,
    /// The top narrower, the bottom wider (seen from below).
    PerspectiveV,
    /// The right side shorter, the left one taller (seen from the left).
    PerspectiveH,
}

impl Move {
    pub const ALL: [Move; 4] = [
        Move::SlantX,
        Move::SlantY,
        Move::PerspectiveH,
        Move::PerspectiveV,
    ];

    /// What one unit of it adds to each corner.
    fn pattern(self) -> [[f32; 2]; 4] {
        match self {
            Move::SlantX => [[1.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [-1.0, 0.0]],
            Move::SlantY => [[0.0, -1.0], [0.0, 1.0], [0.0, 1.0], [0.0, -1.0]],
            Move::PerspectiveV => [[1.0, 0.0], [-1.0, 0.0], [1.0, 0.0], [-1.0, 0.0]],
            Move::PerspectiveH => [[0.0, -1.0], [0.0, 1.0], [0.0, -1.0], [0.0, 1.0]],
        }
    }

    /// What one unit moves a corner by, in parts of the size. A slant is a lean, the same
    /// for a wide text and a square logo: measured against the other side of the image.
    fn unit(self, size: [f32; 2]) -> f32 {
        let [w, h] = size.map(|v| v.max(1e-3));
        match self {
            Move::SlantX => 0.5 * h / w,
            Move::SlantY => 0.5 * w / h,
            Move::PerspectiveV | Move::PerspectiveH => 1.0,
        }
    }
}

/// Farthest a corner goes, in parts of the size.
const LIMIT: f32 = 3.0;

impl Warp {
    pub fn is_none(&self) -> bool {
        self.0
            .iter()
            .all(|c| c[0].abs() < 1e-4 && c[1].abs() < 1e-4)
    }

    /// Kept within reason (a corner three sizes away at most), not a number left out.
    pub fn checked(self) -> Self {
        Warp(self.0.map(|c| {
            c.map(|v| {
                if v.is_finite() {
                    v.clamp(-LIMIT, LIMIT)
                } else {
                    0.0
                }
            })
        }))
    }

    /// How much of a simple move it holds, for an image of this size (width, height).
    pub fn get(&self, m: Move, size: [f32; 2]) -> f32 {
        let p = m.pattern();
        let mut sum = 0.0;
        for (c, q) in self.0.iter().zip(p) {
            sum += c[0] * q[0] + c[1] * q[1];
        }
        sum / 4.0 / m.unit(size)
    }

    /// Sets a simple move, the rest of the warp kept.
    pub fn set(&mut self, m: Move, value: f32, size: [f32; 2]) {
        let d = (value - self.get(m, size)) * m.unit(size);
        for (c, q) in self.0.iter_mut().zip(m.pattern()) {
            c[0] += d * q[0];
            c[1] += d * q[1];
        }
        *self = self.checked();
    }

    /// The same shape seen in a mirror across its vertical middle, the image not flipped.
    pub fn flipped_x(&self) -> Self {
        let [tl, tr, br, bl] = self.0;
        let f = |c: [f32; 2]| [-c[0], c[1]];
        Warp([f(tr), f(tl), f(bl), f(br)])
    }

    /// The same shape seen in a mirror across its horizontal middle, the image not flipped.
    pub fn flipped_y(&self) -> Self {
        let [tl, tr, br, bl] = self.0;
        let f = |c: [f32; 2]| [c[0], -c[1]];
        Warp([f(bl), f(br), f(tr), f(tl)])
    }

    /// Its corners from the centre of a `w` × `h` image, before any turn.
    pub fn corners(&self, w: f32, h: f32) -> [[f32; 2]; 4] {
        let base = [
            [-w / 2.0, -h / 2.0],
            [w / 2.0, -h / 2.0],
            [w / 2.0, h / 2.0],
            [-w / 2.0, h / 2.0],
        ];
        let mut out = base;
        for (o, c) in out.iter_mut().zip(self.0) {
            o[0] += c[0] * w;
            o[1] += c[1] * h;
        }
        out
    }

    /// The warp that puts the corners of a `w` × `h` image there (from its centre).
    pub fn from_corners(corners: [[f32; 2]; 4], w: f32, h: f32) -> Self {
        let (w, h) = (w.max(1.0), h.max(1.0));
        let base = Warp::default().corners(w, h);
        let mut out = [[0.0; 2]; 4];
        for i in 0..4 {
            out[i] = [
                (corners[i][0] - base[i][0]) / w,
                (corners[i][1] - base[i][1]) / h,
            ];
        }
        Warp(out).checked()
    }
}

/// Premultiplied bilinear sample of `src` at pixel centre coordinates (`u`, `v`); `clamp`:
/// its edge texels go on outside it (else it is transparent there).
fn sample(src: &image::RgbaImage, u: f32, v: f32, clamp: bool) -> [f32; 4] {
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let raw = src.as_raw();
    let texel = |x: i32, y: i32| -> [f32; 4] {
        let (x, y) = if clamp {
            (x.clamp(0, sw - 1), y.clamp(0, sh - 1))
        } else if x < 0 || y < 0 || x >= sw || y >= sh {
            return [0.0; 4];
        } else {
            (x, y)
        };
        let p = &raw[(y as usize * sw as usize + x as usize) * 4..][..4];
        let a = p[3] as f32 / 255.0;
        [
            p[0] as f32 * a,
            p[1] as f32 * a,
            p[2] as f32 * a,
            p[3] as f32,
        ]
    };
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
        s[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
    }
    s
}

/// A premultiplied sample as a straight-alpha pixel.
fn straight(s: [f32; 4]) -> [u8; 4] {
    if s[3] < 0.5 {
        return [0; 4];
    }
    let a = s[3] / 255.0;
    [
        (s[0] / a).round().clamp(0.0, 255.0) as u8,
        (s[1] / a).round().clamp(0.0, 255.0) as u8,
        (s[2] / a).round().clamp(0.0, 255.0) as u8,
        s[3].round().clamp(0.0, 255.0) as u8,
    ]
}

/// The matrix that sends the unit square onto a quad (its corners in the order of the
/// square's: 0,0 then 1,0 then 1,1 then 0,1).
fn square_to_quad(q: [[f32; 2]; 4]) -> [[f64; 3]; 3] {
    let p = q.map(|c| [c[0] as f64, c[1] as f64]);
    let (sx, sy) = (
        p[0][0] - p[1][0] + p[2][0] - p[3][0],
        p[0][1] - p[1][1] + p[2][1] - p[3][1],
    );
    let (dx1, dy1) = (p[1][0] - p[2][0], p[1][1] - p[2][1]);
    let (dx2, dy2) = (p[3][0] - p[2][0], p[3][1] - p[2][1]);
    let den = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if (sx.abs() < 1e-9 && sy.abs() < 1e-9) || den.abs() < 1e-12 {
        (0.0, 0.0)
    } else {
        ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den)
    };
    [
        [
            p[1][0] - p[0][0] + g * p[1][0],
            p[3][0] - p[0][0] + h * p[3][0],
            p[0][0],
        ],
        [
            p[1][1] - p[0][1] + g * p[1][1],
            p[3][1] - p[0][1] + h * p[3][1],
            p[0][1],
        ],
        [g, h, 1.0],
    ]
}

/// The adjugate of a 3 × 3 matrix: its inverse, to a factor.
fn adjugate(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [
            m[1][1] * m[2][2] - m[1][2] * m[2][1],
            m[0][2] * m[2][1] - m[0][1] * m[2][2],
            m[0][1] * m[1][2] - m[0][2] * m[1][1],
        ],
        [
            m[1][2] * m[2][0] - m[1][0] * m[2][2],
            m[0][0] * m[2][2] - m[0][2] * m[2][0],
            m[0][2] * m[1][0] - m[0][0] * m[1][2],
        ],
        [
            m[1][0] * m[2][1] - m[1][1] * m[2][0],
            m[0][1] * m[2][0] - m[0][0] * m[2][1],
            m[0][0] * m[1][1] - m[0][1] * m[1][0],
        ],
    ]
}

/// Largest side of what a warp draws.
const MAX_SIDE: i32 = 8192;

/// Draws `src` in perspective: the corners of its `inner` box (x0, y0, x1, y1 in its own
/// pixels: the image itself, without the contour or the shadow around it) go to `corners`
/// (texture pixels: top left, top right, bottom right, bottom left), what is around the box
/// following. 3 × 3 samples per texel: its edges are smooth, and it stays clean where it
/// shrinks.
pub fn quad(src: &image::RgbaImage, inner: [f32; 4], corners: [[f32; 2]; 4]) -> Option<Placed> {
    let (iw, ih) = ((inner[2] - inner[0]) as f64, (inner[3] - inner[1]) as f64);
    if src.width() == 0
        || src.height() == 0
        || iw < 1e-3
        || ih < 1e-3
        || corners.iter().flatten().any(|v| !v.is_finite())
    {
        return None;
    }
    let m = square_to_quad(corners);
    // The whole image, in parts of its box; only the box if the rest would go past the
    // horizon of the perspective.
    let (w, h) = (src.width() as f64, src.height() as f64);
    let whole = [
        -(inner[0] as f64) / iw,
        -(inner[1] as f64) / ih,
        (w - inner[0] as f64) / iw,
        (h - inner[1] as f64) / ih,
    ];
    let forward = |u: f64, v: f64| {
        let k = m[2][0] * u + m[2][1] * v + m[2][2];
        (k > 0.05).then(|| {
            [
                (m[0][0] * u + m[0][1] * v + m[0][2]) / k,
                (m[1][0] * u + m[1][1] * v + m[1][2]) / k,
            ]
        })
    };
    let ends = |r: [f64; 4]| [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])];
    let (range, shown): ([f64; 4], Vec<[f64; 2]>) = {
        let all: Vec<_> = ends(whole)
            .iter()
            .filter_map(|(u, v)| forward(*u, *v))
            .collect();
        if all.len() == 4 {
            (whole, all)
        } else {
            let unit = [0.0, 0.0, 1.0, 1.0];
            (
                unit,
                corners.iter().map(|c| [c[0] as f64, c[1] as f64]).collect(),
            )
        }
    };
    let min_x = shown.iter().map(|c| c[0]).fold(f64::MAX, f64::min).floor() as i32;
    let min_y = shown.iter().map(|c| c[1]).fold(f64::MAX, f64::min).floor() as i32;
    let max_x = shown.iter().map(|c| c[0]).fold(f64::MIN, f64::max).ceil() as i32;
    let max_y = shown.iter().map(|c| c[1]).fold(f64::MIN, f64::max).ceil() as i32;
    let (ow, oh) = (
        (max_x - min_x).clamp(1, MAX_SIDE) as u32,
        (max_y - min_y).clamp(1, MAX_SIDE) as u32,
    );
    let inv = adjugate(m);
    // The sign of the last coordinate inside the quad (at its middle).
    let (mx, my) = (
        corners.iter().map(|c| c[0] as f64).sum::<f64>() / 4.0,
        corners.iter().map(|c| c[1] as f64).sum::<f64>() / 4.0,
    );
    let sign = (inv[2][0] * mx + inv[2][1] * my + inv[2][2]).signum();
    let (ix, iy) = (inner[0] as f64, inner[1] as f64);
    const N: usize = 3;
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    out.par_chunks_mut(ow as usize * 4)
        .enumerate()
        .for_each(|(row, line)| {
            for col in 0..ow as usize {
                let mut acc = [0f32; 4];
                for sy in 0..N {
                    for sx in 0..N {
                        let x = min_x as f64 + col as f64 + (sx as f64 + 0.5) / N as f64;
                        let y = min_y as f64 + row as f64 + (sy as f64 + 0.5) / N as f64;
                        let k = (inv[2][0] * x + inv[2][1] * y + inv[2][2]) * sign;
                        if k <= 1e-12 {
                            continue;
                        }
                        let u = (inv[0][0] * x + inv[0][1] * y + inv[0][2]) * sign / k;
                        let v = (inv[1][0] * x + inv[1][1] * y + inv[1][2]) * sign / k;
                        if u < range[0] || v < range[1] || u > range[2] || v > range[3] {
                            continue;
                        }
                        let s = sample(
                            src,
                            (ix + u * iw - 0.5) as f32,
                            (iy + v * ih - 0.5) as f32,
                            true,
                        );
                        for c in 0..4 {
                            acc[c] += s[c];
                        }
                    }
                }
                let n = (N * N) as f32;
                let px = straight(acc.map(|v| v / n));
                line[col * 4..col * 4 + 4].copy_from_slice(&px);
            }
        });
    Some((min_x, min_y, ow, oh, out))
}

/// A line by its length: where it is `s` along it and which way it goes there. Before its
/// start and after its end it goes on straight.
struct Along {
    points: Vec<[f32; 2]>,
    /// Length up to each point.
    at: Vec<f32>,
}

impl Along {
    fn new(line: &[[f32; 2]]) -> Option<Self> {
        let mut points: Vec<[f32; 2]> = Vec::with_capacity(line.len());
        for p in line {
            if !p[0].is_finite() || !p[1].is_finite() {
                return None;
            }
            if points
                .last()
                .is_none_or(|l| (l[0] - p[0]).hypot(l[1] - p[1]) > 1e-3)
            {
                points.push(*p);
            }
        }
        if points.len() < 2 {
            return None;
        }
        let mut at = vec![0.0f32];
        for w in points.windows(2) {
            let d = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            at.push(at.last().unwrap() + d);
        }
        Some(Along { points, at })
    }

    fn length(&self) -> f32 {
        *self.at.last().unwrap()
    }

    fn point(&self, s: f32) -> [f32; 2] {
        let n = self.points.len();
        let i = if s <= 0.0 {
            0
        } else if s >= self.length() {
            n - 2
        } else {
            self.at.partition_point(|a| *a <= s).clamp(1, n - 1) - 1
        };
        let (a, b) = (self.points[i], self.points[i + 1]);
        let len = (self.at[i + 1] - self.at[i]).max(1e-6);
        let t = (s - self.at[i]) / len;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// Unit direction at `s`, smoothed over `span`.
    fn direction(&self, s: f32, span: f32) -> [f32; 2] {
        let (a, b) = (self.point(s - span), self.point(s + span));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-6);
        [dx / l, dy / l]
    }
}

/// Cells of the mesh a bent image is drawn with, in texels.
const CELL: f32 = 4.0;

/// Bends `src` along a line (points from an origin, in reading order): its middle on the
/// line's, its columns across the line, `offset` texels from it towards its top. Returns the
/// image and where its centre is from the origin.
pub fn along(
    src: &image::RgbaImage,
    line: &[[f32; 2]],
    offset: f32,
) -> Option<(image::RgbaImage, [f32; 2])> {
    let path = Along::new(line)?;
    let (w, h) = (src.width() as f32, src.height() as f32);
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let offset = if offset.is_finite() { offset } else { 0.0 };
    let (nu, nv) = (
        ((w / CELL).ceil() as usize).max(1),
        ((h / CELL).ceil() as usize).max(1),
    );
    let start = (path.length() - w) / 2.0;
    // The mesh: for each column, its point on the line and its way up.
    let mut verts = vec![[0f32; 2]; (nu + 1) * (nv + 1)];
    for k in 0..=nu {
        let u = k as f32 * w / nu as f32;
        let p = path.point(start + u);
        let t = path.direction(start + u, CELL);
        let up = [t[1], -t[0]];
        for j in 0..=nv {
            let v = j as f32 * h / nv as f32;
            let d = offset + h / 2.0 - v;
            verts[j * (nu + 1) + k] = [p[0] + up[0] * d, p[1] + up[1] * d];
        }
    }
    let min_x = verts.iter().map(|c| c[0]).fold(f32::MAX, f32::min).floor() - 1.0;
    let min_y = verts.iter().map(|c| c[1]).fold(f32::MAX, f32::min).floor() - 1.0;
    let max_x = verts.iter().map(|c| c[0]).fold(f32::MIN, f32::max).ceil() + 1.0;
    let max_y = verts.iter().map(|c| c[1]).fold(f32::MIN, f32::max).ceil() + 1.0;
    let ow = ((max_x - min_x) as i32).clamp(1, MAX_SIDE) as usize;
    let oh = ((max_y - min_y) as i32).clamp(1, MAX_SIDE) as usize;
    let mut out = vec![0u8; ow * oh * 4];
    // Each cell as two triangles, the image's coordinates carried across them.
    let mut tri = |p: [[f32; 2]; 3], uv: [[f32; 2]; 3]| {
        let area =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-6 {
            return;
        }
        let x0 = (p.iter().map(|c| c[0]).fold(f32::MAX, f32::min) - min_x).floor() as i32;
        let y0 = (p.iter().map(|c| c[1]).fold(f32::MAX, f32::min) - min_y).floor() as i32;
        let x1 = (p.iter().map(|c| c[0]).fold(f32::MIN, f32::max) - min_x).ceil() as i32;
        let y1 = (p.iter().map(|c| c[1]).fold(f32::MIN, f32::max) - min_y).ceil() as i32;
        for y in y0.max(0)..y1.min(oh as i32) {
            for x in x0.max(0)..x1.min(ow as i32) {
                let (px, py) = (min_x + x as f32 + 0.5, min_y + y as f32 + 0.5);
                let b0 = ((p[1][0] - px) * (p[2][1] - py) - (p[2][0] - px) * (p[1][1] - py)) / area;
                let b1 = ((p[2][0] - px) * (p[0][1] - py) - (p[0][0] - px) * (p[2][1] - py)) / area;
                let b2 = 1.0 - b0 - b1;
                if b0 < -1e-3 || b1 < -1e-3 || b2 < -1e-3 {
                    continue;
                }
                let u = b0 * uv[0][0] + b1 * uv[1][0] + b2 * uv[2][0];
                let v = b0 * uv[0][1] + b1 * uv[1][1] + b2 * uv[2][1];
                let texel = straight(sample(src, u - 0.5, v - 0.5, false));
                let o = (y as usize * ow + x as usize) * 4;
                // Where the mesh folds over itself (a tight bend), the most opaque wins.
                if texel[3] >= out[o + 3] {
                    out[o..o + 4].copy_from_slice(&texel);
                }
            }
        }
    };
    for j in 0..nv {
        for k in 0..nu {
            let at = |k: usize, j: usize| verts[j * (nu + 1) + k];
            let uv = |k: usize, j: usize| [k as f32 * w / nu as f32, j as f32 * h / nv as f32];
            let (a, b, c, d) = (at(k, j), at(k + 1, j), at(k + 1, j + 1), at(k, j + 1));
            let (ta, tb, tc, td) = (uv(k, j), uv(k + 1, j), uv(k + 1, j + 1), uv(k, j + 1));
            tri([a, b, c], [ta, tb, tc]);
            tri([a, c, d], [ta, tc, td]);
        }
    }
    let img = image::RgbaImage::from_raw(ow as u32, oh as u32, out)?;
    Some((img, [min_x + ow as f32 / 2.0, min_y + oh as f32 / 2.0]))
}

/// The most an arc bends, in parts of its length: past it, a full circle.
pub const MAX_BEND: f32 = 0.3;

/// An arc of circle `length` long (a text's width): flat at 0, its middle `bend` texels above
/// its ends (below when negative), from left to right around the origin's vertical.
pub fn arc(length: f32, bend: f32) -> Vec<[f32; 2]> {
    let length = length.max(2.0);
    let ratio = (bend.abs() / length).min(MAX_BEND);
    if !bend.is_finite() || ratio < 1e-4 {
        return vec![[-length / 2.0, 0.0], [length / 2.0, 0.0]];
    }
    // Half its angle: (1 - cos a) / (2 a) = bend / length, which grows with a.
    let (mut lo, mut hi) = (1e-4f32, std::f32::consts::PI);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if (1.0 - mid.cos()) / (2.0 * mid) < ratio {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let half = (lo + hi) / 2.0;
    let radius = length / (2.0 * half);
    let up = if bend > 0.0 { -1.0 } else { 1.0 };
    let steps = ((length / 4.0).ceil() as usize).clamp(8, 2048);
    (0..=steps)
        .map(|k| {
            let t = -half + 2.0 * half * k as f32 / steps as f32;
            [radius * t.sin(), up * radius * (t.cos() - half.cos())]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> image::RgbaImage {
        // Left half red, right half blue, opaque.
        image::RgbaImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        })
    }

    fn at(p: &Placed, x: i32, y: i32) -> [u8; 4] {
        let (x0, y0, w, h, px) = p;
        let (cx, cy) = (x - x0, y - y0);
        if cx < 0 || cy < 0 || cx >= *w as i32 || cy >= *h as i32 {
            return [0; 4];
        }
        let o = (cy as usize * *w as usize + cx as usize) * 4;
        [px[o], px[o + 1], px[o + 2], px[o + 3]]
    }

    #[test]
    fn simple_moves_add_up_and_read_back() {
        let mut w = Warp::default();
        assert!(w.is_none());
        // A square: a slant of 0.2 slides the top and the bottom by a tenth of its side.
        let sq = [100.0, 100.0];
        w.set(Move::SlantX, 0.2, sq);
        assert!((w.0[0][0] - 0.1).abs() < 1e-5 && (w.0[3][0] + 0.1).abs() < 1e-5);
        w.set(Move::PerspectiveH, 0.1, sq);
        assert!((w.get(Move::SlantX, sq) - 0.2).abs() < 1e-5);
        assert!((w.get(Move::PerspectiveH, sq) - 0.1).abs() < 1e-5);
        assert!(w.get(Move::SlantY, sq).abs() < 1e-5 && w.get(Move::PerspectiveV, sq).abs() < 1e-5);
        // The same lean on a wide text moves its corners by less of its width.
        let wide = [500.0, 100.0];
        let mut t = Warp::default();
        t.set(Move::SlantX, 0.2, wide);
        assert!((t.0[0][0] - 0.02).abs() < 1e-5);
        assert!((t.get(Move::SlantX, wide) - 0.2).abs() < 1e-5);
        // A corner moved by hand stays when a setting changes.
        w.0[2][0] += 0.3;
        let before = w.0[2][0];
        let slant = w.get(Move::SlantY, sq);
        w.set(Move::SlantY, slant + 0.1, sq);
        assert!((w.0[2][0] - before).abs() < 1e-5);
        w.set(Move::SlantX, 0.0, sq);
        w.set(Move::PerspectiveH, 0.0, sq);
        w.set(Move::SlantY, 0.0, sq);
        assert!(!w.is_none(), "the corner moved by hand is still there");
        // Corners and back.
        let c = w.corners(200.0, 100.0);
        let back = Warp::from_corners(c, 200.0, 100.0);
        for i in 0..4 {
            assert!((back.0[i][0] - w.0[i][0]).abs() < 1e-4);
            assert!((back.0[i][1] - w.0[i][1]).abs() < 1e-4);
        }
        // Out of reach or not a number: kept sane.
        let wild = Warp([[f32::NAN, 99.0], [0.0; 2], [0.0; 2], [0.0; 2]]).checked();
        assert_eq!(wild.0[0], [0.0, LIMIT]);
    }

    #[test]
    fn a_quad_keeps_the_image_inside_its_corners() {
        let src = card();
        // As it is, at (100, 50): the same pixels.
        let full = [0.0, 0.0, 40.0, 20.0];
        let same = quad(
            &src,
            full,
            [[100.0, 50.0], [140.0, 50.0], [140.0, 70.0], [100.0, 70.0]],
        )
        .unwrap();
        assert_eq!((same.0, same.1, same.2, same.3), (100, 50, 40, 20));
        assert_eq!(at(&same, 105, 55), [255, 0, 0, 255]);
        assert_eq!(at(&same, 135, 65), [0, 0, 255, 255]);
        // A slant: the top slides 20 to the right.
        let slant = quad(
            &src,
            full,
            [[120.0, 50.0], [160.0, 50.0], [140.0, 70.0], [100.0, 70.0]],
        )
        .unwrap();
        assert_eq!(at(&slant, 102, 51)[3], 0, "outside the slanted edge");
        assert_eq!(at(&slant, 125, 51), [255, 0, 0, 255]);
        assert_eq!(at(&slant, 155, 51), [0, 0, 255, 255]);
        assert_eq!(at(&slant, 104, 68), [255, 0, 0, 255]);
        // Its slanted edge is smooth.
        let edge: Vec<u8> = (100..125).map(|x| at(&slant, x, 60)[3]).collect();
        assert!(edge.iter().any(|a| *a > 0 && *a < 255), "{edge:?}");
        // A perspective: the right side half as tall, so the blue half takes less room than
        // the red one.
        let persp = quad(
            &src,
            full,
            [[0.0, 0.0], [40.0, 5.0], [40.0, 15.0], [0.0, 20.0]],
        )
        .unwrap();
        let row: Vec<[u8; 4]> = (0..40).map(|x| at(&persp, x, 10)).collect();
        let red = row.iter().filter(|p| p[0] > 200 && p[2] < 50).count();
        let blue = row.iter().filter(|p| p[2] > 200 && p[0] < 50).count();
        assert!(red > blue + 4, "{red} red, {blue} blue");
        assert_eq!(at(&persp, 38, 2)[3], 0);
        assert_eq!(at(&persp, 2, 2)[3], 255);
        // A contour around the image: its box goes to the corners, the contour around them.
        let framed = quad(
            &src,
            [10.0, 5.0, 30.0, 15.0],
            [[100.0, 50.0], [120.0, 50.0], [120.0, 60.0], [100.0, 60.0]],
        )
        .unwrap();
        assert_eq!((framed.0, framed.1, framed.2, framed.3), (90, 45, 40, 20));
        // Nothing to draw.
        assert!(
            quad(
                &src,
                full,
                [[f32::NAN, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
            )
            .is_none()
        );
    }

    #[test]
    fn a_warp_mirrors_with_its_shape() {
        let w = Warp([[0.1, 0.0], [0.0, 0.2], [0.0, 0.0], [-0.3, 0.0]]);
        let x = w.flipped_x();
        assert_eq!(x.0, [[-0.0, 0.2], [-0.1, 0.0], [0.3, 0.0], [-0.0, 0.0]]);
        assert_eq!(x.flipped_x(), w);
        let y = w.flipped_y();
        assert_eq!(y.0[0], [-0.3, -0.0]);
        assert_eq!(y.flipped_y(), w);
    }

    #[test]
    fn an_image_follows_a_line() {
        let src = card();
        // A straight line: the image as it is, centred on the line's middle.
        let (img, c) = along(&src, &[[0.0, 0.0], [100.0, 0.0]], 0.0).unwrap();
        assert!((c[0] - 50.0).abs() <= 1.0 && c[1].abs() <= 1.0, "{c:?}");
        let (cx, cy) = (img.width() / 2, img.height() / 2);
        assert_eq!(img.get_pixel(cx - 10, cy).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(cx + 10, cy).0, [0, 0, 255, 255]);
        assert_eq!(img.get_pixel(cx - 10, cy - 8).0[3], 255);
        assert_eq!(img.get_pixel(0, 0).0[3], 0);
        // Away from the line, towards its top.
        let (_, up) = along(&src, &[[0.0, 0.0], [100.0, 0.0]], 30.0).unwrap();
        assert!((up[1] + 30.0).abs() <= 1.0, "{up:?}");
        // A line going down: the image turned with it, its start (red) at the top.
        let (down, c) = along(&src, &[[0.0, 0.0], [0.0, 100.0]], 0.0).unwrap();
        assert!(down.height() > down.width());
        assert!((c[1] - 50.0).abs() <= 1.0);
        let (mx, my) = (down.width() / 2, down.height() / 2);
        assert_eq!(down.get_pixel(mx, my - 10).0, [255, 0, 0, 255]);
        assert_eq!(down.get_pixel(mx, my + 10).0, [0, 0, 255, 255]);
        // Longer than the line: it goes on straight past its ends.
        let (long, _) = along(&src, &[[0.0, 0.0], [10.0, 0.0]], 0.0).unwrap();
        assert!(long.width() >= 40);
        // An arc: its middle higher than its ends, as long as the image.
        let wide = image::RgbaImage::from_pixel(200, 10, image::Rgba([255, 255, 255, 255]));
        let pts = arc(200.0, 40.0);
        let len: f32 = pts
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        assert!((len - 200.0).abs() < 0.5, "{len}");
        let apex = pts[pts.len() / 2];
        assert!(
            apex[0].abs() < 0.01 && (apex[1] + 40.0).abs() < 0.05,
            "{apex:?}"
        );
        assert!(pts[0][1].abs() < 0.01 && pts[0][0] < -80.0);
        let (bent, _) = along(&wide, &pts, 0.0).unwrap();
        let top = |x: u32| {
            (0..bent.height())
                .find(|y| bent.get_pixel(x, *y).0[3] > 128)
                .unwrap()
        };
        let mid = top(bent.width() / 2);
        assert!(top(12) > mid + 20 && top(bent.width() - 12) > mid + 20);
        // No hole in it.
        let column: Vec<u8> = (0..bent.height())
            .map(|y| bent.get_pixel(bent.width() / 2, y).0[3])
            .collect();
        assert_eq!(
            column.iter().filter(|a| **a > 128).count(),
            10,
            "{column:?}"
        );
        // Below, flat, and no more than a circle.
        assert!(arc(200.0, -40.0)[pts.len() / 2][1] > 39.0);
        assert_eq!(arc(200.0, 0.0), vec![[-100.0, 0.0], [100.0, 0.0]]);
        assert_eq!(arc(200.0, 500.0), arc(200.0, 60.0));
        assert!(along(&src, &[[0.0, 0.0]], 0.0).is_none());
    }
}
