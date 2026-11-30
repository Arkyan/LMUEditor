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
