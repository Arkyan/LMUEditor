//! The largest size of a logo, a text or a zone that stays inside its piece, with a margin
//! all round: the skill's `fit_logo`. It is searched near where the layer is, so the layer
//! grows where it was put instead of jumping to the roomiest spot of a large piece (a logo of
//! the left door must not end up on the roof that shares its piece).

use rayon::prelude::*;

use crate::edit::{self, Assets, Clip, EditError, EditLayer, Kind, Outline};
use crate::pieces::Pieces;

/// Space kept between the drawing and the piece's edge, in texture pixels. The skill's
/// notes: 6 px looked like it touched the edge in game (the rim eats a few pixels), 12 px did
/// not.
pub const MARGIN: f32 = 12.0;

/// Alpha above which a texel of the drawing has to fit.
const DRAWN: u8 = 25;

#[derive(Debug, thiserror::Error)]
pub enum FitError {
    #[error("only an image, a text or a zone has a size to fit")]
    NotPlaced,
    #[error("the layer is not on a piece")]
    NoPiece,
    #[error("no room for it in its piece around where it is")]
    NoRoom,
    #[error(transparent)]
    Edit(#[from] EditError),
}

/// Where a drawing can go: the distance from each texel of a piece's box to the nearest texel
/// it must not cover (outside the piece, or covered by the template).
struct Room {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    /// Squared distances.
    d2: Vec<f32>,
}

impl Room {
    fn new(pieces: &Pieces, piece: u16, blocked: Option<&[bool]>) -> Option<Room> {
        let [bx0, by0, bx1, by1] = pieces.piece(piece)?.bbox;
        // One texel of border, so the piece's own box edge counts as an edge.
        let (x0, y0) = (bx0 as i64 - 1, by0 as i64 - 1);
        let (w, h) = ((bx1 - bx0) as usize + 2, (by1 - by0) as usize + 2);
        let n = pieces.size as i64;
        let forbidden: Vec<bool> = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (x0 + (i % w) as i64, y0 + (i / w) as i64);
                if x < 0 || y < 0 || x >= n || y >= n {
                    return true;
                }
                let t = (y * n + x) as usize;
                pieces.labels[t] != piece || blocked.is_some_and(|b| b[t])
            })
            .collect();
        Some(Room {
            x0,
            y0,
            w,
            h,
            d2: edit::distance_field(&forbidden, w, h),
        })
    }

    /// Squared distance to what must not be covered, at the texel holding (x, y).
    fn at(&self, x: f32, y: f32) -> f32 {
        let (tx, ty) = (x.floor() as i64 - self.x0, y.floor() as i64 - self.y0);
        if tx < 0 || ty < 0 || tx >= self.w as i64 || ty >= self.h as i64 {
            return 0.0;
        }
        self.d2[ty as usize * self.w + tx as usize]
    }
}

/// The drawing as points around its centre (rotated), one per cell of `cell` × `cell` texels
/// that holds something, farthest first (they fail first).
fn points(img: &image::RgbaImage, rotation: f32, cell: u32) -> Vec<(f32, f32)> {
    let (w, h) = img.dimensions();
    let (sin, cos) = rotation.to_radians().sin_cos();
    let mut out = Vec::new();
    for cy in (0..h).step_by(cell as usize) {
        for cx in (0..w).step_by(cell as usize) {
            let drawn = (cy..(cy + cell).min(h))
                .any(|y| (cx..(cx + cell).min(w)).any(|x| img.get_pixel(x, y).0[3] > DRAWN));
            if !drawn {
                continue;
            }
            let cw = (cx + cell).min(w) - cx;
            let ch = (cy + cell).min(h) - cy;
            let dx = cx as f32 + cw as f32 / 2.0 - w as f32 / 2.0;
            let dy = cy as f32 + ch as f32 / 2.0 - h as f32 / 2.0;
            out.push((dx * cos - dy * sin, dx * sin + dy * cos));
        }
    }
    out.sort_by(|a, b| (b.0.hypot(b.1)).total_cmp(&a.0.hypot(a.1)));
    out
}

/// The layer at the largest size that keeps its drawing `margin` texels inside its piece and
/// off the texels `blocked` marks (the template's stickers and shapes drawn over the livery),
/// moved as little as possible from where it is. Its contour counts; its shadow does not
/// (it is cut at the piece's edge).
pub fn largest(
    layer: &EditLayer,
    pieces: &Pieces,
    blocked: Option<&[bool]>,
    margin: f32,
    assets: &mut Assets,
) -> Result<EditLayer, FitError> {
    let place = *layer.placement().ok_or(FitError::NotPlaced)?;
    let piece = match place.clip {
        Clip::Piece(id) => Some(id),
        Clip::Pieces if place.x >= 0.0 && place.y >= 0.0 => {
            pieces.piece_at(place.x as u32, place.y as u32)
        }
        Clip::Pieces => None,
    }
    .ok_or(FitError::NoPiece)?;
    let room = Room::new(pieces, piece, blocked).ok_or(FitError::NoPiece)?;
    let img = edit::drawing(layer, assets)?.ok_or(FitError::NotPlaced)?;
    let (w, h) = img.dimensions();
    // About 4000 points whatever the drawing's size.
    let cell = (((w * h) as f32 / 4000.0).sqrt().ceil() as u32).max(1);
    let pts = points(&img, place.rotation, cell);
    if pts.is_empty() {
        return Err(FitError::NotPlaced);
    }
    let outline = match &layer.kind {
        Kind::Image { outline, .. } | Kind::Text { outline, .. } => *outline,
        _ => None,
    };
    let margin = margin.max(0.0) + outline.map_or(0.0, |o: Outline| o.width) + 1.0;
    let size = w.max(h) as f32;

    // Centres near the layer where the drawing, `scale` times its size, fits: the closest one.
    let fits = |scale: f32| -> Option<(f32, f32)> {
        // Each point stands for a cell: the cell's farthest texel must fit too.
        let need = margin + scale * cell as f32 * std::f32::consts::FRAC_1_SQRT_2;
        let need2 = need * need;
        let reach = 0.5 * size * scale.max(1.0);
        let step = (reach / 16.0).max(1.0);
        let n = (reach / step).ceil() as i32;
        (-n..=n)
            .into_par_iter()
            .flat_map_iter(|j| (-n..=n).map(move |i| (i, j)))
            .filter_map(|(i, j)| {
                let (cx, cy) = (place.x + i as f32 * step, place.y + j as f32 * step);
                pts.iter()
                    .all(|&(dx, dy)| room.at(cx + dx * scale, cy + dy * scale) > need2)
                    .then_some((cx, cy, (i * i + j * j) as f32))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(x, y, _)| (x, y))
    };

    // Between 8 texels and the whole piece, on a log scale.
    let mut lo = 8.0 / size;
    let mut hi = (room.w.max(room.h) as f32 * 1.5) / size;
    let mut best = fits(lo).ok_or(FitError::NoRoom)?;
    for _ in 0..22 {
        let mid = (lo * hi).sqrt();
        match fits(mid) {
            Some(c) => {
                lo = mid;
                best = c;
            }
            None => hi = mid,
        }
        if hi / lo < 1.002 {
            break;
        }
    }
    // Rounded down, so the size drawn is never above the one that fits.
    let scale = lo * 0.998;
    let mut out = layer.clone();
    match &mut out.kind {
        Kind::Zone { width, height, .. } => {
            *width = (*width * scale).floor().max(1.0);
            *height = (*height * scale).floor().max(1.0);
        }
        Kind::Path { points, width, .. } => {
            for p in points.iter_mut() {
                *p = [p[0] * scale, p[1] * scale];
            }
            *width = (*width * scale).max(1.0);
        }
        Kind::Image { width, .. } => *width = (*width * scale).floor().max(4.0),
        Kind::Text { size, .. } => *size = (*size * scale).floor().max(4.0),
        Kind::Fill { .. } | Kind::Border { .. } => return Err(FitError::NotPlaced),
    }
    let p = out.placement_mut().expect("placed");
    p.x = best.0.round();
    p.y = best.1.round();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Placement, ZoneShape};
    use crate::pieces::{MaskSource, Material, Mirror, Piece};

    /// 200 × 200: piece 1 is the box (20, 40)-(180, 120), with a 20 × 20 hole at (60, 60).
    fn pieces() -> Pieces {
        let n = 200u32;
        let labels = (0..n * n)
            .map(|i| {
                let (x, y) = (i % n, i / n);
                let inside = (20..180).contains(&x) && (40..120).contains(&y);
                let hole = (60..80).contains(&x) && (60..80).contains(&y);
                u16::from(inside && !hole)
            })
            .collect();
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: n,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![Piece {
                id: 1,
                bbox: [20, 40, 180, 120],
                area: 0,
                mirror: Mirror::None,
                mirror_share: 0.0,
                materials: [1.0, 0.0, 0.0, 0.0],
            }],
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    fn zone(x: f32, y: f32, w: f32, h: f32, rotation: f32) -> EditLayer {
        EditLayer {
            id: 1,
            name: "z".into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Zone {
                color: [1, 2, 3],
                width: w,
                height: h,
                shape: ZoneShape::Rectangle,
                edge: None,
                place: Placement {
                    x,
                    y,
                    rotation,
                    clip: Clip::Piece(1),
                    sticker: false,
                    warp: Default::default(),
                },
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    fn size_and_place(l: &EditLayer) -> (f32, f32, f32, f32) {
        let Kind::Zone {
            width,
            height,
            place,
            ..
        } = &l.kind
        else {
            unreachable!()
        };
        (*width, *height, place.x, place.y)
    }

    /// Every texel the zone draws is `margin` inside the piece.
    fn inside(l: &EditLayer, p: &Pieces, margin: u32) -> bool {
        let r = edit::rasterize(l, p, &mut Assets::default()).unwrap().unwrap();
        let n = p.size;
        (0..n * n).all(|i| {
            let (x, y) = (i % n, i / n);
            r.alpha_at(x, y, &p.labels, n) == 0 || {
                let m = margin as i64;
                (-m..=m).all(|dy| {
                    (-m..=m).all(|dx| {
                        let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                        dx * dx + dy * dy > m * m
                            || p.labels[(yy * n as i64 + xx) as usize] == 1
                    })
                })
            }
        })
    }

    #[test]
    fn grows_to_the_room_it_has_near_where_it_is() {
        let p = pieces();
        let mut assets = Assets::default();
        // Right of the hole, x 80..180 is free: 100 wide less the margins, about 90 × 45.
        let z = zone(130.0, 80.0, 20.0, 10.0, 0.0);
        let big = largest(&z, &p, None, 4.0, &mut assets).unwrap();
        let (w, h, x, y) = size_and_place(&big);
        assert!((85.0..=92.0).contains(&w), "{w} × {h}");
        assert!((w / h - 2.0).abs() < 0.1);
        assert!((x - 130.0).abs() < 6.0 && (y - 80.0).abs() < 6.0, "{x}, {y}");
        assert!(inside(&big, &p, 4));

        // Turned a quarter, the same zone grows less: the piece is 80 high.
        let turned = largest(&zone(130.0, 80.0, 20.0, 10.0, 90.0), &p, None, 4.0, &mut assets)
            .unwrap();
        let (w, ..) = size_and_place(&turned);
        assert!((65.0..=72.0).contains(&w), "{w}");
        assert!(inside(&turned, &p, 4));

        // Too big where it is: it shrinks (and keeps off the hole).
        let over = largest(&zone(70.0, 100.0, 120.0, 60.0, 0.0), &p, None, 4.0, &mut assets)
            .unwrap();
        assert!(size_and_place(&over).0 < 120.0);
        assert!(inside(&over, &p, 4));

        // What the template covers is kept clear, like the piece's edge.
        let mut blocked = vec![false; 200 * 200];
        for y in 40..120 {
            for x in 150..180 {
                blocked[y * 200 + x] = true;
            }
        }
        let clear = largest(&z, &p, Some(&blocked), 4.0, &mut assets).unwrap();
        let (w, _, x, _) = size_and_place(&clear);
        assert!(x + w / 2.0 <= 146.0, "{x} + {w} / 2");

        // Off any piece, or a fill: nothing to fit.
        let mut off = z.clone();
        off.placement_mut().unwrap().clip = Clip::Pieces;
        off.placement_mut().unwrap().x = 5.0;
        assert!(matches!(
            largest(&off, &p, None, 4.0, &mut assets),
            Err(FitError::NoPiece)
        ));
    }
}
