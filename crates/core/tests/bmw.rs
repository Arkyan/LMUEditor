//! BMW M4 LMGT3 2025 template (main test file) against the reference output.

mod common;

use lmueditor_core::Project;
use lmueditor_core::psd::PsdFile;
use serde_json::Value;

const PSD: &str = "Template_GT3_BMWM4LMGT3_2025.psd";
const ENV: &str = "LMU_BMW_PSD";

fn reference() -> Value {
    serde_json::from_str(include_str!("data/bmw_reference.json")).unwrap()
}

#[test]
fn layer_records_match_reference() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let file = PsdFile::parse(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!((file.header.width, file.header.height), (4096, 4096));
    assert_eq!(file.layers.len(), 125);
    assert_eq!(file.layers.iter().filter(|l| l.has_pixels).count(), 104);
    common::assert_records(&file, &reference());
    // Spot checks from the architecture document.
    let l = &file.layers;
    assert_eq!(
        (
            l[116].name.as_str(),
            l[124].name.as_str(),
            l[124].blend.as_str()
        ),
        ("Mask(Disable for export)", "Wire", "scrn")
    );
    assert!(l[124].hidden && l[74].hidden && !l[74].hidden_flag);
    assert_eq!(l[67].bbox, [307, 930, 615, 1576]);
    assert_eq!(l[96].bbox, [1538, 1699, 1644, 1736]);
    assert_eq!(l[123].name, "Region");
    assert!((118..=122).all(|i| l[i].group == Some(123)));
}

#[test]
fn decoded_pixels_match_reference() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let file = PsdFile::parse(&bytes).unwrap();
    common::assert_pixels(&file, &bytes, &reference());
}

#[test]
fn cached_reopen_is_fast_and_identical() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let reference = reference();
    Project::open(&path).unwrap(); // builds the cache if needed
    let t0 = std::time::Instant::now();
    let p = Project::open(&path).unwrap();
    let reopen = t0.elapsed();
    assert!(p.cache.reused);
    assert_eq!(p.layers().len(), 125);
    assert!(reopen.as_secs_f32() < 1.0, "reopen took {reopen:?}");
    for i in [0usize, 48, 79, 98, 116, 119, 124] {
        let img = p.layer_image(i).unwrap().unwrap();
        assert_eq!(
            common::sha(&img.pixels),
            reference["layers"][i]["rgba_sha256"].as_str().unwrap(),
            "layer {i}"
        );
    }
    assert!(p.layer_image(123).unwrap().is_none());
    eprintln!("reopen from cache: {reopen:?}");
}

/// Layers composed by default, as in `tools/make_composite.py` (visible, wireframe excluded).
const COMPOSED: &[usize] = &[
    0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
    28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51,
    52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 67, 68, 69, 70, 79, 80, 81, 82, 86, 87, 88,
    89, 90, 91, 92, 95, 96, 97, 98, 99, 100, 101, 103, 104, 105, 106, 107, 108, 112, 113, 116,
];

#[test]
fn composite_matches_pillow_reference() {
    use lmueditor_core::compose::{Composite, default_visibility};
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let p = Project::open(&path).unwrap();
    let visible = default_visibility(p.layers());
    let on: Vec<usize> = (0..visible.len()).filter(|&i| visible[i]).collect();
    assert_eq!(on, COMPOSED);

    let t0 = std::time::Instant::now();
    let mut c = Composite::new(&p.cache, 4096, visible).unwrap();
    eprintln!("full composition: {:?}", t0.elapsed());

    // Raw RGBA written by tools/make_composite.py (outside the repository: 64 MB).
    let reference = std::env::var_os("LMU_BMW_COMPOSITE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/Users/didry/.lmueditor-ref/bmw/composite.rgba".into());
    if let Ok(want) = std::fs::read(&reference) {
        let (mut max, mut differing) = (0u8, 0usize);
        for (a, b) in c.levels[0].iter().zip(&want) {
            let d = a.abs_diff(*b);
            max = max.max(d);
            differing += (d != 0) as usize;
        }
        eprintln!("vs Pillow: max channel difference {max}, {differing} channel values differ");
        assert_eq!(max, 0, "composite differs from Pillow by up to {max}");
    } else {
        eprintln!("reference composite not found at {}", reference.display());
    }

    // Hiding then showing a layer gives back exactly the same texture.
    let before = c.levels[0].clone();
    let t0 = std::time::Instant::now();
    let dirty = c.set_visible(&p.cache, 79, false).unwrap(); // "Fill layer 1", almost full size
    eprintln!("hide layer 79: {:?}, dirty {dirty:?}", t0.elapsed());
    assert_ne!(c.levels[0], before);
    c.set_visible(&p.cache, 79, true).unwrap();
    assert!(c.levels[0] == before);
}
