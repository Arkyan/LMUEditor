//! PSD file reading. Reference: `scripts/psd_layers.py` of the livery skill, ported line for line
//! so that layer indices, boxes and pixels match it exactly.

use std::io::Read;

use serde::{Deserialize, Serialize};

/// File header (first 26 bytes of a PSD).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    #[error("unsupported channel compression {0}")]
    Compression(u16),
    #[error("truncated or corrupt file ({0})")]
    Corrupt(&'static str),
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
        let header = PsdHeader {
            channels: be16(12),
            height: be32(14),
            width: be32(18),
        };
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

/// Layer mask rectangle and settings, as stored in the layer record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerMask {
    pub top: i32,
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
    /// Value outside the mask rectangle.
    pub default: u8,
    /// Bit 2 (value 2) = mask disabled.
    pub flags: u8,
}

impl LayerMask {
    pub fn disabled(&self) -> bool {
        self.flags & 2 != 0
    }
}

/// Group role of a layer record (`lsct` / `lsdk` key).
pub const SECTION_OPEN: u32 = 1;
pub const SECTION_CLOSED: u32 = 2;
pub const SECTION_DIVIDER: u32 = 3;

/// One layer as listed in the PSD. Index 0 is the bottom layer, as stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerInfo {
    pub index: usize,
    pub name: String,
    /// (x0, y0, x1, y1), x1 and y1 excluded.
    pub bbox: [i32; 4],
    /// Blend mode key: `norm`, `scrn`…
    pub blend: String,
    pub opacity: u8,
    /// Hidden flag of the layer itself.
    pub hidden_flag: bool,
    /// Hidden flag or inside a hidden group.
    pub hidden: bool,
    /// 0 = normal layer, 1 / 2 = group header, 3 = group end divider.
    pub section: u32,
    /// Index of the group header this layer belongs to.
    pub group: Option<usize>,
    pub mask: Option<LayerMask>,
    pub has_pixels: bool,
}

impl LayerInfo {
    pub fn is_group(&self) -> bool {
        matches!(self.section, SECTION_OPEN | SECTION_CLOSED)
    }
    pub fn is_divider(&self) -> bool {
        self.section == SECTION_DIVIDER
    }
    pub fn width(&self) -> u32 {
        (self.bbox[2] - self.bbox[0]).max(0) as u32
    }
    pub fn height(&self) -> u32 {
        (self.bbox[3] - self.bbox[1]).max(0) as u32
    }
}

/// RGBA pixels of a layer, covering exactly its bounding box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Channel {
    id: i16,
    /// Start of the channel data (compression word included) in the file.
    offset: usize,
    len: usize,
}

/// A parsed PSD: header, layer list, and where each channel's data lives in the file bytes.
#[derive(Debug, Clone)]
pub struct PsdFile {
    pub header: PsdHeader,
    pub layers: Vec<LayerInfo>,
    channels: Vec<Vec<Channel>>,
}

struct Cursor<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], PsdError> {
        let s = self
            .d
            .get(self.p..self.p + n)
            .ok_or(PsdError::Corrupt("unexpected end of file"))?;
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, PsdError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, PsdError> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i16(&mut self) -> Result<i16, PsdError> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, PsdError> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, PsdError> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn skip_block(&mut self) -> Result<(), PsdError> {
        let n = self.u32()? as usize;
        self.take(n).map(|_| ())
    }
}

impl PsdFile {
    /// Parses the header and every layer record (no pixel decoding).
    pub fn parse(d: &[u8]) -> Result<Self, PsdError> {
        let header = PsdHeader::read(d)?;
        let mut c = Cursor { d, p: 26 };
        c.skip_block()?; // colour mode data
        c.skip_block()?; // image resources
        let _layer_and_mask_len = c.u32()?;
        let layer_info_len = c.u32()?;
        if layer_info_len == 0 {
            return Ok(PsdFile {
                header,
                layers: Vec::new(),
                channels: Vec::new(),
            });
        }
        let count = c.i16()?.unsigned_abs() as usize;

        let mut layers = Vec::with_capacity(count);
        let mut chan_lens = Vec::with_capacity(count);
        for index in 0..count {
            let (top, left, bottom, right) = (c.i32()?, c.i32()?, c.i32()?, c.i32()?);
            let nc = c.u16()?;
            let mut chans = Vec::with_capacity(nc as usize);
            for _ in 0..nc {
                chans.push((c.i16()?, c.u32()? as usize));
            }
            c.take(4)?; // 8BIM
            let blend = String::from_utf8_lossy(c.take(4)?).into_owned();
            let opacity = c.u8()?;
            let _clipping = c.u8()?;
            let flags = c.u8()?;
            let _filler = c.u8()?;
            let extra_len = c.u32()? as usize;
            let extra_start = c.p;
            let pe = extra_start + extra_len;
            if pe > d.len() {
                return Err(PsdError::Corrupt("layer record past end of file"));
            }

            let mask_len = c.u32()? as usize;
            let mask_data = c.take(mask_len)?;
            let mask = (mask_len >= 16).then(|| {
                let i = |k: usize| i32::from_be_bytes(mask_data[k..k + 4].try_into().unwrap());
                LayerMask {
                    top: i(0),
                    left: i(4),
                    bottom: i(8),
                    right: i(12),
                    default: mask_data.get(16).copied().unwrap_or(0),
                    flags: mask_data.get(17).copied().unwrap_or(0),
                }
            });
            c.skip_block()?; // blending ranges
            let name_start = c.p;
            let nl = c.u8()? as usize;
            let mut name: String = c.take(nl)?.iter().map(|&b| b as char).collect(); // latin-1
            let mut section = 0;
            let mut q = name_start + (nl + 1).div_ceil(4) * 4;
            while q + 12 <= pe {
                let sig = &d[q..q + 4];
                if sig != b"8BIM" && sig != b"8B64" {
                    break;
                }
                let key = &d[q + 4..q + 8];
                let ln = u32::from_be_bytes(d[q + 8..q + 12].try_into().unwrap()) as usize;
                let body = d
                    .get(q + 12..q + 12 + ln)
                    .ok_or(PsdError::Corrupt("layer info block"))?;
                if (key == b"lsct" || key == b"lsdk") && ln >= 4 {
                    section = u32::from_be_bytes(body[0..4].try_into().unwrap());
                }
                if key == b"luni" && ln >= 4 {
                    let cnt = u32::from_be_bytes(body[0..4].try_into().unwrap()) as usize;
                    let units: Vec<u16> = body
                        .get(4..4 + cnt * 2)
                        .ok_or(PsdError::Corrupt("unicode name"))?
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| u16::from_be_bytes([b[0], b[1]]))
                        .collect();
                    name = String::from_utf16_lossy(&units);
                }
                q += 12 + ln + (ln % 2);
            }
            c.p = pe;

            let has_pixels = right > left && bottom > top && chans.iter().any(|&(id, _)| id == 0);
            layers.push(LayerInfo {
                index,
                name,
                bbox: [left, top, right, bottom],
                blend,
                opacity,
                hidden_flag: flags & 2 != 0,
                hidden: flags & 2 != 0,
                section,
                group: None,
                mask,
                has_pixels,
            });
            chan_lens.push(chans);
        }

        // Channel image data follows the records, layer after layer, channel after channel.
        let mut channels = Vec::with_capacity(count);
        for chans in chan_lens {
            let mut v = Vec::with_capacity(chans.len());
            for (id, len) in chans {
                if c.p + len > d.len() {
                    return Err(PsdError::Corrupt("channel data past end of file"));
                }
                v.push(Channel {
                    id,
                    offset: c.p,
                    len,
                });
                c.p += len;
            }
            channels.push(v);
        }

        assign_groups(&mut layers);
        Ok(PsdFile {
            header,
            layers,
            channels,
        })
    }

    /// Decodes a layer into RGBA over its bounding box, with opacity and layer mask applied
    /// to alpha. `None` for layers without pixels (group headers, adjustment layers…).
    pub fn decode_layer(&self, d: &[u8], index: usize) -> Result<Option<RgbaImage>, PsdError> {
        let info = &self.layers[index];
        if !info.has_pixels {
            return Ok(None);
        }
        let (w, h) = (info.width() as usize, info.height() as usize);
        let mut planes: [Option<Vec<u8>>; 5] = Default::default(); // R, G, B, alpha, mask
        for ch in &self.channels[index] {
            let slot = match ch.id {
                0..=2 => ch.id as usize,
                -1 => 3,
                -2 => 4,
                _ => continue,
            };
            let (cw, chh) = if ch.id == -2 {
                match info.mask {
                    Some(m) => (
                        (m.right - m.left).max(0) as usize,
                        (m.bottom - m.top).max(0) as usize,
                    ),
                    None => (0, 0),
                }
            } else {
                (w, h)
            };
            if cw == 0 || chh == 0 {
                continue;
            }
            let data = &d[ch.offset..ch.offset + ch.len];
            if data.len() < 2 {
                return Err(PsdError::Corrupt("channel without compression word"));
            }
            let comp = u16::from_be_bytes([data[0], data[1]]);
            planes[slot] = Some(decode_channel(comp, &data[2..], cw, chh)?);
        }

        // alpha = alpha * opacity / 255, then * mask / 255, in f32 then truncated: the same
        // operations as the numpy reference, so the bytes are identical.
        let opacity = info.opacity as f32;
        let mask = match (&planes[4], info.mask) {
            (Some(mp), Some(m)) if !m.disabled() => Some((mp, m)),
            _ => None,
        };
        let [l, t, r, b] = info.bbox;
        let mut pixels = vec![0u8; w * h * 4];
        for (k, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            for c in 0..3 {
                px[c] = planes[c].as_ref().map_or(0, |p| p[k]);
            }
            let mut a = planes[3].as_ref().map_or(255, |p| p[k]) as f32 * opacity / 255.0;
            if let Some((mp, m)) = mask {
                let (x, y) = (l + (k % w) as i32, t + (k / w) as i32);
                let inside = x >= m.left.max(l)
                    && x < m.right.min(r)
                    && y >= m.top.max(t)
                    && y < m.bottom.min(b);
                let mv = if inside {
                    mp[(y - m.top) as usize * (m.right - m.left) as usize + (x - m.left) as usize]
                } else {
                    m.default
                };
                a = a * mv as f32 / 255.0;
            }
            px[3] = a as u8; // truncation, like numpy's astype(uint8)
        }
        Ok(Some(RgbaImage {
            width: w as u32,
            height: h as u32,
            pixels,
        }))
    }
}

/// Parent group of each layer and hidden-group propagation, like
/// `Template._propagate_group_visibility`: groups are stored bottom-up (divider, children,
/// header), so the list is walked from the top.
fn assign_groups(layers: &mut [LayerInfo]) {
    let mut stack: Vec<(usize, bool)> = Vec::new();
    for i in (0..layers.len()).rev() {
        let l = &mut layers[i];
        if l.is_divider() {
            stack.pop();
            continue;
        }
        l.group = stack.last().map(|&(g, _)| g);
        let in_hidden = stack.iter().any(|&(_, h)| h);
        if l.is_group() {
            stack.push((i, l.hidden || in_hidden));
        } else {
            l.hidden = l.hidden || in_hidden;
        }
    }
}

fn decode_channel(comp: u16, data: &[u8], w: usize, h: usize) -> Result<Vec<u8>, PsdError> {
    let n = w * h;
    let mut out = match comp {
        0 => data[..n.min(data.len())].to_vec(),
        1 => rle_decode(data, w, h)?,
        2 | 3 => {
            let mut raw = Vec::with_capacity(n);
            flate2::read::ZlibDecoder::new(data)
                .read_to_end(&mut raw)
                .map_err(|_| PsdError::Corrupt("zip channel"))?;
            if comp == 3 {
                for row in raw.chunks_mut(w) {
                    for x in 1..row.len() {
                        row[x] = row[x].wrapping_add(row[x - 1]);
                    }
                }
            }
            raw
        }
        c => return Err(PsdError::Compression(c)),
    };
    out.resize(n, 0);
    Ok(out)
}

/// PackBits with a table of 2-byte row lengths in front.
fn rle_decode(buf: &[u8], w: usize, h: usize) -> Result<Vec<u8>, PsdError> {
    let counts = buf
        .get(..h * 2)
        .ok_or(PsdError::Corrupt("rle row counts"))?;
    let mut pos = h * 2;
    let mut out = Vec::with_capacity(w * h);
    let mut r = Vec::with_capacity(w + 128);
    for c in counts.as_chunks::<2>().0 {
        let len = u16::from_be_bytes([c[0], c[1]]) as usize;
        let row = buf
            .get(pos..pos + len)
            .ok_or(PsdError::Corrupt("rle row"))?;
        pos += len;
        r.clear();
        let mut i = 0;
        while i < row.len() {
            let n = row[i] as i8 as i32;
            i += 1;
            if n >= 0 {
                let end = (i + n as usize + 1).min(row.len());
                r.extend_from_slice(&row[i..end]);
                i += n as usize + 1;
            } else if n != -128 {
                if let Some(&v) = row.get(i) {
                    r.extend(std::iter::repeat_n(v, (1 - n) as usize));
                }
                i += 1;
            }
        }
        r.resize(w, 0);
        out.extend_from_slice(&r);
    }
    Ok(out)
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
        assert_eq!(
            h,
            PsdHeader {
                channels: 4,
                width: 4096,
                height: 4096
            }
        );
    }

    #[test]
    fn rejects_other_formats() {
        assert!(matches!(
            PsdHeader::read(&b"GIF89a"[..]),
            Err(PsdError::NotPsd)
        ));
        assert!(matches!(
            PsdHeader::read(&[0u8; 40][..]),
            Err(PsdError::NotPsd)
        ));
        assert!(matches!(
            PsdHeader::read(&test_header(2, 8, 8, 8, 3)[..]),
            Err(PsdError::Psb)
        ));
        assert!(matches!(
            PsdHeader::read(&test_header(1, 8, 8, 16, 3)[..]),
            Err(PsdError::Depth(16))
        ));
        assert!(matches!(
            PsdHeader::read(&test_header(1, 8, 8, 8, 4)[..]),
            Err(PsdError::ColorMode(4))
        ));
    }

    #[test]
    fn packbits_literal_and_run() {
        // row 1: literal "ab", then run of 3 x 'c'; row 2: shorter than width -> zero padded
        let mut buf = vec![0, 5, 0, 2];
        buf.extend([1, b'a', b'b', (-2i8) as u8, b'c']);
        buf.extend([0, b'z']);
        assert_eq!(
            rle_decode(&buf, 5, 2).unwrap(),
            b"abccc\x7a\0\0\0\0".to_vec()
        );
    }

    #[test]
    fn zip_with_prediction() {
        use std::io::Write;
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(&[10, 1, 1, 250, 20, 5]).unwrap();
        let z = e.finish().unwrap();
        assert_eq!(
            decode_channel(3, &z, 3, 2).unwrap(),
            vec![10, 11, 12, 250, 14, 19]
        );
        assert_eq!(
            decode_channel(2, &z, 3, 2).unwrap(),
            vec![10, 1, 1, 250, 20, 5]
        );
    }

    fn layer(section: u32, hidden: bool) -> LayerInfo {
        LayerInfo {
            index: 0,
            name: String::new(),
            bbox: [0; 4],
            blend: "norm".into(),
            opacity: 255,
            hidden_flag: hidden,
            hidden,
            section,
            group: None,
            mask: None,
            has_pixels: false,
        }
    }

    #[test]
    fn hidden_group_hides_children() {
        // bottom-up: divider, child, header(hidden), plain layer on top
        let mut v = vec![
            layer(3, false),
            layer(0, false),
            layer(2, true),
            layer(0, false),
        ];
        assign_groups(&mut v);
        assert_eq!(v[1].group, Some(2));
        assert!(v[1].hidden && !v[1].hidden_flag);
        assert!(!v[3].hidden);
        assert_eq!(v[3].group, None);
    }
}
