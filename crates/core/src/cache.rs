//! Disk cache of decoded layers, so that a template reopens without decoding the PSD again.
//!
//! Layout: `<psd dir>/.lmucache/<psd file name>/` holding `manifest.json` (layer list and the
//! PSD's size and modification time) and one `NNN.zst` per layer with pixels (raw RGBA over the
//! layer's box, zstd-compressed). Any change to the PSD's size or date invalidates it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::psd::{LayerInfo, PsdError, PsdFile, PsdHeader, RgbaImage};

const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const ZSTD_LEVEL: i32 = 3;
/// Decoding threads when building the cache: a full-size layer needs ~130 MB while decoding.
const BUILD_THREADS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    size: u64,
    modified_ns: u128,
}

impl Stamp {
    fn of(psd: &Path) -> std::io::Result<Self> {
        let m = fs::metadata(psd)?;
        let modified_ns = m
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        Ok(Stamp {
            size: m.len(),
            modified_ns,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    psd: Stamp,
    header: PsdHeader,
    layers: Vec<LayerInfo>,
}

/// Layer list plus access to cached pixels.
#[derive(Debug, Clone)]
pub struct LayerCache {
    pub dir: PathBuf,
    pub header: PsdHeader,
    pub layers: Vec<LayerInfo>,
    /// True if the cache was already valid (no PSD decoding happened).
    pub reused: bool,
}

/// Cache directory for a PSD: next to it, except inside the game's folder (nothing is ever
/// written there in v0) or where it cannot be created: then under the local app data folder.
pub fn cache_dir(psd: &Path) -> PathBuf {
    let beside = beside_dir(psd);
    if !in_game_folder(psd) && fs::create_dir_all(&beside).is_ok() {
        return beside;
    }
    app_data_dir(psd)
}

/// True if the PSD's cache is complete and matches the PSD as it is now.
pub fn is_fresh(psd: &Path) -> bool {
    let Ok(stamp) = Stamp::of(psd) else {
        return false;
    };
    [beside_dir(psd), app_data_dir(psd)]
        .iter()
        .any(|d| read_manifest(d, &stamp).is_some())
}

fn beside_dir(psd: &Path) -> PathBuf {
    let name = psd.file_name().map(|n| n.to_owned()).unwrap_or_default();
    psd.parent()
        .unwrap_or(Path::new("."))
        .join(".lmucache")
        .join(name)
}

fn app_data_dir(psd: &Path) -> PathBuf {
    let name = psd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // FNV-1a of the full path: two PSDs with the same name in different folders stay apart.
    let full = psd.canonicalize().unwrap_or_else(|_| psd.to_path_buf());
    let hash = full
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("LMUEditor")
        .join("cache")
        .join(format!("{name}-{hash:016x}"))
}

/// Inside an installed game: some ancestor folder is "Le Mans Ultimate".
pub fn in_game_folder(path: &Path) -> bool {
    path.ancestors()
        .filter_map(Path::file_name)
        .any(|n| n.to_string_lossy().eq_ignore_ascii_case("Le Mans Ultimate"))
}

impl LayerCache {
    /// Opens the cache for `psd`, building it first if it is missing or stale.
    pub fn open(psd: &Path) -> Result<Self, PsdError> {
        let dir = cache_dir(psd);
        let stamp = Stamp::of(psd)?;
        if let Some(m) = read_manifest(&dir, &stamp) {
            tracing::info!(dir = %dir.display(), "layer cache reused");
            return Ok(LayerCache {
                dir,
                header: m.header,
                layers: m.layers,
                reused: true,
            });
        }
        let t0 = std::time::Instant::now();
        let bytes = fs::read(psd)?;
        let file = PsdFile::parse(&bytes)?;
        fs::create_dir_all(&dir)?;
        let _ = fs::remove_file(dir.join(MANIFEST)); // invalid until fully rebuilt
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(BUILD_THREADS)
            .build()
            .map_err(|e| PsdError::Io(std::io::Error::other(e)))?;
        pool.install(|| {
            file.layers
                .par_iter()
                .filter(|l| l.has_pixels)
                .try_for_each(|l| {
                    let img = file.decode_layer(&bytes, l.index)?.expect("has_pixels");
                    let z = zstd::encode_all(&img.pixels[..], ZSTD_LEVEL)?;
                    fs::write(layer_path(&dir, l.index), z)?;
                    Ok::<_, PsdError>(())
                })
        })?;
        let manifest = Manifest {
            format: FORMAT,
            psd: stamp,
            header: file.header,
            layers: file.layers,
        };
        let tmp = dir.join("manifest.json.tmp");
        fs::write(
            &tmp,
            serde_json::to_vec(&manifest).map_err(std::io::Error::other)?,
        )?;
        fs::rename(&tmp, dir.join(MANIFEST))?;
        tracing::info!(dir = %dir.display(), elapsed = ?t0.elapsed(), "layer cache built");
        Ok(LayerCache {
            dir,
            header: manifest.header,
            layers: manifest.layers,
            reused: false,
        })
    }

    /// Pixels of a layer over its bounding box, or `None` if it has none.
    pub fn layer_image(&self, index: usize) -> Result<Option<RgbaImage>, PsdError> {
        let l = &self.layers[index];
        if !l.has_pixels {
            return Ok(None);
        }
        let pixels = zstd::decode_all(&fs::read(layer_path(&self.dir, index))?[..])?;
        if pixels.len() != (l.width() * l.height() * 4) as usize {
            return Err(PsdError::Corrupt("cached layer has the wrong size"));
        }
        Ok(Some(RgbaImage {
            width: l.width(),
            height: l.height(),
            pixels,
        }))
    }
}

fn layer_path(dir: &Path, index: usize) -> PathBuf {
    dir.join(format!("{index:03}.zst"))
}

fn read_manifest(dir: &Path, stamp: &Stamp) -> Option<Manifest> {
    let m: Manifest = serde_json::from_slice(&fs::read(dir.join(MANIFEST)).ok()?).ok()?;
    let complete = m
        .layers
        .iter()
        .filter(|l| l.has_pixels)
        .all(|l| layer_path(dir, l.index).is_file());
    (m.format == FORMAT && &m.psd == stamp && complete).then_some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_caches_inside_the_game_folder() {
        let psd =
            Path::new("C:/Steam/steamapps/common/Le Mans Ultimate/Support/LiveryTemplates/T.psd");
        assert!(in_game_folder(psd));
        assert!(!cache_dir(psd).starts_with("C:/Steam"));
        assert!(!in_game_folder(Path::new("D:/work/LiveryTemplates/T.psd")));
    }

    #[test]
    fn same_name_in_two_folders_gets_two_app_data_dirs() {
        assert_ne!(
            app_data_dir(Path::new("C:/a/T.psd")),
            app_data_dir(Path::new("C:/b/T.psd"))
        );
    }
}
