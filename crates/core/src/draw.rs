//! Drawing to the texel: pixels one by one, rectangles, lines and filled polygons, with or
//! without antialiasing, on a transparent canvas placed 1:1 on the texture. A drawing layer is an
//! image layer of that canvas, at its exact place and size, so what Claude draws lands on the
//! texels it named, with no resampling.
//!
//! Coordinates are texture texels. Pixels and lines name texels (their centres are at +0.5);
//! rectangles and polygons name texel corners: the rectangle (x0, y0)-(x1, y1) covers the texels
//! x0..x1, y0..y1 (ends excluded), and a polygon covers the texels whose centre is inside it.

use image::RgbaImage;

/// What one operation draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Texels, each in `colors[i]` if given, else in the op's colour.
    Pixels {
        points: Vec<[i32; 2]>,
        colors: Vec<[u8; 3]>,
    },
    /// Texels x0..x1, y0..y1 (ends excluded).
    Rect { x0: i32, y0: i32, x1: i32, y1: i32 },
    /// A line through texels, `width` thick (1: one texel, without antialias Bresenham's).
    Line { points: Vec<[f32; 2]>, width: f32 },
    /// A filled polygon (corners in texel-corner coordinates).
    Polygon { points: Vec<[f32; 2]> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Op {
    pub shape: Shape,
    pub color: [u8; 3],
    /// 0 to 1.
    pub opacity: f32,
    /// Smooth edges (coverage) instead of whole texels.
    pub antialias: bool,
    /// Makes what it covers transparent instead of painting it.
    pub erase: bool,
}

/// Texels an op can touch: (x0, y0, x1, y1), ends excluded.
pub fn bounds(op: &Op) -> Option<[i32; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let mut add = |a: i32, b: i32, c: i32, d: i32| {
        (x0, y0, x1, y1) = (x0.min(a), y0.min(b), x1.max(c), y1.max(d));
    };
    match &op.shape {
        Shape::Pixels { points, .. } => {
            for p in points {
                add(p[0], p[1], p[0] + 1, p[1] + 1);
            }
        }
        Shape::Rect { x0, y0, x1, y1 } => {
            if x1 > x0 && y1 > y0 {
                add(*x0, *y0, *x1, *y1);
            }
        }
        Shape::Line { points, width } => {
            let r = width / 2.0 + 1.0;
            for p in points {
                add(
                    (p[0] + 0.5 - r).floor() as i32,
                    (p[1] + 0.5 - r).floor() as i32,
                    (p[0] + 0.5 + r).ceil() as i32,
                    (p[1] + 0.5 + r).ceil() as i32,
                );
            }
        }
        Shape::Polygon { points } => {
            if points.len() >= 3 {
                for p in points {
                    add(
                        p[0].floor() as i32,
                        p[1].floor() as i32,
                        p[0].ceil() as i32 + 1,
                        p[1].ceil() as i32 + 1,
                    );
                }
            }
        }
    }
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1, y1])
}

/// A drawing: its pixels and where its top-left texel is on the texture.
#[derive(Debug, Clone)]
pub struct Canvas {
    pub origin: [i32; 2],
    pub image: RgbaImage,
}

impl Canvas {
    /// Its box on the texture, ends excluded.
    pub fn rect(&self) -> [i32; 4] {
        [
            self.origin[0],
            self.origin[1],
            self.origin[0] + self.image.width() as i32,
            self.origin[1] + self.image.height() as i32,
        ]
    }

    /// Grows it to hold `r` (clamped to the texture `size`), its pixels kept in place.
    fn grow(&mut self, r: [i32; 4], size: i32) {
        let cur = self.rect();
        let empty = self.image.width() == 0 || self.image.height() == 0;
        let want = if empty {
            r
        } else {
            [
                cur[0].min(r[0]),
                cur[1].min(r[1]),
                cur[2].max(r[2]),
                cur[3].max(r[3]),
            ]
        };
        let want = [
            want[0].clamp(0, size),
            want[1].clamp(0, size),
            want[2].clamp(0, size),
            want[3].clamp(0, size),
        ];
        if want == cur {
            return;
        }
        let mut img = RgbaImage::new(
            (want[2] - want[0]).max(0) as u32,
            (want[3] - want[1]).max(0) as u32,
        );
        if !empty {
            let (dx, dy) = (cur[0] - want[0], cur[1] - want[1]);
            for (x, y, p) in self.image.enumerate_pixels() {
                let (tx, ty) = (x as i32 + dx, y as i32 + dy);
                if tx >= 0 && ty >= 0 && (tx as u32) < img.width() && (ty as u32) < img.height() {
                    img.put_pixel(tx as u32, ty as u32, *p);
                }
            }
        }
        self.origin = [want[0], want[1]];
        self.image = img;
    }

    /// Lays `cover` (0 to 1) of `color` on the texel (x, y) of the texture.
    fn lay(&mut self, x: i32, y: i32, color: [u8; 3], cover: f32, erase: bool) {
        let (cx, cy) = (x - self.origin[0], y - self.origin[1]);
        if cx < 0 || cy < 0 || cx as u32 >= self.image.width() || cy as u32 >= self.image.height() {
            return;
        }
        let a = cover.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let p = self.image.get_pixel_mut(cx as u32, cy as u32);
        let da = p.0[3] as f32 / 255.0;
        if erase {
            p.0[3] = (da * (1.0 - a) * 255.0).round() as u8;
            return;
        }
        // Source over, straight alpha.
        let oa = a + da * (1.0 - a);
        for (d, c) in p.0[..3].iter_mut().zip(color) {
            let v = (c as f32 * a + *d as f32 * da * (1.0 - a)) / oa;
            *d = v.round().clamp(0.0, 255.0) as u8;
        }
        p.0[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Draws the ops in order, the canvas growing to hold them (within the texture, `size`
    /// texels square), then trims its transparent margins.
    pub fn draw(&mut self, ops: &[Op], size: u32) {
        let size = size as i32;
        for op in ops {
            let Some(r) = bounds(op) else { continue };
            if !op.erase {
                self.grow(r, size);
            }
            let col = op.color;
            let k = op.opacity.clamp(0.0, 1.0);
            match &op.shape {
                Shape::Pixels { points, colors } => {
                    for (i, p) in points.iter().enumerate() {
                        let c = colors.get(i).copied().unwrap_or(col);
                        self.lay(p[0], p[1], c, k, op.erase);
                    }
                }
                Shape::Rect { x0, y0, x1, y1 } => {
                    for y in *y0..*y1 {
                        for x in *x0..*x1 {
                            self.lay(x, y, col, k, op.erase);
                        }
                    }
                }
                Shape::Line { points, width } => {
                    if *width <= 1.0 && !op.antialias {
                        for s in points.windows(2) {
                            for [x, y] in bresenham(s[0], s[1]) {
                                self.lay(x, y, col, k, op.erase);
                            }
                        }
                        if let [p] = points.as_slice() {
                            self.lay(p[0].round() as i32, p[1].round() as i32, col, k, op.erase);
                        }
                    } else {
                        let cover = line_cover(points, *width, op.antialias, r);
                        self.lay_cover(&cover, r, col, k, op.erase);
                    }
                }
                Shape::Polygon { points } => {
                    let cover = polygon_cover(points, op.antialias, r);
                    self.lay_cover(&cover, r, col, k, op.erase);
                }
            }
        }
        self.trim();
    }

    fn lay_cover(&mut self, cover: &[f32], r: [i32; 4], col: [u8; 3], k: f32, erase: bool) {
        let w = (r[2] - r[0]) as usize;
        for (i, c) in cover.iter().enumerate() {
            if *c > 0.0 {
                let (x, y) = (r[0] + (i % w) as i32, r[1] + (i / w) as i32);
                self.lay(x, y, col, c * k, erase);
            }
        }
    }

    /// Cuts the transparent rows and columns around the drawing.
    fn trim(&mut self) {
        let (w, h) = self.image.dimensions();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for (x, y, p) in self.image.enumerate_pixels() {
            if p.0[3] > 0 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        if x1 <= x0 || y1 <= y0 {
            self.image = RgbaImage::new(0, 0);
            return;
        }
        if (x0, y0, x1, y1) == (0, 0, w, h) {
            return;
        }
        self.image = image::imageops::crop_imm(&self.image, x0, y0, x1 - x0, y1 - y0).to_image();
        self.origin = [self.origin[0] + x0 as i32, self.origin[1] + y0 as i32];
    }
}

/// Texels of a one-texel line between two texels (both included).
fn bresenham(a: [f32; 2], b: [f32; 2]) -> Vec<[i32; 2]> {
    let (mut x, mut y) = (a[0].round() as i32, a[1].round() as i32);
    let (x1, y1) = (b[0].round() as i32, b[1].round() as i32);
    let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
    let (sx, sy) = (if x < x1 { 1 } else { -1 }, if y < y1 { 1 } else { -1 });
    let mut err = dx + dy;
    let mut out = Vec::with_capacity((dx - dy + 1) as usize);
    loop {
        out.push([x, y]);
        if x == x1 && y == y1 {
            return out;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Coverage of the texels of `r` by a polyline `width` thick through texel centres: each
/// segment only looks at the texels around it.
fn line_cover(points: &[[f32; 2]], width: f32, aa: bool, r: [i32; 4]) -> Vec<f32> {
    let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
    let half = width / 2.0;
    let segs: Vec<([f32; 2], [f32; 2])> = if points.len() == 1 {
        vec![(points[0], points[0])]
    } else {
        points.windows(2).map(|s| (s[0], s[1])).collect()
    };
    let mut out = vec![0f32; w * h];
    let reach = half + 1.0;
    for (a, b) in segs {
        let x0 = ((a[0].min(b[0]) - reach).floor() as i32).max(r[0]);
        let x1 = ((a[0].max(b[0]) + reach).ceil() as i32 + 1).min(r[2]);
        let y0 = ((a[1].min(b[1]) - reach).floor() as i32).max(r[1]);
        let y1 = ((a[1].max(b[1]) + reach).ceil() as i32 + 1).min(r[3]);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = seg_dist([x as f32, y as f32], a, b);
                let c = if aa {
                    (half - d + 0.5).clamp(0.0, 1.0)
                } else if d <= half {
                    1.0
                } else {
                    0.0
                };
                let o = &mut out[(y - r[1]) as usize * w + (x - r[0]) as usize];
                *o = o.max(c);
            }
        }
    }
    out
}

fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = vx * vx + vy * vy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (p[0] - a[0] - t * vx, p[1] - a[1] - t * vy);
    (dx * dx + dy * dy).sqrt()
}

/// Whether (x, y) is inside the polygon (non-zero winding).
fn inside(points: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut wn = 0;
    let n = points.len();
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let side = (b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1]);
        if a[1] <= y {
            if b[1] > y && side > 0.0 {
                wn += 1;
            }
        } else if b[1] <= y && side < 0.0 {
            wn -= 1;
        }
    }
    wn != 0
}

/// Coverage of the texels of `r` by a polygon: their centre inside, or (antialiased) the share
/// of 4x4 samples inside.
fn polygon_cover(points: &[[f32; 2]], aa: bool, r: [i32; 4]) -> Vec<f32> {
    let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
    let mut out = vec![0f32; w * h];
    for (i, c) in out.iter_mut().enumerate() {
        let (x, y) = (
            (r[0] + (i % w) as i32) as f32,
            (r[1] + (i / w) as i32) as f32,
        );
        *c = if aa {
            let mut n = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let (u, v) = (x + (sx as f32 + 0.5) / 4.0, y + (sy as f32 + 0.5) / 4.0);
                    if inside(points, u, v) {
                        n += 1;
                    }
                }
            }
            n as f32 / 16.0
        } else if inside(points, x + 0.5, y + 0.5) {
            1.0
        } else {
            0.0
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(shape: Shape) -> Op {
        Op {
            shape,
            color: [255, 0, 0],
            opacity: 1.0,
            antialias: false,
            erase: false,
        }
    }

    fn empty() -> Canvas {
        Canvas {
            origin: [0, 0],
            image: RgbaImage::new(0, 0),
        }
    }

    fn alpha(c: &Canvas, x: i32, y: i32) -> u8 {
        let (cx, cy) = (x - c.origin[0], y - c.origin[1]);
        if cx < 0 || cy < 0 || cx as u32 >= c.image.width() || cy as u32 >= c.image.height() {
            return 0;
        }
        c.image.get_pixel(cx as u32, cy as u32).0[3]
    }

    #[test]
    fn pixels_and_rectangles_land_on_their_texels() {
        let mut c = empty();
        c.draw(
            &[op(Shape::Pixels {
                points: vec![[100, 50], [103, 52]],
                colors: vec![[1, 2, 3]],
            })],
            4096,
        );
        assert_eq!(c.rect(), [100, 50, 104, 53]);
        assert_eq!(c.image.get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert_eq!(c.image.get_pixel(3, 2).0, [255, 0, 0, 255]);
        assert_eq!(alpha(&c, 101, 50), 0);
        // A rectangle grows the canvas; the pixels stay where they were.
        c.draw(
            &[op(Shape::Rect {
                x0: 90,
                y0: 40,
                x1: 95,
                y1: 42,
            })],
            4096,
        );
        assert_eq!(c.rect(), [90, 40, 104, 53]);
        assert_eq!(alpha(&c, 94, 41), 255);
        assert_eq!(alpha(&c, 95, 41), 0);
        assert_eq!(alpha(&c, 100, 50), 255);
        // Erased: transparent, and the canvas trimmed to what is left.
        let mut e = op(Shape::Rect {
            x0: 0,
            y0: 0,
            x1: 96,
            y1: 50,
        });
        e.erase = true;
        c.draw(&[e], 4096);
        assert_eq!(c.rect(), [100, 50, 104, 53]);
    }

    #[test]
    fn a_thin_line_is_one_texel_with_no_gap() {
        let mut c = empty();
        c.draw(
            &[op(Shape::Line {
                points: vec![[10.0, 10.0], [20.0, 14.0]],
                width: 1.0,
            })],
            4096,
        );
        // One texel per column, each next to the one before.
        let mut last: Option<i32> = None;
        for x in 10..=20 {
            let ys: Vec<i32> = (0..30).filter(|&y| alpha(&c, x, y) > 0).collect();
            assert_eq!(ys.len(), 1, "column {x}: {ys:?}");
            if let Some(l) = last {
                assert!((ys[0] - l).abs() <= 1);
            }
            last = Some(ys[0]);
        }
    }

    #[test]
    fn polygons_cover_texel_centres_or_smoothly() {
        let tri = vec![[0.0, 0.0], [8.0, 0.0], [0.0, 8.0]];
        let mut c = empty();
        c.draw(
            &[op(Shape::Polygon {
                points: tri.clone(),
            })],
            4096,
        );
        assert_eq!(alpha(&c, 0, 0), 255);
        assert_eq!(alpha(&c, 3, 3), 255);
        assert_eq!(alpha(&c, 4, 4), 0);
        let mut a = op(Shape::Polygon { points: tri });
        a.antialias = true;
        let mut c = empty();
        c.draw(&[a], 4096);
        // On the diagonal: half covered.
        let v = alpha(&c, 4, 3);
        assert!((80..=170).contains(&v), "{v}");
        assert_eq!(alpha(&c, 1, 1), 255);
    }

    #[test]
    fn the_canvas_stays_on_the_texture() {
        let mut c = empty();
        c.draw(
            &[op(Shape::Rect {
                x0: -5,
                y0: -5,
                x1: 3,
                y1: 3,
            })],
            4096,
        );
        assert_eq!(c.rect(), [0, 0, 3, 3]);
    }
}
