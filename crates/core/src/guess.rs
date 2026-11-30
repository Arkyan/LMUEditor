//! Which car a livery image is for. A `customskin.tga` says nothing of its car, but where it is
//! painted follows the car's UV layout: its pieces are painted, the rest stays black (the
//! template's mask). That layout, reduced to a small grid (a silhouette), is compared with the
//! one of each template: from its pieces when it was opened once (cached with them), else from
//! the thumbnail Photoshop keeps in the PSD, read without decoding the file.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::game::TemplateEntry;
use crate::psd::RgbaImage;

/// Side of a silhouette, in cells.
pub const SIDE: usize = 64;
/// File of a template's silhouette, in its cache folder, written with its pieces.
pub const SILHOUETTE_FILE: &str = "silhouette.bin";
/// A texel this bright (any channel) or more is painted; below, it is the black around pieces.
const PAINTED: u8 = 24;
/// Least likeness for a guess.
const SURE: f32 = 0.55;
/// Candidates this close to the best are as likely: a guess only if they are the same car.
const CLOSE: f32 = 0.03;

/// Share of each cell of a `SIDE` × `SIDE` grid that is a piece (or painted), row by row.
pub type Silhouette = Vec<f32>;

/// The silhouette of a template's pieces, from their label map.
pub fn from_labels(labels: &[u16], size: u32) -> Silhouette {
    grid(size as usize, size as usize, |x, y| {
        labels[y * size as usize + x] != 0
    })
}

/// The silhouette of an image: where it is painted (not black).
pub fn from_image(width: u32, height: u32, rgba: &[u8]) -> Silhouette {
    let w = width as usize;
    grid(w, height as usize, |x, y| {
        let p = &rgba[(y * w + x) * 4..][..3];
        p.iter().any(|&c| c >= PAINTED)
    })
}

fn grid(w: usize, h: usize, on: impl Fn(usize, usize) -> bool + Sync) -> Silhouette {
    if w == 0 || h == 0 {
        return vec![0.0; SIDE * SIDE];
    }
    (0..SIDE * SIDE)
        .into_par_iter()
        .map(|cell| {
            let (cx, cy) = (cell % SIDE, cell / SIDE);
            let (x0, x1) = (cx * w / SIDE, ((cx + 1) * w / SIDE).max(cx * w / SIDE + 1));
            let (y0, y1) = (cy * h / SIDE, ((cy + 1) * h / SIDE).max(cy * h / SIDE + 1));
            // At most 8 × 8 samples a cell: enough for a share.
            let (sx, sy) = (((x1 - x0) / 8).max(1), ((y1 - y0) / 8).max(1));
            let (mut n, mut hit) = (0u32, 0u32);
            for y in (y0..y1.min(h)).step_by(sy) {
                for x in (x0..x1.min(w)).step_by(sx) {
                    n += 1;
                    hit += u32::from(on(x, y));
                }
            }
            hit as f32 / n.max(1) as f32
        })
        .collect()
}

/// How alike two silhouettes are: the correlation of their cells, -1 to 1 (0 when one of them
/// is the same everywhere).
pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len()) as f32;
    if n == 0.0 {
        return 0.0;
    }
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (dx, dy) = (x - ma, y - mb);
        ab += dx * dy;
        aa += dx * dx;
        bb += dy * dy;
    }
    if aa <= 1e-9 || bb <= 1e-9 {
        return 0.0;
    }
    ab / (aa * bb).sqrt()
}

pub fn write_silhouette(dir: &Path, s: &Silhouette) -> std::io::Result<()> {
    let bytes: Vec<u8> = s.iter().map(|v| (v * 255.0).round() as u8).collect();
    std::fs::write(dir.join(SILHOUETTE_FILE), bytes)
}

fn read_silhouette(dir: &Path) -> Option<Silhouette> {
    let bytes = std::fs::read(dir.join(SILHOUETTE_FILE)).ok()?;
    (bytes.len() == SIDE * SIDE).then(|| bytes.iter().map(|&b| b as f32 / 255.0).collect())
}

/// The thumbnail Photoshop keeps in a PSD's image resources (1036, or 1033 in old files), read
/// without the rest of the file.
pub fn psd_thumbnail(path: &Path) -> Option<image::RgbaImage> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 26];
    f.read_exact(&mut header).ok()?;
    if &header[..4] != b"8BPS" {
        return None;
    }
    let mut len = [0u8; 4];
    f.read_exact(&mut len).ok()?;
    f.seek(SeekFrom::Current(u32::from_be_bytes(len) as i64))
        .ok()?;
    f.read_exact(&mut len).ok()?;
    let size = u32::from_be_bytes(len) as usize;
    // Image resources are small (thumbnail, colour profile, metadata): anything bigger is odd.
    if size > 64 << 20 {
        return None;
    }
    let mut block = vec![0u8; size];
    f.read_exact(&mut block).ok()?;
    let (data, old) = resource(&block, 1036)
        .map(|d| (d, false))
        .or_else(|| resource(&block, 1033).map(|d| (d, true)))?;
    // 28 bytes of description (format 1 = JPEG), then the JPEG.
    if data.len() <= 28 || u32::from_be_bytes(data[..4].try_into().ok()?) != 1 {
        return None;
    }
    let mut img = image::load_from_memory_with_format(&data[28..], image::ImageFormat::Jpeg)
        .ok()?
        .into_rgba8();
    if old {
        // Photoshop 4 stored it as BGR.
        img.pixels_mut().for_each(|p| p.0.swap(0, 2));
    }
    Some(img)
}

/// Data of an image resource: `8BIM`, id, padded Pascal name, size, data padded to even.
fn resource(block: &[u8], id: u16) -> Option<&[u8]> {
    let mut p = 0;
    while p + 12 <= block.len() {
        if &block[p..p + 4] != b"8BIM" {
            return None;
        }
        let rid = u16::from_be_bytes([block[p + 4], block[p + 5]]);
        let name_len = block[p + 6] as usize;
        let name = (1 + name_len).next_multiple_of(2);
        let q = p + 6 + name;
        let size = u32::from_be_bytes(block.get(q..q + 4)?.try_into().ok()?) as usize;
        let data = block.get(q + 4..q + 4 + size)?;
        if rid == id {
            return Some(data);
        }
        p = q + 4 + size.next_multiple_of(2);
    }
    None
}

/// The silhouette of a template: from its cached pieces, else from its thumbnail.
pub fn template_silhouette(psd: &Path) -> Option<Silhouette> {
    if let Some(s) = read_silhouette(&crate::cache::cache_dir(psd)) {
        return Some(s);
    }
    let t = psd_thumbnail(psd)?;
    Some(from_image(t.width(), t.height(), t.as_raw()))
}

/// The template a livery image is most likely for, when one stands out (or the best ones are
/// variants of the same car: the first of them, the likeliest). Its likeness comes with it.
pub fn guess(livery: &RgbaImage, templates: &[PathBuf]) -> Option<(PathBuf, f32)> {
    let s = from_image(livery.width, livery.height, &livery.pixels);
    let scored: Vec<(PathBuf, f32)> = templates
        .par_iter()
        .filter_map(|t| Some((t.clone(), likeness(&s, &template_silhouette(t)?))))
        .collect();
    pick(scored)
}

fn pick(mut scored: Vec<(PathBuf, f32)>) -> Option<(PathBuf, f32)> {
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (best, score) = scored.first()?.clone();
    if score < SURE {
        return None;
    }
    let car = |p: &Path| TemplateEntry::from_path(p.to_path_buf(), 0).name;
    let name = car(&best);
    scored
        .iter()
        .take_while(|(_, s)| *s >= score - CLOSE)
        .all(|(p, _)| car(p) == name)
        .then_some((best, score))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 256 × 256 image painted inside these rectangles, black elsewhere.
    fn painted(rects: &[[usize; 4]]) -> RgbaImage {
        let n = 256;
        let mut pixels = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let on = rects
                    .iter()
                    .any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
                let c = if on {
                    [200, 40, 40, 255]
                } else {
                    [0, 0, 0, 255]
                };
                pixels[(y * n + x) * 4..][..4].copy_from_slice(&c);
            }
        }
        RgbaImage {
            width: n as u32,
            height: n as u32,
            pixels,
        }
    }

    /// A minimal PSD whose image resources hold this thumbnail (as 1036, a JPEG).
    fn psd_with_thumbnail(path: &Path, thumb: &image::RgbImage) {
        let mut jpeg = Vec::new();
        thumb
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        let mut res = Vec::new();
        // Another resource first, with a name, to walk past.
        res.extend_from_slice(b"8BIM");
        res.extend_from_slice(&1005u16.to_be_bytes());
        res.extend_from_slice(&[3, b'a', b'b', b'c']);
        res.extend_from_slice(&3u32.to_be_bytes());
        res.extend_from_slice(&[1, 2, 3, 0]);
        let mut data = Vec::new();
        data.extend_from_slice(&1u32.to_be_bytes());
        data.extend_from_slice(&[0u8; 24]);
        data.extend_from_slice(&jpeg);
        res.extend_from_slice(b"8BIM");
        res.extend_from_slice(&1036u16.to_be_bytes());
        res.extend_from_slice(&[0, 0]);
        res.extend_from_slice(&(data.len() as u32).to_be_bytes());
        res.extend_from_slice(&data);
        if data.len() % 2 == 1 {
            res.push(0);
        }
        let mut psd = Vec::new();
        psd.extend_from_slice(b"8BPS");
        psd.extend_from_slice(&1u16.to_be_bytes());
        psd.extend_from_slice(&[0u8; 6]);
        psd.extend_from_slice(&3u16.to_be_bytes());
        psd.extend_from_slice(&4096u32.to_be_bytes());
        psd.extend_from_slice(&4096u32.to_be_bytes());
        psd.extend_from_slice(&8u16.to_be_bytes());
        psd.extend_from_slice(&3u16.to_be_bytes());
        psd.extend_from_slice(&0u32.to_be_bytes()); // colour mode data
        psd.extend_from_slice(&(res.len() as u32).to_be_bytes());
        psd.extend_from_slice(&res);
        std::fs::write(path, psd).unwrap();
    }

    fn thumbnail(rects: &[[usize; 4]]) -> image::RgbImage {
        let img = painted(rects);
        let rgb: Vec<u8> = img
            .pixels
            .chunks(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let full = image::RgbImage::from_raw(256, 256, rgb).unwrap();
        image::imageops::resize(&full, 160, 160, image::imageops::FilterType::Triangle)
    }

    #[test]
    fn silhouettes_and_likeness() {
        let a = painted(&[[10, 10, 120, 100], [140, 30, 250, 200]]);
        let sa = from_image(a.width, a.height, &a.pixels);
        assert_eq!(sa.len(), SIDE * SIDE);
        assert!((likeness(&sa, &sa) - 1.0).abs() < 1e-4);
        let b = painted(&[[0, 150, 256, 256]]);
        let sb = from_image(b.width, b.height, &b.pixels);
        assert!(likeness(&sa, &sb) < 0.2);
        // Labels give the same silhouette as an image painted on the pieces.
        let labels: Vec<u16> = a.pixels.chunks(4).map(|p| u16::from(p[0] > 0)).collect();
        assert!(likeness(&from_labels(&labels, 256), &sa) > 0.99);
        // Uniform: no likeness.
        assert_eq!(likeness(&sa, &vec![1.0; SIDE * SIDE]), 0.0);
    }

    #[test]
    fn the_car_is_found_from_the_psd_thumbnails() {
        let dir = std::env::temp_dir().join(format!("lmueditor-guess-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bmw_layout = [[10, 10, 120, 100], [140, 30, 250, 200], [20, 140, 100, 240]];
        let corvette_layout = [[0, 0, 256, 60], [60, 90, 200, 250]];
        let bmw = dir.join("Template_GT3_BMWM4LMGT3_2025.psd");
        let bmw_old = dir.join("Template_GT3_BMWM4LMGT3.psd");
        let corvette = dir.join("Template_GT3_CorvetteZ06LMGT3.psd");
        psd_with_thumbnail(&bmw, &thumbnail(&bmw_layout));
        psd_with_thumbnail(&bmw_old, &thumbnail(&bmw_layout));
        psd_with_thumbnail(&corvette, &thumbnail(&corvette_layout));
        let not_psd = dir.join("Template_GT3_Broken.psd");
        std::fs::write(&not_psd, b"nope").unwrap();
        assert!(psd_thumbnail(&bmw).is_some());
        assert!(psd_thumbnail(&not_psd).is_none());

        let templates = vec![corvette.clone(), bmw.clone(), bmw_old.clone(), not_psd];
        // A livery painted on the BMW's pieces (with a logo of another colour on one).
        let mut livery = painted(&bmw_layout);
        for p in livery.pixels.chunks_mut(4).take(256 * 40) {
            if p[0] > 0 {
                p.copy_from_slice(&[240, 240, 240, 255]);
            }
        }
        let (found, score) = guess(&livery, &templates).expect("a guess");
        // Two variants of the BMW alike: one of them, the car is right.
        assert!(found == bmw || found == bmw_old, "{found:?}");
        assert!(score > 0.9);
        let livery = painted(&corvette_layout);
        assert_eq!(guess(&livery, &templates).unwrap().0, corvette);
        // Painted everywhere: nothing to go by.
        let livery = painted(&[[0, 0, 256, 256]]);
        assert!(guess(&livery, &templates).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_cars_alike_give_no_guess() {
        let p = |n: &str| PathBuf::from(n);
        assert!(
            pick(vec![
                (p("Template_GT3_BMWM4LMGT3.psd"), 0.80),
                (p("Template_GT3_CorvetteZ06LMGT3.psd"), 0.79),
            ])
            .is_none()
        );
        assert_eq!(
            pick(vec![
                (p("Template_GT3_BMWM4LMGT3.psd"), 0.80),
                (p("Template_GT3_CorvetteZ06LMGT3.psd"), 0.60),
            ])
            .unwrap()
            .0,
            p("Template_GT3_BMWM4LMGT3.psd")
        );
        assert!(pick(vec![(p("Template_GT3_BMWM4LMGT3.psd"), 0.3)]).is_none());
    }
}
