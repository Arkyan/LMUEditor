//! Ford Mustang LMGT3 2025: a template without a mask layer, so pieces come from the UVW
//! wireframe (closing + hole filling). Checked against the reference output.

mod common;

use lmueditor_core::Project;
use lmueditor_core::pieces::{MaskSource, Pieces};
use lmueditor_core::psd::PsdFile;
use serde_json::Value;

const PSD: &str = "Template_GT3_FordMustangLMGT3_2025.psd";
const ENV: &str = "LMU_MUSTANG_PSD";

fn reference() -> Value {
    serde_json::from_str(include_str!("data/mustang_reference.json")).unwrap()
}

#[test]
fn layer_records_match_reference() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let file = PsdFile::parse(&std::fs::read(path).unwrap()).unwrap();
    common::assert_records(&file, &reference());
}

#[test]
fn pieces_from_wireframe_match_reference() {
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let reference = reference();
    let p = Project::open(&path).unwrap();
    let pieces = Pieces::compute(&p.cache, 4096).unwrap();
    assert_eq!(pieces.source, MaskSource::Wire(102));
    assert_eq!(
        pieces.pieces.len() as u64,
        reference["piece_count"].as_u64().unwrap()
    );
    assert_eq!(pieces.axis2 as u64, reference["axis2"].as_u64().unwrap());
    if let Some(want) = common::reference_labels("mustang") {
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
    } else {
        eprintln!("reference labels.npy not found: pixel comparison skipped");
    }
}
