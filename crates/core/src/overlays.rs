//! Overlays drawn over the texture: wireframe, material map, piece outlines, and the highlight of
//! a selected piece. Shared by the viewer and (later) the MCP `render_region` tool.

use rayon::prelude::*;

use crate::cache::LayerCache;
use crate::compose::is_wire;
use crate::pieces::{Material, Pieces};
use crate::psd::PsdError;
use crate::pyramid::Pyramid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Overlay {
    Wire,
    Materials,
    Pieces,
}

/// Display colour of each material (paint is left clear).
pub fn material_color(m: Material) -> [u8; 4] {
    match m {
        Material::Paint => [0, 0, 0, 0],
        Material::Carbon => [235, 64, 52, 150],
        Material::Other => [64, 210, 120, 140],
        Material::Sticker => [70, 140, 255, 140],
    }
}

pub const OUTLINE: [u8; 4] = [90, 205, 255, 230];

/// The wireframe layer as lines on a transparent background (it is a "screen" layer: black
/// means nothing, so brightness becomes opacity).
/// Colour of the mesh lines on screen: seen on black, white and the usual livery colours.
pub const WIRE_COLOR: [u8; 3] = [0, 224, 255];

/// The template's mesh lines as an overlay, in [`WIRE_COLOR`] (the line's brightness becomes
/// its opacity). It is drawn over everything on screen and never goes into the texture.
pub fn wire(cache: &LayerCache, size: u32) -> Result<Option<Pyramid>, PsdError> {
    let Some(alpha) = wire_alpha(cache, size)? else {
        return Ok(None);
    };
    let mut out = vec![0u8; alpha.len() * 4];
    out.par_chunks_mut(4)
        .zip(alpha.par_iter())
        .for_each(|(d, a)| {
            if *a > 0 {
                d[..3].copy_from_slice(&WIRE_COLOR);
                d[3] = *a;
            }
        });
    Ok(Some(Pyramid::from_rgba(size, out)))
}

/// Opacity of the mesh lines, texel by texel (`size` × `size`): the paint bucket stops at them.
pub fn wire_alpha(cache: &LayerCache, size: u32) -> Result<Option<Vec<u8>>, PsdError> {
    let Some(l) = cache.layers.iter().find(|l| l.has_pixels && is_wire(l)) else {
        return Ok(None);
    };
    let Some(img) = cache.layer_image(l.index)? else {
        return Ok(None);
    };
    let n = size as usize;
    let mut out = vec![0u8; n * n];
    let [x0, y0, ..] = l.bbox;
    let w = img.width as usize;
    out.par_chunks_mut(n).enumerate().for_each(|(y, row)| {
        let sy = y as i64 - y0 as i64;
        if sy < 0 || sy >= img.height as i64 {
            return;
        }
        for (x, d) in row.iter_mut().enumerate() {
            let sx = x as i64 - x0 as i64;
            if sx < 0 || sx >= w as i64 {
                continue;
            }
            let s = &img.pixels[(sy as usize * w + sx as usize) * 4..][..4];
            *d = (s[0].max(s[1]).max(s[2]) as u32 * s[3] as u32 / 255) as u8;
        }
    });
    Ok(Some(out))
}

pub fn materials(pieces: &Pieces) -> Pyramid {
    materials_from(pieces, &pieces.materials)
}

/// Material overlay from a map of `Material as u8` (the template's, or a livery's region map),
/// on the pieces only: outside them nothing is on the car, and the template's carbon that spills
/// there would only mislead.
pub fn materials_from(pieces: &Pieces, map: &[u8]) -> Pyramid {
    let px: Vec<u8> = map
        .par_iter()
        .zip(&pieces.labels)
        .flat_map_iter(|(&m, &label)| {
            if label == 0 {
                return [0u8; 4];
            }
            let m = match m {
                1 => Material::Carbon,
                2 => Material::Other,
                3 => Material::Sticker,
                _ => Material::Paint,
            };
            material_color(m)
        })
        .collect();
    Pyramid::from_rgba(pieces.size, px)
}

/// One-pixel outline of every piece.
pub fn piece_outlines(pieces: &Pieces) -> Pyramid {
    let n = pieces.size as usize;
    let l = &pieces.labels;
    let mut out = vec![0u8; n * n * 4];
    out.par_chunks_mut(n * 4).enumerate().for_each(|(y, row)| {
        for x in 0..n {
            let v = l[y * n + x];
            if v == 0 {
                continue;
            }
            let edge = x == 0
                || y == 0
                || x + 1 == n
                || y + 1 == n
                || l[y * n + x - 1] != v
                || l[y * n + x + 1] != v
                || l[(y - 1) * n + x] != v
                || l[(y + 1) * n + x] != v;
            if edge {
                row[x * 4..x * 4 + 4].copy_from_slice(&OUTLINE);
            }
        }
    });
    Pyramid::from_lines(pieces.size, out)
}

/// RGBA over a piece's box: a light fill inside and a solid border.
pub fn highlight(
    pieces: &Pieces,
    id: u16,
    color: [u8; 3],
) -> Option<([u32; 4], u32, u32, Vec<u8>)> {
    let piece = pieces.piece(id)?;
    let [x0, y0, x1, y1] = piece.bbox;
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let n = pieces.size as usize;
    let l = &pieces.labels;
    let at = |x: i64, y: i64| -> bool {
        x >= 0 && y >= 0 && x < n as i64 && y < n as i64 && l[y as usize * n + x as usize] == id
    };
    let mut out = vec![0u8; w * h * 4];
    out.par_chunks_mut(w * 4).enumerate().for_each(|(r, row)| {
        let y = y0 as i64 + r as i64;
        for c in 0..w {
            let x = x0 as i64 + c as i64;
            if !at(x, y) {
                continue;
            }
            // Border two pixels wide so it stays visible when zoomed out.
            let edge = (-2..=2).any(|d: i64| !at(x + d, y) || !at(x, y + d));
            let a = if edge { 255 } else { 70 };
            row[c * 4..c * 4 + 4].copy_from_slice(&[color[0], color[1], color[2], a]);
        }
    });
    Some((piece.bbox, w as u32, h as u32, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::MaskSource;

    #[test]
    fn materials_show_on_the_pieces_only() {
        // 2 x 2: the left column is a piece, the right one outside; carbon everywhere.
        let pieces = Pieces {
            size: 2,
            source: MaskSource::MaskLayer(0),
            axis2: 1,
            axis_score: 0.0,
            region_layers: Vec::new(),
            pieces: Vec::new(),
            labels: vec![1, 0, 1, 0],
            materials: vec![Material::Carbon as u8; 4],
        };
        let p = materials(&pieces);
        let px = &p.levels[0];
        assert_eq!(&px[..4], &material_color(Material::Carbon));
        assert_eq!(&px[4..8], &[0, 0, 0, 0]);
        // A livery's own map: paint on the piece shows nothing either.
        let map = [Material::Paint as u8, 1, 1, 1];
        let p = materials_from(&pieces, &map);
        assert_eq!(&p.levels[0][..4], &[0, 0, 0, 0]);
        assert_eq!(&p.levels[0][8..12], &material_color(Material::Carbon));
        assert_eq!(&p.levels[0][12..16], &[0, 0, 0, 0]);
    }
}
