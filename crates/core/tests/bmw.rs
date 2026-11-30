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
