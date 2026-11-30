//! An opened template. The PSD is only ever read, never written.

use std::path::{Path, PathBuf};

use crate::cache::LayerCache;
use crate::psd::{LayerInfo, PsdError, PsdHeader, RgbaImage};

#[derive(Debug, Clone)]
pub struct Project {
    pub psd_path: PathBuf,
    pub header: PsdHeader,
    pub cache: LayerCache,
}

impl Project {
    /// Opens a template, decoding it into the layer cache the first time.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PsdError> {
        let path = path.as_ref();
        // Validate the header first: a wrong file is refused before any cache work.
        let header = PsdHeader::read(std::io::BufReader::new(std::fs::File::open(path)?))?;
        let cache = LayerCache::open(path)?;
        Ok(Project {
            psd_path: path.to_path_buf(),
            header,
            cache,
        })
    }

    pub fn layers(&self) -> &[LayerInfo] {
        &self.cache.layers
    }

    pub fn layer_image(&self, index: usize) -> Result<Option<RgbaImage>, PsdError> {
        self.cache.layer_image(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_rejects_bad_header_before_caching() {
        let dir = std::env::temp_dir().join(format!("lmueditor-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.psd");
        std::fs::write(&path, crate::psd::test_header(1, 64, 64, 16, 3)).unwrap();
        assert!(matches!(Project::open(&path), Err(PsdError::Depth(16))));
        assert!(!crate::cache::cache_dir(&path).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_missing_file_is_io_error() {
        assert!(matches!(
            Project::open("does/not/exist.psd"),
            Err(PsdError::Io(_))
        ));
    }
}
