//! Colour palettes kept once for all the user's liveries (a team's colours, a sponsor's), in
//! `palettes.json` of the logo library's folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file of the library folder that holds them.
pub const FILE: &str = "palettes.json";

/// Colours a palette can hold.
pub const MAX_COLORS: usize = 48;

/// A colour of a palette, with a name if it has one ("Bleu Alpine").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swatch {
    pub color: [u8; 3],
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    pub name: String,
    #[serde(default)]
    pub colors: Vec<Swatch>,
}

impl Palette {
    /// Adds a colour it does not hold yet; `false` when it is there or the palette is full.
    pub fn add(&mut self, color: [u8; 3]) -> bool {
        if self.colors.len() >= MAX_COLORS || self.colors.iter().any(|s| s.color == color) {
            return false;
        }
        self.colors.push(Swatch {
            color,
            name: String::new(),
        });
        true
    }
}

pub fn file(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// "#RRGGBB".
pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// The palettes of the library (none when the file is missing or unreadable).
pub fn load(dir: &Path) -> Vec<Palette> {
    std::fs::read(file(dir))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Palette>>(&b).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, list: &[Palette]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(list).map_err(std::io::Error::other)?;
    // Written whole, then put in place: never half a file.
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, file(dir))
}

/// The palette named `name` (case and accents aside).
pub fn find(list: &[Palette], name: &str) -> Option<usize> {
    let n = crate::logos::fold(name.trim());
    list.iter().position(|p| crate::logos::fold(&p.name) == n)
}

/// A name no palette has yet: `base`, else `base 2`, `base 3`...
pub fn free_name(list: &[Palette], base: &str) -> String {
    let base = base.trim();
    if find(list, base).is_none() {
        return base.to_owned();
    }
    (2..)
        .map(|k| format!("{base} {k}"))
        .find(|n| find(list, n).is_none())
        .unwrap_or_else(|| base.to_owned())
}

/// Puts a palette in the list: a palette of that name is replaced. Returns its index.
pub fn put(list: &mut Vec<Palette>, mut palette: Palette) -> usize {
    palette.name = palette.name.trim().to_owned();
    palette.colors.truncate(MAX_COLORS);
    match find(list, &palette.name) {
        Some(i) => {
            list[i] = palette;
            i
        }
        None => {
            list.push(palette);
            list.len() - 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_are_kept_found_and_replaced() {
        let dir = std::env::temp_dir().join(format!("lmueditor-palettes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load(&dir).is_empty());
        let mut list = Vec::new();
        let team = Palette {
            name: "Équipe ".into(),
            colors: vec![
                Swatch {
                    color: [0, 85, 164],
                    name: "Bleu".into(),
                },
                Swatch {
                    color: [255, 255, 255],
                    name: String::new(),
                },
            ],
        };
        assert_eq!(put(&mut list, team), 0);
        assert_eq!(list[0].name, "Équipe");
        assert_eq!(find(&list, "equipe"), Some(0));
        assert_eq!(find(&list, "sponsor"), None);
        assert_eq!(free_name(&list, "Equipe"), "Equipe 2");
        assert_eq!(free_name(&list, "Sponsor"), "Sponsor");
        // The same colour once only.
        assert!(list[0].add([239, 65, 53]));
        assert!(!list[0].add([239, 65, 53]));
        assert_eq!(list[0].colors.len(), 3);
        // Kept in the library folder, names left out when empty.
        save(&dir, &list).unwrap();
        let text = std::fs::read_to_string(file(&dir)).unwrap();
        assert!(
            text.contains("Bleu") && text.matches("\"name\"").count() == 2,
            "{text}"
        );
        assert_eq!(load(&dir), list);
        // A palette of the same name is replaced.
        let again = Palette {
            name: "EQUIPE".into(),
            colors: Vec::new(),
        };
        assert_eq!(put(&mut list, again), 0);
        assert!(list[0].colors.is_empty() && list.len() == 1);
        assert_eq!(hex([0, 85, 164]), "#0055A4");
        // A broken file: no palette, no panic.
        std::fs::write(file(&dir), b"{").unwrap();
        assert!(load(&dir).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
