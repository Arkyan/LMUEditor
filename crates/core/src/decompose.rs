//! Splitting a finished livery image (a `customskin.tga` made elsewhere, or found in the game's
//! Liveries folder) into layers the editor can change: the colour of each piece becomes a fill,
//! and what stands out of it (logos, numbers, lettering, stripes) becomes image layers cut out
//! of the livery, at their exact place and size, so the layers give back the same texture.
//!
//! Texels the template draws over the livery (its shown stickers, its panel lines) are left
//! out: the template draws them again. Outside the pieces nothing is taken, as the editor draws
//! nothing there.

use std::collections::HashMap;
use std::path::Path;

use rayon::prelude::*;

use crate::edit::{Clip, EditLayer, Kind, Placement};
use crate::library::{LibraryError, SOURCES_DIR};
use crate::pieces::{Material, Pieces};
use crate::psd::RgbaImage;

/// Largest channel difference for a texel to count as its piece's colour.
pub const TOLERANCE: u8 = 24;
/// Distance (texels) under which marks of one piece belong to the same element: the letters
/// of a word, the parts of a logo.
pub const JOIN: usize = 6;
/// Marks smaller than this (texels) are specks (noise, compression): left to the piece colour.
pub const MIN_AREA: u32 = 4;
/// Most elements kept as layers of their own; the smallest others of a piece are grouped.
pub const MAX_ELEMENTS: usize = 150;
/// Template opacity from which a texel counts as drawn by the template (about 10 %).
pub const TEMPLATE_ALPHA: u8 = 24;
/// Below this share of its texels in one colour, a piece (a gradient, a photo, a camouflage)
/// is kept whole as one image.
const PLAIN_SHARE: f32 = 0.4;
/// Folder of the livery's `sources` where the cut-out elements go.
pub const ELEMENTS_DIR: &str = "elements";

/// The colour of a piece, and the material the livery's region map gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceColor {
    pub piece: u16,
    pub color: [u8; 3],
    /// Set when it differs from the template's material for that piece.
    pub material: Option<Material>,
}

/// A part of the livery cut out of a piece.
#[derive(Debug, Clone)]
pub struct Element {
    pub piece: u16,
    /// Top-left texel of `image`.
    pub x0: u32,
    pub y0: u32,
    /// The livery's own texels, transparent around them.
    pub image: image::RgbaImage,
    /// Texels of the element (its size, to sort and name it).
    pub area: u32,
    /// The whole piece, kept as an image (not plain enough to be a fill).
    pub whole_piece: bool,
    /// Counted as sticker in the region map.
    pub sticker: bool,
    /// Material it sets in the region map, when it is neither sticker nor the template's.
    pub material: Option<Material>,
}

/// What the livery is made of.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Colour of most of the car: a fill of every piece.
    pub base: Option<[u8; 3]>,
    /// Pieces of another colour (or material) than the base.
    pub fills: Vec<PieceColor>,
    /// Largest first.
    pub elements: Vec<Element>,
    /// Share of the livery's texels (inside the pieces, not drawn by the template) the layers
    /// give back within the tolerance.
    pub fidelity: f32,
}

/// What a layer made from a plan is, to name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    Base,
    Fill(u16),
    /// The piece and the element's number in it (from 1).
    Element(u16, usize),
    WholePiece(u16),
}

fn differs(a: &[u8], b: &[u8], tolerance: u8) -> bool {
    a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > tolerance)
}

fn argmax(counts: &[u64; 4]) -> Option<Material> {
    let (i, &n) = counts.iter().enumerate().max_by_key(|(_, n)| **n)?;
    (n > 0).then(|| Material::from_u8(i as u8))
}

/// Grows a mask by `r` texels in every direction (a square).
fn dilate(mask: &[bool], size: usize, r: usize) -> Vec<bool> {
    let mut rows = vec![false; mask.len()];
    rows.par_chunks_mut(size).enumerate().for_each(|(y, out)| {
        let src = &mask[y * size..][..size];
        // Distance to the last set texel on the left, then on the right.
        let mut last: Option<usize> = None;
        for x in 0..size {
            if src[x] {
                last = Some(x);
            }
            out[x] = last.is_some_and(|l| x - l <= r);
        }
        let mut next: Option<usize> = None;
        for x in (0..size).rev() {
            if src[x] {
                next = Some(x);
            }
            out[x] |= next.is_some_and(|n| n - x <= r);
        }
    });
    let mut out = vec![false; mask.len()];
    out.par_chunks_mut(size).enumerate().for_each(|(y, line)| {
        for yy in y.saturating_sub(r)..(y + r + 1).min(size) {
            for (o, v) in line.iter_mut().zip(&rows[yy * size..][..size]) {
                *o |= *v;
            }
        }
    });
    out
}

/// Reads what the livery image is made of. `excluded` marks the texels the template draws over
/// the livery (see `Composite::template_over`); `materials` is the livery's region map, as
/// `Material as u8` per texel, when it has one.
pub fn analyse(
    image: &RgbaImage,
    materials: Option<&[u8]>,
    pieces: &Pieces,
    excluded: &[bool],
) -> Plan {
    let n = pieces.size as usize;
    assert_eq!((image.width as usize, image.height as usize), (n, n));
    let px = |i: usize| -> [u8; 3] {
        let p = &image.pixels[i * 4..i * 4 + 3];
        [p[0], p[1], p[2]]
    };
    let seen = |i: usize| pieces.labels[i] != 0 && !excluded.get(i).copied().unwrap_or(false);
    let count = pieces.pieces.len() + 1;

    // 1. The most common colour of each piece: 32 levels per channel, then the mean of the
    //    texels close to the most common one.
    type Bins = HashMap<u32, [u64; 4]>;
    let bins: Bins = (0..n)
        .into_par_iter()
        .fold(Bins::new, |mut h, y| {
            for i in y * n..(y + 1) * n {
                if !seen(i) {
                    continue;
                }
                let [r, g, b] = px(i);
                let key = (pieces.labels[i] as u32) << 15
                    | (r as u32 >> 3) << 10
                    | (g as u32 >> 3) << 5
                    | b as u32 >> 3;
                let e = h.entry(key).or_default();
                *e = [e[0] + 1, e[1] + r as u64, e[2] + g as u64, e[3] + b as u64];
            }
            h
        })
        .reduce(Bins::new, |mut a, b| {
            for (k, v) in b {
                let e = a.entry(k).or_default();
                for j in 0..4 {
                    e[j] += v[j];
                }
            }
            a
        });
    let mut top = vec![(0u64, [0u8; 3]); count];
    for (k, v) in &bins {
        let id = (k >> 15) as usize;
        if v[0] > top[id].0 {
            let mean = |s: u64| (s as f64 / v[0] as f64).round() as u8;
            top[id] = (v[0], [mean(v[1]), mean(v[2]), mean(v[3])]);
        }
    }
    // Refined: mean of every texel within the tolerance of that colour, and their materials.
    #[derive(Default, Clone, Copy)]
    struct Stat {
        total: u64,
        close: u64,
        sum: [u64; 3],
        materials: [u64; 4],
    }
    let stats: Vec<Stat> = (0..n)
        .into_par_iter()
        .fold(
            || vec![Stat::default(); count],
            |mut s, y| {
                for i in y * n..(y + 1) * n {
                    if !seen(i) {
                        continue;
                    }
                    let id = pieces.labels[i] as usize;
                    let p = px(i);
                    let st = &mut s[id];
                    st.total += 1;
                    if !differs(&p, &top[id].1, TOLERANCE) {
                        st.close += 1;
                        for (sum, v) in st.sum.iter_mut().zip(p) {
                            *sum += v as u64;
                        }
                        if let Some(m) = materials {
                            st.materials[(m[i] as usize).min(3)] += 1;
                        }
                    }
                }
                s
            },
        )
        .reduce(
            || vec![Stat::default(); count],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    x.total += y.total;
                    x.close += y.close;
                    for c in 0..3 {
                        x.sum[c] += y.sum[c];
                    }
                    for m in 0..4 {
                        x.materials[m] += y.materials[m];
                    }
                }
                a
            },
        );
    let plain: Vec<bool> = stats
        .iter()
        .map(|s| s.total > 0 && s.close as f32 >= s.total as f32 * PLAIN_SHARE)
        .collect();
    let colour: Vec<[u8; 3]> = stats
        .iter()
        .map(|s| {
            let c = s.close.max(1) as f64;
            [0, 1, 2].map(|k| (s.sum[k] as f64 / c).round() as u8)
        })
        .collect();

    // 2. The base colour: the colour covering most of the car, over all plain pieces.
    let mut groups: Vec<([u8; 3], u64, u64)> = Vec::new(); // colour, texels, heaviest piece
    let mut order: Vec<usize> = (1..count).filter(|&id| plain[id]).collect();
    order.sort_by_key(|&id| std::cmp::Reverse(stats[id].close));
    for &id in &order {
        let c = colour[id];
        match groups
            .iter_mut()
            .find(|g| !differs(&g.0, &c, TOLERANCE / 2))
        {
            Some(g) => g.1 += stats[id].close,
            None => groups.push((c, stats[id].close, stats[id].close)),
        }
    }
    let base = groups.iter().max_by_key(|g| g.1).map(|g| g.0);
    let template_material = |id: usize| -> Material {
        pieces
            .piece(id as u16)
            .and_then(|p| {
                let m = p.materials;
                (0..4)
                    .max_by(|a, b| m[*a].total_cmp(&m[*b]))
                    .map(|i| Material::from_u8(i as u8))
            })
            .unwrap_or(Material::Paint)
    };
    let mut fills = Vec::new();
    for &id in &order {
        let material = materials
            .and_then(|_| argmax(&stats[id].materials))
            .filter(|m| *m != template_material(id));
        let same = base.is_some_and(|b| !differs(&b, &colour[id], 2));
        if !same || material.is_some() {
            fills.push(PieceColor {
                piece: id as u16,
                color: colour[id],
                material,
            });
        }
    }
    fills.sort_by_key(|f| f.piece);

    // 3. What stands out of its piece's colour (a whole piece when it is not plain), with
    //    the texel ring around it (antialiasing, copied as it is).
    let marks: Vec<bool> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            seen(i) && {
                let id = pieces.labels[i] as usize;
                !plain[id] || differs(&px(i), &colour[id], TOLERANCE)
            }
        })
        .collect();
    let keep: Vec<bool> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            if marks[i] {
                return true;
            }
            if !seen(i) {
                return false;
            }
            let (x, y) = (i % n, i / n);
            let id = pieces.labels[i];
            (y.saturating_sub(1)..(y + 2).min(n)).any(|yy| {
                (x.saturating_sub(1)..(x + 2).min(n)).any(|xx| {
                    let j = yy * n + xx;
                    marks[j] && pieces.labels[j] == id
                })
            })
        })
        .collect();

    // 4. Elements: marks of one piece closer than JOIN texels together.
    let near = dilate(&keep, n, JOIN);
    let mut comp = vec![0u32; n * n];
    let mut members: Vec<Vec<u32>> = vec![Vec::new()]; // keep texels of each component
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..n * n {
        if !near[start] || comp[start] != 0 || pieces.labels[start] == 0 {
            continue;
        }
        let id = pieces.labels[start];
        let c = members.len() as u32;
        let mut texels = Vec::new();
        comp[start] = c;
        stack.push(start);
        while let Some(i) = stack.pop() {
            if keep[i] {
                texels.push(i as u32);
            }
            let (x, y) = (i % n, i / n);
            let mut visit = |j: usize| {
                if near[j] && comp[j] == 0 && pieces.labels[j] == id {
                    comp[j] = c;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < n {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - n);
            }
            if y + 1 < n {
                visit(i + n);
            }
        }
        members.push(texels);
    }
    let mut groups: Vec<(u16, Vec<u32>)> = members
        .into_iter()
        .skip(1)
        .filter_map(|t| {
            let id = pieces.labels[*t.first()? as usize];
            let marked = t.iter().filter(|&&i| marks[i as usize]).count() as u32;
            let whole = !plain[id as usize];
            (whole || marked >= MIN_AREA).then_some((id, t))
        })
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.1.len()));
    if groups.len() > MAX_ELEMENTS {
        // The smallest ones of each piece together, in one image per piece.
        let rest = groups.split_off(MAX_ELEMENTS - 1);
        let mut by_piece: Vec<(u16, Vec<u32>)> = Vec::new();
        for (id, t) in rest {
            match by_piece.iter_mut().find(|g| g.0 == id) {
                Some(g) => g.1.extend(t),
                None => by_piece.push((id, t)),
            }
        }
        groups.extend(by_piece);
        groups.sort_by_key(|g| std::cmp::Reverse(g.1.len()));
    }

    let mut kept = 0u64;
    let elements: Vec<Element> = groups
        .into_iter()
        .map(|(id, texels)| {
            kept += texels.iter().filter(|&&i| marks[i as usize]).count() as u64;
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
            let mut mats = [0u64; 4];
            let mut under = [0u64; 4];
            for &i in &texels {
                let (x, y) = (i % n as u32, i / n as u32);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                if let Some(m) = materials {
                    mats[(m[i as usize] as usize).min(3)] += 1;
                }
                under[(pieces.materials[i as usize] as usize).min(3)] += 1;
            }
            let mut img = image::RgbaImage::new(x1 - x0, y1 - y0);
            for &i in &texels {
                let (x, y) = (i % n as u32, i / n as u32);
                let [r, g, b] = px(i as usize);
                img.put_pixel(x - x0, y - y0, image::Rgba([r, g, b, 255]));
            }
            let whole_piece = !plain[id as usize];
            let (sticker, material) = match argmax(&mats) {
                Some(Material::Sticker) => (true, None),
                Some(m) => (false, (Some(m) != argmax(&under)).then_some(m)),
                // No region map: logos are stickers, as the editor's own.
                None => (!whole_piece, None),
            };
            Element {
                piece: id,
                x0,
                y0,
                image: img,
                area: texels.len() as u32,
                whole_piece,
                sticker,
                material,
            }
        })
        .collect();

    let total: u64 = stats.iter().map(|s| s.total).sum();
    let marked: u64 = marks.par_iter().filter(|m| **m).count() as u64;
    let fidelity = if total == 0 {
        1.0
    } else {
        1.0 - (marked - kept.min(marked)) as f32 / total as f32
    };
    Plan {
        base,
        fills,
        elements,
        fidelity,
    }
}

impl Plan {
    /// Writes the elements as PNG files in the livery's `sources/elements` folder (never over
    /// an existing file) and returns the layers, bottom to top: the base colour, the fills, the
    /// elements. Their ids are 0: the editor numbers them when it adds them.
    pub fn write_layers(
        &self,
        dir: &Path,
        name: &dyn Fn(Naming) -> String,
    ) -> Result<Vec<EditLayer>, LibraryError> {
        let folder = dir.join(SOURCES_DIR).join(ELEMENTS_DIR);
        std::fs::create_dir_all(&folder)?;
        let layer = |name: String, kind: Kind, material: Option<Material>| EditLayer {
            id: 0,
            name,
            visible: true,
            opacity: 1.0,
            kind,
            material,
            mirror: None,
        };
        let mut layers = Vec::new();
        if let Some(color) = self.base {
            layers.push(layer(
                name(Naming::Base),
                Kind::Fill {
                    color,
                    piece: None,
                    area: None,
                },
                None,
            ));
        }
        for f in &self.fills {
            layers.push(layer(
                name(Naming::Fill(f.piece)),
                Kind::Fill {
                    color: f.color,
                    piece: Some(f.piece),
                    area: None,
                },
                f.material,
            ));
        }
        let mut number = 1;
        let mut per_piece: HashMap<u16, usize> = HashMap::new();
        for e in &self.elements {
            let file = loop {
                let f = format!("element-{number:03}.png");
                number += 1;
                if !folder.join(&f).exists() {
                    break f;
                }
            };
            e.image
                .save(folder.join(&file))
                .map_err(|err| LibraryError::Image(err.to_string()))?;
            let k = per_piece.entry(e.piece).or_insert(0);
            *k += 1;
            let naming = if e.whole_piece {
                Naming::WholePiece(e.piece)
            } else {
                Naming::Element(e.piece, *k)
            };
            let (w, h) = e.image.dimensions();
            layers.push(layer(
                name(naming),
                Kind::Image {
                    file: format!("{SOURCES_DIR}/{ELEMENTS_DIR}/{file}"),
                    width: w as f32,
                    // The centre, so the image lands on its texels without resampling.
                    place: Placement {
                        x: e.x0 as f32 + w as f32 / 2.0,
                        y: e.y0 as f32 + h as f32 / 2.0,
                        rotation: 0.0,
                        clip: Clip::Piece(e.piece),
                        sticker: e.sticker,
                    },
                    remove_background: false,
                    recolor: None,
                    outline: None,
                    shadow: None,
                },
                e.material,
            ));
        }
        Ok(layers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Assets, Raster, rasterize};
    use crate::pieces::{MaskSource, Mirror, Piece};

    const N: u32 = 64;

    /// Two pieces side by side: on the left piece 1 (paint), on the right the smaller piece 2
    /// (carbon), with a one-texel gap between them.
    fn pieces() -> Pieces {
        let n = N as usize;
        let mut labels = vec![0u16; n * n];
        let mut materials = vec![0u8; n * n];
        for y in 0..n {
            for x in 0..n {
                if x < 40 {
                    labels[y * n + x] = 1;
                } else if x > 40 {
                    labels[y * n + x] = 2;
                    materials[y * n + x] = Material::Carbon as u8;
                }
            }
        }
        let piece = |id, bbox: [u32; 4], materials| Piece {
            id,
            bbox,
            area: ((bbox[2] - bbox[0]) * (bbox[3] - bbox[1])) as u64,
            mirror: Mirror::None,
            mirror_share: 0.0,
            materials,
        };
        Pieces {
            size: N,
            source: MaskSource::MaskLayer(0),
            axis2: N,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![
                piece(1, [0, 0, 40, N], [1.0, 0.0, 0.0, 0.0]),
                piece(2, [41, 0, N, N], [0.0, 1.0, 0.0, 0.0]),
            ],
            labels,
            materials,
        }
    }

    fn livery() -> RgbaImage {
        let n = N as usize;
        let mut pixels = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let c: [u8; 3] = if x < 40 {
                    // Blue piece with a white mark and a red one far from it.
                    if (5..12).contains(&x) && (5..9).contains(&y) {
                        [250, 250, 250]
                    } else if (20..25).contains(&x) && (40..50).contains(&y) {
                        [200, 10, 10]
                    } else if x == 2 && y == 60 {
                        // A speck.
                        [0, 0, 0]
                    } else {
                        [20, 40, 160]
                    }
                } else {
                    [30, 30, 30]
                };
                pixels[(y * n + x) * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        RgbaImage {
            width: N,
            height: N,
            pixels,
        }
    }

    #[test]
    fn dilation_is_a_square() {
        let mut m = vec![false; 49];
        m[24] = true;
        let d = dilate(&m, 7, 1);
        let on: Vec<usize> = (0..49).filter(|&i| d[i]).collect();
        assert_eq!(on, [16, 17, 18, 23, 24, 25, 30, 31, 32]);
    }

    #[test]
    fn a_livery_becomes_fills_and_cut_out_elements_that_give_it_back() {
        let pieces = pieces();
        let img = livery();
        let excluded = vec![false; (N * N) as usize];
        let plan = analyse(&img, None, &pieces, &excluded);
        // The blue covers most of the car; the dark piece is a fill of its own.
        assert_eq!(plan.base, Some([20, 40, 160]));
        assert_eq!(
            plan.fills,
            [PieceColor {
                piece: 2,
                color: [30, 30, 30],
                material: None
            }]
        );
        // Two marks, the speck left out.
        assert_eq!(plan.elements.len(), 2);
        let red = &plan.elements[0];
        assert_eq!((red.piece, red.x0, red.y0), (1, 19, 39));
        assert_eq!(red.image.dimensions(), (7, 12));
        assert!(red.sticker && red.material.is_none());
        assert!(plan.fidelity < 1.0 && plan.fidelity > 0.999);

        // Drawn by the editor, the layers give the livery back.
        let dir = std::env::temp_dir().join(format!("lmueditor-split-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let layers = plan.write_layers(&dir, &|n| format!("{n:?}")).unwrap();
        assert_eq!(layers.len(), 4);
        assert_eq!(layers[0].name, "Base");
        assert!(dir.join("sources/elements/element-001.png").is_file());
        let mut assets = Assets::new(&dir);
        let mut out = vec![[0u8; 3]; (N * N) as usize];
        for l in &layers {
            match rasterize(l, &pieces, &mut assets).unwrap().unwrap() {
                Raster::Fill { rgba, piece, .. } => {
                    for (i, o) in out.iter_mut().enumerate() {
                        let id = pieces.labels[i];
                        if id != 0 && piece.is_none_or(|p| p == id) {
                            *o = [rgba[0], rgba[1], rgba[2]];
                        }
                    }
                }
                Raster::Pixels {
                    x0, y0, w, pixels, ..
                } => {
                    for (k, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
                        if p[3] == 255 {
                            let (x, y) = (x0 + (k as u32 % w) as i32, y0 + (k as u32 / w) as i32);
                            out[(y as u32 * N + x as u32) as usize] = [p[0], p[1], p[2]];
                        }
                    }
                }
            }
        }
        let mut wrong = 0;
        for (i, o) in out.iter().enumerate() {
            if pieces.labels[i] != 0 && o[..] != img.pixels[i * 4..i * 4 + 3] {
                wrong += 1;
            }
        }
        assert_eq!(wrong, 1, "only the speck differs");

        // Again: new files, the first ones kept.
        let again = plan.write_layers(&dir, &|n| format!("{n:?}")).unwrap();
        match &again[2].kind {
            Kind::Image { file, .. } => assert_eq!(file, "sources/elements/element-003.png"),
            k => panic!("{k:?}"),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn region_map_and_template_texels() {
        let pieces = pieces();
        let img = livery();
        let n = (N * N) as usize;
        // The livery says: the carbon piece is painted, the white mark is chrome.
        let mut materials = vec![0u8; n];
        for y in 5..9 {
            for x in 5..12 {
                materials[y * N as usize + x] = Material::Other as u8;
            }
        }
        // The template draws over the red mark: it is not cut out.
        let mut excluded = vec![false; n];
        for y in 38..52 {
            for x in 18..27 {
                excluded[y * N as usize + x] = true;
            }
        }
        let plan = analyse(&img, Some(&materials), &pieces, &excluded);
        assert_eq!(plan.fills.len(), 1);
        assert_eq!(plan.fills[0].material, Some(Material::Paint));
        assert_eq!(plan.elements.len(), 1);
        let white = &plan.elements[0];
        assert_eq!((white.x0, white.y0), (4, 4));
        assert!(!white.sticker);
        assert_eq!(white.material, Some(Material::Other));
    }

    #[test]
    fn a_piece_without_a_main_colour_is_kept_whole() {
        let pieces = pieces();
        let mut img = livery();
        // A gradient over the right piece.
        for y in 0..N as usize {
            for x in 41..N as usize {
                let v = (x * 4 + y * 3) as u8;
                img.pixels[(y * N as usize + x) * 4..][..3].copy_from_slice(&[v, v / 2, 255 - v]);
            }
        }
        let plan = analyse(&img, None, &pieces, &vec![false; (N * N) as usize]);
        let whole: Vec<_> = plan.elements.iter().filter(|e| e.whole_piece).collect();
        assert_eq!(whole.len(), 1);
        assert_eq!(whole[0].piece, 2);
        assert_eq!(whole[0].image.dimensions(), (23, 64));
        assert!(!whole[0].sticker);
        assert!(plan.fills.iter().all(|f| f.piece != 2));
    }
}
