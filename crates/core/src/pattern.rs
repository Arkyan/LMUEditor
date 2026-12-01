//! Patterns drawn inside a layer's shape: stripes, checks, chevrons, dots (a halftone that can
//! fade out) and camouflage. Edges are smoothed over a texel, so no staircase shows in game.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternKind {
    #[default]
    Stripes,
    Checker,
    Chevrons,
    /// Dots in staggered rows (a halftone).
    Dots,
    /// Blobs of noise, one colour per level.
    Camo,
}

/// A colour of a pattern and its opacity (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ink {
    pub color: [u8; 3],
    #[serde(default = "one")]
    pub alpha: f32,
}

fn one() -> f32 {
    1.0
}

fn half() -> f32 {
    0.5
}

fn forty() -> f32 {
    40.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    #[serde(default)]
    pub kind: PatternKind,
    /// Its period in texels (a stripe and its gap, a cell, a dot and its room, a blob).
    #[serde(default = "forty")]
    pub size: f32,
    /// Its turn in degrees, clockwise.
    #[serde(default)]
    pub angle: f32,
    /// Part of the period the first colour takes (stripe width, dot diameter), 0 to 1.
    #[serde(default = "half")]
    pub ratio: f32,
    /// The pattern's colour, then the one between (often transparent); camouflage: one per
    /// level.
    pub inks: Vec<Ink>,
    /// Stripes and dots thin out across the layer's box, along `angle` + 90°: a halftone fade.
    #[serde(default)]
    pub fade: bool,
    /// Camouflage: another seed, other blobs.
    #[serde(default)]
    pub seed: u32,
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// Smooth value noise, 0 to 1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(fx), s(fy));
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v
}

impl Pattern {
    /// At texel centre (`x`, `y`) of a box centred on `c`, `t` (0 to 1) across it: the part of
    /// the first ink (0 to 1), or (camouflage) the ink's index.
    fn sample(&self, x: f32, y: f32, c: (f32, f32), t: f32) -> Sample {
        let p = self.size.max(2.0);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (dx, dy) = (x - c.0, y - c.1);
        // In the pattern's frame: u across its stripes, v along them.
        let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
        let ratio = if self.fade {
            self.ratio.clamp(0.0, 1.0) * (1.0 - t.clamp(0.0, 1.0))
        } else {
            self.ratio.clamp(0.0, 1.0)
        };
        // Signed distance (texels) to the first ink's edge, < 0 inside it.
        let band = |w: f32| {
            let ph = w.rem_euclid(p);
            let on = ratio * p;
            if ph < on {
                -(ph.min(on - ph))
            } else {
                (ph - on).min(p - ph)
            }
        };
        let cover = |sd: f32| (0.5 - sd).clamp(0.0, 1.0);
        match self.kind {
            PatternKind::Stripes => Sample::Cover(if ratio <= 0.0 { 0.0 } else { cover(band(u)) }),
            PatternKind::Chevrons => {
                // Stripes bent into a V every period along them.
                let tri = ((v / p).rem_euclid(1.0) - 0.5).abs() * p;
                Sample::Cover(if ratio <= 0.0 {
                    0.0
                } else {
                    cover(band(u + tri) * 0.7)
                })
            }
            PatternKind::Checker => {
                let (cu, cv) = ((u / p).floor() as i64, (v / p).floor() as i64);
                let on = (cu + cv).rem_euclid(2) == 0;
                // Distance to the nearest cell edge.
                let e = (u.rem_euclid(p))
                    .min(p - u.rem_euclid(p))
                    .min(v.rem_euclid(p))
                    .min(p - v.rem_euclid(p));
                let k = (0.5 + e).clamp(0.5, 1.0);
                Sample::Cover(if on { k } else { 1.0 - k })
            }
            PatternKind::Dots => {
                // Staggered rows: every other row shifted by half a period.
                let row = (v / p).floor();
                let shift = if (row as i64).rem_euclid(2) == 1 {
                    p / 2.0
                } else {
                    0.0
                };
                let cu = ((u - shift) / p).floor() * p + shift + p / 2.0;
                let cv = row * p + p / 2.0;
                let d = ((u - cu).powi(2) + (v - cv).powi(2)).sqrt();
                let r = ratio * p / 2.0;
                Sample::Cover(if r <= 0.0 { 0.0 } else { cover(d - r) })
            }
            PatternKind::Camo => {
                let n = self.inks.len().max(1);
                let (nx, ny) = (u / p, v / p);
                let val = noise(nx, ny, self.seed) * 0.6
                    + noise(nx * 2.1, ny * 2.1, self.seed ^ 0x9e37) * 0.3
                    + noise(nx * 4.3, ny * 4.3, self.seed ^ 0x51ed) * 0.1;
                let v = ((val - 0.5) * 2.4 + 0.5).clamp(0.0, 0.999);
                Sample::Ink((v * n as f32) as usize)
            }
        }
    }

    /// Paints over placed pixels (x0, y0, width, height): their alpha stays the layer's shape.
    pub fn paint(&self, (x0, y0, w, h): (i32, i32, u32, u32), pixels: &mut [u8]) {
        let none = Ink {
            color: [0, 0, 0],
            alpha: 0.0,
        };
        let first = self.inks.first().copied().unwrap_or(Ink {
            color: [0, 0, 0],
            alpha: 1.0,
        });
        let second = self.inks.get(1).copied().unwrap_or(none);
        let c = (x0 as f32 + w as f32 / 2.0, y0 as f32 + h as f32 / 2.0);
        // The fade runs across the box, perpendicular to the stripes.
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let half = (w as f32 * cos.abs() + h as f32 * sin.abs()) / 2.0;
        pixels
            .par_chunks_mut(w as usize * 4)
            .enumerate()
            .for_each(|(row, line)| {
                let y = y0 as f32 + row as f32 + 0.5;
                for (col, px) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    if px[3] == 0 {
                        continue;
                    }
                    let x = x0 as f32 + col as f32 + 0.5;
                    let t = ((x - c.0) * cos + (y - c.1) * sin) / (2.0 * half.max(0.5)) + 0.5;
                    let (rgb, a) = match self.kind {
                        PatternKind::Camo => {
                            // Four samples a texel: smooth edges between the blobs.
                            let mut acc = [0f32; 4];
                            for (ox, oy) in
                                [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)]
                            {
                                let Sample::Ink(i) = self.sample(x + ox, y + oy, c, t) else {
                                    continue;
                                };
                                let ink = self.inks.get(i).copied().unwrap_or(first);
                                for (a, c) in acc.iter_mut().zip(ink.color) {
                                    *a += c as f32 * ink.alpha;
                                }
                                acc[3] += ink.alpha;
                            }
                            let a = acc[3] / 4.0;
                            let rgb = if acc[3] > 0.0 {
                                [acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3]]
                            } else {
                                [0.0; 3]
                            };
                            (rgb, a)
                        }
                        _ => {
                            let Sample::Cover(k) = self.sample(x, y, c, t) else {
                                continue;
                            };
                            // The two inks mixed by coverage (premultiplied).
                            let a = first.alpha * k + second.alpha * (1.0 - k);
                            let rgb = if a > 0.0 {
                                [0, 1, 2].map(|i| {
                                    (first.color[i] as f32 * first.alpha * k
                                        + second.color[i] as f32 * second.alpha * (1.0 - k))
                                        / a
                                })
                            } else {
                                [0.0; 3]
                            };
                            (rgb, a)
                        }
                    };
                    for k in 0..3 {
                        px[k] = rgb[k].round().clamp(0.0, 255.0) as u8;
                    }
                    px[3] = (px[3] as f32 * a.clamp(0.0, 1.0)).round() as u8;
                }
            });
    }
}

enum Sample {
    Cover(f32),
    Ink(usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32) -> Vec<u8> {
        vec![255u8; (w * h * 4) as usize]
    }

    fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    fn pattern(kind: PatternKind) -> Pattern {
        Pattern {
            kind,
            size: 10.0,
            angle: 0.0,
            ratio: 0.5,
            inks: vec![
                Ink {
                    color: [255, 0, 0],
                    alpha: 1.0,
                },
                Ink {
                    color: [0, 0, 255],
                    alpha: 0.0,
                },
            ],
            fade: false,
            seed: 0,
        }
    }

    #[test]
    fn stripes_alternate_with_smooth_edges() {
        // 40 x 10 box centred on x = 20: stripes 5 texels wide every 10.
        let mut px = solid(40, 10);
        pattern(PatternKind::Stripes).paint((0, 0, 40, 10), &mut px);
        let alphas: Vec<u8> = (0..40).map(|x| at(&px, 40, x, 5)[3]).collect();
        let on = alphas.iter().filter(|a| **a == 255).count();
        let off = alphas.iter().filter(|a| **a == 0).count();
        assert!(on >= 16 && off >= 16, "{alphas:?}");
        // Red where on, and transparent between (the second ink's alpha is 0).
        assert_eq!(at(&px, 40, 22, 5), [255, 0, 0, 255]);
        assert_eq!(at(&px, 40, 27, 5)[3], 0);
    }

    #[test]
    fn dots_fade_across_the_box() {
        let mut p = pattern(PatternKind::Dots);
        p.ratio = 0.9;
        p.fade = true;
        let mut px = solid(200, 40);
        p.paint((0, 0, 200, 40), &mut px);
        let ink = |x0: u32, x1: u32| -> u32 {
            (x0..x1)
                .flat_map(|x| (0..40).map(move |y| (x, y)))
                .map(|(x, y)| at(&px, 200, x, y)[3] as u32)
                .sum()
        };
        // Big dots on the left, none left on the right.
        assert!(
            ink(0, 40) > 3 * ink(120, 160),
            "{} {}",
            ink(0, 40),
            ink(120, 160)
        );
        assert!(ink(190, 200) < 255 * 10);
    }

    #[test]
    fn checks_camo_and_chevrons_use_their_inks() {
        let mut px = solid(40, 40);
        pattern(PatternKind::Checker).paint((0, 0, 40, 40), &mut px);
        let cells: Vec<u8> = [(25, 25), (35, 25)]
            .iter()
            .map(|&(x, y)| at(&px, 40, x, y)[3])
            .collect();
        assert!(cells.contains(&255) && cells.contains(&0), "{cells:?}");

        let mut camo = pattern(PatternKind::Camo);
        camo.size = 12.0;
        camo.inks = vec![
            Ink {
                color: [40, 60, 30],
                alpha: 1.0,
            },
            Ink {
                color: [90, 110, 60],
                alpha: 1.0,
            },
            Ink {
                color: [140, 130, 90],
                alpha: 1.0,
            },
        ];
        let mut px = solid(80, 80);
        camo.paint((0, 0, 80, 80), &mut px);
        let mut seen = std::collections::HashSet::new();
        for y in 0..80 {
            for x in 0..80 {
                let p = at(&px, 80, x, y);
                assert_eq!(p[3], 255);
                if camo.inks.iter().any(|i| i.color == [p[0], p[1], p[2]]) {
                    seen.insert([p[0], p[1], p[2]]);
                }
            }
        }
        assert_eq!(seen.len(), 3, "every colour shows");

        let mut px = solid(60, 60);
        pattern(PatternKind::Chevrons).paint((0, 0, 60, 60), &mut px);
        let on = px.chunks(4).filter(|p| p[3] > 200).count();
        assert!(on > 900 && on < 2700, "{on}");
    }
}
