//! Layers the user (or Claude) adds to a livery: a colour fill of a piece (or of a part of
//! it), a zone (rectangle, ellipse, band with pinstripes), an image (a logo) or a text. They are kept in the livery's project file and drawn over its base
//! image, under the template's stickers, as the skill does.
//!
//! Coordinates are texture pixels; an image or a text is placed by its centre, rotated
//! clockwise in degrees, and drawn inside the pieces only (or inside one piece).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::pieces::{Material, Mirror, Pieces};
use crate::profile::{self, Profile};
use crate::pyramid::Rect;
use crate::warp::{self, Warp};

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("i/o error on {0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("unreadable image {0}: {1}")]
    Image(PathBuf, String),
    #[error("font not found: {0}")]
    FontMissing(String),
    #[error("unreadable font {0}")]
    Font(PathBuf),
    #[error("no piece {0}")]
    NoPiece(u16),
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// Where an image or a text may draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Clip {
    /// Inside any piece.
    #[default]
    Pieces,
    /// Inside this piece only.
    Piece(u16),
}

/// Position of an image or a text: its centre, its clockwise rotation in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub clip: Clip,
    /// Counted as sticker material in the region map (logos and lettering are).
    #[serde(default = "yes")]
    pub sticker: bool,
    /// Its corners moved out of its rectangle (a perspective, a slant): an image, a text or a
    /// zone.
    #[serde(default, skip_serializing_if = "Warp::is_none")]
    pub warp: Warp,
}

/// A line a text follows instead of standing straight: an arc, or a line through points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    /// An arc as long as the text: its middle this many texels above its ends (below when
    /// negative). Used when there are no `points`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bend: f32,
    /// Its points, texture pixels, from the text's centre (`place`), in reading order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f32; 2]>,
    /// A smooth curve through the points (else straight from one to the next).
    #[serde(default = "yes")]
    pub smooth: bool,
    /// How far the middle of the text is from the line, towards its top (negative: under it).
    #[serde(default)]
    pub offset: f32,
}

/// A contour around an image or a text (a sticker's white border, a lettering outline).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    /// Texture pixels.
    pub width: f32,
    pub color: [u8; 3],
}

/// A drop shadow under an image or a text.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    /// Offset in texture pixels, before the layer's rotation.
    pub dx: f32,
    pub dy: f32,
    pub color: [u8; 3],
    /// 0 to 1.
    pub opacity: f32,
}

/// Shape of a zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ZoneShape {
    #[default]
    Rectangle,
    Ellipse,
}

/// Pinstripes along both long sides of a zone (the skill's centre stripe edges).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub width: f32,
    /// Space between the zone and each pinstripe.
    pub gap: f32,
    pub color: [u8; 3],
}

/// How the copy of an image or a text on the other side of the car is turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    /// Turned when the copy lands on another piece (the sides), the same on a piece that
    /// wraps around the car (nose, bumper) or sits on its axis (roof, bonnet).
    #[default]
    Auto,
    /// Half a turn with the mirrored angle (180° − rotation): readable on the right side.
    Turned,
    /// The same image at the same angle.
    Same,
}

/// A copy of the layer on the other side of the car, across the mirror axis, that follows
/// every change of the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MirrorCopy {
    #[serde(default)]
    pub turn: Turn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    /// A plain colour over one piece, or over every piece (`piece: null`: the base colour);
    /// `area` limits it to a part of the piece (a named part of the car profile).
    Fill {
        color: [u8; 3],
        #[serde(default)]
        piece: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area: Option<[u32; 4]>,
    },
    /// A rectangle or an ellipse of colour, `width` × `height`, placed like an image: a band
    /// across a piece, a disc for a number... Optional pinstripes along its long sides.
    Zone {
        color: [u8; 3],
        width: f32,
        height: f32,
        #[serde(default)]
        shape: ZoneShape,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<Edge>,
        place: Placement,
    },
    /// An image file of the livery folder (`sources/logo.png`), `width` texture pixels wide.
    Image {
        file: String,
        width: f32,
        place: Placement,
        /// Make the plain background around the logo transparent.
        #[serde(default)]
        remove_background: bool,
        /// Draw the whole logo in one colour (keeping its shape).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recolor: Option<[u8; 3]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<Shadow>,
    },
    /// Bands of colour along a piece's edges, at exact distances from them (texel by texel):
    /// a liseré around a window, the same width everywhere, with no gap against the edge.
    /// `edges` says which edges it follows; `area` limits it to a part of the piece.
    Border {
        piece: u16,
        bands: Vec<crate::border::Band>,
        #[serde(default)]
        edges: crate::border::Edges,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area: Option<[u32; 4]>,
    },
    /// A line through points (a pinstripe, a liseré along an edge): `width` thick, round ends,
    /// smooth through its points if asked, in one colour or several in equal parts along its
    /// length (a tricolour). Cut by its piece like a zone: a line along a piece's edge, half
    /// outside it, ends exactly on the edge.
    Path {
        /// Its points, texture pixels, from its centre (`place`).
        points: Vec<[f32; 2]>,
        width: f32,
        colors: Vec<[u8; 3]>,
        #[serde(default)]
        smooth: bool,
        #[serde(default)]
        closed: bool,
        place: Placement,
        /// Its inside filled with this colour (a shape): the line closed for it. The line is
        /// drawn over it unless `width` is 0.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<[u8; 3]>,
    },
    /// A line (or lines) of text. `font` is a file name of the Windows fonts folder
    /// (`ariblk.ttf`) or a font file of the livery folder; `size` is the font size in pixels.
    Text {
        text: String,
        font: String,
        size: f32,
        color: [u8; 3],
        place: Placement,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline: Option<Outline>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<Shadow>,
        /// Laid along a line (an arc, a piece's edge) instead of standing straight.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        curve: Option<Curve>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditLayer {
    pub id: u32,
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    /// 0 to 1.
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(flatten)]
    pub kind: Kind,
    /// Material it gives the region map where it draws (`None`: the map is left as it is,
    /// except for images and texts marked sticker).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Material>,
    /// Also drawn on the other side of the car.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<MirrorCopy>,
    /// Draws nothing on the texture: only its material, where it would draw (a carbon eraser:
    /// paint over the template's carbon, the livery's colours left as they are).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub material_only: bool,
    /// How it is drawn beyond its shape: a gradient, cut to the layer below.
    #[serde(default, skip_serializing_if = "Style::is_plain")]
    pub style: Style,
}

/// How a layer is drawn beyond its own shape and colour.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Style {
    /// Its colours replaced by a gradient (its shape kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    /// Drawn only where the layer just below it draws (a clipping mask): a pattern or a
    /// gradient inside a stripe, a logo cut to a band.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clip_below: bool,
    /// Its colours replaced by a pattern (stripes, checks, dots...) in its shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<crate::pattern::Pattern>,
    /// How its colours mix with what is under it.
    #[serde(default, skip_serializing_if = "BlendMode::is_normal")]
    pub blend: BlendMode,
}

/// How a layer's colours mix with what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    /// Darkens: a shadow, a grime, a carbon look over the paint.
    Multiply,
    /// Lightens: a shine, a glow.
    Screen,
    /// Contrast: a texture over the colours, keeping them.
    Overlay,
    Darken,
    Lighten,
}

impl BlendMode {
    pub fn is_normal(&self) -> bool {
        *self == BlendMode::Normal
    }

    pub const ALL: [BlendMode; 6] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
    ];

    /// The colour `s` gives over `d`, before its opacity.
    pub fn mix(self, d: u8, s: u8) -> u8 {
        let (d, s) = (d as u32, s as u32);
        (match self {
            BlendMode::Normal => s,
            BlendMode::Multiply => d * s / 255,
            BlendMode::Screen => 255 - (255 - d) * (255 - s) / 255,
            BlendMode::Overlay => {
                if d < 128 {
                    2 * d * s / 255
                } else {
                    255 - 2 * (255 - d) * (255 - s) / 255
                }
            }
            BlendMode::Darken => d.min(s),
            BlendMode::Lighten => d.max(s),
        }) as u8
    }
}

impl Curve {
    /// An arc.
    pub fn arc(bend: f32) -> Self {
        Curve {
            bend,
            points: Vec::new(),
            smooth: true,
            offset: 0.0,
        }
    }

    /// The line a text `width` long follows, from the text's centre.
    pub fn line(&self, width: f32) -> Vec<[f32; 2]> {
        if self.points.len() >= 2 {
            path_line(&self.points, self.smooth, false)
        } else {
            warp::arc(width, self.bend)
        }
    }

    /// Nothing to follow: the text stands straight.
    pub fn is_straight(&self) -> bool {
        self.points.len() < 2 && self.bend.abs() < 0.01
    }
}

impl Style {
    pub fn is_plain(&self) -> bool {
        *self == Style::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientKind {
    /// Along a direction (`angle`).
    #[default]
    Linear,
    /// From the centre of what the layer draws outwards.
    Radial,
}

/// A colour of a gradient, at `at` (0 to 1) along it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub at: f32,
    pub color: [u8; 3],
    /// 0 to 1: a gradient can fade out.
    #[serde(default = "one")]
    pub alpha: f32,
}

/// A gradient over what a layer draws, from one side of its box to the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    #[serde(default)]
    pub kind: GradientKind,
    /// Linear: its direction in degrees, clockwise, 0 = from left to right, 90 = top to bottom.
    #[serde(default)]
    pub angle: f32,
    /// At least two, in order of `at`.
    pub stops: Vec<Stop>,
}

impl Gradient {
    /// Colour and opacity at `t` (0 to 1).
    pub fn at(&self, t: f32) -> ([f32; 3], f32) {
        let t = t.clamp(0.0, 1.0);
        let stops = &self.stops;
        let Some(first) = stops.first() else {
            return ([0.0; 3], 1.0);
        };
        let c = |s: &Stop| s.color.map(|v| v as f32);
        if t <= first.at {
            return (c(first), first.alpha);
        }
        for w in stops.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if t <= b.at {
                let k = if b.at > a.at {
                    (t - a.at) / (b.at - a.at)
                } else {
                    1.0
                };
                let (ca, cb) = (c(a), c(b));
                return (
                    [0, 1, 2].map(|i| ca[i] + (cb[i] - ca[i]) * k),
                    a.alpha + (b.alpha - a.alpha) * k,
                );
            }
        }
        let last = stops.last().unwrap_or(first);
        (c(last), last.alpha)
    }

    /// Paints over `pixels` (a placed raster), their alpha kept as the shape.
    fn paint(&self, (x0, y0, w, h): (i32, i32, u32, u32), pixels: &mut [u8]) {
        // Where each texel is along the gradient: projected on its direction over the box,
        // or its distance from the box's centre.
        let (cx, cy) = (x0 as f32 + w as f32 / 2.0, y0 as f32 + h as f32 / 2.0);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let half = (w as f32 * cos.abs() + h as f32 * sin.abs()) / 2.0;
        let radius = ((w * w + h * h) as f32).sqrt() / 2.0;
        // Ordered dither (4 x 4), a quarter of a level: no bands in a long gradient.
        const BAYER: [f32; 16] = [
            0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
        ];
        pixels
            .par_chunks_mut(w as usize * 4)
            .enumerate()
            .for_each(|(row, line)| {
                let y = y0 as f32 + row as f32 + 0.5;
                for (col, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    if p[3] == 0 {
                        continue;
                    }
                    let x = x0 as f32 + col as f32 + 0.5;
                    let t = match self.kind {
                        GradientKind::Linear => {
                            ((x - cx) * cos + (y - cy) * sin) / (2.0 * half.max(0.5)) + 0.5
                        }
                        GradientKind::Radial => {
                            ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / radius.max(0.5)
                        }
                    };
                    let (c, a) = self.at(t);
                    let d = BAYER[(row % 4) * 4 + col % 4] / 16.0 - 0.47;
                    for k in 0..3 {
                        p[k] = (c[k] + d).round().clamp(0.0, 255.0) as u8;
                    }
                    p[3] = (p[3] as f32 * a.clamp(0.0, 1.0)).round() as u8;
                }
            });
    }
}

/// A raster as placed pixels, a fill turned into its pixels: x0, y0, width, height, RGBA.
pub fn raster_pixels(r: &Raster, pieces: &Pieces) -> Option<(i32, i32, u32, u32, Vec<u8>)> {
    match r {
        Raster::Pixels {
            x0,
            y0,
            w,
            h,
            pixels,
        } => Some((*x0, *y0, *w, *h, pixels.clone())),
        Raster::Fill { rgba, rect, .. } => {
            let (w, h) = (
                rect[2].saturating_sub(rect[0]),
                rect[3].saturating_sub(rect[1]),
            );
            let mut px = vec![0u8; (w * h * 4) as usize];
            px.par_chunks_mut(w as usize * 4)
                .enumerate()
                .for_each(|(row, line)| {
                    let y = rect[1] + row as u32;
                    for (col, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let a = r.alpha_at(rect[0] + col as u32, y, &pieces.labels, pieces.size);
                        if a > 0 {
                            *p = [rgba[0], rgba[1], rgba[2], a];
                        }
                    }
                });
            Some((rect[0] as i32, rect[1] as i32, w, h, px))
        }
        Raster::Material(_) => None,
        Raster::Blend(_, r) => raster_pixels(r, pieces),
    }
}

/// `r` drawn only where `below` draws (its alpha times the one of `below`).
pub fn clip_to(r: &Raster, below: &Raster, pieces: &Pieces) -> Option<Raster> {
    if let Raster::Blend(m, inner) = r {
        return Some(Raster::Blend(*m, Box::new(clip_to(inner, below, pieces)?)));
    }
    let (x0, y0, w, h, mut px) = raster_pixels(r, pieces)?;
    let n = pieces.size as i32;
    px.par_chunks_mut(w as usize * 4)
        .enumerate()
        .for_each(|(row, line)| {
            let y = y0 + row as i32;
            for (col, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = x0 + col as i32;
                if p[3] == 0 {
                    continue;
                }
                let b = if x < 0 || y < 0 || x >= n || y >= n {
                    0
                } else {
                    below.alpha_at(x as u32, y as u32, &pieces.labels, pieces.size)
                };
                p[3] = (p[3] as u32 * b as u32 / 255) as u8;
            }
        });
    Some(Raster::Pixels {
        x0,
        y0,
        w,
        h,
        pixels: px,
    })
}

/// An angle in (-180, 180].
fn angle(a: f32) -> f32 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// The piece across the axis: the profile's pair first, then the computed mirror; a piece
/// centred on the axis is its own mirror.
pub fn mirror_piece(pieces: &Pieces, profile: Option<&Profile>, id: u16) -> Option<u16> {
    match profile::mirror_of(pieces, profile, id)?.0 {
        Mirror::Pair(m) | Mirror::PartOf(m) => Some(m),
        Mirror::Centered => Some(id),
        Mirror::None => None,
    }
}

impl EditLayer {
    /// Its copy on the other side of the car, as a layer of its own (`None` when it has none,
    /// or when the copy would have nowhere to go). Texel row k mirrors row axis2 − k, so a
    /// centre y mirrors to axis2 + 1 − y. Fills and zones are reflected; an image or a text
    /// stays readable: turned on another piece, the same on a piece around the axis.
    pub fn mirror_copy(&self, pieces: &Pieces, profile: Option<&Profile>) -> Option<EditLayer> {
        let turn = self.mirror?.turn;
        let axis = pieces.axis2 + 1;
        let piece_at = |x: f32, y: f32| {
            (x >= 0.0 && y >= 0.0)
                .then(|| pieces.piece_at(x as u32, y as u32))
                .flatten()
        };
        let mut copy = self.clone();
        copy.mirror = None;
        match &mut copy.kind {
            Kind::Fill { piece, area, .. } => {
                let p = (*piece)?;
                let (kind, _) = profile::mirror_of(pieces, profile, p)?;
                let flip = |a: [u32; 4]| {
                    [
                        a[0],
                        axis.saturating_sub(a[3]),
                        a[2],
                        axis.saturating_sub(a[1]).min(pieces.size),
                    ]
                };
                *area = match (*area, kind) {
                    (Some(a), _) => Some(flip(a)),
                    // The reflection covers only a part of the other piece.
                    (None, Mirror::PartOf(_)) => Some(flip(pieces.piece(p)?.bbox)),
                    // Its own mirror: the copy would be the fill itself.
                    (None, Mirror::Centered) => return None,
                    (None, _) => None,
                };
                *piece = Some(mirror_piece(pieces, profile, p)?);
            }
            Kind::Border { piece, area, .. } => {
                let p = *piece;
                let (kind, _) = profile::mirror_of(pieces, profile, p)?;
                let flip = |a: [u32; 4]| {
                    [
                        a[0],
                        axis.saturating_sub(a[3]),
                        a[2],
                        axis.saturating_sub(a[1]).min(pieces.size),
                    ]
                };
                *area = match (*area, kind) {
                    (Some(a), _) => Some(flip(a)),
                    (None, Mirror::PartOf(_)) => Some(flip(pieces.piece(p)?.bbox)),
                    (None, Mirror::Centered) => return None,
                    (None, _) => None,
                };
                *piece = mirror_piece(pieces, profile, p)?;
            }
            Kind::Zone { place, .. } => {
                let y = axis as f32 - place.y;
                place.clip = mirror_clip(place.clip, place.x, y, pieces, profile);
                place.y = y;
                place.rotation = angle(-place.rotation);
                place.warp = place.warp.flipped_y();
            }
            // Reflected: its points across the axis.
            Kind::Path { place, points, .. } => {
                let y = axis as f32 - place.y;
                place.clip = mirror_clip(place.clip, place.x, y, pieces, profile);
                place.y = y;
                place.rotation = angle(-place.rotation);
                for p in points.iter_mut() {
                    p[1] = -p[1];
                }
            }
            Kind::Image { .. } | Kind::Text { .. } => {
                let (place, mut curve) = match &mut copy.kind {
                    Kind::Image { place, .. } => (place, None),
                    Kind::Text { place, curve, .. } => (place, curve.as_mut()),
                    _ => unreachable!(),
                };
                let y = axis as f32 - place.y;
                let from = match place.clip {
                    Clip::Piece(id) => Some(id),
                    Clip::Pieces => piece_at(place.x, place.y),
                };
                place.clip = mirror_clip(place.clip, place.x, y, pieces, profile);
                let to = match place.clip {
                    Clip::Piece(id) => Some(id),
                    Clip::Pieces => piece_at(place.x, y),
                };
                let turned = match turn {
                    Turn::Turned => true,
                    Turn::Same => false,
                    Turn::Auto => from.is_none() || from != to,
                };
                place.y = y;
                // The shape reflected, what it shows still readable.
                if turned {
                    place.rotation = angle(180.0 - place.rotation);
                    place.warp = place.warp.flipped_x();
                    if let Some(c) = curve.as_mut() {
                        c.points.reverse();
                        for p in c.points.iter_mut() {
                            p[0] = -p[0];
                        }
                    }
                } else {
                    place.warp = place.warp.flipped_y();
                    if let Some(c) = curve.as_mut() {
                        c.offset = -c.offset;
                        c.bend = -c.bend;
                        for p in c.points.iter_mut() {
                            p[1] = -p[1];
                        }
                    }
                }
            }
        }
        Some(copy)
    }

    pub fn placement(&self) -> Option<&Placement> {
        match &self.kind {
            Kind::Fill { .. } | Kind::Border { .. } => None,
            Kind::Zone { place, .. }
            | Kind::Path { place, .. }
            | Kind::Image { place, .. }
            | Kind::Text { place, .. } => Some(place),
        }
    }

    pub fn placement_mut(&mut self) -> Option<&mut Placement> {
        match &mut self.kind {
            Kind::Fill { .. } | Kind::Border { .. } => None,
            Kind::Zone { place, .. }
            | Kind::Path { place, .. }
            | Kind::Image { place, .. }
            | Kind::Text { place, .. } => Some(place),
        }
    }

    /// Material it writes into the region map, if any.
    pub fn region_material(&self) -> Option<Material> {
        self.material.or_else(|| {
            let sticker = match &self.kind {
                Kind::Image { place, .. } | Kind::Text { place, .. } => place.sticker,
                _ => false,
            };
            sticker.then_some(Material::Sticker)
        })
    }

    /// What it writes in the region map, for the export.
    pub fn region_use(&self) -> Option<crate::export::RegionUse> {
        self.region_material()
            .map(|material| crate::export::RegionUse {
                material,
                overrides: self.material.is_some(),
            })
    }

    /// Sets the region material: an explicit choice replaces the sticker flag.
    pub fn set_region_material(&mut self, m: Option<Material>) {
        self.material = m;
        if let Some(p) = self.placement_mut() {
            p.sticker = false;
        }
    }
}

/// The clip of a copy across the axis: the mirror piece, else the piece under its centre.
fn mirror_clip(clip: Clip, x: f32, y: f32, pieces: &Pieces, profile: Option<&Profile>) -> Clip {
    match clip {
        Clip::Pieces => Clip::Pieces,
        Clip::Piece(id) => mirror_piece(pieces, profile, id)
            .or_else(|| {
                (x >= 0.0 && y >= 0.0)
                    .then(|| pieces.piece_at(x as u32, y as u32))
                    .flatten()
            })
            .map_or(Clip::Pieces, Clip::Piece),
    }
}

/// Id for a new layer.
pub fn next_id(layers: &[EditLayer]) -> u32 {
    layers.iter().map(|l| l.id).max().unwrap_or(0) + 1
}

/// A layer ready to compose.
#[derive(Debug, Clone, PartialEq)]
pub enum Raster {
    /// Straight-alpha RGBA, `w` × `h`, its top-left corner on texel (`x0`, `y0`); the clip
    /// and the opacity are already in the alpha.
    Pixels {
        x0: i32,
        y0: i32,
        w: u32,
        h: u32,
        pixels: Vec<u8>,
    },
    /// One colour over the pixels of a piece (`None`: of every piece), within `rect`.
    Fill {
        rgba: [u8; 4],
        rect: Rect,
        piece: Option<u16>,
    },
    /// Where a layer sets its material without drawing (`material_only`): the region map uses
    /// its shape, the texture never sees it.
    Material(Box<Raster>),
    /// Mixed with what is under it in a blend mode.
    Blend(BlendMode, Box<Raster>),
}

impl Raster {
    /// Texels it may change, clamped to the texture.
    pub fn bbox(&self, size: u32) -> Option<Rect> {
        let r = match self {
            Raster::Pixels { x0, y0, w, h, .. } => [
                (*x0).clamp(0, size as i32) as u32,
                (*y0).clamp(0, size as i32) as u32,
                (x0 + *w as i32).clamp(0, size as i32) as u32,
                (y0 + *h as i32).clamp(0, size as i32) as u32,
            ],
            Raster::Fill { rect, .. } => rect.map(|v| v.min(size)),
            Raster::Material(r) | Raster::Blend(_, r) => return r.bbox(size),
        };
        (r[2] > r[0] && r[3] > r[1]).then_some(r)
    }

    /// Alpha at a texel (`labels` decide where a fill is).
    pub fn alpha_at(&self, x: u32, y: u32, labels: &[u16], size: u32) -> u8 {
        match self {
            Raster::Pixels {
                x0,
                y0,
                w,
                h,
                pixels,
            } => {
                let (dx, dy) = (x as i32 - x0, y as i32 - y0);
                if dx < 0 || dy < 0 || dx >= *w as i32 || dy >= *h as i32 {
                    return 0;
                }
                pixels[(dy as usize * *w as usize + dx as usize) * 4 + 3]
            }
            Raster::Fill { rgba, rect, piece } => {
                if x < rect[0] || y < rect[1] || x >= rect[2] || y >= rect[3] {
                    return 0;
                }
                let l = labels[(y * size + x) as usize];
                if piece.map_or(l != 0, |p| l == p) {
                    rgba[3]
                } else {
                    0
                }
            }
            Raster::Material(r) | Raster::Blend(_, r) => r.alpha_at(x, y, labels, size),
        }
    }
}

fn is_svg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// An SVG drawn `w` × `h` (stretched to it), straight alpha.
fn render_svg(tree: &resvg::usvg::Tree, w: u32, h: u32) -> image::RgbaImage {
    let size = tree.size();
    let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1)) else {
        return image::RgbaImage::new(w.max(1), h.max(1));
    };
    let t = resvg::tiny_skia::Transform::from_scale(
        w as f32 / size.width().max(1e-3),
        h as f32 / size.height().max(1e-3),
    );
    resvg::render(tree, t, &mut pixmap.as_mut());
    let mut img = image::RgbaImage::new(w.max(1), h.max(1));
    for (d, p) in img.pixels_mut().zip(pixmap.pixels()) {
        let c = p.demultiply();
        d.0 = [c.red(), c.green(), c.blue(), c.alpha()];
    }
    img
}

/// An image file (SVG drawn, others decoded) fitted in `max` × `max` (never enlarged, except
/// an SVG, drawn at that size): a thumbnail, a logo shown to Claude.
pub fn image_file(path: &Path, max: u32) -> Result<image::RgbaImage, EditError> {
    if is_svg(path) {
        let data = std::fs::read(path).map_err(|e| EditError::Io(path.to_path_buf(), e))?;
        let mut opt = resvg::usvg::Options {
            resources_dir: path.parent().map(Path::to_path_buf),
            ..Default::default()
        };
        opt.fontdb_mut().load_system_fonts();
        let tree = resvg::usvg::Tree::from_data(&data, &opt)
            .map_err(|e| EditError::Image(path.to_path_buf(), e.to_string()))?;
        let size = tree.size();
        let k = max as f32 / size.width().max(size.height()).max(1e-3);
        let (w, h) = (
            (size.width() * k).round().max(1.0) as u32,
            (size.height() * k).round().max(1.0) as u32,
        );
        return Ok(render_svg(&tree, w, h));
    }
    let img = image::ImageReader::open(path)
        .map_err(|e| EditError::Io(path.to_path_buf(), e))?
        .with_guessed_format()
        .map_err(|e| EditError::Io(path.to_path_buf(), e))?
        .decode()
        .map_err(|e| EditError::Image(path.to_path_buf(), e.to_string()))?
        .into_rgba8();
    let (w, h) = img.dimensions();
    if w.max(h) <= max {
        return Ok(img);
    }
    let k = max as f32 / w.max(h) as f32;
    let (nw, nh) = (
        ((w as f32 * k).round() as u32).max(1),
        ((h as f32 * k).round() as u32).max(1),
    );
    Ok(resize_premultiplied(&img, nw, nh))
}

/// Decoded images and fonts of a livery, kept between frames.
#[derive(Default)]
pub struct Assets {
    /// The livery folder: relative file names are read there.
    pub dir: PathBuf,
    images: HashMap<PathBuf, (Option<SystemTime>, Arc<image::RgbaImage>)>,
    /// Images prepared (background removed, recoloured) and scaled: (file, prep, w, h).
    scaled: HashMap<(PathBuf, Prep, u32, u32), Arc<image::RgbaImage>>,
    fonts: HashMap<PathBuf, Arc<FontVec>>,
    /// Vector images (SVG), drawn at the size they are shown.
    svgs: HashMap<PathBuf, Arc<resvg::usvg::Tree>>,
    /// Distances to the edges of a piece, for borders: (piece, edges).
    distances: HashMap<(u16, crate::border::Edges), Option<Arc<crate::border::Distances>>>,
    /// What images and texts draw before they are placed (contour and shadow included), by
    /// their kind without its placement and the source they were drawn from (kept, so that its
    /// address is not reused): moving or turning one does not draw it again.
    unplaced: Vec<(Kind, Source, Arc<Unplaced>)>,
}

/// An image or a text drawn, not placed yet: the image with its contour and shadow, how much
/// they move its centre, its size without them, and where its middle is from the layer's
/// centre.
struct Unplaced {
    img: image::RgbaImage,
    pad: (f32, f32),
    natural: (f32, f32),
    centre: [f32; 2],
}

/// What an [`Unplaced`] was drawn from: a scaled image, a font.
type Source = Arc<dyn std::any::Any + Send + Sync>;

/// A kind with its placement set aside: what the drawing depends on.
fn unplaced_key(kind: &Kind) -> Kind {
    let mut k = kind.clone();
    if let Kind::Image { place, .. } | Kind::Text { place, .. } = &mut k {
        place.x = 0.0;
        place.y = 0.0;
        place.rotation = 0.0;
        place.clip = Clip::Pieces;
        place.warp = Warp::default();
    }
    k
}

/// Folders searched for a font given by file name.
pub fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = crate::dirs::home();
    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        dirs.extend(home.map(|h| h.join("Library/Fonts")));
    } else if cfg!(windows) {
        if let Some(windir) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(PathBuf::from("C:/Windows/Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
        }
    } else {
        // Fonts are sorted in sub-folders that change with the distribution: the usual ones.
        for sub in [
            "truetype/dejavu",
            "truetype/liberation",
            "truetype/liberation2",
            "dejavu-sans-fonts",
            "liberation-sans",
            "liberation-sans-fonts",
            "TTF",
            "liberation",
        ] {
            dirs.push(Path::new("/usr/share/fonts").join(sub));
        }
        if let Some(h) = home {
            dirs.push(h.join(".local/share/fonts"));
            dirs.push(h.join(".fonts"));
        }
    }
    dirs
}

/// Fonts offered for text, as (name shown, file): the usual fonts of each system.
const FONTS: &[(&str, &str)] = &[
    ("Arial Black", "ariblk.ttf"),
    ("Arial Gras", "arialbd.ttf"),
    ("Arial Gras italique", "arialbi.ttf"),
    ("Bahnschrift", "bahnschrift.ttf"),
    ("Impact", "impact.ttf"),
    ("Segoe UI Black", "seguibl.ttf"),
    ("Segoe UI Gras", "segoeuib.ttf"),
    ("Segoe UI Gras italique", "segoeuiz.ttf"),
    ("Franklin Gothic", "framd.ttf"),
    ("Trebuchet Gras", "trebucbd.ttf"),
    ("Verdana Gras", "verdanab.ttf"),
    ("Tahoma Gras", "tahomabd.ttf"),
    ("Consolas Gras", "consolab.ttf"),
    ("Georgia Gras", "georgiab.ttf"),
    // macOS names its font files differently.
    ("Arial Black", "Arial Black.ttf"),
    ("Arial Gras", "Arial Bold.ttf"),
    ("Arial Gras italique", "Arial Bold Italic.ttf"),
    ("Impact", "Impact.ttf"),
    ("Trebuchet Gras", "Trebuchet MS Bold.ttf"),
    ("Verdana Gras", "Verdana Bold.ttf"),
    ("Tahoma Gras", "Tahoma Bold.ttf"),
    ("Georgia Gras", "Georgia Bold.ttf"),
    // Linux.
    ("DejaVu Sans Gras", "DejaVuSans-Bold.ttf"),
    ("DejaVu Sans Condensé Gras", "DejaVuSansCondensed-Bold.ttf"),
    ("Liberation Sans Gras", "LiberationSans-Bold.ttf"),
    ("Liberation Sans Gras italique", "LiberationSans-BoldItalic.ttf"),
];

/// A font file every machine of its system has (`ariblk.ttf`): not worth sharing.
pub fn is_common_font(file: &str) -> bool {
    FONTS.iter().any(|(_, f)| f.eq_ignore_ascii_case(file))
}

/// Fonts offered for text, as (name shown, file), when present on this machine.
pub fn common_fonts() -> Vec<(&'static str, &'static str)> {
    let dirs = font_dirs();
    let mut found: Vec<(&str, &str)> = Vec::new();
    for &(name, file) in FONTS {
        // One entry per font: a file system that ignores case finds a file under both names.
        if found.iter().all(|(n, _)| *n != name) && dirs.iter().any(|d| d.join(file).is_file()) {
            found.push((name, file));
        }
    }
    found
}

impl Assets {
    pub fn new(dir: &Path) -> Self {
        Assets {
            dir: dir.to_path_buf(),
            ..Default::default()
        }
    }

    /// The drawing of `kind` from `source`, drawn by `draw` the first time.
    fn unplaced(
        &mut self,
        kind: &Kind,
        source: Source,
        draw: impl FnOnce() -> Option<Unplaced>,
    ) -> Option<Arc<Unplaced>> {
        let key = unplaced_key(kind);
        if let Some((_, _, u)) = self
            .unplaced
            .iter()
            .find(|(k, s, _)| Arc::ptr_eq(s, &source) && *k == key)
        {
            return Some(u.clone());
        }
        let u = Arc::new(draw()?);
        // The layers being edited: a few are enough.
        if self.unplaced.len() >= 16 {
            self.unplaced.remove(0);
        }
        self.unplaced.push((key, source, u.clone()));
        Some(u)
    }

    fn path(&self, file: &str) -> PathBuf {
        let p = Path::new(file);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        }
    }

    /// Distances to a piece's edges, computed once for the livery.
    pub fn distances(
        &mut self,
        pieces: &Pieces,
        piece: u16,
        edges: crate::border::Edges,
    ) -> Option<Arc<crate::border::Distances>> {
        self.distances
            .entry((piece, edges))
            .or_insert_with(|| crate::border::distances(pieces, piece, edges).map(Arc::new))
            .clone()
    }

    /// An image of the livery folder, decoded once (again when the file changes).
    /// Gives the image of a file just written, so it is not read back.
    pub fn put_image(&mut self, file: &str, img: Arc<image::RgbaImage>) {
        let path = self.path(file);
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        self.scaled.retain(|k, _| k.0 != path);
        self.images.insert(path, (stamp, img));
    }

    pub fn image(&mut self, file: &str) -> Result<Arc<image::RgbaImage>, EditError> {
        let path = self.path(file);
        if is_svg(&path) {
            return self.svg_image(&path);
        }
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some((s, img)) = self.images.get(&path)
            && *s == stamp
        {
            return Ok(img.clone());
        }
        let img = image::ImageReader::open(&path)
            .map_err(|e| EditError::Io(path.clone(), e))?
            .with_guessed_format()
            .map_err(|e| EditError::Io(path.clone(), e))?
            .decode()
            .map_err(|e| EditError::Image(path.clone(), e.to_string()))?
            .into_rgba8();
        let img = Arc::new(img);
        self.scaled.retain(|k, _| k.0 != path);
        self.images.insert(path, (stamp, img.clone()));
        Ok(img)
    }

    /// The image prepared and scaled to `w` × `h` (Lanczos, as the skill does), cached.
    fn scaled(
        &mut self,
        file: &str,
        prep: Prep,
        w: u32,
        h: u32,
    ) -> Result<Arc<image::RgbaImage>, EditError> {
        let src = self.image(file)?;
        let key = (self.path(file), prep, w, h);
        if let Some(img) = self.scaled.get(&key) {
            return Ok(img.clone());
        }
        // A vector image is drawn at that size: sharp at any size.
        let src = match self.svgs.get(&key.0) {
            Some(tree) if src.dimensions() != (w, h) => Arc::new(render_svg(tree, w, h)),
            _ => src,
        };
        let src = if prep == Prep::default() {
            src
        } else {
            let mut img = (*src).clone();
            if prep.remove_background {
                remove_background(&mut img);
            }
            if let Some(c) = prep.recolor {
                for p in img.pixels_mut() {
                    p.0[..3].copy_from_slice(&c);
                }
            }
            Arc::new(img)
        };
        let img = if src.dimensions() == (w, h) {
            src
        } else {
            Arc::new(resize_premultiplied(&src, w, h))
        };
        // A handful of sizes is enough: the ones of the layers on screen.
        if self.scaled.len() > 24 {
            self.scaled.clear();
        }
        self.scaled.insert(key, img.clone());
        Ok(img)
    }

    /// An SVG file drawn at its own size (its longest side at least 1024 pixels).
    fn svg_image(&mut self, path: &Path) -> Result<Arc<image::RgbaImage>, EditError> {
        let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if let Some((s, img)) = self.images.get(path)
            && *s == stamp
            && self.svgs.contains_key(path)
        {
            return Ok(img.clone());
        }
        let data = std::fs::read(path).map_err(|e| EditError::Io(path.to_path_buf(), e))?;
        let mut opt = resvg::usvg::Options {
            resources_dir: path.parent().map(Path::to_path_buf),
            ..Default::default()
        };
        opt.fontdb_mut().load_system_fonts();
        let tree = resvg::usvg::Tree::from_data(&data, &opt)
            .map_err(|e| EditError::Image(path.to_path_buf(), e.to_string()))?;
        let size = tree.size();
        let k = (1024.0 / size.width().max(size.height()).max(1.0)).max(1.0);
        let (w, h) = (
            (size.width() * k).round().max(1.0) as u32,
            (size.height() * k).round().max(1.0) as u32,
        );
        let img = Arc::new(render_svg(&tree, w, h));
        self.scaled.retain(|k, _| k.0 != path);
        self.svgs.insert(path.to_path_buf(), Arc::new(tree));
        self.images.insert(path.to_path_buf(), (stamp, img.clone()));
        Ok(img)
    }

    /// A font by file name (Windows fonts) or by a path in the livery folder.
    pub fn font(&mut self, name: &str) -> Result<Arc<FontVec>, EditError> {
        let p = Path::new(name);
        let path = if p.components().count() > 1 || p.is_absolute() {
            self.path(name)
        } else {
            font_dirs()
                .into_iter()
                .map(|d| d.join(name))
                .chain(std::iter::once(self.path(name)))
                .find(|p| p.is_file())
                .ok_or_else(|| EditError::FontMissing(name.to_owned()))?
        };
        if let Some(f) = self.fonts.get(&path) {
            return Ok(f.clone());
        }
        let bytes = std::fs::read(&path).map_err(|e| EditError::Io(path.clone(), e))?;
        let font = FontVec::try_from_vec(bytes).map_err(|_| EditError::Font(path.clone()))?;
        let font = Arc::new(font);
        self.fonts.insert(path, font.clone());
        Ok(font)
    }
}

/// How an image is prepared before it is scaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Prep {
    remove_background: bool,
    recolor: Option<[u8; 3]>,
}

/// Makes the plain background around an image transparent: the colour of its border, spread
/// from the border, with a soft edge. An image already transparent there is left as it is.
pub fn remove_background(img: &mut image::RgbaImage) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    if w < 3 || h < 3 {
        return;
    }
    let border: Vec<[u8; 4]> = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]))
        .map(|(x, y)| img.get_pixel(x as u32, y as u32).0)
        .collect();
    if border.iter().filter(|p| p[3] < 128).count() * 2 > border.len() {
        return;
    }
    // Background colour: the median of the opaque border.
    let mut chans: [Vec<u8>; 3] = Default::default();
    for p in border.iter().filter(|p| p[3] >= 128) {
        for c in 0..3 {
            chans[c].push(p[c]);
        }
    }
    let bg: [f32; 3] = std::array::from_fn(|c| {
        chans[c].sort_unstable();
        chans[c][chans[c].len() / 2] as f32
    });
    const NEAR: f32 = 48.0;
    const SOFT: f32 = 110.0;
    let dist = |p: &[u8; 4]| {
        ((p[0] as f32 - bg[0]).powi(2)
            + (p[1] as f32 - bg[1]).powi(2)
            + (p[2] as f32 - bg[2]).powi(2))
        .sqrt()
    };
    let idx = |x: i32, y: i32| (y * w + x) as usize;
    let mut bgmask = vec![false; (w * h) as usize];
    let mut stack: Vec<(i32, i32)> = Vec::new();
    for x in 0..w {
        stack.push((x, 0));
        stack.push((x, h - 1));
    }
    for y in 0..h {
        stack.push((0, y));
        stack.push((w - 1, y));
    }
    while let Some((x, y)) = stack.pop() {
        if x < 0 || y < 0 || x >= w || y >= h || bgmask[idx(x, y)] {
            continue;
        }
        if dist(&img.get_pixel(x as u32, y as u32).0) > NEAR {
            continue;
        }
        bgmask[idx(x, y)] = true;
        stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    // Background gone; the texels around it keep an alpha that follows their colour, so the
    // logo's anti-aliased edge does not keep a light fringe.
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel_mut(x as u32, y as u32);
            if bgmask[idx(x, y)] {
                p.0[3] = 0;
                continue;
            }
            let near_bg = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                let (nx, ny) = (x + dx, y + dy);
                nx >= 0 && ny >= 0 && nx < w && ny < h && bgmask[idx(nx, ny)]
            });
            if near_bg {
                let d = dist(&p.0);
                if d < SOFT {
                    let a = ((d - NEAR) / (SOFT - NEAR)).clamp(0.0, 1.0);
                    p.0[3] = (p.0[3] as f32 * a).round() as u8;
                }
            }
        }
    }
}

/// Squared Euclidean distance to the nearest `inside` texel (Felzenszwalb & Huttenlocher).
pub(crate) fn distance_field(inside: &[bool], w: usize, h: usize) -> Vec<f32> {
    // Farther than any texel: a finite value keeps the arithmetic exact enough.
    let far = (w * w + h * h + 1) as f64;
    let line = |f: &[f64], d: &mut [f64]| {
        let n = f.len();
        let mut v = vec![0usize; n];
        let mut z = vec![0f64; n + 1];
        let mut k = 0usize;
        z[0] = f64::NEG_INFINITY;
        z[1] = f64::INFINITY;
        for q in 1..n {
            let fq = f[q] + (q * q) as f64;
            let mut s = (fq - (f[v[k]] + (v[k] * v[k]) as f64)) / (2 * q - 2 * v[k]) as f64;
            while s <= z[k] {
                k -= 1;
                s = (fq - (f[v[k]] + (v[k] * v[k]) as f64)) / (2 * q - 2 * v[k]) as f64;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f64::INFINITY;
        }
        k = 0;
        for (q, o) in d.iter_mut().enumerate() {
            while z[k + 1] < q as f64 {
                k += 1;
            }
            let dq = q as f64 - v[k] as f64;
            *o = dq * dq + f[v[k]];
        }
    };
    let mut f: Vec<f64> = inside.iter().map(|&v| if v { 0.0 } else { far }).collect();
    let (mut col, mut tmp) = (vec![0f64; h], vec![0f64; h]);
    for x in 0..w {
        for y in 0..h {
            col[y] = f[y * w + x];
        }
        line(&col, &mut tmp);
        for y in 0..h {
            f[y * w + x] = tmp[y];
        }
    }
    let (mut row, mut out) = (vec![0f64; w], vec![0f64; w]);
    for y in 0..h {
        row.copy_from_slice(&f[y * w..(y + 1) * w]);
        line(&row, &mut out);
        f[y * w..(y + 1) * w].copy_from_slice(&out);
    }
    f.into_iter().map(|v| v as f32).collect()
}

/// "over" of two straight-alpha pixels, in floats.
fn over_f(d: &mut [u8], s: [f32; 4]) {
    let sa = s[3] / 255.0;
    if sa <= 0.0 {
        return;
    }
    let da = d[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    for c in 0..3 {
        let v = (s[c] * sa + d[c] as f32 * da * (1.0 - sa)) / oa;
        d[c] = v.round().clamp(0.0, 255.0) as u8;
    }
    d[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Adds a contour and a shadow under an image (made larger to hold them). Returns the new
/// image and how far its centre moved from the original's.
fn effects(
    img: image::RgbaImage,
    outline: Option<Outline>,
    shadow: Option<Shadow>,
) -> (image::RgbaImage, f32, f32) {
    if outline.is_none() && shadow.is_none() {
        return (img, 0.0, 0.0);
    }
    let r = outline.map_or(0.0, |o| o.width.clamp(0.0, 200.0));
    let pad_o = r.ceil() as i64 + 1;
    let (sdx, sdy) = shadow.map_or((0.0, 0.0), |s| {
        (s.dx.clamp(-400.0, 400.0), s.dy.clamp(-400.0, 400.0))
    });
    let (pl, pr) = (
        pad_o + (-sdx).max(0.0).ceil() as i64,
        pad_o + sdx.max(0.0).ceil() as i64,
    );
    let (pt, pb) = (
        pad_o + (-sdy).max(0.0).ceil() as i64,
        pad_o + sdy.max(0.0).ceil() as i64,
    );
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (nw, nh) = ((w + pl + pr) as usize, (h + pt + pb) as usize);
    // The image (with its contour) on the larger canvas.
    let mut base = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let s = img.get_pixel(x as u32, y as u32).0;
            let o = (((y + pt) as usize) * nw + (x + pl) as usize) * 4;
            base[o..o + 4].copy_from_slice(&s);
        }
    }
    let mut shaped = vec![0u8; nw * nh * 4];
    if let Some(o) = outline.filter(|o| o.width > 0.0) {
        let inside: Vec<bool> = base
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3] >= 128)
            .collect();
        let d2 = distance_field(&inside, nw, nh);
        for (i, px) in shaped.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let cov = (r + 0.5 - d2[i].sqrt()).clamp(0.0, 1.0);
            if cov > 0.0 {
                px[..3].copy_from_slice(&o.color);
                px[3] = (cov * 255.0).round() as u8;
            }
        }
    }
    for (d, s) in shaped
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(base.as_chunks::<4>().0)
    {
        over_f(d, [s[0] as f32, s[1] as f32, s[2] as f32, s[3] as f32]);
    }
    let mut out = vec![0u8; nw * nh * 4];
    if let Some(sh) = shadow {
        let (ox, oy) = (sdx.round() as i64, sdy.round() as i64);
        let k = sh.opacity.clamp(0.0, 1.0);
        for y in 0..nh as i64 {
            for x in 0..nw as i64 {
                let (sx, sy) = (x - ox, y - oy);
                if sx < 0 || sy < 0 || sx >= nw as i64 || sy >= nh as i64 {
                    continue;
                }
                let a = shaped[(sy as usize * nw + sx as usize) * 4 + 3] as f32 * k;
                if a > 0.0 {
                    let o = (y as usize * nw + x as usize) * 4;
                    out[o..o + 3].copy_from_slice(&sh.color);
                    out[o + 3] = a.round() as u8;
                }
            }
        }
    }
    for (d, s) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(shaped.as_chunks::<4>().0)
    {
        over_f(d, [s[0] as f32, s[1] as f32, s[2] as f32, s[3] as f32]);
    }
    let shift_x = (pr - pl) as f32 / 2.0;
    let shift_y = (pb - pt) as f32 / 2.0;
    let img = image::RgbaImage::from_raw(nw as u32, nh as u32, out).expect("sized buffer");
    (img, shift_x, shift_y)
}

/// A zone drawn upright, `w` × `h` plus its pinstripes, 4 × 4 samples per texel.
/// The line a path draws: its points, or a smooth curve through them (Catmull-Rom); closed,
/// back to the first.
pub fn path_line(points: &[[f32; 2]], smooth: bool, closed: bool) -> Vec<[f32; 2]> {
    let n = points.len();
    if !smooth || n < 3 {
        let mut v = points.to_vec();
        if closed && n > 2 {
            v.push(points[0]);
        }
        return v;
    }
    let get = |i: isize| -> [f32; 2] {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let spans = if closed { n } else { n - 1 };
    let mut out = Vec::new();
    for s in 0..spans as isize {
        let (p0, p1, p2, p3) = (get(s - 1), get(s), get(s + 1), get(s + 2));
        let len = ((p2[0] - p1[0]).powi(2) + (p2[1] - p1[1]).powi(2)).sqrt();
        let steps = ((len / 3.0) as usize).clamp(4, 96);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let c = |i: usize| {
                0.5 * (2.0 * p1[i]
                    + (-p0[i] + p2[i]) * t
                    + (2.0 * p0[i] - 5.0 * p1[i] + 4.0 * p2[i] - p3[i]) * t2
                    + (-p0[i] + 3.0 * p1[i] - 3.0 * p2[i] + p3[i]) * t3)
            };
            out.push([c(0), c(1)]);
        }
    }
    out.push(if closed { points[0] } else { points[n - 1] });
    out
}

/// Box of a line, `margin` around it.
fn line_bounds(line: &[[f32; 2]], margin: f32) -> Option<[f32; 4]> {
    let first = line.first()?;
    let mut b = [first[0], first[1], first[0], first[1]];
    for p in line {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    Some([b[0] - margin, b[1] - margin, b[2] + margin, b[3] + margin])
}

/// Draws a path: antialiased, round ends and joins, its colours in equal parts along its length.
/// Returns the image and where its centre is from the path's centre.
fn render_path(
    points: &[[f32; 2]],
    width: f32,
    colors: &[[u8; 3]],
    smooth: bool,
    closed: bool,
    fill: Option<[u8; 3]>,
) -> Option<(image::RgbaImage, [f32; 2])> {
    // A filled shape: closed.
    let closed = closed || fill.is_some();
    let line = path_line(points, smooth, closed);
    if line.len() < 2 || (colors.is_empty() && fill.is_none()) {
        return None;
    }
    let stroke = width > 0.0 && !colors.is_empty();
    let hw = if stroke { (width / 2.0).max(0.25) } else { 0.0 };
    let [bx0, by0, bx1, by1] = line_bounds(&line, hw + 2.0)?;
    let (ox, oy) = (bx0.floor(), by0.floor());
    let w = ((bx1 - ox).ceil() as u32).clamp(1, 8192);
    let h = ((by1 - oy).ceil() as u32).clamp(1, 8192);
    // Nearest point of the line for each texel near it: distance, and how far along it is.
    let mut dist = vec![f32::INFINITY; (w * h) as usize];
    let mut along = vec![0f32; (w * h) as usize];
    let mut done = 0f32;
    for seg in line.windows(2) {
        let ([ax, ay], [bx, by]) = (seg[0], seg[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let len = len2.sqrt();
        let x0 = ((ax.min(bx) - hw - 1.0 - ox).floor().max(0.0)) as u32;
        let y0 = ((ay.min(by) - hw - 1.0 - oy).floor().max(0.0)) as u32;
        let x1 = ((ax.max(bx) + hw + 1.0 - ox).ceil() as u32).min(w);
        let y1 = ((ay.max(by) + hw + 1.0 - oy).ceil() as u32).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (ox + x as f32 + 0.5, oy + y as f32 + 0.5);
                let u = if len2 > 0.0 {
                    (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (qx, qy) = (ax + u * dx - px, ay + u * dy - py);
                let d = (qx * qx + qy * qy).sqrt();
                let i = (y * w + x) as usize;
                if d < dist[i] {
                    dist[i] = d;
                    along[i] = done + u * len;
                }
            }
        }
        done += len;
    }
    let total = done.max(1e-3);
    let k = colors.len();
    let mut img = image::RgbaImage::new(w, h);
    // The inside: the share of 4 x 4 samples of each texel inside the closed line.
    if let Some(fc) = fill
        && line.len() >= 3
    {
        let inside = |x: f32, y: f32| {
            let mut wn = 0i32;
            for s in line.windows(2) {
                let (a, b) = (s[0], s[1]);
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
        let rows: Vec<Vec<u8>> = (0..h)
            .into_par_iter()
            .map(|y| {
                (0..w)
                    .map(|x| {
                        let mut n = 0u32;
                        for sy in 0..4 {
                            for sx in 0..4 {
                                let px = ox + x as f32 + (sx as f32 + 0.5) / 4.0;
                                let py = oy + y as f32 + (sy as f32 + 0.5) / 4.0;
                                n += inside(px, py) as u32;
                            }
                        }
                        (n * 255 / 16) as u8
                    })
                    .collect()
            })
            .collect();
        for (y, row) in rows.iter().enumerate() {
            for (x, a) in row.iter().enumerate() {
                if *a > 0 {
                    img.put_pixel(x as u32, y as u32, image::Rgba([fc[0], fc[1], fc[2], *a]));
                }
            }
        }
    }
    if stroke {
        for (i, p) in img.pixels_mut().enumerate() {
            let a = (hw - dist[i] + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let c = colors[(((along[i] / total) * k as f32) as usize).min(k - 1)];
            // Over the fill.
            let (sa, da) = (a, p.0[3] as f32 / 255.0);
            let oa = sa + da * (1.0 - sa);
            for (d, sc) in p.0[..3].iter_mut().zip(c) {
                *d = ((sc as f32 * sa + *d as f32 * da * (1.0 - sa)) / oa).round() as u8;
            }
            p.0[3] = (oa * 255.0).round() as u8;
        }
    }
    let centre = [ox + w as f32 / 2.0, oy + h as f32 / 2.0];
    Some((img, centre))
}

fn render_zone(
    w: f32,
    h: f32,
    shape: ZoneShape,
    edge: Option<Edge>,
    color: [u8; 3],
) -> image::RgbaImage {
    let extra = edge.map_or(0.0, |e| e.gap.max(0.0) + e.width.max(0.0));
    let (ow, oh) = (
        w.max(1.0).ceil() as u32,
        (h + 2.0 * extra).max(1.0).ceil() as u32,
    );
    let (cx, cy) = (ow as f32 / 2.0, oh as f32 / 2.0);
    let inside = |x: f32, y: f32| -> bool {
        let (dx, dy) = (x - cx, y - cy);
        match shape {
            ZoneShape::Rectangle => dx.abs() <= w / 2.0 && dy.abs() <= h / 2.0,
            ZoneShape::Ellipse => {
                let (a, b) = ((w / 2.0).max(0.5), (h / 2.0).max(0.5));
                (dx / a).powi(2) + (dy / b).powi(2) <= 1.0
            }
        }
    };
    let on_edge = |x: f32, y: f32| -> bool {
        let Some(e) = edge else { return false };
        let dy = (y - cy).abs() - h / 2.0;
        (x - cx).abs() <= w / 2.0 && dy >= e.gap && dy <= e.gap + e.width
    };
    let mut img = image::RgbaImage::new(ow, oh);
    img.as_mut()
        .par_chunks_mut(ow as usize * 4)
        .enumerate()
        .for_each(|(y, line)| {
            for x in 0..ow as usize {
                let (mut fill, mut stripe) = (0u32, 0u32);
                for sy in 0..4 {
                    for sx in 0..4 {
                        let (px, py) = (
                            x as f32 + (sx as f32 + 0.5) / 4.0,
                            y as f32 + (sy as f32 + 0.5) / 4.0,
                        );
                        if inside(px, py) {
                            fill += 1;
                        } else if on_edge(px, py) {
                            stripe += 1;
                        }
                    }
                }
                let o = &mut line[x * 4..x * 4 + 4];
                if fill >= stripe && fill > 0 {
                    o[..3].copy_from_slice(&color);
                    o[3] = (fill * 255 / 16) as u8;
                } else if stripe > 0 {
                    o[..3].copy_from_slice(&edge.map_or(color, |e| e.color));
                    o[3] = (stripe * 255 / 16) as u8;
                }
            }
        });
    img
}

/// Lanczos resize on premultiplied alpha: no dark or light fringe around a logo's edges.
fn resize_premultiplied(src: &image::RgbaImage, w: u32, h: u32) -> image::RgbaImage {
    let mut pre = src.clone();
    for p in pre.pixels_mut() {
        let a = p.0[3] as u32;
        for c in 0..3 {
            p.0[c] = ((p.0[c] as u32 * a + 127) / 255) as u8;
        }
    }
    let mut out = image::imageops::resize(
        &pre,
        w.max(1),
        h.max(1),
        image::imageops::FilterType::Lanczos3,
    );
    for p in out.pixels_mut() {
        let a = p.0[3] as u32;
        for c in 0..3 {
            p.0[c] = (p.0[c] as u32 * 255 + a / 2)
                .checked_div(a)
                .map_or(0, |v| v.min(255) as u8);
        }
    }
    out
}

/// Size of an image layer: `width` wide, height from the image's proportions.
pub fn image_size(img: &image::RgbaImage, width: f32) -> (u32, u32) {
    let w = width.round().max(1.0);
    let h = (w * img.height() as f32 / img.width().max(1) as f32)
        .round()
        .max(1.0);
    (w as u32, h as u32)
}

/// Draws a text in white on a transparent image, lines centred. Alpha = coverage.
fn render_text(font: &FontVec, text: &str, size: f32) -> Option<image::RgbaImage> {
    let scaled = font.as_scaled(PxScale::from(size.max(1.0)));
    let line_h = scaled.height() + scaled.line_gap();
    let lines: Vec<&str> = text.lines().collect();
    if lines.iter().all(|l| l.trim().is_empty()) {
        return None;
    }
    // Glyphs of each line, positioned on its baseline.
    let mut glyphs = Vec::new();
    let mut widths = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let mut x = 0.0f32;
        let mut prev = None;
        let start = glyphs.len();
        for c in line.chars() {
            let id = font.glyph_id(c);
            if let Some(p) = prev {
                x += scaled.kern(p, id);
            }
            glyphs.push(id.with_scale_and_position(
                scaled.scale(),
                ab_glyph::point(x, scaled.ascent() + n as f32 * line_h),
            ));
            x += scaled.h_advance(id);
            prev = Some(id);
        }
        widths.push((start, glyphs.len(), x));
    }
    let width = widths.iter().map(|w| w.2).fold(0.0, f32::max).ceil() as u32 + 2;
    let height = (line_h * lines.len() as f32).ceil() as u32 + 2;
    // Centre each line.
    for &(a, b, w) in &widths {
        let shift = (width as f32 - 2.0 - w) / 2.0 + 1.0;
        for g in &mut glyphs[a..b] {
            g.position.x += shift;
            g.position.y += 1.0;
        }
    }
    let mut img = image::RgbaImage::new(width, height);
    for g in glyphs {
        if let Some(outline) = font.outline_glyph(g) {
            let b = outline.px_bounds();
            outline.draw(|x, y, cov| {
                let (px, py) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
                if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                    let p = img.get_pixel_mut(px as u32, py as u32);
                    let a = (p.0[3] as f32 + cov * 255.0).round().min(255.0) as u8;
                    *p = image::Rgba([255, 255, 255, a]);
                }
            });
        }
    }
    Some(img)
}

/// Draws `src` centred on (`cx`, `cy`), rotated clockwise by `degrees`: bilinear on
/// premultiplied alpha. Without rotation it is pasted as is (rounded to whole texels).
fn place(src: &image::RgbaImage, cx: f32, cy: f32, degrees: f32) -> (i32, i32, u32, u32, Vec<u8>) {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let degrees = degrees.rem_euclid(360.0);
    if degrees.abs() < 1e-3 || (360.0 - degrees).abs() < 1e-3 {
        let x0 = (cx - w / 2.0).round() as i32;
        let y0 = (cy - h / 2.0).round() as i32;
        return (x0, y0, src.width(), src.height(), src.as_raw().clone());
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let corners = [
        (-w / 2.0, -h / 2.0),
        (w / 2.0, -h / 2.0),
        (w / 2.0, h / 2.0),
        (-w / 2.0, h / 2.0),
    ]
    .map(|(x, y)| (cx + x * cos - y * sin, cy + x * sin + y * cos));
    let min_x = corners.iter().map(|c| c.0).fold(f32::MAX, f32::min).floor() as i32;
    let min_y = corners.iter().map(|c| c.1).fold(f32::MAX, f32::min).floor() as i32;
    let max_x = corners.iter().map(|c| c.0).fold(f32::MIN, f32::max).ceil() as i32;
    let max_y = corners.iter().map(|c| c.1).fold(f32::MIN, f32::max).ceil() as i32;
    let (ow, oh) = ((max_x - min_x).max(1) as u32, (max_y - min_y).max(1) as u32);
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let raw = src.as_raw();
    // Premultiplied sample of a source texel (transparent outside).
    let texel = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= sw || y >= sh {
            return [0.0; 4];
        }
        let p = &raw[(y as usize * sw as usize + x as usize) * 4..][..4];
        let a = p[3] as f32 / 255.0;
        [
            p[0] as f32 * a,
            p[1] as f32 * a,
            p[2] as f32 * a,
            p[3] as f32,
        ]
    };
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    out.par_chunks_mut(ow as usize * 4)
        .enumerate()
        .for_each(|(row, line)| {
            let py = min_y as f32 + row as f32 + 0.5 - cy;
            for col in 0..ow as usize {
                let px = min_x as f32 + col as f32 + 0.5 - cx;
                // Inverse rotation, into source pixel centres.
                let u = px * cos + py * sin + w / 2.0 - 0.5;
                let v = -px * sin + py * cos + h / 2.0 - 0.5;
                if u < -1.0 || v < -1.0 || u > w || v > h {
                    continue;
                }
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
                    s[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy)
                        + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
                }
                if s[3] < 0.5 {
                    continue;
                }
                let o = &mut line[col * 4..col * 4 + 4];
                let alpha = s[3] / 255.0;
                for k in 0..3 {
                    o[k] = (s[k] / alpha).round().clamp(0.0, 255.0) as u8;
                }
                o[3] = s[3].round().clamp(0.0, 255.0) as u8;
            }
        });
    (min_x, min_y, ow, oh, out)
}

/// A raster of straight-alpha pixels placed at (`x0`, `y0`), cut as a layer of that clip and
/// opacity would be: a stroke being painted, shown before it goes into its layer.
/// `placed`: x0, y0, width, height, pixels.
pub fn placed_raster(
    placed: (i32, i32, u32, u32, Vec<u8>),
    clip_to: Clip,
    opacity: f32,
    pieces: &Pieces,
) -> Raster {
    clip(placed, clip_to, opacity, None, pieces)
}

/// Applies the clip (pieces) and the opacity to placed pixels.
fn clip(
    (x0, y0, w, h, mut pixels): (i32, i32, u32, u32, Vec<u8>),
    clip: Clip,
    opacity: f32,
    tint: Option<[u8; 3]>,
    pieces: &Pieces,
) -> Raster {
    let n = pieces.size as i32;
    let opacity = opacity.clamp(0.0, 1.0);
    pixels
        .par_chunks_mut(w as usize * 4)
        .enumerate()
        .for_each(|(row, line)| {
            let y = y0 + row as i32;
            for (col, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = x0 + col as i32;
                let inside = x >= 0 && y >= 0 && x < n && y < n && {
                    let l = pieces.labels[(y * n + x) as usize];
                    match clip {
                        Clip::Pieces => l != 0,
                        Clip::Piece(id) => l == id,
                    }
                };
                if !inside {
                    p[3] = 0;
                    continue;
                }
                if let Some(c) = tint {
                    p[..3].copy_from_slice(&c);
                }
                p[3] = (p[3] as f32 * opacity).round() as u8;
            }
        });
    Raster::Pixels {
        x0,
        y0,
        w,
        h,
        pixels,
    }
}

/// The raster of a layer (`None` when hidden or empty).
pub fn rasterize(
    layer: &EditLayer,
    pieces: &Pieces,
    assets: &mut Assets,
) -> Result<Option<Raster>, EditError> {
    if !layer.visible || layer.opacity <= 0.0 {
        return Ok(None);
    }
    let alpha = (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let raster = match &layer.kind {
        Kind::Fill { color, piece, area } => {
            let mut rect = match piece {
                Some(id) => pieces.piece(*id).ok_or(EditError::NoPiece(*id))?.bbox,
                None => [0, 0, pieces.size, pieces.size],
            };
            if let Some(a) = area {
                rect = [
                    rect[0].max(a[0]),
                    rect[1].max(a[1]),
                    rect[2].min(a[2]),
                    rect[3].min(a[3]),
                ];
                if rect[2] <= rect[0] || rect[3] <= rect[1] {
                    return Ok(None);
                }
            }
            Raster::Fill {
                rgba: [color[0], color[1], color[2], alpha],
                rect,
                piece: *piece,
            }
        }
        Kind::Zone {
            color,
            width,
            height,
            shape,
            edge,
            place,
        } => {
            let img = render_zone(*width, *height, *shape, *edge, *color);
            let Some(placed) = put(&img, place, (*width, *height), (0.0, 0.0), [0.0; 2]) else {
                return Ok(None);
            };
            clip(placed, place.clip, layer.opacity, None, pieces)
        }
        Kind::Border {
            piece,
            bands,
            edges,
            area,
        } => {
            pieces.piece(*piece).ok_or(EditError::NoPiece(*piece))?;
            let Some(d) = assets.distances(pieces, *piece, *edges) else {
                return Ok(None);
            };
            let Some((x0, y0, w, h, mut pixels)) = crate::border::render(&d, bands, *area) else {
                return Ok(None);
            };
            if alpha < 255 {
                for p in pixels.as_chunks_mut::<4>().0 {
                    p[3] = (p[3] as u32 * alpha as u32 / 255) as u8;
                }
            }
            Raster::Pixels {
                x0,
                y0,
                w,
                h,
                pixels,
            }
        }
        Kind::Path {
            points,
            width,
            colors,
            smooth,
            closed,
            place,
            fill,
        } => {
            let Some((img, [ox, oy])) =
                render_path(points, *width, colors, *smooth, *closed, *fill)
            else {
                return Ok(None);
            };
            // The image's centre, from the path's, turned with it.
            let (sin, cos) = place.rotation.to_radians().sin_cos();
            let (cx, cy) = (place.x + ox * cos - oy * sin, place.y + ox * sin + oy * cos);
            let placed = self::place(&img, cx, cy, place.rotation);
            clip(placed, place.clip, layer.opacity, None, pieces)
        }
        Kind::Image {
            file,
            width,
            place,
            remove_background,
            recolor,
            outline,
            shadow,
        } => {
            let src = assets.image(file)?;
            let (w, h) = image_size(&src, *width);
            let prep = Prep {
                remove_background: *remove_background,
                recolor: *recolor,
            };
            let scaled = assets.scaled(file, prep, w, h)?;
            let drawn = assets.unplaced(&layer.kind, scaled.clone(), || {
                let (img, sx, sy) = effects((*scaled).clone(), *outline, *shadow);
                Some(Unplaced {
                    img,
                    pad: (sx, sy),
                    natural: (w as f32, h as f32),
                    centre: [0.0; 2],
                })
            });
            let Some(u) = drawn else { return Ok(None) };
            let Some(placed) = put(&u.img, place, u.natural, u.pad, u.centre) else {
                return Ok(None);
            };
            clip(placed, place.clip, layer.opacity, None, pieces)
        }
        Kind::Text { place, .. } => {
            let drawn = text_drawing(&layer.kind, assets)?;
            let Some(u) = drawn else { return Ok(None) };
            let Some(placed) = put(&u.img, place, u.natural, u.pad, u.centre) else {
                return Ok(None);
            };
            clip(placed, place.clip, layer.opacity, None, pieces)
        }
    };
    // A pattern instead of its colours, in its shape.
    let raster = match &layer.style.pattern {
        Some(p) if !layer.material_only => match raster_pixels(&raster, pieces) {
            Some((x0, y0, w, h, mut px)) => {
                p.paint((x0, y0, w, h), &mut px);
                Raster::Pixels {
                    x0,
                    y0,
                    w,
                    h,
                    pixels: px,
                }
            }
            None => raster,
        },
        _ => raster,
    };
    // A gradient instead of its colours, its shape kept.
    let raster = match &layer.style.gradient {
        Some(g) if !layer.material_only && !g.stops.is_empty() => {
            match raster_pixels(&raster, pieces) {
                Some((x0, y0, w, h, mut px)) => {
                    g.paint((x0, y0, w, h), &mut px);
                    Raster::Pixels {
                        x0,
                        y0,
                        w,
                        h,
                        pixels: px,
                    }
                }
                None => raster,
            }
        }
        _ => raster,
    };
    // Its material only: the shape for the region map, nothing on the texture.
    Ok(Some(if layer.material_only {
        Raster::Material(Box::new(raster))
    } else if !layer.style.blend.is_normal() {
        Raster::Blend(layer.style.blend, Box::new(raster))
    } else {
        raster
    }))
}

/// The raster of a layer and the one of its copy on the other side of the car.
pub fn rasterize_with_copy(
    layer: &EditLayer,
    pieces: &Pieces,
    profile: Option<&Profile>,
    assets: &mut Assets,
) -> Result<(Option<Raster>, Option<Raster>), EditError> {
    let own = rasterize(layer, pieces, assets)?;
    let copy = match layer.mirror_copy(pieces, profile) {
        Some(c) => rasterize(&c, pieces, assets)?,
        None => None,
    };
    Ok((own, copy))
}

/// What an image, a text or a zone draws, before its contour, shadow, rotation and clip:
/// the shape that has to fit in its piece (`None` for a fill or an empty text).
pub(crate) fn drawing(
    layer: &EditLayer,
    assets: &mut Assets,
) -> Result<Option<image::RgbaImage>, EditError> {
    Ok(match &layer.kind {
        Kind::Fill { .. } | Kind::Border { .. } => None,
        Kind::Zone {
            color,
            width,
            height,
            shape,
            edge,
            ..
        } => Some(render_zone(*width, *height, *shape, *edge, *color)),
        Kind::Path {
            points,
            width,
            colors,
            smooth,
            closed,
            fill,
            ..
        } => render_path(points, *width, colors, *smooth, *closed, *fill).map(|(img, _)| img),
        Kind::Image {
            file,
            width,
            remove_background,
            recolor,
            ..
        } => {
            let src = assets.image(file)?;
            let (w, h) = image_size(&src, *width);
            let prep = Prep {
                remove_background: *remove_background,
                recolor: *recolor,
            };
            Some((*assets.scaled(file, prep, w, h)?).clone())
        }
        Kind::Text {
            text,
            font,
            size,
            curve,
            ..
        } => {
            let f = assets.font(font)?;
            let img = render_text(&f, text, *size);
            match (img, curve) {
                (Some(img), Some(c)) => Some(bent(&img, c).map_or(img, |(b, _)| b)),
                (img, _) => img,
            }
        }
    })
}

/// A text's image laid along its curve: the image, and where its centre is from the text's.
fn bent(img: &image::RgbaImage, curve: &Curve) -> Option<(image::RgbaImage, [f32; 2])> {
    warp::along(img, &curve.line(img.width() as f32), curve.offset)
}

/// Places an image: `natural` is the size of what it shows, `pad` how far the middle of the
/// image is from the middle of that (a shadow on one side), `centre` where that is from the
/// layer's centre (a curved text), all before its turn. Turned, and onto its warped corners if
/// it has any.
fn put(
    img: &image::RgbaImage,
    at: &Placement,
    natural: (f32, f32),
    pad: (f32, f32),
    centre: [f32; 2],
) -> Option<warp::Placed> {
    if at.warp.is_none() {
        let (cx, cy) = shifted(at, pad.0 + centre[0], pad.1 + centre[1]);
        return Some(place(img, cx, cy, at.rotation));
    }
    let (w, h) = natural;
    // The box of what it shows inside the image (larger with a contour or a shadow).
    let x0 = (img.width() as f32 - w) / 2.0 - pad.0;
    let y0 = (img.height() as f32 - h) / 2.0 - pad.1;
    warp::quad(img, [x0, y0, x0 + w, y0 + h], warped(at, natural, centre))
}

/// Where the corners of a `natural` box go on the texture: warped, then turned with the layer.
fn warped(at: &Placement, natural: (f32, f32), centre: [f32; 2]) -> [[f32; 2]; 4] {
    let (sin, cos) = at.rotation.to_radians().sin_cos();
    at.warp.corners(natural.0, natural.1).map(|[x, y]| {
        let (x, y) = (x + centre[0], y + centre[1]);
        [at.x + x * cos - y * sin, at.y + x * sin + y * cos]
    })
}

/// Where the four corners of an image, a text or a zone are on the texture (top left, top
/// right, bottom right, bottom left), its warp and its turn included.
pub fn corners(layer: &EditLayer, assets: &mut Assets) -> Option<[[f32; 2]; 4]> {
    if matches!(layer.kind, Kind::Path { .. }) {
        return None;
    }
    let (w, h, centre) = frame(layer, assets)?;
    Some(warped(layer.placement()?, (w, h), centre))
}

/// Moves corner `i` of an image, a text or a zone to a point of the texture: its warp.
pub fn move_corner(layer: &mut EditLayer, assets: &mut Assets, i: usize, to: [f32; 2]) -> bool {
    let Some(mut all) = corners(layer, assets) else {
        return false;
    };
    let Some((w, h, centre)) = frame(layer, assets) else {
        return false;
    };
    let Some(at) = layer.placement_mut() else {
        return false;
    };
    if i >= 4 || !to[0].is_finite() || !to[1].is_finite() {
        return false;
    }
    all[i] = to;
    // Back into the layer's own frame.
    let (sin, cos) = at.rotation.to_radians().sin_cos();
    let local = all.map(|[x, y]| {
        let (dx, dy) = (x - at.x, y - at.y);
        [
            dx * cos + dy * sin - centre[0],
            -dx * sin + dy * cos - centre[1],
        ]
    });
    at.warp = Warp::from_corners(local, w, h);
    true
}

/// Centre of a layer whose image grew unevenly (a shadow on one side), rotated with it.
fn shifted(place: &Placement, sx: f32, sy: f32) -> (f32, f32) {
    let (sin, cos) = place.rotation.to_radians().sin_cos();
    (place.x + sx * cos - sy * sin, place.y + sx * sin + sy * cos)
}

/// Size of an image or text layer before rotation (texture pixels), for handles on screen.
pub fn natural_size(layer: &EditLayer, assets: &mut Assets) -> Option<(f32, f32)> {
    frame(layer, assets).map(|(w, h, _)| (w, h))
}

/// What a placed layer shows before its turn: its size, and where its middle is from the
/// layer's centre (a text along a curve is not centred on it).
pub fn frame(layer: &EditLayer, assets: &mut Assets) -> Option<(f32, f32, [f32; 2])> {
    match &layer.kind {
        Kind::Fill { .. } | Kind::Border { .. } => None,
        Kind::Zone { width, height, .. } => Some((*width, *height, [0.0; 2])),
        Kind::Path {
            points,
            width,
            smooth,
            closed,
            ..
        } => {
            let line = path_line(points, *smooth, *closed);
            let [x0, y0, x1, y1] = line_bounds(&line, *width / 2.0)?;
            Some((x1 - x0, y1 - y0, [0.0; 2]))
        }
        Kind::Image { file, width, .. } => {
            let img = assets.image(file).ok()?;
            let (w, h) = image_size(&img, *width);
            Some((w as f32, h as f32, [0.0; 2]))
        }
        Kind::Text { .. } => {
            let u = text_drawing(&layer.kind, assets).ok()??;
            Some((u.natural.0, u.natural.1, u.centre))
        }
    }
}

/// What a text draws before it is placed (contour and shadow included), drawn once for its
/// letters, font, size, colour, curve and effects.
fn text_drawing(kind: &Kind, assets: &mut Assets) -> Result<Option<Arc<Unplaced>>, EditError> {
    let Kind::Text {
        text,
        font,
        size,
        color,
        outline,
        shadow,
        curve,
        ..
    } = kind
    else {
        return Ok(None);
    };
    let f = assets.font(font)?;
    Ok(assets.unplaced(kind, f.clone(), || {
        let mut img = render_text(&f, text, *size)?;
        for p in img.pixels_mut() {
            p.0[..3].copy_from_slice(color);
        }
        // Along its curve first: its contour and its shadow are those of the bent letters.
        let (img, centre) = match curve.as_ref().and_then(|c| bent(&img, c)) {
            Some((bent, centre)) => (bent, centre),
            None => (img, [0.0; 2]),
        };
        let natural = (img.width() as f32, img.height() as f32);
        let (img, sx, sy) = effects(img, *outline, *shadow);
        Some(Unplaced {
            img,
            pad: (sx, sy),
            natural,
            centre,
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::{MaskSource, Material, Mirror, Piece};

    /// 16 × 16 texture: piece 1 on the left half, piece 2 on the right half, a frame of
    /// 2 texels outside any piece.
    fn pieces() -> Pieces {
        let n = 16u32;
        let mut labels = vec![0u16; (n * n) as usize];
        for y in 2..14 {
            for x in 2..14 {
                labels[(y * n + x) as usize] = if x < 8 { 1 } else { 2 };
            }
        }
        let piece = |id, bbox| Piece {
            id,
            bbox,
            area: 72,
            mirror: Mirror::None,
            mirror_share: 0.0,
            materials: [1.0, 0.0, 0.0, 0.0],
        };
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: n,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![piece(1, [2, 2, 8, 14]), piece(2, [8, 2, 14, 14])],
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lmueditor-edit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sources")).unwrap();
        d
    }

    fn layer(kind: Kind) -> EditLayer {
        EditLayer {
            id: 1,
            name: "x".into(),
            visible: true,
            opacity: 1.0,
            kind,
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    #[test]
    fn a_filled_path_is_a_shape() {
        // A triangle, filled red, no line around it.
        let (img, _) = render_path(
            &[[0.0, 0.0], [40.0, 0.0], [0.0, 40.0]],
            0.0,
            &[[0, 0, 0]],
            false,
            false,
            Some([255, 0, 0]),
        )
        .unwrap();
        let at = |x: u32, y: u32| img.get_pixel(x, y).0;
        // The box starts 2 texels before the shape.
        assert_eq!(at(2 + 5, 2 + 5), [255, 0, 0, 255]);
        assert_eq!(at(2 + 35, 2 + 35)[3], 0);
        // On the slanted side: a smooth edge.
        let edge = at(2 + 20, 2 + 19)[3];
        assert!(edge > 0 && edge < 255, "{edge}");
        // With a white line 4 wide: white on the edge, red inside.
        let (img, _) = render_path(
            &[[0.0, 0.0], [40.0, 0.0], [0.0, 40.0]],
            4.0,
            &[[255, 255, 255]],
            false,
            false,
            Some([255, 0, 0]),
        )
        .unwrap();
        assert_eq!(img.get_pixel(4 + 10, 4).0, [255, 255, 255, 255]);
        assert_eq!(img.get_pixel(4 + 10, 4 + 10).0, [255, 0, 0, 255]);
    }

    #[test]
    fn a_gradient_recolours_a_layer_and_can_fade_out() {
        let p = pieces();
        let mut assets = Assets::default();
        let mut l = layer(Kind::Fill {
            color: [0, 0, 0],
            piece: Some(1),
            area: None,
        });
        // Piece 1 spans x 2..8: red on the left, blue and transparent on the right.
        l.style.gradient = Some(Gradient {
            kind: GradientKind::Linear,
            angle: 0.0,
            stops: vec![
                Stop {
                    at: 0.0,
                    color: [255, 0, 0],
                    alpha: 1.0,
                },
                Stop {
                    at: 1.0,
                    color: [0, 0, 255],
                    alpha: 0.0,
                },
            ],
        });
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        let (x0, y0, w, _, px) = raster_pixels(&r, &p).unwrap();
        let at = |x: i32, y: i32| {
            let i = (((y - y0) as u32 * w + (x - x0) as u32) * 4) as usize;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        let (left, right) = (at(2, 5), at(7, 5));
        assert!(left[0] > 200 && left[2] < 50 && left[3] > 200, "{left:?}");
        assert!(
            right[2] > 150 && right[0] < 100 && right[3] < 60,
            "{right:?}"
        );
        // Off the piece: still nothing.
        assert_eq!(r.alpha_at(9, 5, &p.labels, p.size), 0);
        assert_eq!(r.alpha_at(1, 5, &p.labels, p.size), 0);
        // Radial: the middle is the first stop.
        let g = Gradient {
            kind: GradientKind::Radial,
            angle: 0.0,
            stops: vec![
                Stop {
                    at: 0.0,
                    color: [0, 255, 0],
                    alpha: 1.0,
                },
                Stop {
                    at: 1.0,
                    color: [0, 0, 0],
                    alpha: 1.0,
                },
            ],
        };
        assert_eq!(g.at(0.0).0, [0.0, 255.0, 0.0]);
        assert_eq!(g.at(0.5).0, [0.0, 127.5, 0.0]);
    }

    #[test]
    fn an_svg_logo_is_drawn_sharp_at_its_size() {
        let dir = std::env::temp_dir().join(format!("lmueditor-svg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("logo.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
                <rect x="0" y="0" width="10" height="10" fill="#ff0000"/>
                <rect x="10" y="0" width="10" height="10" fill="#0000ff"/></svg>"##,
        )
        .unwrap();
        let mut assets = Assets::new(&dir);
        let natural = assets.image("logo.svg").unwrap();
        assert_eq!(natural.dimensions(), (1024, 512));
        // At 200 px wide: drawn at that size, a sharp edge in the middle.
        let img = assets
            .scaled("logo.svg", Prep::default(), 200, 100)
            .unwrap();
        assert_eq!(img.dimensions(), (200, 100));
        assert_eq!(img.get_pixel(99, 50).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(100, 50).0, [0, 0, 255, 255]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clipped_layer_draws_only_on_the_one_below() {
        let p = pieces();
        let mut assets = Assets::default();
        // Below: piece 2 only. Above: every piece, cut to it.
        let below = rasterize(
            &layer(Kind::Fill {
                color: [0, 0, 0],
                piece: Some(2),
                area: None,
            }),
            &p,
            &mut assets,
        )
        .unwrap()
        .unwrap();
        let above = rasterize(
            &layer(Kind::Fill {
                color: [9, 9, 9],
                piece: None,
                area: None,
            }),
            &p,
            &mut assets,
        )
        .unwrap()
        .unwrap();
        let cut = clip_to(&above, &below, &p).unwrap();
        assert_eq!(cut.alpha_at(10, 5, &p.labels, p.size), 255);
        assert_eq!(cut.alpha_at(4, 5, &p.labels, p.size), 0);
    }

    #[test]
    fn fill_covers_its_piece() {
        let p = pieces();
        let mut assets = Assets::default();
        let l = layer(Kind::Fill {
            color: [200, 10, 20],
            piece: Some(2),
            area: None,
        });
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.bbox(16), Some([8, 2, 14, 14]));
        assert_eq!(r.alpha_at(10, 5, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(5, 5, &p.labels, 16), 0);
        let all = layer(Kind::Fill {
            color: [1, 2, 3],
            piece: None,
            area: None,
        });
        let r = rasterize(&all, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.alpha_at(5, 5, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(0, 0, &p.labels, 16), 0);
        // Hidden or transparent: nothing to draw; unknown piece: an error.
        let mut hidden = l.clone();
        hidden.visible = false;
        assert!(rasterize(&hidden, &p, &mut assets).unwrap().is_none());
        let bad = layer(Kind::Fill {
            color: [0; 3],
            piece: Some(9),
            area: None,
        });
        assert!(matches!(
            rasterize(&bad, &p, &mut assets),
            Err(EditError::NoPiece(9))
        ));
    }

    #[test]
    fn a_logo_moved_is_drawn_as_if_new() {
        let dir = temp("moved");
        image::RgbaImage::from_fn(6, 3, |x, _| image::Rgba([40 * x as u8, 0, 0, 255]))
            .save(dir.join("sources/logo.png"))
            .unwrap();
        let p = pieces();
        let at = |x: f32, rotation: f32| {
            layer(Kind::Image {
                file: "sources/logo.png".into(),
                width: 6.0,
                place: Placement {
                    x,
                    y: 8.0,
                    rotation,
                    clip: Clip::Pieces,
                    sticker: true,
                    warp: Default::default(),
                },
                remove_background: false,
                recolor: None,
                outline: Some(Outline {
                    width: 1.0,
                    color: [255; 3],
                }),
                shadow: Some(Shadow {
                    dx: 1.0,
                    dy: 1.0,
                    color: [0; 3],
                    opacity: 0.5,
                }),
            })
        };
        // Drawn once, then only placed elsewhere: the same as drawn there from scratch.
        let mut assets = Assets::new(&dir);
        rasterize(&at(6.0, 0.0), &p, &mut assets).unwrap();
        for (x, r) in [(9.0, 0.0), (7.0, 30.0)] {
            let moved = rasterize(&at(x, r), &p, &mut assets).unwrap();
            let fresh = rasterize(&at(x, r), &p, &mut Assets::new(&dir)).unwrap();
            assert_eq!(moved, fresh);
        }
        assert_eq!(assets.unplaced.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_is_placed_scaled_and_clipped() {
        let dir = temp("image");
        // 4 × 2 red logo.
        image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255]))
            .save(dir.join("sources/logo.png"))
            .unwrap();
        let p = pieces();
        let mut assets = Assets::new(&dir);
        let place = Placement {
            x: 8.0,
            y: 8.0,
            rotation: 0.0,
            clip: Clip::Pieces,
            sticker: true,
            warp: Default::default(),
        };
        let mut l = layer(Kind::Image {
            file: "sources/logo.png".into(),
            width: 8.0,
            place,
            remove_background: false,
            recolor: None,
            outline: None,
            shadow: None,
        });
        // 8 × 4 once scaled, centred on (8, 8).
        let Raster::Pixels {
            x0,
            y0,
            w,
            h,
            pixels,
        } = rasterize(&l, &p, &mut assets).unwrap().unwrap()
        else {
            panic!("pixels expected");
        };
        assert_eq!((x0, y0, w, h), (4, 6, 8, 4));
        assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
        assert_eq!(natural_size(&l, &mut assets), Some((8.0, 4.0)));
        // Clipped to piece 1: the right half is gone.
        if let Kind::Image { place, .. } = &mut l.kind {
            place.clip = Clip::Piece(1);
        }
        l.opacity = 0.5;
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.alpha_at(5, 7, &p.labels, 16), 128);
        assert_eq!(r.alpha_at(9, 7, &p.labels, 16), 0);
        // Rotated a quarter turn: 4 wide, 8 tall.
        if let Kind::Image { place, .. } = &mut l.kind {
            place.rotation = 90.0;
            place.clip = Clip::Pieces;
        }
        l.opacity = 1.0;
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.bbox(16), Some([6, 4, 10, 12]));
        assert_eq!(r.alpha_at(8, 5, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(5, 8, &p.labels, 16), 0);
        // A missing file is an error, not a panic.
        if let Kind::Image { file, .. } = &mut l.kind {
            *file = "sources/none.png".into();
        }
        assert!(rasterize(&l, &p, &mut assets).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn text_is_drawn_in_its_colour() {
        let p = pieces();
        let mut assets = Assets::default();
        let Some((_, font)) = common_fonts().into_iter().next() else {
            eprintln!("no Windows font: skipped");
            return;
        };
        let l = layer(Kind::Text {
            text: "I".into(),
            font: font.into(),
            size: 12.0,
            color: [0, 0, 255],
            place: Placement {
                x: 5.0,
                y: 8.0,
                rotation: 0.0,
                clip: Clip::Pieces,
                sticker: true,
                warp: Default::default(),
            },
            outline: None,
            shadow: None,
            curve: None,
        });
        let Raster::Pixels { pixels, .. } = rasterize(&l, &p, &mut assets).unwrap().unwrap() else {
            panic!("pixels expected");
        };
        // Anti-aliased: the stem is not on whole texels at this size.
        let drawn: Vec<&[u8]> = pixels.chunks(4).filter(|p| p[3] > 0).collect();
        assert!(drawn.iter().map(|p| p[3]).max().unwrap() > 200);
        assert!(drawn.iter().all(|p| p[..3] == [0, 0, 255]));
        assert!(matches!(
            assets.font("pas-une-police.ttf"),
            Err(EditError::FontMissing(_))
        ));
    }

    #[test]
    fn layers_round_trip_through_json() {
        let layers = vec![
            layer(Kind::Fill {
                color: [1, 2, 3],
                piece: None,
                area: None,
            }),
            layer(Kind::Text {
                text: "RACCOON".into(),
                font: "ariblk.ttf".into(),
                size: 90.0,
                color: [255, 255, 255],
                place: Placement {
                    x: 100.0,
                    y: 200.0,
                    rotation: -90.0,
                    clip: Clip::Piece(38),
                    sticker: true,
                    warp: Default::default(),
                },
                outline: None,
                shadow: None,
                curve: None,
            }),
        ];
        let json = serde_json::to_string(&layers).unwrap();
        assert!(json.contains(r#""type":"fill""#) && json.contains(r#""clip":{"piece":38}"#));
        let back: Vec<EditLayer> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, layers);
        // Optional fields take their defaults.
        let l: EditLayer = serde_json::from_str(
            r#"{"id":3,"name":"a","type":"image","file":"sources/a.png","width":10,
                "place":{"x":1,"y":2}}"#,
        )
        .unwrap();
        assert!(l.visible && l.opacity == 1.0);
        assert_eq!(l.region_material(), Some(Material::Sticker));
        assert_eq!(next_id(&[l]), 4);
    }

    fn place(x: f32, y: f32, clip: Clip) -> Placement {
        Placement {
            x,
            y,
            rotation: 0.0,
            clip,
            sticker: false,
            warp: Default::default(),
        }
    }

    #[test]
    fn fill_of_a_part_of_a_piece() {
        let p = pieces();
        let mut assets = Assets::default();
        let l = layer(Kind::Fill {
            color: [9, 9, 9],
            piece: Some(1),
            area: Some([4, 0, 16, 6]),
        });
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(r.bbox(16), Some([4, 2, 8, 6]));
        assert_eq!(r.alpha_at(5, 3, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(3, 3, &p.labels, 16), 0);
        assert_eq!(r.alpha_at(5, 8, &p.labels, 16), 0);
        // A part outside the piece: nothing to draw.
        let none = layer(Kind::Fill {
            color: [9, 9, 9],
            piece: Some(1),
            area: Some([10, 0, 16, 16]),
        });
        assert!(rasterize(&none, &p, &mut assets).unwrap().is_none());
    }

    #[test]
    fn zones_rectangle_ellipse_and_pinstripes() {
        let rect = render_zone(8.0, 4.0, ZoneShape::Rectangle, None, [1, 2, 3]);
        assert_eq!(rect.dimensions(), (8, 4));
        assert!(rect.pixels().all(|p| p.0 == [1, 2, 3, 255]));
        let disc = render_zone(8.0, 8.0, ZoneShape::Ellipse, None, [1, 2, 3]);
        assert_eq!(disc.get_pixel(4, 4).0[3], 255);
        assert_eq!(disc.get_pixel(0, 0).0[3], 0);
        // Anti-aliased rim.
        assert!(disc.pixels().any(|p| p.0[3] > 0 && p.0[3] < 255));
        // Band 10 x 4 with a gap of 1 and pinstripes of 2: 4 + 2 * 3 = 10 tall.
        let edge = Edge {
            width: 2.0,
            gap: 1.0,
            color: [200, 0, 0],
        };
        let band = render_zone(10.0, 4.0, ZoneShape::Rectangle, Some(edge), [255, 255, 255]);
        assert_eq!(band.dimensions(), (10, 10));
        assert_eq!(band.get_pixel(5, 5).0, [255, 255, 255, 255]);
        assert_eq!(band.get_pixel(5, 2).0[3], 0); // the gap
        assert_eq!(band.get_pixel(5, 0).0, [200, 0, 0, 255]);
        assert_eq!(band.get_pixel(5, 9).0, [200, 0, 0, 255]);
        // As a layer: placed, clipped to its piece, painted as asked.
        let p = pieces();
        let mut z = layer(Kind::Zone {
            color: [0, 0, 0],
            width: 20.0,
            height: 2.0,
            shape: ZoneShape::Rectangle,
            edge: None,
            place: place(8.0, 8.0, Clip::Piece(2)),
        });
        z.set_region_material(Some(Material::Carbon));
        assert_eq!(z.region_material(), Some(Material::Carbon));
        let r = rasterize(&z, &p, &mut Assets::default()).unwrap().unwrap();
        assert_eq!(r.alpha_at(10, 7, &p.labels, 16), 255);
        assert_eq!(r.alpha_at(5, 7, &p.labels, 16), 0);
        assert_eq!(natural_size(&z, &mut Assets::default()), Some((20.0, 2.0)));
    }

    #[test]
    fn distances_are_euclidean() {
        let mut inside = vec![false; 25];
        inside[12] = true;
        let d = distance_field(&inside, 5, 5);
        assert_eq!(d[12], 0.0);
        assert_eq!(d[13], 1.0);
        assert_eq!(d[18], 2.0);
        assert_eq!(d[0], 8.0);
    }

    #[test]
    fn outline_shadow_background_and_recolour() {
        // A 6 x 6 black square on white.
        let mut logo = image::RgbaImage::from_pixel(10, 10, image::Rgba([255, 255, 255, 255]));
        for y in 2..8 {
            for x in 2..8 {
                logo.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        let mut cut = logo.clone();
        remove_background(&mut cut);
        assert_eq!(cut.get_pixel(0, 0).0[3], 0);
        assert_eq!(cut.get_pixel(5, 5).0, [0, 0, 0, 255]);
        // Already transparent around: left as it is.
        let mut again = cut.clone();
        remove_background(&mut again);
        assert!(again == cut);

        // A white contour of 2: the image grows by 3 each side, centred.
        let (out, sx, sy) = effects(
            cut.clone(),
            Some(Outline {
                width: 2.0,
                color: [255, 255, 255],
            }),
            None,
        );
        assert_eq!(out.dimensions(), (16, 16));
        assert_eq!((sx, sy), (0.0, 0.0));
        assert_eq!(out.get_pixel(8, 8).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(4, 8).0, [255, 255, 255, 255]); // 1 texel off the square
        assert_eq!(out.get_pixel(1, 8).0[3], 0);
        // A shadow 4 down and right: the image grows on that side, its centre moves.
        let (out, sx, sy) = effects(
            cut.clone(),
            None,
            Some(Shadow {
                dx: 4.0,
                dy: 4.0,
                color: [0, 0, 255],
                opacity: 1.0,
            }),
        );
        assert_eq!(out.dimensions(), (16, 16));
        assert_eq!((sx, sy), (2.0, 2.0));
        assert_eq!(out.get_pixel(11, 11).0, [0, 0, 255, 255]);
        assert_eq!(out.get_pixel(4, 4).0, [0, 0, 0, 255]);

        // Through a layer: background removed and recoloured white.
        let dir = temp("prep");
        logo.save(dir.join("sources/logo.png")).unwrap();
        let p = pieces();
        let mut assets = Assets::new(&dir);
        let l = layer(Kind::Image {
            file: "sources/logo.png".into(),
            width: 10.0,
            place: place(8.0, 8.0, Clip::Pieces),
            remove_background: true,
            recolor: Some([255, 255, 255]),
            outline: None,
            shadow: None,
        });
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        let Raster::Pixels { pixels, w, .. } = &r else {
            panic!("pixels expected");
        };
        let px = |x: usize, y: usize| &pixels[(y * *w as usize + x) * 4..][..4];
        assert_eq!(px(5, 5), &[255, 255, 255, 255]); // the square, now white
        assert_eq!(px(0, 0)[3], 0); // the background, gone (texel (3, 3): inside a piece)
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 16 × 16, axis2 = 15 (row k mirrors row 15 − k): piece 1 above the axis, its pair 2
    /// below, piece 3 across the axis.
    /// One piece over a whole `n` × `n` texture.
    fn one_piece(n: u32) -> Pieces {
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: n - 1,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![Piece {
                id: 1,
                bbox: [0, 0, n, n],
                area: (n * n) as _,
                mirror: Mirror::None,
                mirror_share: 0.0,
                materials: [1.0, 0.0, 0.0, 0.0],
            }],
            labels: vec![1u16; (n * n) as usize],
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    fn alpha(r: &Raster, x: i32, y: i32) -> u8 {
        let Raster::Pixels {
            x0,
            y0,
            w,
            h,
            pixels,
        } = r
        else {
            panic!("pixels expected");
        };
        let (cx, cy) = (x - x0, y - y0);
        if cx < 0 || cy < 0 || cx >= *w as i32 || cy >= *h as i32 {
            return 0;
        }
        pixels[(cy as usize * *w as usize + cx as usize) * 4 + 3]
    }

    #[test]
    fn an_image_is_warped_onto_its_corners() {
        let dir = temp("warp");
        image::RgbaImage::from_pixel(40, 20, image::Rgba([255, 0, 0, 255]))
            .save(dir.join("sources/logo.png"))
            .unwrap();
        let p = one_piece(200);
        let mut assets = Assets::new(&dir);
        let mut l = layer(Kind::Image {
            file: "sources/logo.png".into(),
            width: 40.0,
            place: place(100.0, 100.0, Clip::Pieces),
            remove_background: false,
            recolor: None,
            outline: None,
            shadow: None,
        });
        assert_eq!(
            corners(&l, &mut assets),
            Some([[80.0, 90.0], [120.0, 90.0], [120.0, 110.0], [80.0, 110.0]])
        );
        // Its top slides 10 to the right, its bottom 10 to the left (an italic).
        l.placement_mut()
            .unwrap()
            .warp
            .set(crate::warp::Move::SlantX, 1.0, [40.0, 20.0]);
        let c = corners(&l, &mut assets).unwrap();
        assert_eq!(c[0], [90.0, 90.0]);
        assert_eq!(c[3], [70.0, 110.0]);
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(alpha(&r, 82, 92), 0, "left of the slanted side");
        assert_eq!(alpha(&r, 95, 92), 255);
        assert_eq!(alpha(&r, 124, 92), 255);
        assert_eq!(alpha(&r, 74, 108), 255);
        assert_eq!(alpha(&r, 118, 108), 0);
        // A corner dragged on the texture: it is there, the others stay.
        assert!(move_corner(&mut l, &mut assets, 1, [140.0, 80.0]));
        let c2 = corners(&l, &mut assets).unwrap();
        assert!((c2[1][0] - 140.0).abs() < 0.01 && (c2[1][1] - 80.0).abs() < 0.01);
        assert!((c2[0][0] - 90.0).abs() < 0.01 && (c2[3][1] - 110.0).abs() < 0.01);
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        assert_eq!(alpha(&r, 130, 85), 255, "towards the corner pulled out");
        // Turned a quarter: the corners turn with it, and a drag lands where the pointer is.
        l.placement_mut().unwrap().rotation = 90.0;
        assert!(move_corner(&mut l, &mut assets, 2, [60.0, 150.0]));
        let c3 = corners(&l, &mut assets).unwrap();
        assert!((c3[2][0] - 60.0).abs() < 0.01 && (c3[2][1] - 150.0).abs() < 0.01);
        // A contour does not move the corners: it goes around them.
        l.placement_mut().unwrap().rotation = 0.0;
        l.placement_mut().unwrap().warp = Default::default();
        l.placement_mut()
            .unwrap()
            .warp
            .set(crate::warp::Move::PerspectiveH, 0.2, [40.0, 20.0]);
        let before = corners(&l, &mut assets).unwrap();
        if let Kind::Image { outline, .. } = &mut l.kind {
            *outline = Some(Outline {
                width: 4.0,
                color: [255, 255, 255],
            });
        }
        assert_eq!(corners(&l, &mut assets).unwrap(), before);
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        // Right side shorter (6 to 14 from the centre line instead of 10): the contour is
        // just outside it.
        assert_eq!(alpha(&r, 118, 100), 255);
        assert!(
            alpha(&r, 118, 92) > 0,
            "the contour, above the shorter side"
        );
        assert_eq!(alpha(&r, 118, 84), 0);
        assert!(alpha(&r, 82, 84) > 0, "the taller left side");
        // Nothing to warp on a fill.
        let fill = layer(Kind::Fill {
            color: [0, 0, 0],
            piece: Some(1),
            area: None,
        });
        assert_eq!(corners(&fill, &mut assets), None);
        // Saved with the layer, left out when there is none.
        let json = serde_json::to_string(&l).unwrap();
        assert!(json.contains("\"warp\""), "{json}");
        assert_eq!(serde_json::from_str::<EditLayer>(&json).unwrap(), l);
        l.placement_mut().unwrap().warp = Default::default();
        assert!(!serde_json::to_string(&l).unwrap().contains("warp"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A font to test texts with: one of this machine's.
    fn any_font() -> Option<String> {
        let linux = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf";
        if Path::new(linux).exists() {
            return Some(linux.to_owned());
        }
        common_fonts().into_iter().next().map(|(_, f)| f.to_owned())
    }

    #[test]
    fn a_text_follows_a_curve() {
        let Some(font) = any_font() else {
            eprintln!("no font: skipped");
            return;
        };
        let p = one_piece(600);
        let mut assets = Assets::default();
        let mut l = layer(Kind::Text {
            text: "HHHHHHHHHH".into(),
            font,
            size: 40.0,
            color: [0, 0, 255],
            place: place(300.0, 300.0, Clip::Pieces),
            outline: None,
            shadow: None,
            curve: None,
        });
        let (w0, h0, c0) = frame(&l, &mut assets).unwrap();
        assert_eq!(c0, [0.0, 0.0]);
        // An arc: its middle 80 above its ends.
        let set = |l: &mut EditLayer, c: Option<Curve>| {
            if let Kind::Text { curve, .. } = &mut l.kind {
                *curve = c;
            }
        };
        set(&mut l, Some(Curve::arc(80.0)));
        let (w1, h1, c1) = frame(&l, &mut assets).unwrap();
        assert!(h1 > h0 + 50.0, "taller: {h0} -> {h1}");
        assert!(w1 < w0 + 20.0);
        assert!(c1[1] < -20.0, "its middle above its centre: {c1:?}");
        let r = rasterize(&l, &p, &mut assets).unwrap().unwrap();
        // The letters are on the arc: high in the middle, low at the ends.
        let top = |x: i32| (100..500).find(|y| alpha(&r, x, *y) > 128);
        let (mid, left, right) = (
            (290..310).filter_map(top).min().unwrap(),
            (300 - w0 as i32 / 2 + 6..300 - w0 as i32 / 2 + 40)
                .filter_map(top)
                .min()
                .unwrap(),
            (300 + w0 as i32 / 2 - 40..300 + w0 as i32 / 2 - 6)
                .filter_map(top)
                .min()
                .unwrap(),
        );
        assert!(mid < 300 - 60, "middle at {mid}");
        assert!(left > mid + 40 && right > mid + 40, "{left} {mid} {right}");
        // Away from its line.
        set(
            &mut l,
            Some(Curve {
                bend: 0.0,
                points: vec![[-100.0, 0.0], [100.0, 0.0]],
                smooth: false,
                offset: 50.0,
            }),
        );
        let (_, _, c2) = frame(&l, &mut assets).unwrap();
        assert!((c2[1] + 50.0).abs() <= 1.5, "{c2:?}");
        // Its copy on the other side: the line reflected, read the right way round.
        l.mirror = Some(MirrorCopy { turn: Turn::Turned });
        set(
            &mut l,
            Some(Curve {
                bend: 0.0,
                points: vec![[-100.0, 0.0], [0.0, -30.0], [120.0, 10.0]],
                smooth: true,
                offset: 5.0,
            }),
        );
        let copy = l.mirror_copy(&p, None).unwrap();
        let Kind::Text {
            curve: Some(c),
            place,
            ..
        } = &copy.kind
        else {
            panic!("a curved text expected");
        };
        assert_eq!(c.points, vec![[-120.0, 10.0], [-0.0, -30.0], [100.0, 0.0]]);
        assert_eq!((c.offset, place.rotation), (5.0, 180.0));
        l.mirror = Some(MirrorCopy { turn: Turn::Same });
        let copy = l.mirror_copy(&p, None).unwrap();
        let Kind::Text { curve: Some(c), .. } = &copy.kind else {
            panic!("a curved text expected");
        };
        assert_eq!(c.points[1], [0.0, 30.0]);
        assert_eq!(c.offset, -5.0);
        // Saved with the layer.
        let json = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<EditLayer>(&json).unwrap(), l);
        // An older file, without a curve: straight.
        let old: EditLayer = serde_json::from_str(
            r#"{"id":3,"name":"t","type":"text","text":"A","font":"x.ttf","size":40,
                "color":[0,0,0],"place":{"x":1,"y":2}}"#,
        )
        .unwrap();
        assert!(matches!(old.kind, Kind::Text { curve: None, .. }));
        assert!(old.placement().unwrap().warp.is_none());
    }

    fn mirrored_pieces() -> Pieces {
        let n = 16u32;
        let mut labels = vec![0u16; (n * n) as usize];
        for y in 0..n {
            for x in 0..n {
                let l = match (x, y) {
                    (2..=7, 1..=6) => 1,
                    (2..=7, 9..=14) => 2,
                    (9..=14, 3..=12) => 3,
                    _ => 0,
                };
                labels[(y * n + x) as usize] = l;
            }
        }
        let piece = |id, bbox, mirror| Piece {
            id,
            bbox,
            area: 36,
            mirror,
            mirror_share: 1.0,
            materials: [1.0, 0.0, 0.0, 0.0],
        };
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2: 15,
            axis_score: 1.0,
            region_layers: Vec::new(),
            pieces: vec![
                piece(1, [2, 1, 8, 7], Mirror::Pair(2)),
                piece(2, [2, 9, 8, 15], Mirror::Pair(1)),
                piece(3, [9, 3, 15, 13], Mirror::Centered),
            ],
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    #[test]
    fn copies_on_the_other_side() {
        let p = mirrored_pieces();
        let mut assets = Assets::default();
        let on = Some(MirrorCopy::default());
        // A fill of a side goes to the other side; of a piece across the axis, nowhere,
        // unless it covers only a part of it.
        let mut fill = layer(Kind::Fill {
            color: [1, 2, 3],
            piece: Some(1),
            area: None,
        });
        assert!(fill.mirror_copy(&p, None).is_none(), "no copy asked");
        fill.mirror = on;
        let Kind::Fill { piece, area, .. } = fill.mirror_copy(&p, None).unwrap().kind else {
            unreachable!()
        };
        assert_eq!((piece, area), (Some(2), None));
        fill.kind = Kind::Fill {
            color: [1, 2, 3],
            piece: Some(3),
            area: None,
        };
        assert!(fill.mirror_copy(&p, None).is_none());
        fill.kind = Kind::Fill {
            color: [1, 2, 3],
            piece: Some(3),
            area: Some([9, 3, 15, 6]),
        };
        let (own, copy) = rasterize_with_copy(&fill, &p, None, &mut assets).unwrap();
        let (own, copy) = (own.unwrap(), copy.unwrap());
        for y in 0..16 {
            for x in 0..16 {
                let a = own.alpha_at(x, y, &p.labels, 16);
                assert_eq!(a, copy.alpha_at(x, 15 - y, &p.labels, 16), "({x}, {y})");
            }
        }

        // A zone is reflected, texel for texel.
        let mut zone = layer(Kind::Zone {
            color: [9, 9, 9],
            width: 4.0,
            height: 2.0,
            shape: ZoneShape::Rectangle,
            edge: None,
            place: place(5.0, 3.0, Clip::Piece(1)),
        });
        zone.mirror = on;
        let (own, copy) = rasterize_with_copy(&zone, &p, None, &mut assets).unwrap();
        let (own, copy) = (own.unwrap(), copy.unwrap());
        let mut drawn = 0;
        for y in 0..16 {
            for x in 0..16 {
                let a = own.alpha_at(x, y, &p.labels, 16);
                drawn += usize::from(a > 0);
                assert_eq!(a, copy.alpha_at(x, 15 - y, &p.labels, 16), "({x}, {y})");
            }
        }
        assert_eq!(drawn, 8);
        if let Kind::Zone { place: pl, .. } = &mut zone.kind {
            pl.rotation = 20.0;
        }
        assert_eq!(
            zone.mirror_copy(&p, None)
                .unwrap()
                .placement()
                .unwrap()
                .rotation,
            -20.0
        );

        // An image stays readable: turned (180° − angle) on the other side, the same on a
        // piece across the axis; or as asked.
        let mut logo = layer(Kind::Image {
            file: "logo.png".into(),
            width: 4.0,
            place: Placement {
                rotation: 10.0,
                ..place(5.0, 3.0, Clip::Piece(1))
            },
            remove_background: false,
            recolor: None,
            outline: None,
            shadow: None,
        });
        logo.mirror = on;
        let at = |l: &EditLayer| {
            let c = l.mirror_copy(&p, None).unwrap();
            let pl = *c.placement().unwrap();
            (pl.x, pl.y, pl.rotation, pl.clip)
        };
        assert_eq!(at(&logo), (5.0, 13.0, 170.0, Clip::Piece(2)));
        logo.placement_mut().unwrap().clip = Clip::Piece(3);
        logo.placement_mut().unwrap().x = 12.0;
        assert_eq!(at(&logo), (12.0, 13.0, 10.0, Clip::Piece(3)));
        logo.mirror = Some(MirrorCopy { turn: Turn::Turned });
        assert_eq!(at(&logo).2, 170.0);
        logo.mirror = Some(MirrorCopy { turn: Turn::Same });
        logo.placement_mut().unwrap().clip = Clip::Piece(1);
        assert_eq!(at(&logo).2, 10.0);

        // Kept in the project file only when asked.
        let json = serde_json::to_value(&logo).unwrap();
        assert_eq!(json["mirror"], serde_json::json!({"turn": "same"}));
        logo.mirror = None;
        assert!(serde_json::to_value(&logo).unwrap().get("mirror").is_none());
    }

    #[test]
    fn a_material_only_layer_draws_nothing_but_keeps_its_shape() {
        let pieces = pieces();
        let mut assets = Assets::new(&temp("material-only"));
        let mut eraser = layer(Kind::Zone {
            color: [235, 64, 52],
            width: 4.0,
            height: 4.0,
            shape: ZoneShape::Rectangle,
            edge: None,
            place: Placement {
                x: 5.0,
                y: 6.0,
                rotation: 0.0,
                clip: Clip::Piece(1),
                sticker: false,
                warp: Default::default(),
            },
        });
        eraser.set_region_material(Some(Material::Paint));
        let drawn = rasterize(&eraser, &pieces, &mut assets).unwrap().unwrap();
        eraser.material_only = true;
        let only = rasterize(&eraser, &pieces, &mut assets).unwrap().unwrap();
        let Raster::Material(inner) = &only else {
            panic!("{only:?}")
        };
        assert_eq!(**inner, drawn);
        // Where it sets its material: the same texels as when drawn.
        assert_eq!(only.bbox(16), drawn.bbox(16));
        for (x, y) in [(3, 4), (5, 6), (6, 7), (10, 6)] {
            assert_eq!(
                only.alpha_at(x, y, &pieces.labels, 16),
                drawn.alpha_at(x, y, &pieces.labels, 16)
            );
        }
        assert_eq!(only.alpha_at(5, 6, &pieces.labels, 16), 255);
        // Kept in the project only when set.
        let json = serde_json::to_string(&eraser).unwrap();
        assert!(json.contains("material_only"));
        eraser.material_only = false;
        let json = serde_json::to_string(&eraser).unwrap();
        assert!(!json.contains("material_only"));
    }

    #[test]
    fn a_path_is_smooth_and_its_colours_follow_its_length() {
        let (img, centre) = render_path(
            &[[-30.0, 0.0], [30.0, 0.0]],
            3.0,
            &[[255, 0, 0], [255, 255, 255], [0, 0, 255]],
            false,
            false,
            None,
        )
        .unwrap();
        let (w, h) = img.dimensions();
        assert!(w >= 64 && h >= 8);
        let at = |x: f32, y: f32| {
            let (ix, iy) = (
                (x - centre[0] + w as f32 / 2.0) as u32,
                (y - centre[1] + h as f32 / 2.0) as u32,
            );
            img.get_pixel(ix, iy).0
        };
        assert_eq!(at(-20.0, 0.5), [255, 0, 0, 255]);
        assert_eq!(at(0.0, 0.5), [255, 255, 255, 255]);
        assert_eq!(at(20.0, 0.5), [0, 0, 255, 255]);
        // Antialiased edge, nothing beyond.
        let edge = at(0.0, 1.5)[3];
        assert!(edge > 0 && edge < 255, "{edge}");
        assert_eq!(at(0.0, 3.5)[3], 0);
        // Smooth: a curve through three points passes through them.
        let line = path_line(&[[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]], true, false);
        assert!(line.len() > 6);
        assert!(
            line.iter()
                .any(|p| (p[0] - 10.0).abs() < 0.01 && (p[1] - 10.0).abs() < 0.01)
        );
        assert_eq!(line.last(), Some(&[20.0, 0.0]));
        // Drawn where it is placed, cut by its piece.
        let pieces = pieces();
        let layer = layer(Kind::Path {
            fill: None,
            points: vec![[-4.0, 0.0], [4.0, 0.0]],
            width: 2.0,
            colors: vec![[10, 200, 10]],
            smooth: false,
            closed: false,
            place: Placement {
                x: 5.0,
                y: 6.0,
                rotation: 0.0,
                clip: Clip::Piece(1),
                sticker: false,
                warp: Default::default(),
            },
        });
        let r = rasterize(&layer, &pieces, &mut Assets::new(&temp("path")))
            .unwrap()
            .unwrap();
        assert_eq!(r.alpha_at(4, 6, &pieces.labels, 16), 255);
        // Beyond piece 1 (x >= 8): cut.
        assert_eq!(r.alpha_at(8, 6, &pieces.labels, 16), 0);
    }
}
