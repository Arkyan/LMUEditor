//! A livery: the `customskin.tga` painted for a car (any TGA / PNG / JPEG / BMP works) and,
//! when it sits next to it, its region map `customskin_region.tga` (black = paint, red = carbon,
//! green = other material, blue = sticker). Liveries are only read, never written.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::pieces::Material;
use crate::psd::RgbaImage;

#[derive(Debug, thiserror::Error)]
pub enum LiveryError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unreadable image: {0}")]
    Image(String),
}

/// A livery scaled to the template's texture size.
#[derive(Debug, Clone)]
pub struct Livery {
    pub path: PathBuf,
    /// RGBA, `size` × `size`.
    pub image: RgbaImage,
    /// Region map next to the livery, as `Material as u8` per pixel.
    pub materials: Option<Vec<u8>>,
    pub region_path: Option<PathBuf>,
    /// Size of the file on disk before scaling.
    pub source_size: (u32, u32),
}

/// Modification times of the livery and its region map: a change means "reload".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp(Option<SystemTime>, Option<SystemTime>);

/// File extensions accepted as a livery.
pub const EXTENSIONS: &[&str] = &["tga", "png", "jpg", "jpeg", "bmp"];

pub fn is_livery_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Only a PNG is taken as partly transparent (it then shows the template through). The alpha
/// channel of a TGA is not an opacity for the game, so those files are drawn opaque.
fn keeps_alpha(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
}

/// `customskin.tga` -> `customskin_region.tga`, if that file exists.
pub fn region_path(livery: &Path) -> Option<PathBuf> {
    let stem = livery.file_stem()?.to_string_lossy();
    let ext = livery.extension()?.to_string_lossy();
    if stem.to_lowercase().ends_with("_region") {
        return None;
    }
    let p = livery.with_file_name(format!("{stem}_region.{ext}"));
    p.is_file().then_some(p)
}

pub fn stamp(livery: &Path) -> Stamp {
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    Stamp(
        modified(livery),
        region_path(livery).and_then(|p| modified(&p)),
    )
}

fn read(
    path: &Path,
    size: u32,
    filter: image::imageops::FilterType,
) -> Result<(image::RgbaImage, (u32, u32)), LiveryError> {
    let img = image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()
        .map_err(|e| LiveryError::Image(e.to_string()))?
        .into_rgba8();
    let source = img.dimensions();
    let img = if source == (size, size) {
        img
    } else {
        image::imageops::resize(&img, size, size, filter)
    };
    Ok((img, source))
}

impl Livery {
    /// Loads a livery (and its region map if present), scaled to `size` × `size`.
    pub fn load(path: &Path, size: u32) -> Result<Self, LiveryError> {
        let (mut img, source_size) = read(path, size, image::imageops::FilterType::Triangle)?;
        if !keeps_alpha(path) {
            img.pixels_mut().for_each(|p| p.0[3] = 255);
        }
        let region_path = region_path(path);
        let materials = match &region_path {
            // Nearest: a region map must keep its pure colours when scaled.
            Some(p) => Some(
                read(p, size, image::imageops::FilterType::Nearest)?
                    .0
                    .pixels()
                    .map(|p| classify(p.0) as u8)
                    .collect(),
            ),
            None => None,
        };
        Ok(Livery {
            path: path.to_path_buf(),
            image: RgbaImage {
                width: size,
                height: size,
                pixels: img.into_raw(),
            },
            materials,
            region_path,
            source_size,
        })
    }
}

/// Material of a region-map pixel: the dominant channel, black = paint.
fn classify([r, g, b, _]: [u8; 4]) -> Material {
    let max = r.max(g).max(b);
    if max < 96 {
        Material::Paint
    } else if r == max {
        Material::Carbon
    } else if g == max {
        Material::Other
    } else {
        Material::Sticker
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_colours() {
        assert_eq!(classify([0, 0, 0, 255]), Material::Paint);
        assert_eq!(classify([255, 0, 0, 255]), Material::Carbon);
        assert_eq!(classify([0, 255, 0, 255]), Material::Other);
        assert_eq!(classify([0, 0, 255, 255]), Material::Sticker);
        assert_eq!(classify([40, 40, 40, 255]), Material::Paint);
    }

    #[test]
    fn loads_scales_and_finds_the_region_map() {
        let dir = std::env::temp_dir().join(format!("lmueditor-livery-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let skin = dir.join("customskin.tga");
        // 2 x 2 livery: red, green / blue, white; region: carbon on the top-left only.
        let img =
            image::RgbImage::from_raw(2, 2, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255])
                .unwrap();
        img.save(&skin).unwrap();
        assert!(region_path(&skin).is_none());
        let l = Livery::load(&skin, 4).unwrap();
        assert_eq!((l.image.width, l.source_size), (4, (2, 2)));
        assert!(l.materials.is_none());
        // Orientation: the first row of the file is the top of the texture.
        assert_eq!(&l.image.pixels[..4], &[255, 0, 0, 255]);
        assert_eq!(
            &l.image.pixels[l.image.pixels.len() - 4..],
            &[255, 255, 255, 255]
        );

        let region =
            image::RgbImage::from_raw(2, 2, vec![255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255]).unwrap();
        region.save(dir.join("customskin_region.tga")).unwrap();
        let before = stamp(&skin);
        let l = Livery::load(&skin, 4).unwrap();
        let m = l.materials.unwrap();
        assert_eq!(m[0], Material::Carbon as u8);
        assert_eq!(m[3], Material::Paint as u8);
        assert_eq!(m[15], Material::Sticker as u8);
        assert_eq!(before, stamp(&skin));
        assert!(is_livery_file(&skin) && !is_livery_file(Path::new("a.psd")));
        // The alpha channel of a TGA is ignored, a PNG's is kept.
        let rgba = image::RgbaImage::from_raw(1, 1, vec![9, 8, 7, 0]).unwrap();
        rgba.save(dir.join("alpha.tga")).unwrap();
        rgba.save(dir.join("alpha.png")).unwrap();
        let tga = Livery::load(&dir.join("alpha.tga"), 1).unwrap();
        assert_eq!(tga.image.pixels, [9, 8, 7, 255]);
        let png = Livery::load(&dir.join("alpha.png"), 1).unwrap();
        assert_eq!(png.image.pixels, [9, 8, 7, 0]);
        // A region map is not itself a livery with a region map.
        assert!(region_path(&dir.join("customskin_region.tga")).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
