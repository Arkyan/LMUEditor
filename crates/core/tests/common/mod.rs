//! Comparison with the livery skill's reference output (`data/*_reference.json`, produced by
//! `tools/make_reference.py`). Template PSDs are not in the repository: they are read from
//! `reference/LiveryTemplates/` (the game's templates folder, git-ignored) or from an
//! environment variable; without them the tests are skipped.
#![allow(dead_code)]

use std::path::PathBuf;

use lmueditor_core::LayerInfo;
use lmueditor_core::psd::PsdFile;
use rayon::prelude::*;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub fn template(file: &str, env: &str) -> Option<PathBuf> {
    let p = std::env::var_os(env).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/LiveryTemplates")
            .join(file)
    });
    if p.is_file() {
        Some(p)
    } else {
        eprintln!("skipped: {file} not found at {} (set {env})", p.display());
        None
    }
}

pub fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn check_layer(l: &LayerInfo, r: &Value) {
    let ctx = format!("layer {} {:?}", l.index, l.name);
    assert_eq!(l.name, r["name"].as_str().unwrap(), "{ctx}");
    let bbox: Vec<i32> = r["bbox"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap() as i32)
        .collect();
    assert_eq!(l.bbox.to_vec(), bbox, "{ctx}");
    assert_eq!(l.blend, r["blend"].as_str().unwrap(), "{ctx}");
    assert_eq!(l.opacity as u64, r["opacity"].as_u64().unwrap(), "{ctx}");
    assert_eq!(l.hidden_flag, r["hidden_flag"].as_bool().unwrap(), "{ctx}");
    assert_eq!(l.hidden, r["hidden"].as_bool().unwrap(), "{ctx}");
    assert_eq!(l.section as u64, r["section"].as_u64().unwrap(), "{ctx}");
    assert_eq!(l.group.map(|g| g as u64), r["group"].as_u64(), "{ctx}");
    assert_eq!(l.has_pixels, r["has_pixels"].as_bool().unwrap(), "{ctx}");
    let mask = l.mask.map(|m| {
        vec![
            m.top as i64,
            m.left as i64,
            m.bottom as i64,
            m.right as i64,
            m.default as i64,
            m.flags as i64,
        ]
    });
    let rmask = r["mask"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>());
    assert_eq!(mask, rmask, "{ctx}");
}

/// Every layer record equals the reference's.
pub fn assert_records(file: &PsdFile, reference: &Value) {
    let refs = reference["layers"].as_array().unwrap();
    assert_eq!(file.layers.len(), refs.len());
    for (l, r) in file.layers.iter().zip(refs) {
        check_layer(l, r);
    }
}

/// Every decoded layer is byte-identical to the reference's PNG.
pub fn assert_pixels(file: &PsdFile, bytes: &[u8], reference: &Value) {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let bad: Vec<String> = pool.install(|| {
        file.layers
            .par_iter()
            .filter(|l| l.has_pixels)
            .filter_map(|l| {
                let img = file.decode_layer(bytes, l.index).unwrap().unwrap();
                let want = reference["layers"][l.index]["rgba_sha256"]
                    .as_str()
                    .unwrap();
                (sha(&img.pixels) != want).then(|| format!("{} {:?}", l.index, l.name))
            })
            .collect()
    });
    assert!(
        bad.is_empty(),
        "layers whose pixels differ from the reference: {bad:?}"
    );
}

/// Piece labels saved by `tools/make_reference.py` (`labels.npy`, uint16, outside the repo).
pub fn reference_labels(car: &str) -> Option<Vec<u16>> {
    let path = std::env::var_os("LMU_REF_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "C:/Users/didry/.lmueditor-ref".into())
        .join(car)
        .join("labels.npy");
    let bytes = std::fs::read(&path).ok()?;
    assert_eq!(&bytes[..6], b"\x93NUMPY");
    let header_len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let header = std::str::from_utf8(&bytes[10..10 + header_len]).unwrap();
    assert!(
        header.contains("'<u2'") && header.contains("'fortran_order': False"),
        "{header}"
    );
    Some(
        bytes[10 + header_len..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect(),
    )
}

/// The profile of a template agrees with it: same axis, existing pieces and layers.
pub fn assert_profile_consistent(path: &std::path::Path) {
    use lmueditor_core::Project;
    use lmueditor_core::pieces::Pieces;
    use lmueditor_core::profile;
    let p = Project::open(path).unwrap();
    let pieces = Pieces::load(&p.cache, p.header.width).unwrap();
    let loaded = profile::find(path, std::path::Path::new("no-user-profiles"))
        .unwrap()
        .expect("a built-in profile for this template");
    let prof = &loaded.profile;
    assert_eq!(
        prof.axis2,
        Some(pieces.axis2),
        "axis2 in {}",
        loaded.file_name
    );
    for id in prof.pieces.keys() {
        assert!(
            pieces.piece(*id).is_some(),
            "piece {id} of {} does not exist",
            loaded.file_name
        );
    }
    for pair in &prof.pairs {
        assert!(pieces.piece(pair.left).is_some() && pieces.piece(pair.right).is_some());
    }
    for (role, indices) in &prof.layers {
        for &i in indices {
            assert!(i < p.layers().len(), "layer {i} ({role}) does not exist");
        }
    }
}
