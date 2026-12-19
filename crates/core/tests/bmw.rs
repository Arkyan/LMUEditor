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
        for (a, b) in c.image.levels[0].iter().zip(&want) {
            let d = a.abs_diff(*b);
            max = max.max(d);
            differing += (d != 0) as usize;
        }
        eprintln!("vs Pillow: max channel difference {max}, {differing} channel values differ");
        assert_eq!(max, 0, "composite differs from Pillow by up to {max}");
    } else {
        eprintln!("reference composite not found at {}", reference.display());
    }

    // Layers drawing at a point, top first: the FIA | ACO sticker on the left door sits on the base.
    let at: Vec<usize> = c
        .layers_at(p.layers(), 1590, 3588)
        .into_iter()
        .map(|(i, _)| i)
        .collect();
    // (the mask layer is transparent inside pieces, so it draws nothing here)
    assert_eq!(at, vec![95, 0]);

    // Hiding then showing a layer gives back exactly the same texture.
    let before = c.image.levels[0].clone();
    let t0 = std::time::Instant::now();
    let dirty = c.set_visible(&p.cache, 79, false).unwrap(); // "Fill layer 1", almost full size
    eprintln!("hide layer 79: {:?}, dirty {dirty:?}", t0.elapsed());
    assert_ne!(c.image.levels[0], before);
    c.set_visible(&p.cache, 79, true).unwrap();
    assert!(c.image.levels[0] == before);
}

#[test]
fn pieces_match_reference() {
    use lmueditor_core::pieces::{MaskSource, Mirror, Pieces};
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let p = Project::open(&path).unwrap();
    let t0 = std::time::Instant::now();
    let pieces = Pieces::compute(&p.cache, 4096).unwrap();
    eprintln!("pieces computed in {:?}", t0.elapsed());
    assert_eq!(pieces.source, MaskSource::MaskLayer(116));
    assert_eq!(pieces.pieces.len(), 125);
    assert_eq!(pieces.axis2, 5318);
    assert!(
        (pieces.axis_score - 0.902).abs() < 0.0005,
        "{}",
        pieces.axis_score
    );

    if let Some(want) = common::reference_labels("bmw") {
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

    // (piece, bbox, area, mirror) from the architecture document.
    let table: &[(u16, [u32; 4], u64, Mirror)] = &[
        (84, [1320, 2272, 3478, 3908], 1_833_186, Mirror::Pair(59)),
        (59, [1322, 1401, 3477, 2289], 1_115_495, Mirror::Pair(84)),
        (38, [16, 940, 1297, 4080], 1_499_349, Mirror::Centered),
        (78, [710, 2125, 1694, 3196], 605_884, Mirror::Centered),
        (82, [2850, 2218, 3600, 3102], 420_365, Mirror::Centered),
        (66, [3387, 1684, 3813, 4087], 427_349, Mirror::Centered),
        (122, [1374, 3874, 2697, 4051], 168_913, Mirror::Pair(53)),
        (53, [1374, 1267, 2690, 1444], 168_102, Mirror::Pair(122)),
        (93, [3781, 2957, 4067, 3131], 42_211, Mirror::Pair(80)),
        (80, [3784, 2197, 4069, 2372], 42_229, Mirror::Pair(93)),
        (90, [3769, 2753, 4065, 2948], 48_509, Mirror::Pair(86)),
        (86, [3780, 2380, 4077, 2576], 48_691, Mirror::Pair(90)),
        (105, [370, 3443, 1298, 3723], 97_184, Mirror::PartOf(38)),
    ];
    for &(id, bbox, area, mirror) in table {
        let piece = pieces.piece(id).unwrap();
        assert_eq!(
            (piece.bbox, piece.area, piece.mirror),
            (bbox, area, mirror),
            "piece {id}"
        );
    }
    for id in [31, 41, 51] {
        assert_eq!(pieces.piece(id).unwrap().mirror, Mirror::None, "piece {id}");
    }
    for ((x, y), id) in [
        ((2545, 3465), 84),
        ((2545, 1853), 59),
        ((600, 3200), 38),
        ((158, 3484), 38),
        ((3913, 3040), 93),
        ((3915, 2288), 80),
    ] {
        assert_eq!(pieces.piece_at(x, y), Some(id), "probe ({x}, {y})");
    }

    // Materials: Region 1 = carbon, Region 2 = other; Region 0 (full) and 3, 4 (empty) ignored.
    use lmueditor_core::pieces::Material;
    assert_eq!(
        pieces.region_layers,
        vec![(119, Material::Carbon), (120, Material::Other)]
    );
    let count = |m: Material| pieces.materials.iter().filter(|&&v| v == m as u8).count();
    assert_eq!(count(Material::Carbon), 4_779_971);
    // "other" pixels under carbon count as carbon (carbon is drawn on top).
    assert!(count(Material::Other) <= 267_067);
    // The inner faces of the fins are carbon in the template.
    assert!(pieces.piece(86).unwrap().materials[Material::Carbon as usize] > 0.5);
    assert!(pieces.piece(90).unwrap().materials[Material::Carbon as usize] > 0.5);
}

#[test]
fn profile_matches_template() {
    use lmueditor_core::pieces::{Mirror, Pieces};
    use lmueditor_core::profile;
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    common::assert_profile_consistent(&path);
    let p = Project::open(&path).unwrap();
    let pieces = Pieces::load(&p.cache, 4096).unwrap();
    let prof = profile::find(&path, std::path::Path::new("none"))
        .unwrap()
        .unwrap()
        .profile;
    // The rear-wing endplates say which face they are (by name: numbers are not shown).
    for (id, face) in [
        (80, "Face extérieure"),
        (93, "Face extérieure"),
        (86, "Face intérieure"),
        (90, "Face intérieure"),
    ] {
        let entry = prof.piece(id).unwrap();
        assert!(
            entry.notes.iter().any(|n| n.starts_with(face)),
            "piece {id}"
        );
    }
    // No trap refers to a piece by its number alone.
    for (id, entry) in &prof.pieces {
        for note in &entry.notes {
            assert!(
                !note.contains("Miroir de 8") && !note.contains("= 59") && !note.contains("de 38"),
                "piece {id}: {note}"
            );
        }
    }
    assert_eq!(
        prof.piece(84).unwrap().name.as_deref(),
        Some("Toit + flanc gauche")
    );
    // Declared pair wins over the computed "no mirror".
    assert_eq!(pieces.piece(51).unwrap().mirror, Mirror::None);
    assert_eq!(
        profile::mirror_of(&pieces, Some(&prof), 51),
        Some((Mirror::Pair(31), true))
    );
    assert_eq!(
        profile::mirror_of(&pieces, Some(&prof), 84),
        Some((Mirror::Pair(59), false))
    );
    // Layer roles point at the layers named in the architecture document.
    let l = p.layers();
    for i in [95, 96, 97] {
        assert!(l[i].name.starts_with("fia aco"), "{i}");
    }
    for i in [98, 99, 101] {
        assert!(l[i].name.starts_with("2025_GT3_Numplate"), "{i}");
    }
    assert_eq!(l[67].name, "Rectangle 6");
}

#[test]
fn livery_is_drawn_inside_the_pieces_only() {
    use lmueditor_core::compose::{Composite, TopImage, default_visibility};
    use lmueditor_core::livery::Livery;
    use lmueditor_core::pieces::Pieces;
    use lmueditor_core::psd::RgbaImage;
    use std::sync::Arc;
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let p = Project::open(&path).unwrap();
    let pieces = Arc::new(Pieces::load(&p.cache, 4096).unwrap());
    let mut c = Composite::new(&p.cache, 4096, default_visibility(p.layers())).unwrap();
    let template = c.image.levels[0].clone();

    // A plain green "livery": green inside the pieces, template untouched outside.
    let green = RgbaImage {
        width: 4096,
        height: 4096,
        pixels: [10u8, 200, 30, 255].repeat(4096 * 4096),
    };
    c.set_top(
        &p.cache,
        Some(TopImage {
            image: Arc::new(green),
            pieces: Some(pieces.clone()),
            visible: true,
        }),
    )
    .unwrap();
    assert_eq!(c.image.pixel(2545, 3465), Some([10, 200, 30, 255])); // left flank
    assert_eq!(pieces.piece_at(2, 2), None);
    assert_eq!(c.image.pixel(2, 2), Some([0, 0, 0, 255])); // outside any piece: the mask layer
    // Hidden, then removed: back to the template, byte for byte.
    assert!(c.set_top_visible(&p.cache, false).unwrap());
    assert!(c.image.levels[0] == template);
    assert!(c.set_top_visible(&p.cache, true).unwrap());
    c.set_top(&p.cache, None).unwrap();
    assert!(c.image.levels[0] == template);

    // The test livery rebuilt by tools/build_test_livery.py, when it is on this machine.
    let skin = std::env::var_os("LMU_TEST_LIVERY")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            "C:/Users/didry/.lmueditor-ref/livree_bmw_raccoon/customskin.tga".into()
        });
    if skin.is_file() {
        let livery = Livery::load(&skin, 4096).unwrap();
        assert_eq!(livery.source_size, (4096, 4096));
        // Centre stripe on the roof is white, the door is anthracite: the image is the right way up.
        let px = |x: usize, y: usize| &livery.image.pixels[(y * 4096 + x) * 4..][..3];
        assert_eq!(px(2300, 2659), &[242, 242, 240]);
        assert_eq!(px(1700, 3700), &[50, 53, 58]);
        // Its region map is read, and the skirts are paint there (carbon in the template).
        let m = livery
            .materials
            .as_ref()
            .expect("customskin_region.tga next to it");
        let skirt = pieces.shares_in(122, m).unwrap();
        assert!(skirt[1] < 0.01, "carbon on the skirt: {skirt:?}");
        assert!(pieces.piece(122).unwrap().materials[1] > 0.05);
    } else {
        eprintln!("test livery not found at {}: skipped", skin.display());
    }
}

#[test]
fn livery_layers_and_export() {
    use lmueditor_core::compose::{Composite, TopImage, default_visibility};
    use lmueditor_core::edit::{self, Assets, Clip, EditLayer, Kind, Placement};
    use lmueditor_core::export;
    use lmueditor_core::livery::Livery;
    use lmueditor_core::pieces::{Material, Pieces};
    use std::sync::Arc;
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let p = Project::open(&path).unwrap();
    let pieces = Arc::new(Pieces::load(&p.cache, 4096).unwrap());
    let visible = default_visibility(p.layers());
    let mut c = Composite::new(&p.cache, 4096, visible.clone()).unwrap();
    let template = c.image.levels[0].clone();
    let dir = std::env::temp_dir().join(format!("lmueditor-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    image::RgbaImage::from_pixel(40, 20, image::Rgba([250, 200, 0, 255]))
        .save(dir.join("sources/logo.png"))
        .unwrap();

    // Roof + left flank in blue, a yellow logo on it.
    let layers = [
        EditLayer {
            id: 1,
            name: "Toit".into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Fill {
                color: [20, 40, 200],
                piece: Some(84),
                area: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        },
        EditLayer {
            id: 2,
            name: "Logo".into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Image {
                file: "sources/logo.png".into(),
                width: 200.0,
                place: Placement {
                    x: 2545.0,
                    y: 3465.0,
                    rotation: 0.0,
                    clip: Clip::Piece(84),
                    sticker: true,
                    warp: Default::default(),
                },
                remove_background: false,
                recolor: None,
                outline: None,
                shadow: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        },
    ];
    let mut assets = Assets::new(&dir);
    let rasters: Vec<Arc<edit::Raster>> = layers
        .iter()
        .map(|l| Arc::new(edit::rasterize(l, &pieces, &mut assets).unwrap().unwrap()))
        .collect();
    let dirty = c
        .set_edits(&p.cache, rasters, Some(pieces.clone()))
        .unwrap();
    assert!(dirty.is_some());
    // A texel of the flank away from the logo.
    let (fx, fy) = (0..4096u32 * 4096)
        .map(|i| (i % 4096, i / 4096))
        .find(|&(x, y)| pieces.piece_at(x, y) == Some(84) && x.abs_diff(2545) > 300)
        .unwrap();
    assert_eq!(c.image.pixel(fx, fy), Some([20, 40, 200, 255])); // left flank
    assert_eq!(c.image.pixel(2545, 3465), Some([250, 200, 0, 255])); // the logo
    assert_eq!(c.image.pixel(2, 2), Some([0, 0, 0, 255])); // outside: the mask
    // The mask stays over the template's shapes that spill out of their piece, as without a
    // livery: outside the pieces, nothing changed.
    for i in (0..4096 * 4096).step_by(97) {
        if pieces.labels[i] == 0 {
            assert_eq!(
                c.image.levels[0][i * 4..i * 4 + 4],
                template[i * 4..i * 4 + 4]
            );
        }
    }

    let (skin, region) = export::export(
        &dir,
        &c.freeze(),
        &p.cache,
        &pieces,
        None,
        &visible,
        &[
            None,
            Some(export::RegionUse {
                material: lmueditor_core::pieces::Material::Sticker,
                overrides: false,
            }),
        ],
    )
    .unwrap();
    assert_eq!(std::fs::metadata(&skin).unwrap().len(), 50_331_692);
    let rgb = image::open(&skin).unwrap().into_rgb8();
    assert_eq!(rgb.get_pixel(fx, fy).0, [20, 40, 200]);
    assert_eq!(rgb.get_pixel(2545, 3465).0, [250, 200, 0]);
    let reg = image::open(&region).unwrap().into_rgb8();
    assert_eq!(reg.get_pixel(2545, 3465).0, [0, 0, 255]); // the logo is a sticker
    assert_eq!(reg.get_pixel(fx, fy).0, [0, 0, 0]); // paint
    // The template's carbon stays carbon.
    let carbon = (0..4096u32 * 4096)
        .find(|&i| pieces.materials[i as usize] == Material::Carbon as u8)
        .unwrap();
    assert_eq!(reg.get_pixel(carbon % 4096, carbon / 4096).0, [255, 0, 0]);

    // A fill of that carbon piece given the paint material: paint wins there, nothing else
    // changes in the map.
    let (cx, cy) = (carbon % 4096, carbon / 4096);
    let carbon_piece = pieces.piece_at(cx, cy).expect("carbon inside a piece");
    let mut repaint = EditLayer {
        id: 3,
        name: "Bas de caisse".into(),
        visible: true,
        opacity: 1.0,
        kind: Kind::Fill {
            color: [200, 30, 30],
            piece: Some(carbon_piece),
            area: None,
        },
        material: None,
        mirror: None,
        material_only: false,
        style: Default::default(),
    };
    repaint.set_region_material(Some(Material::Paint));
    let raster = Arc::new(
        edit::rasterize(&repaint, &pieces, &mut assets)
            .unwrap()
            .unwrap(),
    );
    let frozen = c.freeze().with_livery(vec![raster]);
    let map = export::region_map(
        &frozen,
        &p.cache,
        &pieces,
        None,
        &visible,
        &[repaint.region_use()],
    )
    .unwrap();
    assert_eq!(map[carbon as usize], Material::Paint as u8);
    let elsewhere = (0..4096u32 * 4096)
        .find(|&i| {
            pieces.materials[i as usize] == Material::Carbon as u8
                && pieces.labels[i as usize] != carbon_piece
        })
        .unwrap();
    assert_eq!(map[elsewhere as usize], Material::Carbon as u8);

    // The skill's livery as base image, without layers, the template layers its script
    // excluded hidden: exporting gives it back (its stickers drawn again on themselves change
    // at most their soft edges; two Goodyear logos it recoloured stay in the template's).
    let skill = std::env::var_os("LMU_TEST_LIVERY")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            "C:/Users/didry/.lmueditor-ref/livree_bmw_raccoon/customskin.tga".into()
        });
    if skill.is_file() {
        let livery = Livery::load(&skill, 4096).unwrap();
        c.set_edits(&p.cache, Vec::new(), Some(pieces.clone()))
            .unwrap();
        // A plain design has none of the stickers: they all stay, to go on top of it.
        let plain = lmueditor_core::psd::RgbaImage {
            width: 4096,
            height: 4096,
            pixels: [10u8, 200, 30, 255].repeat(4096 * 4096),
        };
        assert!(c.stickers_missing_from(&p.cache, &plain).is_empty());
        // The layers its script excluded (and the two it recoloured) are found from the image.
        let missing = c.stickers_missing_from(&p.cache, &livery.image);
        for i in [51, 52, 8, 67, 95, 96, 98, 99, 101, 112, 113, 107, 108] {
            assert!(
                missing.contains(&i),
                "layer {i} not found missing: {missing:?}"
            );
        }
        assert!(missing.len() <= 20, "{missing:?}");
        let mut shown = visible.clone();
        for i in missing {
            shown[i] = false;
        }
        c.set_all_visible(&p.cache, shown).unwrap();
        c.set_top(
            &p.cache,
            Some(TopImage {
                image: Arc::new(livery.image.clone()),
                pieces: Some(pieces.clone()),
                visible: true,
            }),
        )
        .unwrap();
        let out = c.freeze().export_rgb(&p.cache.layers);
        let mut differ = 0usize;
        for (i, px) in out.as_chunks::<3>().0.iter().enumerate() {
            if pieces.labels[i] == 0 {
                continue;
            }
            let src = &livery.image.pixels[i * 4..i * 4 + 3];
            if px.iter().zip(src).any(|(a, b)| a.abs_diff(*b) > 8) {
                differ += 1;
            }
        }
        let inside = pieces.labels.iter().filter(|&&l| l != 0).count();
        // 0.6 % here; upside down or in the wrong order, most of it would differ.
        assert!(
            differ * 100 < inside,
            "{differ} of {inside} texels differ from the skill's livery"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Copies on the other side land where the skill's BMW livery put its right-side logos by
/// hand (references/cars/bmw_m4_lmgt3_2025.md).
#[test]
fn mirror_copies_match_the_skill() {
    use lmueditor_core::edit::{Clip, EditLayer, Kind, MirrorCopy, Placement};
    use lmueditor_core::pieces::Pieces;
    use lmueditor_core::profile;
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let p = Project::open(&path).unwrap();
    let pieces = Pieces::load(&p.cache, 4096).unwrap();
    let none = std::env::temp_dir().join("lmueditor-no-user-profiles");
    let prof = profile::find(&path, &none).unwrap().map(|l| l.profile);
    let logo = |x: f32, y: f32, rotation: f32, piece: u16| EditLayer {
        id: 1,
        name: "Logo".into(),
        visible: true,
        opacity: 1.0,
        kind: Kind::Image {
            file: "logo.png".into(),
            width: 200.0,
            place: Placement {
                x,
                y,
                rotation,
                clip: Clip::Piece(piece),
                sticker: true,
                warp: Default::default(),
            },
            remove_background: false,
            recolor: None,
            outline: None,
            shadow: None,
        },
        material: None,
        mirror: Some(MirrorCopy::default()),
        material_only: false,
        style: Default::default(),
    };
    let copy = |l: &EditLayer| {
        let c = l.mirror_copy(&pieces, prof.as_ref()).expect("a copy");
        let pl = *c.placement().unwrap();
        (pl.y, pl.rotation, pl.clip)
    };
    // Team name on the left door (84): turned, with the mirrored angle, on the right door
    // (59); the skill put it at y = 1796, rot 180 − 2.28.
    let (y, rot, clip) = copy(&logo(1818.0, 3522.0, 2.55, 84));
    assert_eq!((y, clip), (1797.0, Clip::Piece(59)));
    assert!((rot - 177.45).abs() < 1e-3, "{rot}");
    // ACDelco on the left skirt (122) lands turned on the right one (53).
    let (_, rot, clip) = copy(&logo(1820.0, 3992.0, 0.0, 122));
    assert_eq!((rot, clip), (180.0, Clip::Piece(53)));
    // elf on the nose (38, wraps around the car): the same image at the mirrored y.
    let (y, rot, clip) = copy(&logo(446.0, 3135.0, -90.0, 38));
    assert_eq!((y, rot, clip), (2184.0, -90.0, Clip::Piece(38)));
    // A logo on the bonnet beside the axis: the same image, on the bonnet.
    let bonnet = pieces.piece_at(868, 2659).unwrap();
    let (_, rot, clip) = copy(&logo(868.0, 2500.0, 0.0, bonnet));
    assert_eq!((rot, clip), (0.0, Clip::Piece(bonnet)));
}

/// The largest logo that fits where it is: the rear wing endplate plate, where the skill's
/// fit_logo (margin 12) gave 140 px for the CD87 logo, validated in game; and the left door,
/// whose piece also holds the roof: the logo grows on the door.
#[test]
fn largest_logo_that_fits() {
    use lmueditor_core::compose::{Composite, default_visibility};
    use lmueditor_core::edit::{Assets, Clip, EditLayer, Kind, Placement};
    use lmueditor_core::fit;
    use lmueditor_core::pieces::Pieces;
    let Some(path) = common::template(PSD, ENV) else {
        return;
    };
    let p = Project::open(&path).unwrap();
    let pieces = Pieces::load(&p.cache, 4096).unwrap();
    let c = Composite::new(&p.cache, 4096, default_visibility(p.layers())).unwrap();
    let covered = c.covered(p.layers());
    let dir = std::env::temp_dir().join(format!("lmueditor-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sources")).unwrap();
    image::RgbaImage::from_pixel(100, 100, image::Rgba([0, 90, 160, 255]))
        .save(dir.join("sources/square.png"))
        .unwrap();
    image::RgbaImage::from_pixel(300, 100, image::Rgba([0, 90, 160, 255]))
        .save(dir.join("sources/wide.png"))
        .unwrap();
    let mut assets = Assets::new(&dir);
    let logo = |file: &str, x: f32, y: f32, width: f32| {
        let piece = pieces.piece_at(x as u32, y as u32).unwrap();
        EditLayer {
            id: 1,
            name: "Logo".into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Image {
                file: format!("sources/{file}"),
                width,
                place: Placement {
                    x,
                    y,
                    rotation: 0.0,
                    clip: Clip::Piece(piece),
                    sticker: true,
                    warp: Default::default(),
                },
                remove_background: false,
                recolor: None,
                outline: None,
                shadow: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    };
    let width = |l: &EditLayer| match &l.kind {
        Kind::Image { width, .. } => *width,
        _ => unreachable!(),
    };
    let t0 = std::time::Instant::now();
    let plate = logo("square.png", 3889.0, 3038.0, 60.0);
    let big = fit::largest(&plate, &pieces, Some(&covered), fit::MARGIN, &mut assets).unwrap();
    let w = width(&big);
    let pl = big.placement().unwrap();
    eprintln!("plate: {w} px at ({}, {}) in {:?}", pl.x, pl.y, t0.elapsed());
    assert!((120.0..=160.0).contains(&w), "{w}");
    assert!((pl.x - 3889.0).abs() < 40.0 && (pl.y - 3038.0).abs() < 40.0);

    let t0 = std::time::Instant::now();
    let door = logo("wide.png", 1818.0, 3522.0, 200.0);
    let big = fit::largest(&door, &pieces, Some(&covered), fit::MARGIN, &mut assets).unwrap();
    let w = width(&big);
    let pl = big.placement().unwrap();
    eprintln!("door: {w} px at ({}, {}) in {:?}", pl.x, pl.y, t0.elapsed());
    // Between the window strip and the number plates of the template, still on the door
    // (the roof is above y = 3060).
    assert!(w > 300.0, "{w}");
    assert!(pl.y > 3200.0, "{}", pl.y);
    std::fs::remove_dir_all(&dir).unwrap();
}
