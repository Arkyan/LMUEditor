//! PSD file reading. Reference: `scripts/psd_layers.py` of the livery skill.

use std::io::Read;

/// File header (first 26 bytes of a PSD).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PsdHeader {
    pub channels: u16,
    pub width: u32,
    pub height: u32,
}

/// Why a file is not accepted. The UI turns these into user-facing text.
#[derive(Debug, thiserror::Error)]
pub enum PsdError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a PSD file")]
    NotPsd,
    #[error("PSB (large document format) is not supported")]
    Psb,
    #[error("unsupported PSD version {0}")]
    Version(u16),
    #[error("unsupported bit depth {0} (8 expected)")]
    Depth(u16),
    #[error("unsupported colour mode {0} (RGB expected)")]
    ColorMode(u16),
}

const MODE_RGB: u16 = 3;

impl PsdHeader {
    /// Reads and validates the header: PSD version 1, 8 bits, RGB.
    pub fn read(mut r: impl Read) -> Result<Self, PsdError> {
        let mut b = [0u8; 26];
        r.read_exact(&mut b).map_err(|e| match e.kind() {
            std::io::ErrorKind::UnexpectedEof => PsdError::NotPsd,
            _ => PsdError::Io(e),
        })?;
        if &b[0..4] != b"8BPS" {
            return Err(PsdError::NotPsd);
        }
        let be16 = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
        let be32 = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        match be16(4) {
            1 => {}
            2 => return Err(PsdError::Psb),
            v => return Err(PsdError::Version(v)),
        }
        let header = PsdHeader { channels: be16(12), height: be32(14), width: be32(18) };
        let depth = be16(22);
        if depth != 8 {
            return Err(PsdError::Depth(depth));
        }
        let mode = be16(24);
        if mode != MODE_RGB {
            return Err(PsdError::ColorMode(mode));
        }
        Ok(header)
    }
}

#[cfg(test)]
pub(crate) fn test_header(version: u16, w: u32, h: u32, depth: u16, mode: u16) -> Vec<u8> {
    let mut v = b"8BPS".to_vec();
    v.extend(version.to_be_bytes());
    v.extend([0u8; 6]);
    v.extend(4u16.to_be_bytes());
    v.extend(h.to_be_bytes());
    v.extend(w.to_be_bytes());
    v.extend(depth.to_be_bytes());
    v.extend(mode.to_be_bytes());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_8bit_rgb() {
        let h = PsdHeader::read(&test_header(1, 4096, 4096, 8, 3)[..]).unwrap();
        assert_eq!(h, PsdHeader { channels: 4, width: 4096, height: 4096 });
    }

    #[test]
    fn rejects_other_formats() {
        assert!(matches!(PsdHeader::read(&b"GIF89a"[..]), Err(PsdError::NotPsd)));
        assert!(matches!(PsdHeader::read(&[0u8; 40][..]), Err(PsdError::NotPsd)));
        assert!(matches!(PsdHeader::read(&test_header(2, 8, 8, 8, 3)[..]), Err(PsdError::Psb)));
        assert!(matches!(PsdHeader::read(&test_header(1, 8, 8, 16, 3)[..]), Err(PsdError::Depth(16))));
        assert!(matches!(PsdHeader::read(&test_header(1, 8, 8, 8, 4)[..]), Err(PsdError::ColorMode(4))));
    }
}
