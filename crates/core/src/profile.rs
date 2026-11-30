//! Car profiles (`profiles/<car>.toml`): piece names, known traps, hand-declared mirror pairs and
//! notable template layers, written by hand from the skill's car sheets.
//!
//! Profiles shipped with the editor are built in; a `.toml` with the same `template` in
//! `%APPDATA%\LMUEditor\profiles` replaces the built-in one (to edit it without rebuilding).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::pieces::{Mirror, Pieces};

/// Profiles shipped with the editor: (file name, contents).
const BUILTIN: &[(&str, &str)] = &[
    (
        "bmw_m4_lmgt3.toml",
        include_str!("../../../profiles/bmw_m4_lmgt3.toml"),
    ),
    (
        "corvette_z06_lmgt3.toml",
        include_str!("../../../profiles/corvette_z06_lmgt3.toml"),
    ),
    (
        "peugeot_9x8_2026.toml",
        include_str!("../../../profiles/peugeot_9x8_2026.toml"),
    ),
];

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PieceEntry {
    pub name: Option<String>,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// A named part of a piece (the roof of an island that also holds a side): a fill can be
/// limited to it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Part {
    pub name: String,
    pub piece: u16,
    /// (x0, y0, x1, y1), x1 and y1 excluded.
    pub area: [u32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Pair {
    pub left: u16,
    pub right: u16,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub car: String,
    /// PSD file name this profile describes.
    pub template: String,
    /// Expected mirror axis (2·AX): a check against the computed value.
    pub axis2: Option<u32>,
    /// Keyed by piece number.
    #[serde(default)]
    pub pieces: BTreeMap<u16, PieceEntry>,
    /// Mirror pairs declared by hand: they take priority over the computed mirror.
    #[serde(default)]
    pub pairs: Vec<Pair>,
    /// Notable template layers: role -> layer indices.
    #[serde(default)]
    pub layers: BTreeMap<String, Vec<usize>>,
    /// Named parts of pieces.
    #[serde(default)]
    pub parts: Vec<Part>,
}

/// A profile and where it came from.
#[derive(Debug, Clone)]
pub struct LoadedProfile {
    pub profile: Profile,
    /// File it was read from; `None` for a built-in profile.
    pub path: Option<PathBuf>,
    pub file_name: String,
}

#[derive(Debug, thiserror::Error)]
#[error("{file}: {message}")]
pub struct ProfileError {
    pub file: String,
    pub message: String,
}

impl Profile {
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn piece(&self, id: u16) -> Option<&PieceEntry> {
        self.pieces.get(&id)
    }

    /// The named parts of a piece.
    pub fn parts_of(&self, piece: u16) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(move |p| p.piece == piece)
    }

    /// Hand-declared mirror of a piece.
    pub fn declared_mirror(&self, id: u16) -> Option<u16> {
        self.pairs.iter().find_map(|p| {
            if p.left == id {
                Some(p.right)
            } else if p.right == id {
                Some(p.left)
            } else {
                None
            }
        })
    }

    /// Roles of a layer (keys of `[layers]` listing it).
    pub fn layer_roles(&self, index: usize) -> Vec<&str> {
        self.layers
            .iter()
            .filter(|(_, v)| v.contains(&index))
            .map(|(k, _)| k.as_str())
            .collect()
    }

    pub fn matches(&self, psd_file_name: &str) -> bool {
        self.template.eq_ignore_ascii_case(psd_file_name)
    }
}

/// The mirror of a piece: the profile's declared pair first, else the computed one.
/// Returns the mirror and whether it comes from the profile.
pub fn mirror_of(pieces: &Pieces, profile: Option<&Profile>, id: u16) -> Option<(Mirror, bool)> {
    if let Some(m) = profile.and_then(|p| p.declared_mirror(id)) {
        return Some((Mirror::Pair(m), true));
    }
    pieces.piece(id).map(|p| (p.mirror, false))
}

pub fn user_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LMUEditor")
        .join("profiles")
}

/// Finds the profile of a template: a user profile first, then the built-in ones.
/// A user profile that does not parse is reported (it would otherwise be silently ignored).
pub fn find(psd: &Path, user_dir: &Path) -> Result<Option<LoadedProfile>, ProfileError> {
    let name = psd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Ok(entries) = std::fs::read_dir(user_dir) {
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("toml"))
            })
            .collect();
        files.sort();
        for path in files {
            let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).map_err(|e| ProfileError {
                file: file_name.clone(),
                message: e.to_string(),
            })?;
            let profile = Profile::parse(&text).map_err(|message| ProfileError {
                file: file_name.clone(),
                message,
            })?;
            if profile.matches(&name) {
                return Ok(Some(LoadedProfile {
                    profile,
                    path: Some(path),
                    file_name,
                }));
            }
        }
    }
    for (file_name, text) in BUILTIN {
        let profile = Profile::parse(text).map_err(|message| ProfileError {
            file: (*file_name).to_owned(),
            message,
        })?;
        if profile.matches(&name) {
            return Ok(Some(LoadedProfile {
                profile,
                path: None,
                file_name: (*file_name).to_owned(),
            }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_parse() {
        for (file, text) in BUILTIN {
            let p = Profile::parse(text).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(p.template.ends_with(".psd"), "{file}");
        }
    }

    #[test]
    fn spec_example_parses() {
        let p = Profile::parse(
            r#"
car = "BMW M4 LMGT3"
template = "Template_GT3_BMWM4LMGT3_2025.psd"
axis2 = 5318              # check: must equal the computed value

[pieces.84]
name = "Toit + flanc gauche"
[pieces.38]
name = "Nez, pare-chocs avant, dessus d'aileron"
notes = ["Pièce qui fait le tour du nez : côté droit = même image à y miroir"]

[[pairs]]
left = 51
right = 31

[layers]
lm_gt3_badges = [98, 99, 101]
fia_aco = [95, 96, 97]
"#,
        )
        .unwrap();
        assert_eq!(p.axis2, Some(5318));
        assert_eq!(
            p.piece(84).unwrap().name.as_deref(),
            Some("Toit + flanc gauche")
        );
        assert_eq!(p.piece(38).unwrap().notes.len(), 1);
        assert_eq!(p.declared_mirror(31), Some(51));
        assert_eq!(p.layer_roles(96), vec!["fia_aco"]);
        assert!(p.matches("template_gt3_bmwm4lmgt3_2025.PSD"));
    }

    #[test]
    fn unknown_keys_are_refused() {
        assert!(Profile::parse("car = \"x\"\ntemplate = \"t.psd\"\naxe = 3").is_err());
    }

    #[test]
    fn user_profile_replaces_builtin() {
        let dir = std::env::temp_dir().join(format!("lmueditor-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let psd = Path::new("x/Template_GT3_BMWM4LMGT3_2025.psd");
        assert!(find(psd, &dir).unwrap().unwrap().path.is_none()); // built-in
        std::fs::write(
            dir.join("mine.toml"),
            "car = \"Mine\"\ntemplate = \"Template_GT3_BMWM4LMGT3_2025.psd\"\n",
        )
        .unwrap();
        let found = find(psd, &dir).unwrap().unwrap();
        assert_eq!(found.profile.car, "Mine");
        std::fs::write(dir.join("broken.toml"), "car = ").unwrap();
        assert!(find(psd, &dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(find(Path::new("Unknown.psd"), &dir).unwrap().is_none());
    }
}
