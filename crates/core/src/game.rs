//! The game's folders: where Le Mans Ultimate keeps its livery templates (read here) and the
//! `UserData\Liveries` folder, where the game reads the active custom livery.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::livery;

/// Game folder inside a Steam library.
const GAME_DIR: &str = "steamapps/common/Le Mans Ultimate";
const TEMPLATES_SUBDIR: &str = "Support/LiveryTemplates";
const LIVERIES_SUBDIR: &str = "UserData/Liveries";

/// Where Steam usually lives; its `libraryfolders.vdf` lists the other libraries.
const STEAM_ROOTS: &[&str] = &["C:/Program Files (x86)/Steam", "C:/Program Files/Steam"];
/// The same, under the home folder (Linux, where the game runs with Proton, and macOS).
const STEAM_HOME_ROOTS: &[&str] = &[
    ".local/share/Steam",
    ".steam/steam",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    "Library/Application Support/Steam",
];

/// The two folders the editor knows about. Each is optional until found or chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameFolders {
    pub templates: Option<PathBuf>,
    pub liveries: Option<PathBuf>,
}

/// Looks for an installed Le Mans Ultimate in the Steam libraries.
pub fn detect() -> GameFolders {
    let home = crate::dirs::home();
    let libraries: Vec<PathBuf> = STEAM_ROOTS
        .iter()
        .map(PathBuf::from)
        .chain(
            home.iter()
                .flat_map(|h| STEAM_HOME_ROOTS.iter().map(move |r| h.join(r))),
        )
        .filter(|root| root.is_dir())
        .flat_map(|root| {
            let vdf = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf"))
                .unwrap_or_default();
            std::iter::once(root.to_path_buf()).chain(library_paths(&vdf))
        })
        .collect();
    detect_in(&libraries)
}

fn detect_in(libraries: &[PathBuf]) -> GameFolders {
    for lib in libraries {
        let game = lib.join(GAME_DIR);
        if game.is_dir() {
            let templates = game.join(TEMPLATES_SUBDIR);
            let liveries = game.join(LIVERIES_SUBDIR);
            return GameFolders {
                templates: templates.is_dir().then_some(templates),
                // The folder may not exist before the first custom livery: still the right place.
                liveries: Some(liveries),
            };
        }
    }
    GameFolders::default()
}

/// `"path"  "D:\\SteamLibrary"` lines of Steam's `libraryfolders.vdf`.
fn library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let mut parts = line.split('"').filter(|s| !s.trim().is_empty());
            if parts.next()? != "path" {
                return None;
            }
            Some(PathBuf::from(parts.next()?.replace("\\\\", "\\")))
        })
        .collect()
}

/// Racing class, from the template file name (`Template_GT3_…`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CarClass {
    Hypercar,
    Lmp2,
    Lmp3,
    Gte,
    Gt3,
    Other,
}

/// A template PSD found in the templates folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateEntry {
    pub path: PathBuf,
    pub class: CarClass,
    /// File name without `Template_`, the class and `.psd`, underscores as spaces:
    /// `BMWM4LMGT3 2025`.
    pub car: String,
    /// Readable car name: `BMW M4 LMGT3`.
    pub name: String,
    /// Variant tags from the file name: `2025`, `ELMS`, `EVO`.
    pub tags: Vec<String>,
    pub size_bytes: u64,
}

impl TemplateEntry {
    pub fn from_path(path: PathBuf, size_bytes: u64) -> Self {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let rest = strip_prefix_ci(&stem, "Template_").unwrap_or(&stem);
        let (class, car) = match rest.split_once('_') {
            Some((c, car)) => match c.to_ascii_uppercase().as_str() {
                "HYPER" => (CarClass::Hypercar, car),
                "LMP2" => (CarClass::Lmp2, car),
                "LMP3" => (CarClass::Lmp3, car),
                "GTE" => (CarClass::Gte, car),
                "GT3" => (CarClass::Gt3, car),
                _ => (CarClass::Other, rest),
            },
            None => (CarClass::Other, rest),
        };
        let car = car
            .split('_')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let (name, tags) = readable_name(&car);
        TemplateEntry {
            path,
            class,
            car,
            name,
            tags,
            size_bytes,
        }
    }
}

/// Model names as written in the game's template file names.
const MODEL_NAMES: &[(&str, &str)] = &[
    ("AstonMartinVantage", "Aston Martin Vantage"),
    ("AstonMartinValkyrie", "Aston Martin Valkyrie"),
    ("AlpineA424", "Alpine A424"),
    ("BMWM4LMGT3", "BMW M4 LMGT3"),
    ("BMWMHybrid", "BMW M Hybrid V8"),
    ("CadillacVSeries", "Cadillac V-Series.R"),
    ("CorvetteZ06LMGT3", "Corvette Z06 LMGT3"),
    ("CorvetteC8R", "Corvette C8.R"),
    ("Ferrari296LMGT3", "Ferrari 296 LMGT3"),
    ("Ferrari488", "Ferrari 488 GTE"),
    ("Ferrari499P", "Ferrari 499P"),
    ("FordMustangLMGT3", "Ford Mustang LMGT3"),
    ("FordMustang", "Ford Mustang"),
    ("GenesisGMR001", "Genesis GMR-001"),
    ("GlickenhausSCG007", "Glickenhaus SCG 007"),
    ("IsottaFraschiniTipo6", "Isotta Fraschini Tipo 6"),
    ("LamborghiniHuracan", "Lamborghini Huracán"),
    ("LamborghiniSC63", "Lamborghini SC63"),
    ("LexusRCF", "Lexus RC F"),
    ("McLaren720EVO", "McLaren 720S Evo"),
    ("MercedesAMG", "Mercedes-AMG"),
    ("Peugeot9x8", "Peugeot 9X8"),
    ("Porsche911LMGT3R", "Porsche 911 LMGT3 R"),
    ("Porsche963", "Porsche 963"),
    ("PorscheRSR", "Porsche 911 RSR"),
    ("ToyotaGR010", "Toyota GR010"),
    ("ToyotaTR010", "Toyota TR010"),
    ("Vanwall680", "Vanwall 680"),
    ("Oreca07", "Oreca 07"),
    ("G61Evo", "G61 Evo"),
    ("JSP325", "JS P325"),
];

/// `BMWM4LMGT3 2025` -> (`BMW M4 LMGT3`, [`2025`]). Years, `ELMS` and `EVO` become tags; known
/// model names are spelled out; anything else is kept as written.
fn readable_name(car: &str) -> (String, Vec<String>) {
    let mut name = Vec::new();
    let mut tags = Vec::new();
    for token in car.split(' ').filter(|t| !t.is_empty()) {
        let is_year = token.len() == 4 && token.bytes().all(|b| b.is_ascii_digit());
        if is_year || token.eq_ignore_ascii_case("ELMS") || token.eq_ignore_ascii_case("EVO") {
            tags.push(token.to_ascii_uppercase());
        } else {
            let spelled = MODEL_NAMES
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(token))
                .map_or(token, |(_, v)| v);
            name.push(spelled.to_owned());
        }
    }
    (name.join(" "), tags)
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix))
        .then(|| &s[prefix.len()..])
}

/// Template PSDs of a folder (not recursive), sorted by class then car.
pub fn list_templates(dir: &Path) -> std::io::Result<Vec<TemplateEntry>> {
    let mut v: Vec<TemplateEntry> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("psd"))
        })
        .filter_map(|e| Some(TemplateEntry::from_path(e.path(), e.metadata().ok()?.len())))
        .collect();
    v.sort_by_key(|a| (a.class, a.car.to_lowercase()));
    Ok(v)
}

/// A livery image found in the game's Liveries folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundLivery {
    pub path: PathBuf,
    /// Its region map, when `<name>_region` sits next to it.
    pub region: Option<PathBuf>,
    /// Path inside the Liveries folder, `/` separated: `customskin.tga`,
    /// `ancienne_livree/2026-11-30 11-05-00/customskin.tga`.
    pub relative: String,
    pub modified: Option<SystemTime>,
    /// `customskin` at the root of the folder: the livery the game uses now.
    pub active: bool,
}

impl FoundLivery {
    /// Local day it was last written: (year, month, day).
    pub fn day(&self) -> Option<(u32, u32, u32)> {
        let z = jiff::ZonedDateTime::try_from(self.modified?).ok()?;
        Some((z.year() as u32, z.month() as u32, z.day() as u32))
    }

    /// Name of the folder it is in, inside the Liveries folder (`None` at its root).
    pub fn folder(&self) -> Option<&str> {
        let (dir, _) = self.relative.rsplit_once('/')?;
        Some(dir.rsplit('/').next().unwrap_or(dir))
    }
}

/// How deep subfolders of the Liveries folder are searched.
const FOUND_DEPTH: usize = 4;

/// Livery images (TGA, PNG...) of the game's Liveries folder and its subfolders, without the
/// region maps: the active one first, then the most recent.
pub fn found_liveries(dir: &Path) -> Vec<FoundLivery> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<FoundLivery>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < FOUND_DEPTH {
                    walk(root, &path, depth + 1, out);
                }
                continue;
            }
            let is_region = path
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().to_lowercase().ends_with("_region"));
            if !livery::is_livery_file(&path) || is_region {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(FoundLivery {
                region: livery::region_path(&path),
                modified: entry.metadata().and_then(|m| m.modified()).ok(),
                active: depth == 0
                    && path.file_stem().is_some_and(|s| {
                        s.to_string_lossy()
                            .eq_ignore_ascii_case(crate::library::SKIN_STEM)
                    }),
                relative,
                path,
            });
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, 0, &mut out);
    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.modified.cmp(&a.modified))
            .then_with(|| a.relative.cmp(&b.relative))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_names() {
        let e = TemplateEntry::from_path("x/Template_GT3_BMWM4LMGT3_2025.psd".into(), 1);
        assert_eq!(
            (e.class, e.car.as_str()),
            (CarClass::Gt3, "BMWM4LMGT3 2025")
        );
        let e = TemplateEntry::from_path("Template_HYPER_Porsche963.psd".into(), 1);
        assert_eq!(
            (e.class, e.car.as_str()),
            (CarClass::Hypercar, "Porsche963")
        );
        let e = TemplateEntry::from_path("Template_GT3_McLaren720EVO_2025 _ELMS.psd".into(), 1);
        assert_eq!(e.car, "McLaren720EVO 2025 ELMS");
        let e = TemplateEntry::from_path("my_livery.psd".into(), 1);
        assert_eq!((e.class, e.car.as_str()), (CarClass::Other, "my livery"));
        // Readable names and variant tags.
        let e = TemplateEntry::from_path("x/Template_GT3_BMWM4LMGT3_2025.psd".into(), 1);
        assert_eq!(e.name, "BMW M4 LMGT3");
        assert_eq!(e.tags, ["2025"]);
        let e = TemplateEntry::from_path("Template_GT3_FordMustang_EVO_LMGT3.psd".into(), 1);
        assert_eq!(e.name, "Ford Mustang LMGT3");
        assert_eq!(e.tags, ["EVO"]);
        let e = TemplateEntry::from_path("Template_LMP2_Oreca07_ELMS_2025.psd".into(), 1);
        assert_eq!(e.name, "Oreca 07");
        assert_eq!(e.tags, ["ELMS", "2025"]);
        let e = TemplateEntry::from_path("Template_LMP3_Ligier_JSP325.psd".into(), 1);
        assert_eq!(e.name, "Ligier JS P325");
        assert!(e.tags.is_empty());
    }

    #[test]
    fn steam_library_paths() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";
        assert_eq!(
            library_paths(vdf),
            vec![
                PathBuf::from("C:\\Program Files (x86)\\Steam"),
                PathBuf::from("D:\\SteamLibrary")
            ]
        );
    }

    #[test]
    fn detects_game_in_a_library() {
        let lib = std::env::temp_dir().join(format!("lmueditor-steam-{}", std::process::id()));
        let game = lib.join(GAME_DIR);
        std::fs::create_dir_all(game.join(TEMPLATES_SUBDIR)).unwrap();
        let found = detect_in(&[lib.join("nowhere"), lib.clone()]);
        assert_eq!(found.templates, Some(game.join(TEMPLATES_SUBDIR)));
        assert_eq!(found.liveries, Some(game.join(LIVERIES_SUBDIR)));
        assert_eq!(detect_in(&[lib.join("nowhere")]), GameFolders::default());
        std::fs::remove_dir_all(&lib).unwrap();
    }

    #[test]
    fn lists_only_psds_sorted() {
        let dir = std::env::temp_dir().join(format!("lmueditor-tpl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "Template_GT3_Zeta.psd",
            "Template_GT3_Alpha.PSD",
            "Template_HYPER_X.psd",
            "notes.txt",
        ] {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        let cars: Vec<String> = list_templates(&dir)
            .unwrap()
            .into_iter()
            .map(|e| e.car)
            .collect();
        assert_eq!(cars, ["X", "Alpha", "Zeta"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_the_liveries_of_the_game_folder() {
        let dir = std::env::temp_dir().join(format!("lmueditor-found-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = dir.join("ancienne_livree").join("2026-11-01 10-00-00");
        std::fs::create_dir_all(&old).unwrap();
        for f in [
            "customskin.tga",
            "customskin_region.tga",
            "customskin.tga.tmp",
            "notes.txt",
        ] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        std::fs::write(old.join("customskin.tga"), b"x").unwrap();
        std::fs::write(dir.join("Ma livree.png"), b"x").unwrap();
        let found = found_liveries(&dir);
        let names: Vec<&str> = found.iter().map(|f| f.relative.as_str()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(names[0], "customskin.tga");
        assert!(found[0].active && found[0].region == Some(dir.join("customskin_region.tga")));
        assert!(names.contains(&"ancienne_livree/2026-11-01 10-00-00/customskin.tga"));
        let old_one = found
            .iter()
            .find(|f| f.relative.starts_with("ancienne"))
            .unwrap();
        assert!(!old_one.active && old_one.region.is_none());
        assert_eq!(old_one.folder(), Some("2026-11-01 10-00-00"));
        assert_eq!(found[0].folder(), None);
        assert!(found[0].day().is_some());
        assert!(found_liveries(&dir.join("nowhere")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
