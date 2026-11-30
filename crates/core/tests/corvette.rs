//! Corvette Z06 LMGT3 2025 template (second test file) against the reference output.

mod common;

use lmueditor_core::psd::PsdFile;
use serde_json::Value;

const PSD: &str = "Template_GT3_CorvetteZ06LMGT3_2025.psd";
const ENV: &str = "LMU_CORVETTE_PSD";

fn reference() -> Value {
    serde_json::from_str(include_str!("data/corvette_reference.json")).unwrap()
}

#[test]
fn layer_records_match_reference() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let file = PsdFile::parse(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(file.layers.len(), 102);
    assert_eq!(file.layers.iter().filter(|l| l.has_pixels).count(), 71);
    common::assert_records(&file, &reference());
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
fn pieces_match_reference() {
    use lmueditor_core::Project;
    use lmueditor_core::pieces::Pieces;
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let reference = reference();
    let p = Project::open(&path).unwrap();
    let pieces = Pieces::compute(&p.cache, 4096).unwrap();
    assert_eq!(
        pieces.pieces.len() as u64,
        reference["piece_count"].as_u64().unwrap()
    );
    assert_eq!(pieces.axis2 as u64, reference["axis2"].as_u64().unwrap());
    if let Some(want) = common::reference_labels("corvette") {
        let differing = pieces
            .labels
            .iter()
            .zip(&want)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            differing, 0,
            "labels differ from the reference on {differing} pixels"
        );
    }
}

#[test]
fn profile_matches_template() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    common::assert_profile_consistent(&path);
}
