//! The paint bucket: the area around a texel, within its piece, bounded by the template's mesh
//! lines (the wire), by a change of colour, or by nothing else than the piece.

use crate::pieces::Pieces;

/// Opacity from which a texel of the wire counts as a line.
pub const LINE: u8 = 48;
/// How far (texels) the fill goes into the lines with `lines: true`: a line's width.
const LINE_WIDTH: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bounds {
    /// The mesh lines: `lines` false stops before them, true takes the lines that border the
    /// area too.
    Wire { lines: bool },
    /// Texels of about the colour clicked (each channel within `tolerance`).
    Color { tolerance: u8 },
    /// The whole piece.
    Piece,
}

/// The area: its box (x0, y0, x1, y1, ends excluded) and 255 on its texels.
pub type Area = ([i32; 4], Vec<u8>);

/// The area to fill from `seed`. `wire` is the wire's opacity texel by texel (for
/// [`Bounds::Wire`]), `color` the colour of a texel (for [`Bounds::Color`]). `None` off the pieces,
/// or on a line with no area next to it.
pub fn area(
    pieces: &Pieces,
    wire: Option<&[u8]>,
    color: &dyn Fn(u32, u32) -> [u8; 4],
    seed: (u32, u32),
    bounds: Bounds,
) -> Option<Area> {
    let n = pieces.size as usize;
    let (sx, sy) = (seed.0 as usize, seed.1 as usize);
    if sx >= n || sy >= n {
        return None;
    }
    let label = pieces.labels[sy * n + sx];
    if label == 0 {
        return None;
    }
    let wire = match bounds {
        Bounds::Wire { .. } => Some(wire?),
        _ => None,
    };
    let start = color(seed.0, seed.1);
    let passes = |i: usize| -> bool {
        if pieces.labels[i] != label {
            return false;
        }
        match bounds {
            Bounds::Wire { .. } => wire.is_some_and(|w| w[i] < LINE),
            Bounds::Color { tolerance } => {
                let c = color((i % n) as u32, (i / n) as u32);
                (0..4).all(|k| c[k].abs_diff(start[k]) <= tolerance)
            }
            Bounds::Piece => true,
        }
    };
    // Clicked on a line: the nearest texel off it.
    let mut first = None;
    'search: for r in 0..=4i64 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let (x, y) = (sx as i64 + dx, sy as i64 + dy);
                if x >= 0 && y >= 0 && (x as usize) < n && (y as usize) < n {
                    let i = y as usize * n + x as usize;
                    if passes(i) {
                        first = Some(i);
                        break 'search;
                    }
                }
            }
        }
    }
    let first = first?;
    let mut inside = vec![false; n * n];
    let (mut x0, mut y0, mut x1, mut y1) = (n, n, 0, 0);
    let mut stack = vec![first];
    inside[first] = true;
    let add = |i: usize, (x0, y0, x1, y1): (&mut usize, &mut usize, &mut usize, &mut usize)| {
        let (x, y) = (i % n, i / n);
        *x0 = (*x0).min(x);
        *y0 = (*y0).min(y);
        *x1 = (*x1).max(x + 1);
        *y1 = (*y1).max(y + 1);
    };
    while let Some(i) = stack.pop() {
        add(i, (&mut x0, &mut y0, &mut x1, &mut y1));
        let (x, y) = (i % n, i / n);
        let mut go = |j: usize| {
            if !inside[j] && passes(j) {
                inside[j] = true;
                stack.push(j);
            }
        };
        if x > 0 {
            go(i - 1);
        }
        if x + 1 < n {
            go(i + 1);
        }
        if y > 0 {
            go(i - n);
        }
        if y + 1 < n {
            go(i + n);
        }
    }
    // The lines around it: the line texels (opaque enough) nearer to the area than to the faces
    // across them, ties to the area: a line between two faces is shared, a one-texel line is
    // taken whole, and the faint texels around the lines (on the other side) are never taken.
    if let (Bounds::Wire { lines: true }, Some(w)) = (bounds, wire) {
        let m = LINE_WIDTH as usize + 2;
        let (wx0, wy0) = (x0.saturating_sub(m), y0.saturating_sub(m));
        let (wx1, wy1) = ((x1 + m).min(n), (y1 + m).min(n));
        let ww = wx1 - wx0;
        let at = |x: usize, y: usize| (y - wy0) * ww + (x - wx0);
        let line = |i: usize| pieces.labels[i] == label && w[i] >= LINE;
        // Distances through line texels: from the area, from the other faces.
        let spread = |seed: &dyn Fn(usize) -> bool| -> Vec<u8> {
            let mut d = vec![u8::MAX; ww * (wy1 - wy0)];
            let mut front = Vec::new();
            for y in wy0..wy1 {
                for x in wx0..wx1 {
                    if seed(y * n + x) {
                        d[at(x, y)] = 0;
                        front.push((x, y));
                    }
                }
            }
            for step in 1..=LINE_WIDTH as u8 {
                let mut next = Vec::new();
                for &(x, y) in &front {
                    for dy in -1i64..=1 {
                        for dx in -1i64..=1 {
                            let (a, b) = (x as i64 + dx, y as i64 + dy);
                            if a < wx0 as i64
                                || b < wy0 as i64
                                || a >= wx1 as i64
                                || b >= wy1 as i64
                            {
                                continue;
                            }
                            let (a, b) = (a as usize, b as usize);
                            if d[at(a, b)] == u8::MAX && line(b * n + a) {
                                d[at(a, b)] = step;
                                next.push((a, b));
                            }
                        }
                    }
                }
                if next.is_empty() {
                    break;
                }
                front = next;
            }
            d
        };
        let from_area = spread(&|i| inside[i]);
        let from_others = spread(&|i| !inside[i] && pieces.labels[i] == label && w[i] < LINE);
        for y in wy0..wy1 {
            for x in wx0..wx1 {
                let (k, j) = (from_area[at(x, y)], from_others[at(x, y)]);
                if k > 0 && k != u8::MAX && k <= j {
                    inside[y * n + x] = true;
                    add(y * n + x, (&mut x0, &mut y0, &mut x1, &mut y1));
                }
            }
        }
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut cover = vec![0u8; w * h];
    for y in y0..y1 {
        for x in x0..x1 {
            if inside[y * n + x] {
                cover[(y - y0) * w + x - x0] = 255;
            }
        }
    }
    Some(([x0 as i32, y0 as i32, x1 as i32, y1 as i32], cover))
}

/// Smooths the edges of an area so its texels don't show (antialiasing): its contour is
/// smoothed (the signed distance to it, blurred), and the texels just outside it take the part
/// of them the smooth contour covers. A straight edge along the texels stays as it is; a
/// staircase along a slanted line becomes a gradient. The area's own texels stay whole, so two
/// areas side by side leave no seam; nothing goes off its piece.
pub fn soften(pieces: &Pieces, area: &Area) -> Area {
    const M: i32 = 3;
    let (r, cover) = area;
    let n = pieces.size as i32;
    let (rw, rh) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
    let q = [
        (r[0] - M).max(0),
        (r[1] - M).max(0),
        (r[2] + M).min(n),
        (r[3] + M).min(n),
    ];
    let (w, h) = ((q[2] - q[0]) as usize, (q[3] - q[1]) as usize);
    if w == 0 || h == 0 {
        return area.clone();
    }
    let mut inside = vec![false; w * h];
    let mut label = 0u16;
    for y in 0..rh {
        for x in 0..rw {
            if cover[y * rw + x] >= 128 {
                let (tx, ty) = (r[0] + x as i32, r[1] + y as i32);
                let i = (ty - q[1]) as usize * w + (tx - q[0]) as usize;
                inside[i] = true;
                if label == 0 {
                    label = pieces.labels[(ty * n + tx) as usize];
                }
            }
        }
    }
    let outside: Vec<bool> = inside.iter().map(|v| !v).collect();
    let d_out = crate::border::edt(&inside, w, h);
    let d_in = crate::border::edt(&outside, w, h);
    // Signed distance to the contour, between texel centres: < 0 inside.
    let sdf: Vec<f32> = (0..w * h)
        .map(|i| {
            if inside[i] {
                0.5 - d_in[i]
            } else {
                d_out[i] - 0.5
            }
        })
        .collect();
    // Blurred (1 4 6 4 1, rows then columns): a staircase's contour becomes its slope.
    const K: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    let blur = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut v = 0.0;
                for (k, c) in K.iter().enumerate() {
                    let o = k as i64 - 2;
                    let (sx, sy) = if horizontal {
                        ((x as i64 + o).clamp(0, w as i64 - 1) as usize, y)
                    } else {
                        (x, (y as i64 + o).clamp(0, h as i64 - 1) as usize)
                    };
                    v += c * src[sy * w + sx];
                }
                out[y * w + x] = v;
            }
        }
        out
    };
    let smooth = blur(&blur(&sdf, true), false);
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let t = ((q[1] + y as i32) * n + q[0] + x as i32) as usize;
            out[i] = if inside[i] {
                255
            } else if pieces.labels[t] == label {
                ((0.5 - smooth[i]).clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                0
            };
        }
    }
    (q, out)
}

/// How a new area goes with the selection there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combine {
    Replace,
    Add,
    Subtract,
}

/// The coverage (0-255) of an area at texel (x, y).
pub fn at(area: &Area, x: i32, y: i32) -> u8 {
    let (r, c) = area;
    if x < r[0] || y < r[1] || x >= r[2] || y >= r[3] {
        return 0;
    }
    c[((y - r[1]) * (r[2] - r[0]) + x - r[0]) as usize]
}

/// `b` added to or taken from `a` (or put instead of it). `None`: nothing left.
pub fn combine(a: Option<&Area>, b: &Area, op: Combine) -> Option<Area> {
    let a = match (a, op) {
        (_, Combine::Replace) | (None, Combine::Add) => {
            return b.1.iter().any(|v| *v > 0).then(|| b.clone());
        }
        (None, Combine::Subtract) => return None,
        (Some(a), _) => a,
    };
    let r = match op {
        Combine::Add => [
            a.0[0].min(b.0[0]),
            a.0[1].min(b.0[1]),
            a.0[2].max(b.0[2]),
            a.0[3].max(b.0[3]),
        ],
        _ => a.0,
    };
    let w = (r[2] - r[0]).max(0) as usize;
    let mut out = vec![0u8; w * (r[3] - r[1]).max(0) as usize];
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            let (va, vb) = (at(a, x, y) as u32, at(b, x, y) as u32);
            out[(y - r[1]) as usize * w + (x - r[0]) as usize] = match op {
                Combine::Add => va.max(vb),
                _ => va * (255 - vb) / 255,
            } as u8;
        }
    }
    out.iter().any(|v| *v > 0).then_some((r, out))
}

/// A polygon (texel-corner coordinates) as an area, its edges smoothed (4 x 4 samples).
pub fn polygon(points: &[[f32; 2]], size: u32) -> Option<Area> {
    if points.len() < 3 {
        return None;
    }
    let n = size as i32;
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in points {
        x0 = x0.min(p[0].floor() as i32);
        y0 = y0.min(p[1].floor() as i32);
        x1 = x1.max(p[0].ceil() as i32 + 1);
        y1 = y1.max(p[1].ceil() as i32 + 1);
    }
    let r = [x0.max(0), y0.max(0), x1.min(n), y1.min(n)];
    if r[2] <= r[0] || r[3] <= r[1] {
        return None;
    }
    let inside = |x: f32, y: f32| {
        let mut wn = 0i32;
        let m = points.len();
        for i in 0..m {
            let (a, b) = (points[i], points[(i + 1) % m]);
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
    };
    let w = (r[2] - r[0]) as usize;
    let mut out = vec![0u8; w * (r[3] - r[1]) as usize];
    for (i, v) in out.iter_mut().enumerate() {
        let (x, y) = (
            (r[0] + (i % w) as i32) as f32,
            (r[1] + (i / w) as i32) as f32,
        );
        let mut k = 0u32;
        for sy in 0..4 {
            for sx in 0..4 {
                k += inside(x + (sx as f32 + 0.5) / 4.0, y + (sy as f32 + 0.5) / 4.0) as u32;
            }
        }
        *v = (k * 255 / 16) as u8;
    }
    out.iter().any(|v| *v > 0).then_some((r, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::{MaskSource, Mirror, Piece};

    /// One 32 × 32 piece crossed by a vertical line at x = 15..17 (a soft texel at 17).
    fn setup() -> (Pieces, Vec<u8>) {
        let n = 64usize;
        let mut labels = vec![0u16; n * n];
        let mut wire = vec![0u8; n * n];
        for y in 8..40 {
            for x in 8..40 {
                labels[y * n + x] = 1;
            }
            wire[y * n + 15] = 255;
            wire[y * n + 16] = 200;
            wire[y * n + 17] = 30;
            // A faint halo on the other side, as real wire layers have.
            wire[y * n + 14] = 20;
        }
        let pieces = Pieces {
            size: n as u32,
            source: MaskSource::MaskLayer(0),
            axis2: n as u32,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![Piece {
                id: 1,
                bbox: [8, 8, 40, 40],
                area: 32 * 32,
                mirror: Mirror::None,
                mirror_share: 0.0,
                materials: [1.0, 0.0, 0.0, 0.0],
            }],
            labels,
            materials: vec![0; n * n],
        };
        (pieces, wire)
    }

    fn count(a: &Area) -> usize {
        a.1.iter().filter(|c| **c > 0).count()
    }

    #[test]
    fn softened_edges_are_gradients_on_slopes_and_sharp_on_straight_lines() {
        let (pieces, _) = setup();
        // A right triangle: x in 10..30, its slanted side x - 10 < y - 10.
        let mut cover = vec![0u8; 20 * 20];
        for y in 0..20 {
            for x in 0..20 {
                if x < y {
                    cover[y * 20 + x] = 255;
                }
            }
        }
        let (q, soft) = soften(&pieces, &([10, 10, 30, 30], cover));
        let at = |x: i32, y: i32| soft[((y - q[1]) * (q[2] - q[0]) + x - q[0]) as usize];
        // Whole inside, a gradient in the steps of the slope, sharp along the straight sides.
        assert_eq!(at(10, 25), 255);
        let step = at(20, 20);
        assert!(step > 30 && step < 230, "{step}");
        assert_eq!(at(9, 20), 0);
        assert_eq!(at(20, 30), 0);
        // Nothing off the piece (it ends at 40).
        let mut full = vec![255u8; 32 * 32];
        full[0] = 255;
        let (q, soft) = soften(&pieces, &([8, 8, 40, 40], full));
        assert!(q[2] > 40);
        assert_eq!(
            soft[(20 - q[1] as usize) * (q[2] - q[0]) as usize + 41 - q[0] as usize],
            0
        );
    }

    #[test]
    fn a_thin_line_is_taken_whole_and_nothing_beyond_it() {
        // A one-texel line at x = 20 with faint texels on both sides, and a diagonal line
        // starting from it into the right face.
        let (pieces, _) = setup();
        let n = 64usize;
        let mut wire = vec![0u8; n * n];
        for y in 8..40 {
            wire[y * n + 20] = 255;
            wire[y * n + 19] = 25;
            wire[y * n + 21] = 25;
        }
        for k in 1..10 {
            wire[(20 + k) * n + 20 + k] = 255;
        }
        let none = |_: u32, _: u32| [0u8; 4];
        let left = area(
            &pieces,
            Some(&wire),
            &none,
            (10, 30),
            Bounds::Wire { lines: true },
        )
        .unwrap();
        let inside = |x: usize, y: usize| {
            let r = left.0;
            x as i32 >= r[0]
                && (y as i32) >= r[1]
                && (x as i32) < r[2]
                && (y as i32) < r[3]
                && left.1[(y - r[1] as usize) * (r[2] - r[0]) as usize + x - r[0] as usize] > 0
        };
        assert!((8..40).all(|y| inside(20, y)), "the line is taken");
        assert!(
            (8..40).all(|y| !inside(21, y)),
            "not the faint texels beyond it"
        );
        assert!(
            (2..10).all(|k| !inside(20 + k, 20 + k)),
            "not the diagonal line"
        );
    }

    #[test]
    fn selections_add_up_and_cut() {
        let a = polygon(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], 64).unwrap();
        assert_eq!(a.0, [0, 0, 11, 11]);
        assert_eq!(at(&a, 5, 5), 255);
        assert_eq!(at(&a, 10, 5), 0);
        let b = polygon(&[[20.0, 0.0], [30.0, 0.0], [30.0, 10.0], [20.0, 10.0]], 64).unwrap();
        let both = combine(Some(&a), &b, Combine::Add).unwrap();
        assert_eq!(
            (at(&both, 5, 5), at(&both, 25, 5), at(&both, 15, 5)),
            (255, 255, 0)
        );
        let hole = polygon(&[[2.0, 2.0], [6.0, 2.0], [6.0, 6.0], [2.0, 6.0]], 64).unwrap();
        let cut = combine(Some(&both), &hole, Combine::Subtract).unwrap();
        assert_eq!((at(&cut, 4, 4), at(&cut, 8, 8)), (0, 255));
        assert!(combine(Some(&hole), &a, Combine::Subtract).is_none());
        assert_eq!(combine(Some(&a), &b, Combine::Replace).unwrap().0, b.0);
    }

    #[test]
    fn the_bucket_stops_at_the_lines_or_takes_them() {
        let (pieces, wire) = setup();
        let none = |_: u32, _: u32| [0u8; 4];
        let inside = area(
            &pieces,
            Some(&wire),
            &none,
            (30, 20),
            Bounds::Wire { lines: false },
        )
        .unwrap();
        // x 17..40 (the faint texel at 17 is not a line), y 8..40.
        assert_eq!(inside.0, [17, 8, 40, 40]);
        assert_eq!(count(&inside), 23 * 32);
        let with = area(
            &pieces,
            Some(&wire),
            &none,
            (30, 20),
            Bounds::Wire { lines: true },
        )
        .unwrap();
        // The two-texel line is shared: its near texel (16) comes, its far one (15) and the
        // faint halo beyond it (14) stay with the other face.
        assert_eq!(with.0, [16, 8, 40, 40]);
        assert_eq!(count(&with), 24 * 32);
        // Left of the line; clicked on the line: the nearest side.
        let left = area(
            &pieces,
            Some(&wire),
            &none,
            (10, 20),
            Bounds::Wire { lines: false },
        )
        .unwrap();
        assert_eq!(left.0, [8, 8, 15, 40]);
        assert!(
            area(
                &pieces,
                Some(&wire),
                &none,
                (15, 20),
                Bounds::Wire { lines: false }
            )
            .is_some()
        );
        // Off the pieces: nothing. The whole piece.
        assert!(area(&pieces, Some(&wire), &none, (2, 2), Bounds::Piece).is_none());
        let all = area(&pieces, None, &none, (30, 20), Bounds::Piece).unwrap();
        assert_eq!(count(&all), 32 * 32);
        // By colour: the left half is red.
        let red = |x: u32, _: u32| {
            if x < 20 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 0, 255]
            }
        };
        let r = area(&pieces, None, &red, (9, 9), Bounds::Color { tolerance: 10 }).unwrap();
        assert_eq!(r.0, [8, 8, 20, 40]);
    }
}
