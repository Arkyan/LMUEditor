//! Ready-made actions: what a livery maker does again and again, done in one click by plain
//! rules, without Claude. A colour changed everywhere it is used, a liseré round a piece in a
//! colour that stands out, the race number and the sponsors placed where there is room.
//!
//! Each action only builds or changes layers: the caller adds them to the livery, so one
//! `Ctrl+Z` undoes the whole action.

use rayon::prelude::*;

use crate::border::{Band, Edges};
use crate::edit::{
    self, Assets, Clip, EditError, EditLayer, Kind, MirrorCopy, Outline, Placement, Raster,
    ZoneShape,
};
use crate::fit;
use crate::pieces::{Mirror, Pieces};
use crate::profile::{self, Profile};

// ------------------------------------------------------------------ colours

/// Relative luminance (WCAG), 0 (black) to 1 (white).
pub fn luminance(c: [u8; 3]) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// Contrast ratio (WCAG), 1 (the same) to 21 (black on white).
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub const WHITE: [u8; 3] = [245, 245, 245];
pub const BLACK: [u8; 3] = [16, 16, 16];

/// Of `candidates` (the livery's colours), the one that stands out most on `background`; white
/// or black when none of them reads well (a contrast under 3).
pub fn standing_out(background: [u8; 3], candidates: &[[u8; 3]]) -> [u8; 3] {
    let best = candidates
        .iter()
        .copied()
        .filter(|&c| distance(c, background) > 40.0)
        .max_by(|a, b| contrast(*a, background).total_cmp(&contrast(*b, background)));
    match best {
        Some(c) if contrast(c, background) >= 3.0 => c,
        _ => {
            if contrast(WHITE, background) >= contrast(BLACK, background) {
                WHITE
            } else {
                BLACK
            }
        }
    }
}

/// Distance between two colours (RGB, 0 to about 441).
pub fn distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let d = |i: usize| a[i] as f32 - b[i] as f32;
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// Every colour a layer sets, to change it: its own, its contour, pinstripes, shadow, bands,
/// the stops of its gradient and the inks of its pattern. A logo's own colours are in its
/// file: only the one it is recoloured with counts.
fn colors_mut(layer: &mut EditLayer) -> Vec<&mut [u8; 3]> {
    let mut out: Vec<&mut [u8; 3]> = Vec::new();
    match &mut layer.kind {
        Kind::Fill { color, .. } => out.push(color),
        Kind::Zone { color, edge, .. } => {
            out.push(color);
            if let Some(e) = edge {
                out.push(&mut e.color);
            }
        }
        Kind::Image {
            recolor,
            outline,
            shadow,
            ..
        } => {
            if let Some(c) = recolor {
                out.push(c);
            }
            if let Some(o) = outline {
                out.push(&mut o.color);
            }
            if let Some(s) = shadow {
                out.push(&mut s.color);
            }
        }
        Kind::Border { bands, .. } => out.extend(bands.iter_mut().map(|b| &mut b.color)),
        Kind::Path { colors, fill, .. } => {
            out.extend(colors.iter_mut());
            if let Some(f) = fill {
                out.push(f);
            }
        }
        Kind::Text {
            color,
            outline,
            shadow,
            ..
        } => {
            out.push(color);
            if let Some(o) = outline {
                out.push(&mut o.color);
            }
            if let Some(s) = shadow {
                out.push(&mut s.color);
            }
        }
    }
    if let Some(g) = &mut layer.style.gradient {
        out.extend(g.stops.iter_mut().map(|s| &mut s.color));
    }
    if let Some(p) = &mut layer.style.pattern {
        out.extend(p.inks.iter_mut().map(|i| &mut i.color));
    }
    out
}

/// The colours the livery uses, the most used first, with how many times each is used.
/// Layers that only set a material draw nothing: their colour does not count.
pub fn colors(layers: &[EditLayer]) -> Vec<([u8; 3], usize)> {
    let mut count: Vec<([u8; 3], usize)> = Vec::new();
    for l in layers.iter().filter(|l| !l.material_only) {
        let mut l = l.clone();
        for c in colors_mut(&mut l) {
            match count.iter_mut().find(|(k, _)| k == c) {
                Some(e) => e.1 += 1,
                None => count.push((*c, 1)),
            }
        }
    }
    count.sort_by_key(|c| std::cmp::Reverse(c.1));
    count
}

/// Changes a colour everywhere the livery uses it: `from` (and colours within `tolerance` of
/// it, RGB distance) becomes `to`. A near colour keeps its difference to `from`, so a shade
/// stays a shade. Returns how many layers changed.
pub fn recolor(layers: &mut [EditLayer], from: [u8; 3], to: [u8; 3], tolerance: f32) -> usize {
    let mut changed = 0;
    for l in layers.iter_mut().filter(|l| !l.material_only) {
        let mut any = false;
        for c in colors_mut(l) {
            if distance(*c, from) <= tolerance {
                let shifted = std::array::from_fn(|i| {
                    (to[i] as i32 + c[i] as i32 - from[i] as i32).clamp(0, 255) as u8
                });
                if *c != shifted {
                    *c = shifted;
                    any = true;
                }
            }
        }
        changed += usize::from(any);
    }
    changed
}

// ------------------------------------------------------------------ liseré

/// How a ready-made liseré looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderStyle {
    /// One band.
    #[default]
    Simple,
    /// A thin band, a gap of the piece's colour, a wider band: the classic double liseré.
    Double,
    /// A wide band with a thin one inside it, in a second colour.
    Wide,
}

/// A liseré along the edges of `piece`, `width` texels wide (its main band), in `color`, or by
/// default in the livery colour that stands out most on `background` (the piece's colour).
/// `second` is the other colour of a double or a wide one (by default the next best).
/// It is copied on the other side of the car when `both_sides` and the piece has a mirror.
#[allow(clippy::too_many_arguments)]
pub fn border_layer(
    piece: u16,
    background: [u8; 3],
    palette: &[[u8; 3]],
    style: BorderStyle,
    width: f32,
    color: Option<[u8; 3]>,
    edges: Edges,
    both_sides: bool,
) -> EditLayer {
    let main = color.unwrap_or_else(|| standing_out(background, palette));
    let others: Vec<[u8; 3]> = palette
        .iter()
        .copied()
        .filter(|&c| distance(c, main) > 40.0)
        .collect();
    let second = standing_out(background, &others);
    let width = width.max(1.0);
    let bands = match style {
        BorderStyle::Simple => vec![Band { width, color: main }],
        BorderStyle::Double => vec![
            Band {
                width: (width * 0.5).max(1.0).round(),
                color: main,
            },
            Band {
                width: (width * 0.5).max(1.0).round(),
                color: background,
            },
            Band { width, color: main },
        ],
        BorderStyle::Wide => vec![
            Band { width, color: main },
            Band {
                width: (width * 0.35).max(1.0).round(),
                color: second,
            },
        ],
    };
    EditLayer {
        id: 0,
        name: String::new(),
        visible: true,
        opacity: 1.0,
        kind: Kind::Border {
            piece,
            bands,
            edges,
            area: None,
        },
        material: None,
        mirror: both_sides.then_some(MirrorCopy::default()),
        material_only: false,
        style: Default::default(),
    }
}

// ------------------------------------------------------------------ where things go

/// What the template and the livery leave free.
pub struct Scene<'a> {
    pub pieces: &'a Pieces,
    pub profile: Option<&'a Profile>,
    /// Texels the template draws over (its stickers, its shapes), `size` × `size`.
    pub covered: Option<&'a [bool]>,
}

/// Where a piece sits on the car, for what is placed on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// A side of the car: placed here, it is copied on the other side.
    Side,
    /// On the car's axis (bonnet, roof, nose, boot): placed on the axis, once.
    Top,
    /// A piece with no mirror: placed once.
    Single,
}

/// A free spot of a piece: the point farthest from its edges and from what is already there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub piece: u16,
    pub x: f32,
    pub y: f32,
    /// Distance from the point to the nearest edge or taken texel.
    pub radius: f32,
    pub side: Side,
}

/// Pieces too small for a number or a logo are left out (texels, at 4096).
const MIN_AREA: f64 = 20_000.0;
/// A spot narrower than this (radius, at 4096) takes no logo.
const MIN_RADIUS: f32 = 40.0;

/// Pieces worth placing on, with where they are: mostly paint, large enough, and of a pair,
/// only the one of the lower half of the texture (the left side of the car): its copy goes on
/// the other.
fn candidates(scene: &Scene) -> Vec<(u16, Side)> {
    let p = scene.pieces;
    let scale = (p.size as f64 / 4096.0).powi(2);
    let axis = p.axis2 as f32 / 2.0;
    p.pieces
        .iter()
        .filter(|q| q.area as f64 >= MIN_AREA * scale && q.materials[0] >= 0.5)
        .filter_map(|q| {
            let mid = (q.bbox[1] + q.bbox[3]) as f32 / 2.0;
            let side = match profile::mirror_of(p, scene.profile, q.id).map(|m| m.0) {
                Some(Mirror::Centered) => Side::Top,
                Some(Mirror::Pair(_)) | Some(Mirror::PartOf(_)) => {
                    if mid < axis {
                        return None;
                    }
                    Side::Side
                }
                _ => Side::Single,
            };
            Some((q.id, side))
        })
        .collect()
}

/// The free spot of a piece: its point farthest from its edges and from the `taken` texels.
/// On the axis for a piece centred on it, when the piece has room there.
fn spot(pieces: &Pieces, id: u16, side: Side, taken: &[bool]) -> Option<Spot> {
    let [bx0, by0, bx1, by1] = pieces.piece(id)?.bbox;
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
            pieces.labels[t] != id || taken[t]
        })
        .collect();
    let d2 = edit::distance_field(&forbidden, w, h);
    let best = |rows: std::ops::Range<usize>| {
        rows.into_par_iter()
            .flat_map_iter(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| (x, y, d2[y * w + x]))
            .max_by(|a, b| a.2.total_cmp(&b.2))
    };
    let (mut bx, mut by, mut bd) = best(0..h)?;
    if side == Side::Top {
        // On the axis when it is nearly as roomy there: a logo of the bonnet sits in its middle.
        let row = (pieces.axis2 as i64 / 2 - y0).clamp(0, h as i64 - 1) as usize;
        if let Some((ax, ay, ad)) = best(row..row + 1)
            && ad.sqrt() >= bd.sqrt() * 0.7
        {
            (bx, by, bd) = (ax, ay, ad);
        }
    }
    let radius = bd.sqrt();
    (radius >= 1.0).then(|| Spot {
        piece: id,
        x: (x0 + bx as i64) as f32 + 0.5,
        y: (y0 + by as i64) as f32 + 0.5,
        radius,
        side,
    })
}

/// How much a piece is worth for a number, from its name in the car's profile: the doors and
/// the number plates of the sheets first.
fn number_bonus(profile: Option<&Profile>, id: u16) -> f32 {
    let Some(name) = profile
        .and_then(|p| p.piece(id))
        .and_then(|e| e.name.as_ref())
    else {
        return 1.0;
    };
    let name = name.to_lowercase();
    if name.contains("numéro") || name.contains("numero") {
        1.6
    } else if name.contains("portière") || name.contains("porte") {
        1.4
    } else if name.contains("toit") || name.contains("capot") {
        1.2
    } else {
        1.0
    }
}

/// What the livery's images and texts cover already (their drawn texels), with the template's
/// own stickers: where a new number or logo must not go.
pub fn taken(
    scene: &Scene,
    layers: &[EditLayer],
    assets: &mut Assets,
) -> Result<Vec<bool>, EditError> {
    let n = scene.pieces.size as usize;
    let mut taken = match scene.covered {
        Some(c) if c.len() == n * n => c.to_vec(),
        _ => vec![false; n * n],
    };
    for l in layers
        .iter()
        .filter(|l| matches!(l.kind, Kind::Image { .. } | Kind::Text { .. }))
    {
        mark(scene, l, assets, &mut taken)?;
    }
    Ok(taken)
}

/// Marks what a layer (and its copy) draws as taken.
fn mark(
    scene: &Scene,
    layer: &EditLayer,
    assets: &mut Assets,
    taken: &mut [bool],
) -> Result<(), EditError> {
    let n = scene.pieces.size;
    let (own, copy) = edit::rasterize_with_copy(layer, scene.pieces, scene.profile, assets)?;
    for r in [own, copy].into_iter().flatten() {
        let Some([x0, y0, x1, y1]) = r.bbox(n) else {
            continue;
        };
        // A fill draws on whole pieces: never over a logo, nothing to mark.
        if !matches!(r, Raster::Pixels { .. }) {
            continue;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                if r.alpha_at(x, y, &scene.pieces.labels, n) > 25 {
                    taken[(y * n + x) as usize] = true;
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("no free piece is large enough")]
    NoRoom,
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Fit(#[from] fit::FitError),
}

fn placed(spot: &Spot, sticker: bool) -> Placement {
    Placement {
        x: spot.x.round(),
        y: spot.y.round(),
        rotation: 0.0,
        clip: Clip::Piece(spot.piece),
        sticker,
        warp: Default::default(),
    }
}

fn layer(name: &str, kind: Kind, side: Side) -> EditLayer {
    EditLayer {
        id: 0,
        name: name.to_owned(),
        visible: true,
        opacity: 1.0,
        kind,
        material: None,
        mirror: (side == Side::Side).then_some(MirrorCopy::default()),
        material_only: false,
        style: Default::default(),
    }
}

/// A placed layer made `k` times its size, around its centre.
fn scaled(mut l: EditLayer, k: f32) -> EditLayer {
    match &mut l.kind {
        Kind::Zone { width, height, .. } => {
            *width = (*width * k).round().max(1.0);
            *height = (*height * k).round().max(1.0);
        }
        Kind::Image { width, .. } => *width = (*width * k).round().max(4.0),
        Kind::Text { size, .. } => *size = (*size * k).round().max(4.0),
        _ => {}
    }
    l
}

// ------------------------------------------------------------------ the number

/// What is under the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberBack {
    /// The number alone, outlined when it does not stand out enough.
    #[default]
    None,
    /// A disc (the roundel of the old days).
    Disc,
    /// A rectangle, a little wider than high (the plate of today's endurance cars).
    Plate,
}

/// How the race number looks and where it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberStyle {
    pub text: String,
    /// Font file (`ariblk.ttf`).
    pub font: String,
    /// Its colour; by default the one that stands out most on what is under it.
    pub color: Option<[u8; 3]>,
    pub back: NumberBack,
    /// The colour of its disc or plate; by default white, black on a light car.
    pub back_color: Option<[u8; 3]>,
    /// On the sides (the door, copied on the other side).
    pub sides: bool,
    /// On top too (roof or bonnet), readable from the left of the car.
    pub top: bool,
}

/// The layers of the race number: on the roomiest side piece (a door, with its copy on the
/// other side) and, if asked, on the roomiest piece on the axis. Each place gives its back (a
/// disc, a plate) then the number over it. `background` tells the colour of the livery at a
/// point; `palette` is the livery's colours.
pub fn number_layers(
    scene: &Scene,
    layers: &[EditLayer],
    style: &NumberStyle,
    palette: &[[u8; 3]],
    background: &dyn Fn(f32, f32) -> [u8; 3],
    assets: &mut Assets,
) -> Result<Vec<EditLayer>, ActionError> {
    let mut taken = taken(scene, layers, assets)?;
    let cands = candidates(scene);
    let mut out = Vec::new();
    for want in [Side::Side, Side::Top] {
        if (want == Side::Side && !style.sides) || (want == Side::Top && !style.top) {
            continue;
        }
        let best = cands
            .par_iter()
            .filter(|(_, s)| *s == want)
            .filter_map(|&(id, s)| spot(scene.pieces, id, s, &taken))
            .max_by(|a, b| {
                let k = |s: &Spot| s.radius * number_bonus(scene.profile, s.piece);
                k(a).total_cmp(&k(b))
            });
        let Some(spot) =
            best.filter(|s| s.radius >= MIN_RADIUS * scene.pieces.size as f32 / 4096.0)
        else {
            continue;
        };
        let made = number_at(scene, &spot, style, palette, background, &taken, assets)?;
        for l in &made {
            mark(scene, l, assets, &mut taken)?;
        }
        out.extend(made);
    }
    if out.is_empty() {
        return Err(ActionError::NoRoom);
    }
    Ok(out)
}

fn number_at(
    scene: &Scene,
    spot: &Spot,
    style: &NumberStyle,
    palette: &[[u8; 3]],
    background: &dyn Fn(f32, f32) -> [u8; 3],
    taken: &[bool],
    assets: &mut Assets,
) -> Result<Vec<EditLayer>, ActionError> {
    let under = background(spot.x, spot.y);
    let text = style.text.trim().to_owned();
    let text = if text.is_empty() {
        "1".to_owned()
    } else {
        text
    };
    let text_layer = |size: f32, color: [u8; 3], outline: Option<Outline>, place: Placement| {
        layer(
            &format!("Numéro {text}"),
            Kind::Text {
                text: text.clone(),
                font: style.font.clone(),
                size,
                color,
                place,
                outline,
                shadow: None,
                curve: None,
            },
            spot.side,
        )
    };
    let start = (spot.radius * 1.2).max(24.0);
    if style.back == NumberBack::None {
        let color = style.color.unwrap_or_else(|| standing_out(under, palette));
        // Outlined when it does not stand out: a number must read from afar.
        let outline = (contrast(color, under) < 3.0).then(|| Outline {
            width: 0.0,
            color: if luminance(color) > 0.4 { BLACK } else { WHITE },
        });
        let l = text_layer(start, color, outline, placed(spot, true));
        let mut l = scaled(
            fit::largest(&l, scene.pieces, Some(taken), fit::MARGIN, assets)?,
            0.85,
        );
        if let Kind::Text { size, outline, .. } = &mut l.kind
            && let Some(o) = outline
        {
            o.width = (*size * 0.04).round().max(2.0);
        }
        return Ok(vec![l]);
    }
    // The back first, as large as the room allows, then the number inside it.
    let back_color = style
        .back_color
        .unwrap_or(if luminance(under) > 0.6 { BLACK } else { WHITE });
    let (w, h, shape) = match style.back {
        NumberBack::Disc => (start, start, ZoneShape::Ellipse),
        _ => (start * 1.3, start, ZoneShape::Rectangle),
    };
    let back = layer(
        &format!("Fond du numéro {text}"),
        Kind::Zone {
            color: back_color,
            width: w,
            height: h,
            shape,
            edge: None,
            place: placed(spot, true),
        },
        spot.side,
    );
    let back = scaled(
        fit::largest(&back, scene.pieces, Some(taken), fit::MARGIN, assets)?,
        0.9,
    );
    let Some(place) = back.placement().copied() else {
        return Err(ActionError::NoRoom);
    };
    let Kind::Zone { width, height, .. } = back.kind else {
        return Err(ActionError::NoRoom);
    };
    let color = style
        .color
        .unwrap_or_else(|| standing_out(back_color, &[BLACK, WHITE]));
    // The number's size for its drawing to fill most of the back: measured at 100 px.
    let probe = text_layer(100.0, color, None, place);
    let (tw, th) = edit::natural_size(&probe, assets).unwrap_or((100.0, 100.0));
    let room = match shape {
        // Inside the disc: the text's diagonal within the diameter.
        ZoneShape::Ellipse => (width * 0.78) / tw.hypot(th),
        ZoneShape::Rectangle => ((width * 0.82) / tw).min((height * 0.78) / th),
    };
    let size = (100.0 * room).floor().max(8.0);
    Ok(vec![back, text_layer(size, color, None, place)])
}

// ------------------------------------------------------------------ the sponsors

/// Logo layers for the sponsors, one per file (files of the livery's folder, the main
/// sponsor first): each on the roomiest free spot left, as large as it fits, a side one
/// copied on the other side. Returns the layers and how many logos found no room.
pub fn sponsor_layers(
    scene: &Scene,
    layers: &[EditLayer],
    files: &[(String, String)],
    assets: &mut Assets,
) -> Result<(Vec<EditLayer>, usize), ActionError> {
    let mut taken = taken(scene, layers, assets)?;
    let cands = candidates(scene);
    let min = MIN_RADIUS * scene.pieces.size as f32 / 4096.0;
    let mut spots: Vec<Spot> = cands
        .par_iter()
        .filter_map(|&(id, s)| spot(scene.pieces, id, s, &taken))
        .collect();
    let mut out = Vec::new();
    let mut skipped = 0;
    for (name, file) in files {
        let img = assets.image(file)?;
        let aspect = img.width().max(1) as f32 / img.height().max(1) as f32;
        spots.sort_by(|a, b| b.radius.total_cmp(&a.radius));
        // Of the roomiest few, the one where the logo is drawn largest: a long logo prefers a
        // long piece to a round one.
        let mut best: Option<(f32, EditLayer, u16)> = None;
        for s in spots.iter().filter(|s| s.radius >= min).take(4) {
            let width = (s.radius * 2.0 * aspect.sqrt()).max(16.0);
            let l = layer(
                name,
                Kind::Image {
                    file: file.clone(),
                    width,
                    place: placed(s, true),
                    remove_background: false,
                    recolor: None,
                    outline: None,
                    shadow: None,
                },
                s.side,
            );
            let Ok(l) = fit::largest(&l, scene.pieces, Some(&taken), fit::MARGIN, assets) else {
                continue;
            };
            let area = edit::natural_size(&l, assets).map_or(0.0, |(w, h)| w * h);
            if best.as_ref().is_none_or(|b| area > b.0) {
                best = Some((area, l, s.piece));
            }
        }
        let Some((_, l, piece)) = best else {
            skipped += 1;
            continue;
        };
        // A little smaller than the room: logos side by side need air between them.
        let l = scaled(l, 0.85);
        mark(scene, &l, assets, &mut taken)?;
        // Only the piece it went on has less room now.
        if let Some(i) = spots.iter().position(|s| s.piece == piece) {
            match spot(scene.pieces, piece, spots[i].side, &taken) {
                Some(s) => spots[i] = s,
                None => {
                    spots.remove(i);
                }
            }
        }
        out.push(l);
    }
    Ok((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Gradient, GradientKind, Stop};
    use crate::pieces::{MaskSource, Material, Piece};

    fn fill(color: [u8; 3]) -> EditLayer {
        EditLayer {
            id: 1,
            name: "f".into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Fill {
                color,
                piece: None,
                area: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    #[test]
    fn a_colour_changes_everywhere() {
        let red = [200, 30, 40];
        let blue = [20, 40, 200];
        let mut a = fill(red);
        a.style.gradient = Some(Gradient {
            kind: GradientKind::Linear,
            angle: 0.0,
            stops: vec![
                Stop {
                    at: 0.0,
                    color: red,
                    alpha: 1.0,
                },
                Stop {
                    at: 1.0,
                    color: [0, 0, 0],
                    alpha: 1.0,
                },
            ],
        });
        let mut b = fill([0, 0, 0]);
        b.kind = Kind::Border {
            piece: 3,
            bands: vec![
                Band {
                    width: 4.0,
                    color: [205, 30, 40],
                },
                Band {
                    width: 4.0,
                    color: [255, 255, 255],
                },
            ],
            edges: Edges::All,
            area: None,
        };
        let mut layers = vec![a, b, fill([1, 2, 3])];
        assert_eq!(colors(&layers)[0], (red, 2));

        // Exactly: the near red is left.
        assert_eq!(recolor(&mut layers, red, blue, 0.0), 1);
        let Kind::Fill { color, .. } = layers[0].kind else {
            unreachable!()
        };
        assert_eq!(color, blue);
        assert_eq!(
            layers[0].style.gradient.as_ref().unwrap().stops[0].color,
            blue
        );
        let Kind::Border { bands, .. } = &layers[1].kind else {
            unreachable!()
        };
        assert_eq!(bands[0].color, [205, 30, 40]);

        // Near colours too, keeping their shade; white is far.
        assert_eq!(recolor(&mut layers, blue, red, 0.0), 1);
        assert_eq!(recolor(&mut layers, red, blue, 20.0), 2);
        let Kind::Border { bands, .. } = &layers[1].kind else {
            unreachable!()
        };
        assert_eq!(bands[0].color, [25, 40, 200]);
        assert_eq!(bands[1].color, [255, 255, 255]);
    }

    #[test]
    fn the_colour_that_stands_out() {
        let navy = [10, 20, 80];
        // Yellow reads on navy better than red.
        assert_eq!(
            standing_out(navy, &[[200, 30, 40], [250, 210, 0]]),
            [250, 210, 0]
        );
        // Nothing reads: white on a dark piece, black on a light one.
        assert_eq!(standing_out(navy, &[[20, 30, 90]]), WHITE);
        assert_eq!(standing_out([240, 240, 230], &[[230, 230, 220]]), BLACK);
        // The piece's own colour is never the answer.
        assert_eq!(standing_out(WHITE, &[WHITE]), BLACK);
    }

    #[test]
    fn a_double_border_keeps_the_piece_colour_between() {
        let navy = [10, 20, 80];
        let l = border_layer(
            7,
            navy,
            &[navy, [250, 210, 0], [200, 30, 40]],
            BorderStyle::Double,
            10.0,
            None,
            Edges::Outer,
            true,
        );
        let Kind::Border {
            piece,
            bands,
            edges,
            ..
        } = &l.kind
        else {
            unreachable!()
        };
        assert_eq!((*piece, *edges), (7, Edges::Outer));
        assert_eq!(
            bands.iter().map(|b| (b.width, b.color)).collect::<Vec<_>>(),
            [(5.0, [250, 210, 0]), (5.0, navy), (10.0, [250, 210, 0])]
        );
        assert!(l.mirror.is_some());
    }

    /// 400 × 400, axis at y = 200: a long side piece below the axis (1) and its mirror above
    /// it (2), a bonnet across the axis (3), a small piece (4).
    fn car() -> Pieces {
        let n = 400u32;
        let rects: [(u16, [u32; 4]); 4] = [
            (1, [40, 260, 360, 380]),
            (2, [40, 20, 360, 140]),
            (3, [100, 160, 300, 240]),
            (4, [370, 300, 390, 320]),
        ];
        let labels = (0..n * n)
            .map(|i| {
                let (x, y) = (i % n, i / n);
                rects
                    .iter()
                    .find(|(_, [x0, y0, x1, y1])| {
                        (*x0..*x1).contains(&x) && (*y0..*y1).contains(&y)
                    })
                    .map_or(0, |r| r.0)
            })
            .collect();
        let piece = |id: u16, bbox: [u32; 4], mirror| Piece {
            id,
            bbox,
            area: ((bbox[2] - bbox[0]) * (bbox[3] - bbox[1])) as u64 * 100,
            mirror,
            mirror_share: 1.0,
            materials: [1.0, 0.0, 0.0, 0.0],
        };
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: 400,
            axis_score: 1.0,
            region_layers: Vec::new(),
            pieces: vec![
                piece(1, rects[0].1, Mirror::Pair(2)),
                piece(2, rects[1].1, Mirror::Pair(1)),
                piece(3, rects[2].1, Mirror::Centered),
                Piece {
                    area: 100,
                    ..piece(4, rects[3].1, Mirror::None)
                },
            ],
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    fn font() -> Option<String> {
        edit::common_fonts().first().map(|f| f.1.to_owned())
    }

    #[test]
    fn spots_are_on_the_left_side_and_on_the_axis() {
        let p = car();
        let scene = Scene {
            pieces: &p,
            profile: None,
            covered: None,
        };
        let c = candidates(&scene);
        assert_eq!(c, [(1, Side::Side), (3, Side::Top)]);
        let taken = vec![false; 400 * 400];
        let s = spot(&p, 1, Side::Side, &taken).unwrap();
        assert!(
            (s.y - 320.0).abs() <= 1.0 && (s.radius - 60.0).abs() <= 1.5,
            "{s:?}"
        );
        // The bonnet's spot is on the axis.
        let t = spot(&p, 3, Side::Top, &taken).unwrap();
        assert!((t.y - 200.0).abs() <= 1.0, "{t:?}");
    }

    #[test]
    fn the_number_goes_on_the_side_and_on_top() {
        let Some(font) = font() else {
            eprintln!("no font on this machine: skipped");
            return;
        };
        let p = car();
        let scene = Scene {
            pieces: &p,
            profile: None,
            covered: None,
        };
        let style = NumberStyle {
            text: "23".into(),
            font,
            color: None,
            back: NumberBack::Plate,
            back_color: None,
            sides: true,
            top: true,
        };
        let navy = [10, 20, 80];
        let mut assets = Assets::default();
        let made = number_layers(&scene, &[], &style, &[navy], &|_, _| navy, &mut assets).unwrap();
        // A plate and its number on the side (copied), the same on the bonnet (once).
        assert_eq!(made.len(), 4);
        let Kind::Zone { color, place, .. } = &made[0].kind else {
            panic!("{:?}", made[0].kind)
        };
        assert_eq!(*color, WHITE);
        assert_eq!(place.clip, Clip::Piece(1));
        assert!(made[0].mirror.is_some() && made[1].mirror.is_some());
        let Kind::Text { color, size, .. } = &made[1].kind else {
            unreachable!()
        };
        assert_eq!(*color, BLACK);
        assert!(*size > 30.0, "{size}");
        // The number fits in its plate.
        let (tw, th) = edit::natural_size(&made[1], &mut assets).unwrap();
        let Kind::Zone { width, height, .. } = made[0].kind else {
            unreachable!()
        };
        assert!(
            tw <= width && th <= height,
            "{tw} × {th} in {width} × {height}"
        );
        assert_eq!(made[2].placement().unwrap().clip, Clip::Piece(3));
        assert!(made[2].mirror.is_none());

        // Alone, it stands out on the piece.
        let alone = NumberStyle {
            back: NumberBack::None,
            top: false,
            ..style
        };
        let made = number_layers(&scene, &[], &alone, &[navy], &|_, _| navy, &mut assets).unwrap();
        assert_eq!(made.len(), 1);
        let Kind::Text { color, .. } = &made[0].kind else {
            unreachable!()
        };
        assert_eq!(*color, WHITE);
    }

    #[test]
    fn sponsors_share_the_room() {
        let dir = std::env::temp_dir().join(format!("lmu-actions-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sources")).unwrap();
        // A long logo and a square one.
        image::RgbaImage::from_pixel(120, 30, image::Rgba([255, 0, 0, 255]))
            .save(dir.join("sources/long.png"))
            .unwrap();
        image::RgbaImage::from_pixel(40, 40, image::Rgba([0, 0, 255, 255]))
            .save(dir.join("sources/square.png"))
            .unwrap();
        let p = car();
        let scene = Scene {
            pieces: &p,
            profile: None,
            covered: None,
        };
        let mut assets = Assets::new(&dir);
        let files = [
            ("Long".to_owned(), "sources/long.png".to_owned()),
            ("Carré".to_owned(), "sources/square.png".to_owned()),
            ("Carré 2".to_owned(), "sources/square.png".to_owned()),
        ];
        let (made, skipped) = sponsor_layers(&scene, &[], &files, &mut assets).unwrap();
        assert_eq!((made.len(), skipped), (3, 0));
        // The main sponsor is large, on the side piece, copied.
        let Kind::Image { width, place, .. } = &made[0].kind else {
            unreachable!()
        };
        assert_eq!(place.clip, Clip::Piece(1));
        assert!(*width > 150.0, "{width}");
        assert!(made[0].mirror.is_some());
        // No two logos overlap.
        let mut taken = vec![false; 400 * 400];
        for l in &made {
            let r = edit::rasterize(l, &p, &mut assets).unwrap().unwrap();
            let [x0, y0, x1, y1] = r.bbox(400).unwrap();
            for y in y0..y1 {
                for x in x0..x1 {
                    if r.alpha_at(x, y, &p.labels, 400) > 25 {
                        let t = (y * 400 + x) as usize;
                        assert!(!taken[t], "{} over another at ({x}, {y})", l.name);
                        taken[t] = true;
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
