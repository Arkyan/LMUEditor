//! An opened template. The PSD is only ever read, never written.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use crate::psd::{PsdError, PsdHeader};

#[derive(Debug, Clone)]
pub struct Project {
    pub psd_path: PathBuf,
    pub header: PsdHeader,
}

impl Project {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PsdError> {
        let path = path.as_ref();
        let header = PsdHeader::read(BufReader::new(File::open(path)?))?;
        Ok(Project { psd_path: path.to_path_buf(), header })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_reads_header() {
        let dir = std::env::temp_dir().join(format!("lmueditor-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.psd");
        std::fs::write(&path, crate::psd::test_header(1, 4096, 4096, 8, 3)).unwrap();
        let p = Project::open(&path).unwrap();
        assert_eq!((p.header.width, p.header.height), (4096, 4096));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_missing_file_is_io_error() {
        assert!(matches!(Project::open("does/not/exist.psd"), Err(PsdError::Io(_))));
    }
}
