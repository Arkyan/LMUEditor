//! The livery generator: from a few colours and a look (stripes, gradient, slashes...), a
//! whole livery in ordinary layers, in several variants to choose from. No AI and nothing
//! online: an algorithm that reads the car's pieces (the big sides and their mirror, the
//! pieces across the axis) and lays out fills, zones and borders on them. Every layer stays
//! editable, as if it had been added by hand.
//!
//! Sides are read from the template alone: the biggest painted pieces that have a mirror. A
//! side runs along its longer edge; its top is taken to be towards the mirror axis (the roof
//! sits between the two sides in the textures of the game), its bottom away from it. What is
//! drawn on a side gets a mirror copy, so both sides of the car match.

use serde::{Deserialize, Serialize};

use crate::border::{Band, Edges};
use crate::edit::{
    Clip, Edge, EditLayer, Gradient, GradientKind, Kind, MirrorCopy, Placement, Stop, Style,
    ZoneShape, mirror_piece,
};
use crate::pattern::{Ink, Pattern, PatternKind};
use crate::pieces::{Material, Mirror, Pieces};
use crate::profile::{self, Profile};

/// The look of a generated livery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// One of each, a different look per variant.
    #[default]
    Mixed,
    /// A plain colour, pinstripes along the sides, the windows outlined.
    Classic,
    /// Racing stripes over the car's centre line, a band low on the sides.
    Stripes,
    /// The sides fading from one colour to the other.
    Gradient,
    /// Slanted slashes across the sides.
    Slashes,
    /// The lower part of the sides in another colour, under a pinstripe.
    TwoTone,
    /// One end of the sides in a pattern (chevrons, checks, camouflage, dots).
    Pattern,
}

impl Look {
    /// The looks a mixed set goes through, in this order.
    pub const ALL: [Look; 6] = [
        Look::Stripes,
        Look::Slashes,
        Look::TwoTone,
        Look::Gradient,
        Look::Pattern,
        Look::Classic,
    ];

    /// Its name, as the variants are named.
    pub fn name(self) -> &'static str {
        match self {
            Look::Mixed => "Au hasard",
            Look::Classic => "Classique",
            Look::Stripes => "Bandes",
            Look::Gradient => "Dégradé",
            Look::Slashes => "Éclats",
            Look::TwoTone => "Deux tons",
            Look::Pattern => "Motif",
        }
    }
}

/// What the user asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brief {
    /// From none to three: the base colour, the second, the accent. Missing ones are chosen
    /// to go with the others.
    pub colors: Vec<[u8; 3]>,
    pub look: Look,
    /// Another seed, other variants.
    pub seed: u64,
}

/// A generated livery: its name (letter and look) and its layers, bottom to top, ids to set.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: String,
    pub look: Look,
    /// Base, second, accent.
    pub colors: [[u8; 3]; 3],
    pub layers: Vec<EditLayer>,
}

// ---------------------------------------------------------------------------------------------
// Random numbers: the same seed gives the same variants.

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0 to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }

    /// -1 or 1.
    fn sign(&mut self) -> f32 {
        if self.chance(0.5) { 1.0 } else { -1.0 }
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() % items.len() as u64) as usize]
    }
}

// ---------------------------------------------------------------------------------------------
// Colours.

/// Hue (degrees), saturation and lightness (0 to 1).
pub fn to_hsl(c: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-6 {
        return [0.0, 0.0, l];
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6);
    let h = if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    [h, s.clamp(0.0, 1.0), l]
}

pub fn from_hsl([h, s, l]: [f32; 3]) -> [u8; 3] {
    let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Relative luminance (WCAG), 0 to 1.
pub fn luminance(c: [u8; 3]) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// Contrast ratio (WCAG), 1 to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Darker (negative) or lighter (positive) by `by` in lightness.
fn shade(c: [u8; 3], by: f32) -> [u8; 3] {
    let [h, s, l] = to_hsl(c);
    from_hsl([h, s, l + by])
}

const WHITE: [u8; 3] = [242, 242, 238];
const BLACK: [u8; 3] = [22, 22, 24];

/// White or black, whichever stands out more on `c`.
fn neutral_on(c: [u8; 3]) -> [u8; 3] {
    if contrast(c, WHITE) >= contrast(c, BLACK) {
        WHITE
    } else {
        BLACK
    }
}

/// Hues an accent can take against a colour of hue `h`: across the wheel, or a warm step
/// aside (gold on red, orange on blue). Greens only on greenish colours: a green accent on a
/// red car reads as Christmas, not racing.
fn accent_hues(h: f32) -> Vec<f32> {
    let greenish = (70.0..170.0).contains(&h);
    [180.0, 150.0, 210.0, 42.0, -42.0]
        .iter()
        .map(|d| (h + d).rem_euclid(360.0))
        .filter(|a| greenish || !(75.0..165.0).contains(a))
        .collect()
}

/// A vivid colour that goes with `c` (a warm one if `c` is grey), clear on `on`; a neutral
/// when nothing vivid stands out.
fn accent_for(c: [u8; 3], on: &[[u8; 3]], rng: &mut Rng) -> [u8; 3] {
    let [h, s, _] = to_hsl(c);
    let hue = if s < 0.15 {
        rng.pick(&[0.0, 12.0, 28.0, 48.0, 205.0, 220.0])
    } else {
        rng.pick(&accent_hues(h))
    };
    // The lightness that stands out most from every colour it goes on.
    let mut best = (from_hsl([hue, 0.85, 0.5]), 0.0);
    for l in [0.42, 0.5, 0.58, 0.66] {
        let cand = from_hsl([hue, 0.85, l]);
        let worst = on
            .iter()
            .map(|o| contrast(cand, *o))
            .fold(f32::MAX, f32::min);
        if worst > best.1 {
            best = (cand, worst);
        }
    }
    if best.1 < 1.6 {
        // Black or white, the one not already there.
        let n = neutral_on(c);
        if on.contains(&n) {
            if n == WHITE { BLACK } else { WHITE }
        } else {
            n
        }
    } else {
        best.0
    }
}

/// Three colours that go together, at random: a vivid base, a neutral, an accent.
pub fn random_colors(rng: &mut Rng) -> Vec<[u8; 3]> {
    let hue = rng.range(0.0, 360.0);
    let base = match rng.pick(&[0, 0, 1, 2]) {
        // Vivid
        0 => from_hsl([hue, rng.range(0.7, 0.95), rng.range(0.38, 0.52)]),
        // Deep
        1 => from_hsl([hue, rng.range(0.5, 0.8), rng.range(0.14, 0.24)]),
        // Black or white car
        _ => {
            if rng.chance(0.5) {
                BLACK
            } else {
                WHITE
            }
        }
    };
    complete(&[base], rng).to_vec()
}

/// The three colours of a livery: those given, then those that go with them.
pub fn complete(given: &[[u8; 3]], rng: &mut Rng) -> [[u8; 3]; 3] {
    match given {
        [] => {
            let c = random_colors(rng);
            [c[0], c[1], c[2]]
        }
        [a] => {
            let second = neutral_on(*a);
            let accent = accent_for(*a, &[*a, second], rng);
            [*a, second, accent]
        }
        [a, b] => {
            // A neutral accent when the two are colourful, else a vivid one.
            let accent = if to_hsl(*a)[1] > 0.3 && to_hsl(*b)[1] > 0.3 {
                let n = neutral_on(*a);
                if contrast(n, *b) > 1.5 {
                    n
                } else {
                    neutral_on(*b)
                }
            } else {
                accent_for(*a, &[*a, *b], rng)
            };
            [*a, *b, accent]
        }
        [a, b, c, ..] => [*a, *b, *c],
    }
}

// ---------------------------------------------------------------------------------------------
// The car, read from its pieces.

/// A side of the car (one piece; its mirror gets the copy).
#[derive(Debug, Clone, Copy)]
struct Side {
    id: u16,
    /// Whether its copy across the axis exists.
    mirrored: bool,
    /// Where (u, v) = (0, 0) is: the start of its length, its top.
    origin: [f32; 2],
    /// Along its length and towards its bottom, unit vectors.
    eu: [f32; 2],
    ev: [f32; 2],
    len: f32,
    cross: f32,
}

impl Side {
    /// Texture point at (u, v), both 0 to 1 over the side's box.
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        [
            self.origin[0] + self.eu[0] * u * self.len + self.ev[0] * v * self.cross,
            self.origin[1] + self.eu[1] * u * self.len + self.ev[1] * v * self.cross,
        ]
    }

    /// Texture angle (clockwise degrees) of a line `a` degrees off the length, towards the
    /// bottom.
    fn angle(&self, a: f32) -> f32 {
        let (s, c) = a.to_radians().sin_cos();
        let d = [
            self.eu[0] * c + self.ev[0] * s,
            self.eu[1] * c + self.ev[1] * s,
        ];
        d[1].atan2(d[0]).to_degrees()
    }

    /// The box's diagonal: long enough to cross the side at any angle.
    fn diagonal(&self) -> f32 {
        (self.len * self.len + self.cross * self.cross).sqrt()
    }

    /// Whether it runs along x (a gradient along it keeps its angle in the mirror copy).
    fn along_x(&self) -> bool {
        self.eu[0].abs() > 0.5
    }
}

/// What the generator draws on.
struct Body {
    size: f32,
    axis: f32,
    sides: Vec<Side>,
    /// Big pieces across the axis: bonnet, roof, boot.
    centre: Vec<u16>,
}

/// Paint pieces (not mostly carbon or other materials).
fn paintable(p: &crate::pieces::Piece) -> bool {
    p.materials[Material::Carbon as usize] < 0.5 && p.materials[Material::Other as usize] < 0.5
}

fn body(pieces: &Pieces, profile: Option<&Profile>) -> Body {
    let size = pieces.size as f32;
    // Texel row k mirrors row axis2 - k: centred on the axis, a shape covers both alike.
    let axis = (pieces.axis2 + 1) as f32 / 2.0;
    let mut by_area: Vec<_> = pieces.pieces.iter().filter(|p| paintable(p)).collect();
    by_area.sort_by(|a, b| b.area.cmp(&a.area).then(a.id.cmp(&b.id)));
    let mirror_kind =
        |id: u16| profile::mirror_of(pieces, profile, id).map_or(Mirror::None, |m| m.0);
    let largest_side = by_area
        .iter()
        .find(|p| mirror_kind(p.id) != Mirror::Centered)
        .map_or(0, |p| p.area);
    let mut sides = Vec::new();
    let mut taken: Vec<u16> = Vec::new();
    for p in &by_area {
        if sides.len() >= 3 || p.area * 4 < largest_side || taken.contains(&p.id) {
            continue;
        }
        let kind = mirror_kind(p.id);
        if kind == Mirror::Centered {
            continue;
        }
        let other = mirror_piece(pieces, profile, p.id).filter(|m| *m != p.id);
        taken.push(p.id);
        if let Some(o) = other {
            taken.push(o);
        }
        let [x0, y0, x1, y1] = p.bbox.map(|v| v as f32);
        let (w, h) = (x1 - x0, y1 - y0);
        let below = (y0 + y1) / 2.0 > axis;
        let side = if w >= h {
            // Its top towards the axis.
            let (oy, ev) = if below {
                (y0, [0.0, 1.0])
            } else {
                (y1, [0.0, -1.0])
            };
            Side {
                id: p.id,
                mirrored: other.is_some(),
                origin: [x0, oy],
                eu: [1.0, 0.0],
                ev,
                len: w,
                cross: h,
            }
        } else {
            Side {
                id: p.id,
                mirrored: other.is_some(),
                origin: [x0, y0],
                eu: [0.0, 1.0],
                ev: [1.0, 0.0],
                len: h,
                cross: w,
            }
        };
        sides.push(side);
    }
    let largest = by_area.first().map_or(0, |p| p.area);
    let centre = by_area
        .iter()
        .filter(|p| mirror_kind(p.id) == Mirror::Centered && p.area * 12 >= largest)
        .take(4)
        .map(|p| p.id)
        .collect();
    Body {
        size,
        axis,
        sides,
        centre,
    }
}

// ---------------------------------------------------------------------------------------------
// Layers.

fn layer(name: &str, kind: Kind) -> EditLayer {
    EditLayer {
        id: 0,
        name: name.to_owned(),
        visible: true,
        opacity: 1.0,
        kind,
        material: None,
        mirror: None,
        material_only: false,
        style: Style::default(),
    }
}

fn fill(name: &str, color: [u8; 3], piece: Option<u16>) -> EditLayer {
    layer(
        name,
        Kind::Fill {
            color,
            piece,
            area: None,
        },
    )
}

fn place(at: [f32; 2], rotation: f32, clip: Clip) -> Placement {
    Placement {
        x: at[0].round(),
        y: at[1].round(),
        rotation: (rotation * 10.0).round() / 10.0,
        clip,
        sticker: false,
        warp: Default::default(),
    }
}

/// A rectangle `length` × `thick` centred on `at`, on a side (its copy on the other side).
fn slab(
    name: &str,
    side: &Side,
    color: [u8; 3],
    at: [f32; 2],
    rotation: f32,
    (length, thick): (f32, f32),
    edge: Option<Edge>,
) -> EditLayer {
    let mut l = layer(
        name,
        Kind::Zone {
            color,
            width: even(length),
            height: even(thick),
            shape: ZoneShape::Rectangle,
            edge,
            place: place(at, rotation, Clip::Piece(side.id)),
        },
    );
    if side.mirrored {
        l.mirror = Some(MirrorCopy::default());
    }
    l
}

/// To an even number of texels, 2 or more: centred on a whole texel, a zone then covers
/// whole rows, and its copy across the axis the same rows mirrored.
fn even(v: f32) -> f32 {
    ((v / 2.0).round() * 2.0).max(2.0)
}

/// The point `d` texels from `at`, across a line of that rotation (towards its local +y).
fn across(at: [f32; 2], rotation: f32, d: f32) -> [f32; 2] {
    let (s, c) = rotation.to_radians().sin_cos();
    [at[0] - s * d, at[1] + c * d]
}

/// A thin line's thickness on a side, in texels.
fn thin(side: &Side, s: f32, k: f32) -> f32 {
    (side.cross * k).clamp(6.0 * s, 40.0 * s)
}

/// Its layers, bottom to top.
fn build(
    look: Look,
    [base, second, accent]: [[u8; 3]; 3],
    b: &Body,
    rng: &mut Rng,
) -> Vec<EditLayer> {
    let s = b.size / 4096.0;
    let mut out = vec![fill("Couleur de base", base, None)];
    match look {
        Look::Mixed | Look::Classic => {
            let v = rng.range(0.38, 0.58);
            let a = rng.range(-3.0, 3.0);
            let twin = rng.chance(0.6);
            for side in &b.sides {
                let t = thin(side, s, 0.03);
                let rot = side.angle(a);
                let at = side.at(0.5, v);
                let len = side.diagonal() * 1.3;
                out.push(slab("Filet", side, accent, at, rot, (len, t), None));
                if twin {
                    let at2 = across(at, rot, t * 2.2);
                    out.push(slab("Filet", side, second, at2, rot, (len, t * 0.6), None));
                }
                let mut l = layer(
                    "Liseré des vitres",
                    Kind::Border {
                        piece: side.id,
                        bands: vec![Band {
                            width: (10.0 * s).max(2.0).round(),
                            color: second,
                        }],
                        edges: Edges::Holes,
                        area: None,
                    },
                );
                l.mirror = side.mirrored.then(MirrorCopy::default);
                out.push(l);
            }
        }
        Look::Stripes => {
            let h = rng.range(220.0, 420.0) * s;
            let w = rng.range(22.0, 44.0) * s;
            let gap = rng.range(10.0, 24.0) * s;
            let centre = [b.size / 2.0, b.axis];
            let clip = Clip::Pieces;
            if rng.chance(0.45) {
                // Twin stripes, a gap of the base colour between them.
                let split = rng.range(40.0, 90.0) * s;
                for d in [-1.0, 1.0] {
                    out.push(layer(
                        "Bande centrale",
                        Kind::Zone {
                            color: second,
                            width: b.size,
                            height: even(h / 2.0),
                            shape: ZoneShape::Rectangle,
                            edge: Some(Edge {
                                width: (w * 0.6).round(),
                                gap: gap.round(),
                                color: accent,
                            }),
                            place: place(
                                [centre[0], centre[1] + d * (h / 4.0 + split / 2.0)],
                                0.0,
                                clip,
                            ),
                        },
                    ));
                }
            } else {
                out.push(layer(
                    "Bande centrale",
                    Kind::Zone {
                        color: second,
                        width: b.size,
                        height: even(h),
                        shape: ZoneShape::Rectangle,
                        edge: Some(Edge {
                            width: w.round(),
                            gap: gap.round(),
                            color: accent,
                        }),
                        place: place(centre, 0.0, clip),
                    },
                ));
            }
            // A band low on the sides, the same colours.
            let v = rng.range(0.68, 0.8);
            for side in &b.sides {
                let t = (side.cross * rng.range(0.07, 0.11)).max(8.0 * s);
                let e = thin(side, s, 0.02);
                out.push(slab(
                    "Bande latérale",
                    side,
                    second,
                    side.at(0.5, v),
                    side.angle(0.0),
                    (side.diagonal() * 1.3, t),
                    Some(Edge {
                        width: e.round(),
                        gap: (e * 0.8).round(),
                        color: accent,
                    }),
                ));
            }
        }
        Look::Gradient => {
            let from = rng.range(0.12, 0.35);
            let to = rng.range(0.65, 0.9);
            let backwards = rng.chance(0.5);
            for side in &b.sides {
                let mut l = fill("Dégradé", second, Some(side.id));
                let angle = match (side.along_x(), backwards) {
                    (true, false) => 0.0,
                    (true, true) => 180.0,
                    // Across a side that runs along y: left to right, unchanged by the copy.
                    (false, _) => 0.0,
                };
                l.style.gradient = Some(Gradient {
                    kind: GradientKind::Linear,
                    angle,
                    stops: vec![
                        Stop {
                            at: from,
                            color: base,
                            alpha: 1.0,
                        },
                        Stop {
                            at: to,
                            color: second,
                            alpha: 1.0,
                        },
                    ],
                });
                l.mirror = side.mirrored.then(MirrorCopy::default);
                out.push(l);
                // A pinstripe across the fade.
                let v = rng.range(0.45, 0.6);
                let t = thin(side, s, 0.025);
                out.push(slab(
                    "Filet",
                    side,
                    accent,
                    side.at(0.5, v),
                    side.angle(rng.range(-2.0, 2.0)),
                    (side.diagonal() * 1.3, t),
                    None,
                ));
            }
        }
        Look::Slashes => {
            let a = rng.sign() * rng.range(22.0, 48.0);
            let u = rng.range(0.32, 0.62);
            let big = rng.range(0.22, 0.42);
            let three = rng.chance(0.6);
            for side in &b.sides {
                let rot = side.angle(a + 90.0);
                let len = side.diagonal() * 1.6;
                let at = side.at(u, 0.5);
                let w = side.len * big;
                let t = thin(side, s, 0.06);
                let gap = t * 0.8;
                out.push(slab("Éclat", side, second, at, rot, (len, w), None));
                // The pieces of the slash along its length: across the zone's height.
                let at2 = across(at, rot, w / 2.0 + gap + t / 2.0);
                out.push(slab("Éclat", side, accent, at2, rot, (len, t), None));
                if three {
                    let at3 = across(at2, rot, t / 2.0 + gap + t * 0.3);
                    out.push(slab("Éclat", side, second, at3, rot, (len, t * 0.6), None));
                }
            }
        }
        Look::TwoTone => {
            let v = rng.range(0.4, 0.6);
            let a = rng.range(-8.0, 8.0);
            for side in &b.sides {
                let rot = side.angle(a);
                let t = thin(side, s, 0.025);
                let hh = side.cross * 1.6;
                // Its top edge on the line, the rest down to the bottom of the side.
                let line = side.at(0.5, v);
                let down = [side.ev[0], side.ev[1]];
                // Which way the zone's +y points: towards the bottom of the side.
                let (sn, cs) = rot.to_radians().sin_cos();
                let toward = if -sn * down[0] + cs * down[1] >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let at = across(line, rot, toward * hh / 2.0);
                out.push(slab(
                    "Bas de caisse",
                    side,
                    second,
                    at,
                    rot,
                    (side.diagonal() * 1.4, hh),
                    Some(Edge {
                        width: t.round(),
                        gap: (t * 0.8).round(),
                        color: accent,
                    }),
                ));
            }
            if rng.chance(0.55) {
                for &id in &b.centre {
                    out.push(fill("Dessus", second, Some(id)));
                }
            }
        }
        Look::Pattern => {
            let kind = rng.pick(&[
                PatternKind::Chevrons,
                PatternKind::Checker,
                PatternKind::Stripes,
                PatternKind::Camo,
                PatternKind::Dots,
            ]);
            let slant = rng.range(8.0, 24.0) * rng.sign();
            let rear = rng.chance(0.5);
            let reach = rng.range(0.35, 0.55);
            let angle = rng.pick(&[0.0, 45.0, 90.0, 135.0]);
            for side in &b.sides {
                // A zone across the side (its length across the car), covering one end.
                let rot = side.angle(90.0 + slant);
                let span = side.len * reach;
                let u = if rear { 1.0 - reach / 2.0 } else { reach / 2.0 };
                // Wide enough to reach past the side's end at that slant.
                let at = side.at(u + if rear { 0.15 } else { -0.15 }, 0.5);
                let height = span + side.len * 0.3;
                let mut l = slab(
                    "Motif",
                    side,
                    second,
                    at,
                    rot,
                    (side.diagonal() * 1.6, height),
                    None,
                );
                let size = (side.cross * rng.range(0.1, 0.18)).max(12.0 * s);
                let inks = match kind {
                    PatternKind::Camo => vec![
                        Ink {
                            color: shade(base, -0.12),
                            alpha: 1.0,
                        },
                        Ink {
                            color: second,
                            alpha: 1.0,
                        },
                        Ink {
                            color: shade(second, -0.15),
                            alpha: 1.0,
                        },
                    ],
                    _ => vec![
                        Ink {
                            color: second,
                            alpha: 1.0,
                        },
                        Ink {
                            color: base,
                            alpha: 0.0,
                        },
                    ],
                };
                l.style.pattern = Some(Pattern {
                    kind,
                    size: size.round(),
                    angle,
                    ratio: if kind == PatternKind::Dots { 0.7 } else { 0.5 },
                    inks,
                    fade: kind == PatternKind::Dots,
                    seed: rng.range(0.0, 1000.0) as u32,
                });
                out.push(l);
                // A pinstripe where the pattern starts.
                let t = thin(side, s, 0.035);
                let towards_middle = if rear { -1.0 } else { 1.0 };
                // The zone's local +y, in texture, against the side's length.
                let (sn, cs) = rot.to_radians().sin_cos();
                let along = -sn * side.eu[0] + cs * side.eu[1];
                let k = if along * towards_middle >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let edge = across(at, rot, k * (height / 2.0 + t));
                out.push(slab(
                    "Filet",
                    side,
                    accent,
                    edge,
                    rot,
                    (side.diagonal() * 1.6, t),
                    None,
                ));
            }
        }
    }
    out
}

/// `count` variants of the brief. Their layers have id 0: the caller numbers them.
pub fn generate(
    brief: &Brief,
    count: usize,
    pieces: &Pieces,
    profile: Option<&Profile>,
) -> Vec<Variant> {
    let b = body(pieces, profile);
    let mut rng = Rng::new(brief.seed);
    let colors = complete(&brief.colors, &mut rng);
    // When the look is set, the variants differ by their colours' roles and their layout.
    let roles: [[usize; 3]; 4] = [[0, 1, 2], [1, 0, 2], [0, 2, 1], [2, 0, 1]];
    let start = (rng.unit() * Look::ALL.len() as f32) as usize;
    (0..count)
        .map(|i| {
            let look = match brief.look {
                Look::Mixed => Look::ALL[(start + i) % Look::ALL.len()],
                l => l,
            };
            // A mixed set keeps the colours as given: the looks already differ.
            let r = if brief.look == Look::Mixed {
                [0, 1, 2]
            } else {
                roles[i % roles.len()]
            };
            let mut c = [colors[r[0]], colors[r[1]], colors[r[2]]];
            // The accent must show on the base.
            if contrast(c[2], c[0]) < 1.4 {
                c[2] = neutral_on(c[0]);
            }
            let layers = build(look, c, &b, &mut rng);
            let letter = (b'A' + (i % 26) as u8) as char;
            Variant {
                name: format!("{letter} · {}", look.name()),
                look,
                colors: c,
                layers,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Assets, Raster, rasterize_with_copy};
    use crate::pieces::{MaskSource, Piece};

    /// A car as the game lays it out: the left side above the axis, the right side mirrored
    /// below it, a window in each side; bonnet, roof and boot across the axis.
    pub(crate) fn car(n: u32) -> Pieces {
        let k = n as f32 / 1024.0;
        let r = |v: f32| (v * k) as u32;
        let axis2 = n; // axis at y = n / 2
        let mut labels = vec![0u16; (n * n) as usize];
        let mut set = |id: u16, x0: u32, y0: u32, x1: u32, y1: u32| {
            for y in y0..y1 {
                for x in x0..x1 {
                    labels[(y * n + x) as usize] = id;
                }
            }
        };
        // Left side, its window cut out.
        set(1, r(60.0), r(120.0), r(960.0), r(400.0));
        set(0, r(380.0), r(330.0), r(640.0), r(390.0));
        // Right side, its mirror.
        set(2, r(60.0), n + 1 - r(400.0), r(960.0), n + 1 - r(120.0));
        set(0, r(380.0), n + 1 - r(390.0), r(640.0), n + 1 - r(330.0));
        // Roof, bonnet, boot across the axis.
        set(3, r(380.0), r(440.0), r(640.0), n + 1 - r(440.0));
        set(4, r(60.0), r(450.0), r(300.0), n + 1 - r(450.0));
        set(5, r(720.0), r(460.0), r(960.0), n + 1 - r(460.0));
        let mut pieces: Vec<Piece> = (1..=5)
            .map(|id| Piece {
                id,
                bbox: [n, n, 0, 0],
                area: 0,
                mirror: match id {
                    1 => Mirror::Pair(2),
                    2 => Mirror::Pair(1),
                    _ => Mirror::Centered,
                },
                mirror_share: 1.0,
                materials: [1.0, 0.0, 0.0, 0.0],
            })
            .collect();
        for y in 0..n {
            for x in 0..n {
                let l = labels[(y * n + x) as usize];
                if l == 0 {
                    continue;
                }
                let p = &mut pieces[l as usize - 1];
                p.area += 1;
                p.bbox = [
                    p.bbox[0].min(x),
                    p.bbox[1].min(y),
                    p.bbox[2].max(x + 1),
                    p.bbox[3].max(y + 1),
                ];
            }
        }
        Pieces {
            size: n,
            source: MaskSource::MaskLayer(0),
            axis2,
            axis_score: 1.0,
            region_layers: Vec::new(),
            pieces,
            labels,
            materials: vec![Material::Paint as u8; (n * n) as usize],
        }
    }

    /// The layers drawn over a black texture, straight from their rasters.
    fn draw(layers: &[EditLayer], pieces: &Pieces) -> Vec<[u8; 3]> {
        let n = pieces.size as usize;
        let mut img = vec![[0u8; 3]; n * n];
        let mut assets = Assets::default();
        for l in layers {
            let (own, copy) = rasterize_with_copy(l, pieces, None, &mut assets).unwrap();
            for r in [own, copy].into_iter().flatten() {
                over(&mut img, &r, pieces);
            }
        }
        img
    }

    fn over(img: &mut [[u8; 3]], r: &Raster, pieces: &Pieces) {
        let n = pieces.size as i32;
        let Some((x0, y0, w, h, px)) = crate::edit::raster_pixels(r, pieces) else {
            return;
        };
        for row in 0..h as i32 {
            for col in 0..w as i32 {
                let (x, y) = (x0 + col, y0 + row);
                if x < 0 || y < 0 || x >= n || y >= n {
                    continue;
                }
                let p = &px[((row * w as i32 + col) * 4) as usize..][..4];
                let a = p[3] as u32;
                let d = &mut img[(y * n + x) as usize];
                for k in 0..3 {
                    d[k] = ((p[k] as u32 * a + d[k] as u32 * (255 - a)) / 255) as u8;
                }
            }
        }
    }

    fn brief(look: Look, seed: u64) -> Brief {
        Brief {
            colors: vec![[200, 20, 40]],
            look,
            seed,
        }
    }

    #[test]
    fn colours_are_completed_to_stand_out() {
        let mut rng = Rng::new(1);
        let [base, second, accent] = complete(&[[200, 20, 40]], &mut rng);
        assert_eq!(base, [200, 20, 40]);
        assert!(contrast(base, second) > 3.0);
        assert!(contrast(base, accent) > 1.5);
        // White car: a dark second colour.
        let [_, second, _] = complete(&[[245, 245, 245]], &mut rng);
        assert!(luminance(second) < 0.1);
        // Three given: kept.
        let three = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
        assert_eq!(complete(&three, &mut rng), three);
        // None given: three at random, the same for the same seed.
        assert_eq!(
            complete(&[], &mut Rng::new(7)),
            complete(&[], &mut Rng::new(7))
        );
    }

    #[test]
    fn hsl_round_trips() {
        for c in [[200, 20, 40], [12, 200, 90], [30, 60, 250], [128, 128, 128]] {
            let back = from_hsl(to_hsl(c));
            for k in 0..3 {
                assert!(
                    (back[k] as i32 - c[k] as i32).abs() <= 1,
                    "{c:?} -> {back:?}"
                );
            }
        }
    }

    #[test]
    fn sides_are_found_with_their_top_towards_the_axis() {
        let p = car(256);
        let b = body(&p, None);
        assert_eq!(b.sides.len(), 1, "one side and its mirror copy");
        let s = b.sides[0];
        assert!(s.mirrored);
        assert!(s.along_x());
        // The left side is above the axis: its top is its bottom edge in the texture.
        if s.id == 1 {
            assert!(s.ev[1] < 0.0);
        } else {
            assert!(s.ev[1] > 0.0);
        }
        let mut centre = b.centre.clone();
        centre.sort();
        assert_eq!(centre, [3, 4, 5]);
    }

    #[test]
    fn every_look_paints_the_car_symmetrically() {
        let p = car(256);
        let n = p.size;
        for look in Look::ALL {
            for seed in 0..3 {
                let v = &generate(&brief(look, seed), 1, &p, None)[0];
                assert_eq!(v.look, look);
                assert!(v.layers.len() >= 2, "{look:?}: more than the base colour");
                let img = draw(&v.layers, &p);
                // Every piece texel painted, nothing outside the pieces.
                let mut colours = std::collections::HashSet::new();
                for y in 0..n {
                    for x in 0..n {
                        let i = (y * n + x) as usize;
                        if p.labels[i] == 0 {
                            assert_eq!(img[i], [0, 0, 0], "{look:?} outside the pieces");
                        } else {
                            colours.insert(img[i]);
                        }
                    }
                }
                assert!(colours.len() >= 2, "{look:?} {seed}: more than one colour");
                // Both sides alike: texel (x, y) of the left side is (x, axis2 - y) on the
                // right. A pattern is laid on the texture, not reflected: its shape only.
                let plain: Vec<EditLayer> = v
                    .layers
                    .iter()
                    .cloned()
                    .map(|mut l| {
                        l.style.pattern = None;
                        l
                    })
                    .collect();
                let flat = draw(&plain, &p);
                let (mut same, mut total) = (0, 0);
                for y in 0..n / 2 {
                    for x in 0..n {
                        let i = (y * n + x) as usize;
                        if p.labels[i] != 1 {
                            continue;
                        }
                        let j = ((p.axis2 - y) * n + x) as usize;
                        total += 1;
                        let d: i32 = (0..3)
                            .map(|k| (flat[i][k] as i32 - flat[j][k] as i32).abs())
                            .sum();
                        if d <= 24 {
                            same += 1;
                        }
                    }
                }
                assert!(
                    same as f32 / total as f32 > 0.97,
                    "{look:?} {seed}: sides differ ({same} / {total})"
                );
                // The side is not one plain colour: the look shows on it.
                let side: std::collections::HashSet<_> = (0..(n * n) as usize)
                    .filter(|&i| p.labels[i] == 1)
                    .map(|i| img[i])
                    .collect();
                assert!(side.len() >= 2, "{look:?} {seed}: nothing on the side");
            }
        }
    }

    #[test]
    fn variants_differ_and_repeat_with_their_seed() {
        let p = car(256);
        let a = generate(&brief(Look::Mixed, 3), 4, &p, None);
        assert_eq!(a.len(), 4);
        let looks: std::collections::HashSet<_> = a.iter().map(|v| v.look).collect();
        assert_eq!(looks.len(), 4, "a mixed set: four looks");
        assert!(a[0].name.starts_with("A · "));
        assert_eq!(a, generate(&brief(Look::Mixed, 3), 4, &p, None));
        assert_ne!(a, generate(&brief(Look::Mixed, 4), 4, &p, None));
        let s = generate(&brief(Look::Stripes, 3), 4, &p, None);
        assert!(s.iter().all(|v| v.look == Look::Stripes));
        assert_ne!(s[0].colors, s[1].colors, "the colours change roles");
    }

    #[test]
    fn a_template_without_sides_still_gets_a_livery() {
        let mut p = car(128);
        for piece in &mut p.pieces {
            piece.mirror = Mirror::None;
        }
        for look in Look::ALL {
            let v = &generate(&brief(look, 1), 1, &p, None)[0];
            assert!(!v.layers.is_empty());
            draw(&v.layers, &p);
        }
    }

    /// Writes the looks over the test car as PNGs, to look at: `cargo test -p lmueditor-core
    /// generate::tests::pictures -- --ignored`.
    #[test]
    #[ignore]
    fn pictures() {
        let p = car(1024);
        let dir = std::env::temp_dir().join("lmueditor-generate");
        std::fs::create_dir_all(&dir).unwrap();
        for (i, v) in generate(&brief(Look::Mixed, 11), 6, &p, None)
            .iter()
            .chain(generate(&brief(Look::Pattern, 5), 4, &p, None).iter())
            .enumerate()
        {
            let img = draw(&v.layers, &p);
            let raw: Vec<u8> = img.iter().flat_map(|c| *c).collect();
            image::RgbImage::from_raw(p.size, p.size, raw)
                .unwrap()
                .save(dir.join(format!("{i:02}-{:?}.png", v.look)))
                .unwrap();
        }
    }
}
