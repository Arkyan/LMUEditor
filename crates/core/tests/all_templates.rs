//! Robustness check: every template PSD of the game parses and every layer decodes.
//!
//! Slow (several GB of PSD), so ignored by default:
//!     cargo test --release -p lmueditor-core --test all_templates -- --ignored --nocapture
//! Folder: `LMU_TEMPLATES_DIR`, default `reference/LiveryTemplates` at the repository root.

use std::path::PathBuf;

use lmueditor_core::psd::PsdFile;
use rayon::prelude::*;

#[test]
#[ignore]
fn every_game_template_decodes() {
    let dir = std::env::var_os("LMU_TEMPLATES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../reference/LiveryTemplates")
        });
    let mut psds: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("psd")))
        .collect();
    psds.sort();
    assert!(!psds.is_empty(), "no PSD in {}", dir.display());

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let mut failures = Vec::new();
    for path in &psds {
        let name = path.file_name().unwrap().to_string_lossy();
        let t0 = std::time::Instant::now();
        let bytes = std::fs::read(path).unwrap();
        let file = match PsdFile::parse(&bytes) {
            Ok(f) => f,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                eprintln!("FAIL {name}: {e}");
                continue;
            }
        };
        let errors: Vec<String> = pool.install(|| {
            file.layers
                .par_iter()
                .filter(|l| l.has_pixels)
                .filter_map(|l| {
                    file.decode_layer(&bytes, l.index)
                        .err()
                        .map(|e| format!("layer {} {:?}: {e}", l.index, l.name))
                })
                .collect()
        });
        let with_pixels = file.layers.iter().filter(|l| l.has_pixels).count();
        eprintln!(
            "{} {name}: {}x{}, {} layers ({} with pixels), {:.1} s",
            if errors.is_empty() { "ok  " } else { "FAIL" },
            file.header.width,
            file.header.height,
            file.layers.len(),
            with_pixels,
            t0.elapsed().as_secs_f32()
        );
        failures.extend(errors.into_iter().map(|e| format!("{name}: {e}")));
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Pieces of every template: mask source, count, axis. Slow, ignored by default.
#[test]
#[ignore]
fn every_game_template_has_pieces() {
    use lmueditor_core::Project;
    use lmueditor_core::pieces::Pieces;
    let dir = std::env::var_os("LMU_TEMPLATES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../reference/LiveryTemplates")
        });
    let mut psds: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("psd")))
        .collect();
    psds.sort();
    let mut failures = Vec::new();
    for path in &psds {
        let name = path.file_name().unwrap().to_string_lossy();
        let t0 = std::time::Instant::now();
        match Project::open(path).and_then(|p| Pieces::compute(&p.cache, p.header.width)) {
            Ok(pc) => eprintln!(
                "ok   {name}: {:?}, {} pieces, axis2 {} (score {:.3}), regions {:?}, {:.1} s",
                pc.source,
                pc.pieces.len(),
                pc.axis2,
                pc.axis_score,
                pc.region_layers,
                t0.elapsed().as_secs_f32()
            ),
            Err(e) => {
                eprintln!("FAIL {name}: {e}");
                failures.push(format!("{name}: {e}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
