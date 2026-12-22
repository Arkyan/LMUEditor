//! Export of a livery as the game reads it: `customskin.tga` (the design) and
//! `customskin_region.tga` (its materials), 24-bit, uncompressed, bottom-up, byte for byte
//! the layout Pillow writes for the skill; and sending them to the game's `UserData\Liveries`,
//! where the active livery sits at the root.

use serde::{Deserialize, Serialize};

use std::io::Write;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::cache::LayerCache;
use crate::compose::{Frozen, is_full_size, is_guide};
use crate::pieces::{Material, Pieces};
use crate::psd::PsdError;

pub const SKIN_FILE: &str = "customskin.tga";
pub const REGION_FILE: &str = "customskin_region.tga";

/// Folder of the game's Liveries where a livery found there is put aside before it is
/// replaced (as the skill does: the user may have an older livery there).
pub const BACKUP_DIR: &str = "ancienne_livree";

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Psd(#[from] PsdError),
    #[error("not exported yet: {0} is missing")]
    Missing(PathBuf),
    #[error("game folder not found: {0}")]
    NoGameFolder(PathBuf),
}

/// What LMUEditor last put in the game's Liveries folder: the files' fingerprints, so a
/// livery it sent itself is replaced without being put aside again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub skin: String,
    pub region: String,
    /// The livery's name and folder in the library.
    pub name: String,
    pub livery: PathBuf,
    /// RFC 3339 with the local offset.
    pub at: String,
}

/// What a send did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReport {
    pub target: PathBuf,
    /// Where the livery that was in the game was put aside, if one was.
    pub backup: Option<PathBuf>,
    pub sent: Sent,
}

/// FNV-1a 64 of a file, in hex.
pub fn fingerprint(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(path)?);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    Ok(format!("{h:016x}"))
}

fn fingerprint_if_present(path: &Path) -> std::io::Result<Option<String>> {
    match fingerprint(path) {
        Ok(h) => Ok(Some(h)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Copies the exported livery of `livery_dir` to the root of the game's Liveries folder,
/// where the game reads the active livery. A livery already there that LMUEditor did not
/// send (`last`) is first moved to `ancienne_livree\<date>\`. The folder is created if the
/// game's `UserData` exists (the game makes it with the first custom livery).
pub fn send_to_game(
    livery_dir: &Path,
    name: &str,
    game_dir: &Path,
    last: Option<&Sent>,
) -> Result<SendReport, ExportError> {
    let src = [livery_dir.join(SKIN_FILE), livery_dir.join(REGION_FILE)];
    for p in &src {
        if !p.is_file() {
            return Err(ExportError::Missing(p.clone()));
        }
    }
    if !game_dir.is_dir() {
        match game_dir.parent() {
            Some(parent) if parent.is_dir() => std::fs::create_dir(game_dir)?,
            _ => return Err(ExportError::NoGameFolder(game_dir.to_path_buf())),
        }
    }
    let new = [fingerprint(&src[0])?, fingerprint(&src[1])?];
    let dst = [game_dir.join(SKIN_FILE), game_dir.join(REGION_FILE)];
    let old = [
        fingerprint_if_present(&dst[0])?,
        fingerprint_if_present(&dst[1])?,
    ];
    let present = old.iter().any(Option::is_some);
    let same =
        old[0].as_deref() == Some(new[0].as_str()) && old[1].as_deref() == Some(new[1].as_str());
    let ours = last.is_some_and(|s| {
        old[0].as_deref() == Some(s.skin.as_str()) && old[1].as_deref() == Some(s.region.as_str())
    });
    let mut backup = None;
    if present && !same && !ours {
        let stamp = jiff::ZonedDateTime::now()
            .strftime("%Y-%m-%d %H-%M-%S")
            .to_string();
        let dir = game_dir.join(BACKUP_DIR).join(stamp);
        std::fs::create_dir_all(&dir)?;
        for (d, o) in dst.iter().zip(&old) {
            if o.is_some() {
                std::fs::rename(d, dir.join(d.file_name().unwrap_or_default()))?;
            }
        }
        backup = Some(dir);
    }
    // Through a temporary file: the game, watching the folder, never reads half a texture.
    for (s, d) in src.iter().zip(&dst) {
        let tmp = d.with_extension("tga.tmp");
        std::fs::copy(s, &tmp)?;
        std::fs::rename(&tmp, d)?;
    }
    Ok(SendReport {
        target: game_dir.to_path_buf(),
        backup,
        sent: Sent {
            skin: new[0].clone(),
            region: new[1].clone(),
            name: name.to_owned(),
            livery: livery_dir.to_path_buf(),
            at: crate::pins::now(),
        },
    })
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

/// What a livery layer writes in the region map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionUse {
    pub material: Material,
    /// Chosen for the layer: it wins over the template's carbon. Otherwise (a logo's
    /// sticker) the carbon stays.
    pub overrides: bool,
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
/// - a layer given a material (paint over a carbon piece, chrome...) sets it, last;
/// - from the template, carbon stays carbon (the skill: "carbon always wins").
pub fn region_map(
    frozen: &Frozen,
    cache: &LayerCache,
    pieces: &Pieces,
    base_materials: Option<&[u8]>,
    default_visible: &[bool],
    uses: &[Option<RegionUse>],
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
    // A layer's material where it draws: stickers before the template's carbon (which wins
    // over them, as in the skill), a material chosen for the layer after it (it wins).
    let paint = |m: &mut Vec<u8>, explicit: bool| {
        for (r, u) in frozen.edits().iter().zip(uses) {
            let Some(RegionUse {
                material,
                overrides,
            }) = u
            else {
                continue;
            };
            if *overrides != explicit {
                continue;
            }
            let Some([x0, y0, x1, y1]) = r.bbox(frozen.size) else {
                continue;
            };
            let v = *material as u8;
            m.par_chunks_mut(size)
                .enumerate()
                .skip(y0 as usize)
                .take((y1 - y0) as usize)
                .for_each(|(y, row)| {
                    for x in x0..x1 {
                        if r.alpha_at(x, y as u32, &pieces.labels, frozen.size) > 60 {
                            row[x as usize] = v;
                        }
                    }
                });
        }
    };
    paint(&mut m, false);
    if base_materials.is_none() {
        m.par_iter_mut()
            .zip(&pieces.materials)
            .filter(|(_, t)| **t == Material::Carbon as u8)
            .for_each(|(v, _)| *v = Material::Carbon as u8);
    }
    paint(&mut m, true);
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
    uses: &[Option<RegionUse>],
) -> Result<(PathBuf, PathBuf), ExportError> {
    std::fs::create_dir_all(dir)?;
    let size = frozen.size;
    let (skin_path, region_path) = (dir.join(SKIN_FILE), dir.join(REGION_FILE));
    // The texture and the region map side by side, each written as soon as it is made.
    let (skin, region) = rayon::join(
        || write_tga(&skin_path, size, &frozen.export_rgb(&cache.layers)),
        || -> Result<(), ExportError> {
            let materials =
                region_map(frozen, cache, pieces, base_materials, default_visible, uses)?;
            let region: Vec<u8> = materials
                .par_iter()
                .flat_map_iter(|&v| region_color(Material::from_u8(v)))
                .collect();
            Ok(write_tga(&region_path, size, &region)?)
        },
    );
    skin?;
    region?;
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
    fn sending_puts_aside_what_it_did_not_send() {
        let root = std::env::temp_dir().join(format!("lmueditor-send-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let livery = root.join("lib/Raccoon");
        std::fs::create_dir_all(&livery).unwrap();
        let game = root.join("Le Mans Ultimate/UserData/Liveries");
        // Not exported yet.
        assert!(matches!(
            send_to_game(&livery, "Raccoon", &game, None),
            Err(ExportError::Missing(_))
        ));
        std::fs::write(livery.join(SKIN_FILE), b"skin v1").unwrap();
        std::fs::write(livery.join(REGION_FILE), b"region v1").unwrap();
        // No game there.
        assert!(matches!(
            send_to_game(&livery, "Raccoon", &game, None),
            Err(ExportError::NoGameFolder(_))
        ));
        // The game's UserData without Liveries yet: the folder is made.
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        let first = send_to_game(&livery, "Raccoon", &game, None).unwrap();
        assert!(first.backup.is_none());
        assert_eq!(std::fs::read(game.join(SKIN_FILE)).unwrap(), b"skin v1");
        assert_eq!(
            first.sent.skin,
            fingerprint(&livery.join(SKIN_FILE)).unwrap()
        );

        // A new version over the one LMUEditor sent: replaced, nothing put aside.
        std::fs::write(livery.join(SKIN_FILE), b"skin v2").unwrap();
        let second = send_to_game(&livery, "Raccoon", &game, Some(&first.sent)).unwrap();
        assert!(second.backup.is_none());
        assert_eq!(std::fs::read(game.join(SKIN_FILE)).unwrap(), b"skin v2");

        // A livery LMUEditor did not send (the user's own): put aside first.
        std::fs::write(game.join(SKIN_FILE), b"their skin").unwrap();
        std::fs::write(game.join(REGION_FILE), b"their region").unwrap();
        let third = send_to_game(&livery, "Raccoon", &game, Some(&second.sent)).unwrap();
        let kept = third.backup.expect("the previous livery put aside");
        assert!(kept.starts_with(game.join(BACKUP_DIR)));
        assert_eq!(std::fs::read(kept.join(SKIN_FILE)).unwrap(), b"their skin");
        assert_eq!(
            std::fs::read(kept.join(REGION_FILE)).unwrap(),
            b"their region"
        );
        assert_eq!(std::fs::read(game.join(REGION_FILE)).unwrap(), b"region v1");
        // Sent again as it is: identical, nothing put aside even without a record.
        assert!(
            send_to_game(&livery, "Raccoon", &game, None)
                .unwrap()
                .backup
                .is_none()
        );
        // No temporary file left behind.
        let names: Vec<String> = std::fs::read_dir(&game)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
        std::fs::remove_dir_all(&root).unwrap();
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
