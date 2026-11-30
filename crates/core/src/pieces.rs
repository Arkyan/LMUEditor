//! Pieces (UV islands), mirror axis, mirror pieces and material map.
//!
//! Reference: `Template` in the skill's `lmu_livery.py` (`_island_mask`, `_find_axis2`,
//! `labels`). Piece numbers must be identical to the reference: the car sheets depend on them.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::cache::LayerCache;
use crate::compose::is_wire;
use crate::psd::{LayerInfo, PsdError};

const FORMAT: u32 = 1;

/// Where the piece mask comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskSource {
    /// First layer named `mask…`: in a piece where alpha < 128.
    MaskLayer(usize),
    /// Wireframe layer: luminance > 20, closed 3 times, holes filled.
    Wire(usize),
}

/// The mirror of a piece across the axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mirror {
    /// Reflects onto itself: nose, bonnet, boot.
    Centered,
    /// Left / right pair.
    Pair(u16),
    /// Reflects into part of a bigger piece that is not its pair (BMW: 105 into 38).
    PartOf(u16),
    /// Reflection mostly outside any single piece: the unwrap is not symmetric there.
    None,
}

/// Material classes of the template's `Region N` layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Material {
    Paint = 0,
    Carbon = 1,
    Other = 2,
    Sticker = 3,
}

impl Material {
    pub const ALL: [Material; 4] = [
        Material::Paint,
        Material::Carbon,
        Material::Other,
        Material::Sticker,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Material::Carbon,
            2 => Material::Other,
            3 => Material::Sticker,
            _ => Material::Paint,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub id: u16,
    /// (x0, y0, x1, y1), x1 and y1 excluded.
    pub bbox: [u32; 4],
    pub area: u64,
    pub mirror: Mirror,
    /// Share of this piece's reflection covered by the majority piece.
    pub mirror_share: f32,
    /// Share of paint, carbon, other, sticker pixels.
    pub materials: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Table {
    format: u32,
    source: MaskSource,
    axis2: u32,
    axis_score: f64,
    region_layers: Vec<(usize, Material)>,
    pieces: Vec<Piece>,
}

/// Pieces of a template, with the per-pixel label and material maps.
pub struct Pieces {
    pub size: u32,
    pub source: MaskSource,
    /// Mirror of (x, y) is (x, axis2 − y); the axis itself is y = axis2 / 2.
    pub axis2: u32,
    pub axis_score: f64,
    /// Region layers used for the material map, with their class.
    pub region_layers: Vec<(usize, Material)>,
    /// `pieces[id − 1]`
    pub pieces: Vec<Piece>,
    /// Piece number per pixel, 0 = outside any piece.
    pub labels: Vec<u16>,
    /// `Material as u8` per pixel.
    pub materials: Vec<u8>,
}

impl Pieces {
    pub fn piece_at(&self, x: u32, y: u32) -> Option<u16> {
        (x < self.size && y < self.size)
            .then(|| self.labels[(y * self.size + x) as usize])
            .filter(|&l| l > 0)
    }

    pub fn material_at(&self, x: u32, y: u32) -> Option<Material> {
        (x < self.size && y < self.size)
            .then(|| Material::from_u8(self.materials[(y * self.size + x) as usize]))
    }

    pub fn piece(&self, id: u16) -> Option<&Piece> {
        self.pieces.get((id as usize).checked_sub(1)?)
    }

    /// Share of each material inside a piece, read in another material map of the same size
    /// (a livery's region map).
    pub fn shares_in(&self, id: u16, materials: &[u8]) -> Option<[f32; 4]> {
        let piece = self.piece(id)?;
        let n = self.size as usize;
        let [x0, y0, x1, y1] = piece.bbox.map(|v| v as usize);
        let mut counts = [0u64; 4];
        for y in y0..y1 {
            for x in x0..x1 {
                let p = y * n + x;
                if self.labels[p] == id {
                    counts[(materials[p] as usize).min(3)] += 1;
                }
            }
        }
        let total = counts.iter().sum::<u64>().max(1) as f32;
        Some(counts.map(|c| c as f32 / total))
    }

    pub fn mirror_point(&self, x: u32, y: u32) -> Option<(u32, u32)> {
        let my = self.axis2 as i64 - y as i64;
        (0..self.size as i64)
            .contains(&my)
            .then_some((x, my as u32))
    }

    /// Outer edge of a piece: its boundary texels in order around it (texel centres), traced
    /// with the 8 neighbours of each.
    pub fn outline(&self, id: u16) -> Vec<[f32; 2]> {
        let Some(piece) = self.piece(id) else {
            return Vec::new();
        };
        let n = self.size as i64;
        let inside = |x: i64, y: i64| {
            x >= 0 && y >= 0 && x < n && y < n && self.labels[(y * n + x) as usize] == id
        };
        let [x0, y0, x1, y1] = piece.bbox.map(|v| v as i64);
        let Some(start) = (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .find(|&(x, y)| inside(x, y))
        else {
            return Vec::new();
        };
        // Clockwise, y down: E, SE, S, SW, W, NW, N, NE.
        const DIRS: [(i64, i64); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let mut out = vec![[start.0 as f32 + 0.5, start.1 as f32 + 0.5]];
        let (mut c, mut dir) = (start, 0usize);
        // The first step, to stop when it is taken again from the start.
        let mut first: Option<((i64, i64), usize)> = None;
        for _ in 0..(piece.area as usize * 4 + 16) {
            // Search clockwise from the neighbour after the one we came back to.
            let from = (dir + 6) % 8;
            let next = (0..8).map(|k| (from + k) % 8).find(|&d| {
                let (dx, dy) = DIRS[d];
                inside(c.0 + dx, c.1 + dy)
            });
            let Some(d) = next else { break };
            let nc = (c.0 + DIRS[d].0, c.1 + DIRS[d].1);
            match first {
                None => first = Some((nc, d)),
                Some(f) if c == start && f == (nc, d) => {
                    out.pop();
                    break;
                }
                _ => {}
            }
            c = nc;
            dir = d;
            out.push([c.0 as f32 + 0.5, c.1 as f32 + 0.5]);
        }
        out
    }

    /// A line along a piece's edge: from the edge point nearest `from` to the one nearest `to`,
    /// the shorter way round (the longer with `long`), else all around (closed); smoothed, a
    /// point every `step` texels, `inset` texels inside the piece (outside if negative).
    pub fn edge_line(
        &self,
        id: u16,
        ends: Option<([f32; 2], [f32; 2])>,
        long: bool,
        inset: f32,
        step: f32,
    ) -> Option<(Vec<[f32; 2]>, bool)> {
        let edge = self.outline(id);
        if edge.len() < 3 {
            return None;
        }
        let near = |p: [f32; 2]| {
            (0..edge.len())
                .min_by(|&a, &b| {
                    let d = |i: usize| (edge[i][0] - p[0]).powi(2) + (edge[i][1] - p[1]).powi(2);
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(0)
        };
        let m = edge.len();
        let (raw, closed) = match ends {
            None => (edge.clone(), true),
            Some((a, b)) => {
                let (ia, ib) = (near(a), near(b));
                let forward: Vec<[f32; 2]> = (0..=((ib + m - ia) % m))
                    .map(|k| edge[(ia + k) % m])
                    .collect();
                let backward: Vec<[f32; 2]> = (0..=((ia + m - ib) % m))
                    .map(|k| edge[(ia + m - k) % m])
                    .collect();
                let shorter = forward.len() <= backward.len();
                (if shorter != long { forward } else { backward }, false)
            }
        };
        // A point every `step` along it.
        let step = step.max(2.0);
        let mut pts = vec![raw[0]];
        let mut carry = 0.0;
        let mut ring = raw.clone();
        if closed {
            ring.push(raw[0]);
        }
        for w in ring.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let mut t = step - carry;
            while t <= len {
                let u = t / len;
                pts.push([a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]);
                t += step;
            }
            carry = (carry + len) % step;
        }
        if closed {
            pts.pop();
        } else if pts.last() != raw.last() {
            pts.push(*raw.last()?);
        }
        if pts.len() < 2 {
            return None;
        }
        // The texel stairs smoothed away (the ends of an open line stay).
        for _ in 0..2 {
            let prev = pts.clone();
            let k = prev.len();
            for i in 0..k {
                if !closed && (i == 0 || i + 1 == k) {
                    continue;
                }
                let (a, b) = (prev[(i + k - 1) % k], prev[(i + 1) % k]);
                pts[i] = [
                    (a[0] + 2.0 * prev[i][0] + b[0]) / 4.0,
                    (a[1] + 2.0 * prev[i][1] + b[1]) / 4.0,
                ];
            }
        }
        // Moved inside the piece (along the normal that points into it).
        if inset != 0.0 {
            let prev = pts.clone();
            let k = prev.len();
            for i in 0..k {
                let (a, b) = if closed {
                    (prev[(i + k - 1) % k], prev[(i + 1) % k])
                } else {
                    (prev[i.saturating_sub(1)], prev[(i + 1).min(k - 1)])
                };
                let (tx, ty) = (b[0] - a[0], b[1] - a[1]);
                let len = (tx * tx + ty * ty).sqrt().max(1e-3);
                let mut nrm = [-ty / len, tx / len];
                let probe = |s: f32| {
                    let (x, y) = (prev[i][0] + nrm[0] * s, prev[i][1] + nrm[1] * s);
                    self.piece_at(x.max(0.0) as u32, y.max(0.0) as u32) == Some(id)
                };
                if !probe(3.0) && probe(-3.0) {
                    nrm = [-nrm[0], -nrm[1]];
                }
                pts[i] = [prev[i][0] + nrm[0] * inset, prev[i][1] + nrm[1] * inset];
            }
        }
        Some((pts, closed))
    }

    /// Loads the pieces from the template's cache, computing and caching them the first time.
    pub fn load(cache: &LayerCache, size: u32) -> Result<Self, PsdError> {
        let p = match Self::read_cached(&cache.dir, size) {
            Some(p) => p,
            None => {
                let p = Self::compute(cache, size)?;
                p.write_cache(&cache.dir)?;
                p
            }
        };
        // The car's layout, to recognise its liveries (written once, also for older caches).
        if !cache.dir.join(crate::guess::SILHOUETTE_FILE).is_file() {
            let s = crate::guess::from_labels(&p.labels, p.size);
            if let Err(e) = crate::guess::write_silhouette(&cache.dir, &s) {
                tracing::warn!(error = %e, "silhouette not written");
            }
        }
        Ok(p)
    }

    pub fn compute(cache: &LayerCache, size: u32) -> Result<Self, PsdError> {
        let t0 = std::time::Instant::now();
        let n = size as usize;
        let (source, island) = island_mask(cache, n)?;
        let (labels, count) = label_4(&island, n);
        let (axis2, axis_score) = find_axis2(&island, n);
        let region_layers = region_layers(cache)?;
        let materials = material_map(cache, &region_layers, n)?;
        let pieces = piece_table(&labels, &materials, count, n, axis2);
        tracing::info!(pieces = count, axis2, axis_score, elapsed = ?t0.elapsed(), "pieces computed");
        Ok(Pieces {
            size,
            source,
            axis2,
            axis_score,
            region_layers,
            pieces,
            labels,
            materials,
        })
    }

    fn paths(dir: &Path) -> (PathBuf, PathBuf) {
        (dir.join("pieces.json"), dir.join("pieces.zst"))
    }

    fn write_cache(&self, dir: &Path) -> Result<(), PsdError> {
        let (json, bin) = Self::paths(dir);
        let mut raw = Vec::with_capacity(self.labels.len() * 3);
        for l in &self.labels {
            raw.extend_from_slice(&l.to_le_bytes());
        }
        raw.extend_from_slice(&self.materials);
        std::fs::write(&bin, zstd::encode_all(&raw[..], 3)?)?;
        let table = Table {
            format: FORMAT,
            source: self.source,
            axis2: self.axis2,
            axis_score: self.axis_score,
            region_layers: self.region_layers.clone(),
            pieces: self.pieces.clone(),
        };
        std::fs::write(
            json,
            serde_json::to_vec(&table).map_err(std::io::Error::other)?,
        )?;
        Ok(())
    }

    fn read_cached(dir: &Path, size: u32) -> Option<Self> {
        let (json, bin) = Self::paths(dir);
        let t: Table = serde_json::from_slice(&std::fs::read(json).ok()?).ok()?;
        if t.format != FORMAT {
            return None;
        }
        let raw = zstd::decode_all(&std::fs::read(bin).ok()?[..]).ok()?;
        let n = (size as usize).pow(2);
        if raw.len() != n * 3 {
            return None;
        }
        let labels = raw[..n * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let materials = raw[n * 2..].to_vec();
        Some(Pieces {
            size,
            source: t.source,
            axis2: t.axis2,
            axis_score: t.axis_score,
            region_layers: t.region_layers,
            pieces: t.pieces,
            labels,
            materials,
        })
    }

    /// Removes cached pieces (the layer cache was rebuilt).
    pub fn clear_cache(dir: &Path) {
        let (json, bin) = Self::paths(dir);
        let _ = std::fs::remove_file(json);
        let _ = std::fs::remove_file(bin);
        let _ = std::fs::remove_file(dir.join(crate::guess::SILHOUETTE_FILE));
    }
}

/// Full-canvas RGBA of a layer (transparent outside its box), like `Template.layer`.
fn full_layer(cache: &LayerCache, i: usize, n: usize) -> Result<Vec<u8>, PsdError> {
    let mut out = vec![0u8; n * n * 4];
    let l = &cache.layers[i];
    if let Some(img) = cache.layer_image(i)? {
        let [x0, y0, ..] = l.bbox;
        let w = img.width as usize;
        for row in 0..img.height as usize {
            let y = y0 as i64 + row as i64;
            if !(0..n as i64).contains(&y) {
                continue;
            }
            for col in 0..w {
                let x = x0 as i64 + col as i64;
                if (0..n as i64).contains(&x) {
                    let s = (row * w + col) * 4;
                    let d = (y as usize * n + x as usize) * 4;
                    out[d..d + 4].copy_from_slice(&img.pixels[s..s + 4]);
                }
            }
        }
    }
    Ok(out)
}

fn first_layer(layers: &[LayerInfo], pred: impl Fn(&str) -> bool) -> Option<usize> {
    layers
        .iter()
        .find(|l| l.has_pixels && pred(&l.name))
        .map(|l| l.index)
}

fn island_mask(cache: &LayerCache, n: usize) -> Result<(MaskSource, Vec<bool>), PsdError> {
    if let Some(i) = first_layer(&cache.layers, |name| {
        name.to_lowercase().starts_with("mask")
    }) {
        let px = full_layer(cache, i, n)?;
        return Ok((
            MaskSource::MaskLayer(i),
            px.as_chunks::<4>().0.iter().map(|p| p[3] < 128).collect(),
        ));
    }
    let i = first_layer(&cache.layers, |name| name.eq_ignore_ascii_case("uvw"))
        .or_else(|| {
            cache
                .layers
                .iter()
                .find(|l| l.has_pixels && is_wire(l))
                .map(|l| l.index)
        })
        .ok_or(PsdError::Corrupt(
            "no mask or wireframe layer to find the pieces",
        ))?;
    let px = full_layer(cache, i, n)?;
    // Pillow's RGB -> L: (R*19595 + G*38470 + B*7471 + 0x8000) >> 16
    let m: Vec<bool> = px
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            ((p[0] as u32 * 19595 + p[1] as u32 * 38470 + p[2] as u32 * 7471 + 0x8000) >> 16) > 20
        })
        .collect();
    let closed = closing(&m, n, 3);
    Ok((MaskSource::Wire(i), fill_holes(&closed, n)))
}

/// `scipy.ndimage.binary_dilation` / `binary_erosion` with the cross structure, outside = 0.
fn morph(m: &[bool], n: usize, dilate: bool) -> Vec<bool> {
    let mut out = vec![false; n * n];
    out.par_chunks_mut(n).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let at = |dx: i64, dy: i64| -> bool {
                let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                if xx < 0 || yy < 0 || xx >= n as i64 || yy >= n as i64 {
                    false
                } else {
                    m[yy as usize * n + xx as usize]
                }
            };
            let nb = [at(0, 0), at(1, 0), at(-1, 0), at(0, 1), at(0, -1)];
            *o = if dilate {
                nb.iter().any(|&b| b)
            } else {
                nb.iter().all(|&b| b)
            };
        }
    });
    out
}

fn closing(m: &[bool], n: usize, iterations: usize) -> Vec<bool> {
    let mut v = m.to_vec();
    for _ in 0..iterations {
        v = morph(&v, n, true);
    }
    for _ in 0..iterations {
        v = morph(&v, n, false);
    }
    v
}

/// `scipy.ndimage.binary_fill_holes`: background not 4-connected to the border becomes foreground.
fn fill_holes(m: &[bool], n: usize) -> Vec<bool> {
    let mut outside = vec![false; n * n];
    let mut q = VecDeque::new();
    for i in 0..n {
        for p in [i, (n - 1) * n + i, i * n, i * n + n - 1] {
            if !m[p] && !outside[p] {
                outside[p] = true;
                q.push_back(p);
            }
        }
    }
    while let Some(p) = q.pop_front() {
        let (x, y) = (p % n, p / n);
        let mut visit = |np: usize| {
            if !m[np] && !outside[np] {
                outside[np] = true;
                q.push_back(np);
            }
        };
        if x > 0 {
            visit(p - 1);
        }
        if x + 1 < n {
            visit(p + 1);
        }
        if y > 0 {
            visit(p - n);
        }
        if y + 1 < n {
            visit(p + n);
        }
    }
    outside.iter().map(|&o| !o).collect()
}

/// 4-connected components numbered 1..N in raster order of their first pixel
/// (the order of `scipy.ndimage.label`).
fn label_4(m: &[bool], n: usize) -> (Vec<u16>, usize) {
    let mut labels = vec![0u16; n * n];
    let mut next = 0usize;
    let mut stack = Vec::new();
    for start in 0..n * n {
        if !m[start] || labels[start] != 0 {
            continue;
        }
        next += 1;
        let id = next.min(u16::MAX as usize) as u16;
        labels[start] = id;
        stack.push(start);
        while let Some(p) = stack.pop() {
            let (x, y) = (p % n, p / n);
            let mut visit = |np: usize| {
                if m[np] && labels[np] == 0 {
                    labels[np] = id;
                    stack.push(np);
                }
            };
            if x > 0 {
                visit(p - 1);
            }
            if x + 1 < n {
                visit(p + 1);
            }
            if y > 0 {
                visit(p - n);
            }
            if y + 1 < n {
                visit(p + n);
            }
        }
    }
    (labels, next)
}

/// `_find_axis2`: the a in [0.9 N, 1.6 N) maximising the share of equal pixels between rows
/// y and a − y (rows where both exist, at least 30 % of the rows); first maximum wins.
fn find_axis2(m: &[bool], n: usize) -> (u32, f64) {
    let words = n.div_ceil(64);
    let rows: Vec<Vec<u64>> = (0..n)
        .map(|y| {
            let mut w = vec![0u64; words];
            for x in 0..n {
                if m[y * n + x] {
                    w[x / 64] |= 1 << (x % 64);
                }
            }
            w
        })
        .collect();
    let lo = (n as f64 * 0.9) as usize;
    let hi = (n as f64 * 1.6) as usize;
    let scores: Vec<(usize, f64)> = (lo..hi)
        .into_par_iter()
        .filter_map(|a| {
            let y0 = a.saturating_sub(n - 1);
            let y1 = a.min(n - 1);
            if y1 < y0 {
                return None;
            }
            let valid = y1 - y0 + 1;
            if (valid as f64) < n as f64 * 0.3 {
                return None;
            }
            let mut differ = 0u64;
            for y in y0..=y1 {
                let (r1, r2) = (&rows[y], &rows[a - y]);
                differ += r1
                    .iter()
                    .zip(r2)
                    .map(|(a, b)| (a ^ b).count_ones() as u64)
                    .sum::<u64>();
            }
            let total = (valid * n) as u64;
            Some((a, (total - differ) as f64 / total as f64))
        })
        .collect();
    let mut best = (n, 0.0);
    for (a, s) in scores {
        if s > best.1 {
            best = (a, s);
        }
    }
    (best.0 as u32, best.1)
}

/// `Region N` layers with pixels, neither empty nor full, classed by their colour.
fn region_layers(cache: &LayerCache) -> Result<Vec<(usize, Material)>, PsdError> {
    let mut out = Vec::new();
    for l in cache
        .layers
        .iter()
        .filter(|l| l.has_pixels && l.name.to_lowercase().starts_with("region "))
    {
        let Some(img) = cache.layer_image(l.index)? else {
            continue;
        };
        let (mut count, mut sum) = (0u64, [0u64; 3]);
        for p in img.pixels.as_chunks::<4>().0 {
            if p[3] > 0 {
                count += 1;
                for c in 0..3 {
                    sum[c] += p[c] as u64;
                }
            }
        }
        let full = (cache.header.width as u64) * (cache.header.height as u64);
        if count == 0 || count == full {
            continue; // empty, or the background
        }
        let [r, g, b] = sum.map(|s| s / count);
        let material = if r.max(g).max(b) < 64 {
            Material::Paint
        } else if r >= g && r >= b {
            Material::Carbon
        } else if g >= b {
            Material::Other
        } else {
            Material::Sticker
        };
        out.push((l.index, material));
    }
    Ok(out)
}

/// Per-pixel material: region layers bottom to top, carbon last (on top of everything, as in
/// the game). A pixel belongs to a region where its alpha > 0.
fn material_map(
    cache: &LayerCache,
    regions: &[(usize, Material)],
    n: usize,
) -> Result<Vec<u8>, PsdError> {
    let mut map = vec![Material::Paint as u8; n * n];
    let mut ordered: Vec<_> = regions
        .iter()
        .filter(|(_, m)| *m != Material::Carbon)
        .collect();
    ordered.extend(regions.iter().filter(|(_, m)| *m == Material::Carbon));
    for &(i, material) in ordered {
        let px = full_layer(cache, i, n)?;
        map.par_iter_mut()
            .zip(px.par_chunks_exact(4))
            .for_each(|(m, p)| {
                if p[3] > 0 {
                    *m = material as u8;
                }
            });
    }
    Ok(map)
}

fn piece_table(labels: &[u16], materials: &[u8], count: usize, n: usize, axis2: u32) -> Vec<Piece> {
    let mut bbox = vec![[u32::MAX, u32::MAX, 0u32, 0u32]; count + 1];
    let mut area = vec![0u64; count + 1];
    let mut mats = vec![[0u64; 4]; count + 1];
    for (p, &l) in labels.iter().enumerate() {
        if l == 0 {
            continue;
        }
        let (x, y) = ((p % n) as u32, (p / n) as u32);
        let b = &mut bbox[l as usize];
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x + 1);
        b[3] = b[3].max(y + 1);
        area[l as usize] += 1;
        mats[l as usize][materials[p] as usize] += 1;
    }
    // Label under the reflection of every pixel: counts[(piece, label under its mirror)].
    let counts: HashMap<(u16, u16), u64> = labels
        .par_chunks(n)
        .enumerate()
        .fold(HashMap::new, |mut acc, (y, row)| {
            let my = axis2 as i64 - y as i64;
            if (0..n as i64).contains(&my) {
                let mrow = &labels[my as usize * n..(my as usize + 1) * n];
                for (x, &l) in row.iter().enumerate() {
                    if l > 0 && mrow[x] > 0 {
                        *acc.entry((l, mrow[x])).or_insert(0) += 1;
                    }
                }
            }
            acc
        })
        .reduce(HashMap::new, |mut a, b| {
            for (k, v) in b {
                *a.entry(k).or_insert(0) += v;
            }
            a
        });
    let mut majority: Vec<(u16, u64)> = vec![(0, 0); count + 1];
    for (&(k, m), &c) in &counts {
        let best = &mut majority[k as usize];
        if c > best.1 || (c == best.1 && m < best.0) {
            *best = (m, c);
        }
    }
    (1..=count)
        .map(|k| {
            let (m, c) = majority[k];
            let share = if area[k] > 0 {
                c as f64 / area[k] as f64
            } else {
                0.0
            };
            let mirror = if m == 0 || share < 0.5 {
                Mirror::None
            } else if m as usize == k {
                Mirror::Centered
            } else if majority[m as usize].0 as usize == k {
                Mirror::Pair(m)
            } else {
                Mirror::PartOf(m)
            };
            let a = area[k].max(1) as f32;
            Piece {
                id: k as u16,
                bbox: bbox[k],
                area: area[k],
                mirror,
                mirror_share: share as f32,
                materials: mats[k].map(|v| v as f32 / a),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&str]) -> (Vec<bool>, usize) {
        let n = rows.len();
        (
            rows.iter()
                .flat_map(|r| r.chars().map(|c| c == '#'))
                .collect(),
            n,
        )
    }

    #[test]
    fn labels_in_raster_order_with_4_connectivity() {
        // The diagonal does not connect; the U shape is numbered by its first (top) pixel.
        let (m, n) = grid(&["#..#", ".#.#", "...#", "###."]);
        let (l, count) = label_4(&m, n);
        assert_eq!(count, 4);
        assert_eq!(&l[0..4], &[1, 0, 0, 2]);
        assert_eq!(l[5], 3);
        assert_eq!(&l[12..15], &[4, 4, 4]);
    }

    #[test]
    fn fill_holes_keeps_border_background() {
        let (m, n) = grid(&["#####", "#...#", "#.#.#", "#...#", "####."]);
        let f = fill_holes(&m, n);
        assert!(f[6] && f[12]); // inside filled
        assert!(!f[24]); // corner touching the border stays background
    }

    #[test]
    fn closing_bridges_one_pixel_gaps() {
        // A thick bar with a one-pixel gap: the middle row gets bridged (cross structure).
        let (m, n) = grid(&[
            "........", "........", "..##.##.", "..##.##.", "..##.##.", "........", "........",
            "........",
        ]);
        let c = closing(&m, n, 1);
        assert!(c[3 * n + 4]);
        assert!(!c[2 * n + 4]);
    }

    #[test]
    fn axis_of_a_symmetric_mask() {
        let n = 64;
        let mut m = vec![false; n * n];
        // two blobs mirrored about y = 30 (axis2 = 60), plus one on the axis
        for y in 10..20 {
            for x in 5..15 {
                m[y * n + x] = true;
                m[(60 - y) * n + x] = true;
            }
        }
        let (a, s) = find_axis2(&m, n);
        assert_eq!(a, 60);
        assert_eq!(s, 1.0);
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    /// 40 x 40: piece 1 a rectangle (10..30, 10..20), piece 2 an L.
    fn shapes() -> Pieces {
        let n = 40usize;
        let mut labels = vec![0u16; n * n];
        for y in 10..20 {
            for x in 10..30 {
                labels[y * n + x] = 1;
            }
        }
        for y in 24..38 {
            for x in 4..8 {
                labels[y * n + x] = 2;
            }
        }
        for y in 34..38 {
            for x in 4..20 {
                labels[y * n + x] = 2;
            }
        }
        let piece = |id, bbox: [u32; 4], area| Piece {
            id,
            bbox,
            area,
            mirror: Mirror::None,
            mirror_share: 0.0,
            materials: [1.0, 0.0, 0.0, 0.0],
        };
        Pieces {
            size: n as u32,
            source: MaskSource::MaskLayer(0),
            axis2: n as u32,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: vec![
                piece(1, [10, 10, 30, 20], 200),
                piece(2, [4, 24, 20, 38], 104),
            ],
            labels,
            materials: vec![0; n * n],
        }
    }

    #[test]
    fn the_outline_goes_once_round_the_edge() {
        let p = shapes();
        for id in [1u16, 2] {
            let o = p.outline(id);
            let n = p.size as usize;
            let boundary: std::collections::HashSet<(i64, i64)> = (0..n * n)
                .filter(|&i| p.labels[i] == id)
                .map(|i| ((i % n) as i64, (i / n) as i64))
                .filter(|&(x, y)| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                        let (a, b) = (x + dx, y + dy);
                        a < 0 || b < 0 || p.piece_at(a as u32, b as u32) != Some(id)
                    })
                })
                .collect();
            let traced: std::collections::HashSet<(i64, i64)> =
                o.iter().map(|q| (q[0] as i64, q[1] as i64)).collect();
            assert_eq!(traced, boundary, "piece {id}");
            // Each step to a neighbour, and back to the start at the end.
            for w in o
                .windows(2)
                .chain(std::iter::once(&[o[o.len() - 1], o[0]][..]))
            {
                assert!((w[0][0] - w[1][0]).abs() <= 1.0 && (w[0][1] - w[1][1]).abs() <= 1.0);
            }
        }
        assert_eq!(p.outline(1).len(), 2 * 20 + 2 * 10 - 4);
    }

    #[test]
    fn a_line_along_the_edge_between_two_points() {
        let p = shapes();
        // Along the top edge, from left to right.
        let (line, closed) = p
            .edge_line(1, Some(([10.0, 9.0], [30.0, 9.0])), false, 0.0, 4.0)
            .unwrap();
        assert!(!closed);
        assert!(line.iter().all(|q| (q[1] - 10.5).abs() < 0.6), "{line:?}");
        assert!((line[0][0] - 10.5).abs() < 0.6 && (line.last().unwrap()[0] - 29.5).abs() < 0.6);
        // Inside it by 3 texels.
        let (line, _) = p
            .edge_line(1, Some(([10.0, 9.0], [30.0, 9.0])), false, 3.0, 4.0)
            .unwrap();
        let mid = line[line.len() / 2];
        assert!((mid[1] - 13.5).abs() < 0.6, "{mid:?}");
        // The longer way round goes by the bottom.
        let (long, _) = p
            .edge_line(1, Some(([10.0, 9.0], [30.0, 9.0])), true, 0.0, 4.0)
            .unwrap();
        assert!(long.iter().any(|q| q[1] > 18.0));
        // All round: closed.
        let (all, closed) = p.edge_line(1, None, false, 0.0, 4.0).unwrap();
        assert!(closed && all.len() >= 14);
        assert!(p.edge_line(9, None, false, 0.0, 4.0).is_none());
    }
}
