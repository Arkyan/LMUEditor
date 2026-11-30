//! The game's folders: where Le Mans Ultimate keeps its livery templates (read here) and the
//! `UserData\Liveries` folder for custom liveries (only recorded in v0; export comes in v1).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Game folder inside a Steam library.
const GAME_DIR: &str = "steamapps/common/Le Mans Ultimate";
const TEMPLATES_SUBDIR: &str = "Support/LiveryTemplates";
const LIVERIES_SUBDIR: &str = "UserData/Liveries";

/// Where Steam usually lives; its `libraryfolders.vdf` lists the other libraries.
const STEAM_ROOTS: &[&str] = &["C:/Program Files (x86)/Steam", "C:/Program Files/Steam"];

/// The two folders the editor knows about. Each is optional until found or chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameFolders {
    pub templates: Option<PathBuf>,
    pub liveries: Option<PathBuf>,
}

/// Looks for an installed Le Mans Ultimate in the Steam libraries.
pub fn detect() -> GameFolders {
    let libraries: Vec<PathBuf> = STEAM_ROOTS
        .iter()
        .map(Path::new)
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
        TemplateEntry {
            path,
            class,
            car,
            size_bytes,
        }
    }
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
}
