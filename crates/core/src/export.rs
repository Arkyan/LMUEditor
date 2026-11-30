//! Export of a livery as the game reads it: `customskin.tga` (the design) and
//! `customskin_region.tga` (its materials), 24-bit, uncompressed, bottom-up, byte for byte
//! the layout Pillow writes for the skill.

use std::io::Write;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::cache::LayerCache;
use crate::compose::{Frozen, is_full_size, is_guide};
use crate::edit::Raster;
use crate::pieces::{Material, Pieces};
use crate::psd::PsdError;

pub const SKIN_FILE: &str = "customskin.tga";
pub const REGION_FILE: &str = "customskin_region.tga";

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Psd(#[from] PsdError),
}

/// Writes an RGB image as an uncompressed 24-bit TGA (bottom-left origin, TGA 2.0 footer).
pub fn write_tga(path: &Path, size: u32, rgb: &[u8]) -> std::io::Result<()> {
    let n = size as usize;
    assert_eq!(rgb.len(), n * n * 3);
    let mut header = [0u8; 18];
    header[2] = 2; // uncompressed true colour
    header[12..14].copy_from_slice(&(size as u16).to_le_bytes());
    header[14..16].copy_from_slice(&(size as u16).to_le_bytes());
    header[16] = 24;
    // Rows bottom to top, BGR.
    let mut data = vec![0u8; n * n * 3];
    data.par_chunks_mut(n * 3)
        .enumerate()
        .for_each(|(row, out)| {
            let src = &rgb[(n - 1 - row) * n * 3..][..n * 3];
            for (o, s) in out
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<3>().0)
            {
                *o = [s[2], s[1], s[0]];
            }
        });
    let tmp = path.with_extension("tga.tmp");
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        f.write_all(&header)?;
        f.write_all(&data)?;
        f.write_all(&[0u8; 8])?;
        f.write_all(b"TRUEVISION-XFILE.\0")?;
        f.flush()?;
    }
    std::fs::rename(tmp, path)
}

/// Colour of a material in the region map.
pub fn region_color(m: Material) -> [u8; 3] {
    match m {
        Material::Paint => [0, 0, 0],
        Material::Carbon => [255, 0, 0],
        Material::Other => [0, 255, 0],
        Material::Sticker => [0, 0, 255],
    }
}

/// Grows a mask by `r` texels in every direction (a square, like Pillow's MaxFilter).
fn dilate(mask: &mut [bool], size: usize, r: usize) {
    let mut tmp = vec![false; mask.len()];
    tmp.par_chunks_mut(size).enumerate().for_each(|(y, row)| {
        let src = &mask[y * size..][..size];
        for x in 0..size {
            row[x] = src[x.saturating_sub(r)..(x + r + 1).min(size)]
                .iter()
                .any(|&v| v);
        }
    });
    mask.par_chunks_mut(size).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            *v = (y.saturating_sub(r)..(y + r + 1).min(size)).any(|yy| tmp[yy * size + x]);
        }
    });
}

/// The livery's material map, as `Material as u8` per texel:
/// - the base image's own region map when it has one, else the template's materials;
/// - template stickers the livery hides lose their material (as the skill's `exclude`);
/// - the livery's logos and lettering (alpha > 60) are sticker;
/// - from the template, carbon stays carbon (the skill: "carbon always wins").
pub fn region_map(
    frozen: &Frozen,
    cache: &LayerCache,
    pieces: &Pieces,
    base_materials: Option<&[u8]>,
    default_visible: &[bool],
    sticker: &[bool],
) -> Result<Vec<u8>, ExportError> {
    let size = frozen.size as usize;
    let mut m = base_materials.unwrap_or(&pieces.materials).to_vec();
    if base_materials.is_none() {
        let mut cleared = vec![false; size * size];
        let mut any = false;
        for (i, l) in cache.layers.iter().enumerate() {
            let hidden_by_livery = default_visible.get(i).copied().unwrap_or(false)
                && !frozen.visible[i]
                && !is_guide(l)
                && !is_full_size(l, frozen.size);
            if !hidden_by_livery {
                continue;
            }
            let Some(img) = cache.layer_image(i)? else {
                continue;
            };
            let [x0, y0, ..] = l.bbox;
            for (k, p) in img.pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (
                    x0 + (k as u32 % img.width) as i32,
                    y0 + (k as u32 / img.width) as i32,
                );
                if p[3] > 0 && x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                    cleared[y as usize * size + x as usize] = true;
                    any = true;
                }
            }
        }
        if any {
            dilate(&mut cleared, size, 3);
            m.par_iter_mut()
                .zip(&cleared)
                .filter(|(_, c)| **c)
                .for_each(|(v, _)| *v = Material::Paint as u8);
        }
    }
    for (r, _) in frozen.edits().iter().zip(sticker).filter(|(_, s)| **s) {
        let Raster::Pixels {
            x0,
            y0,
            w,
            h,
            pixels,
        } = r.as_ref()
        else {
            continue;
        };
        for dy in 0..*h as i32 {
            let y = y0 + dy;
            if y < 0 || y as usize >= size {
                continue;
            }
            for dx in 0..*w as i32 {
                let x = x0 + dx;
                if x < 0 || x as usize >= size {
                    continue;
                }
                if pixels[(dy as usize * *w as usize + dx as usize) * 4 + 3] > 60 {
                    m[y as usize * size + x as usize] = Material::Sticker as u8;
                }
            }
        }
    }
    if base_materials.is_none() {
        m.par_iter_mut()
            .zip(&pieces.materials)
            .filter(|(_, t)| **t == Material::Carbon as u8)
            .for_each(|(v, _)| *v = Material::Carbon as u8);
    }
    Ok(m)
}

/// Writes `customskin.tga` and `customskin_region.tga` into `dir`.
pub fn export(
    dir: &Path,
    frozen: &Frozen,
    cache: &LayerCache,
    pieces: &Pieces,
    base_materials: Option<&[u8]>,
    default_visible: &[bool],
    sticker: &[bool],
) -> Result<(PathBuf, PathBuf), ExportError> {
    std::fs::create_dir_all(dir)?;
    let size = frozen.size;
    let rgb = frozen.export_rgb(&cache.layers);
    let materials = region_map(
        frozen,
        cache,
        pieces,
        base_materials,
        default_visible,
        sticker,
    )?;
    let region: Vec<u8> = materials
        .par_iter()
        .flat_map_iter(|&v| region_color(Material::from_u8(v)))
        .collect();
    let (skin_path, region_path) = (dir.join(SKIN_FILE), dir.join(REGION_FILE));
    write_tga(&skin_path, size, &rgb)?;
    write_tga(&region_path, size, &region)?;
    Ok((skin_path, region_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tga_layout_is_pillows() {
        let dir = std::env::temp_dir().join(format!("lmueditor-tga-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.tga");
        // 2 × 2: red, green / blue, white.
        let rgb = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        write_tga(&path, 2, &rgb).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 18 + 12 + 26);
        assert_eq!(
            &bytes[..18],
            &[0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 24, 0]
        );
        // Bottom row first, BGR.
        assert_eq!(&bytes[18..24], &[255, 0, 0, 255, 255, 255]);
        assert!(bytes.ends_with(b"TRUEVISION-XFILE.\0"));
        // Read back the right way up.
        let img = image::open(&path).unwrap().into_rgb8();
        assert_eq!(img.as_raw().as_slice(), &rgb);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dilation_is_a_square() {
        let mut m = vec![false; 49];
        m[24] = true;
        dilate(&mut m, 7, 1);
        let on: Vec<usize> = (0..49).filter(|&i| m[i]).collect();
        assert_eq!(on, [16, 17, 18, 23, 24, 25, 30, 31, 32]);
    }
}
