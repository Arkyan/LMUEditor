//! Pins: points on the texture with a comment, saved in `<psd name>.pins.json` next to the PSD
//! (or in `%APPDATA%\LMUEditor\pins` when the PSD is inside the game folder, which v0 never
//! writes to). This file is the first piece of the future project format.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: String,
    pub x: u32,
    pub y: u32,
    /// Piece under the pin (`null` outside any piece).
    pub piece: Option<u16>,
    pub comment: String,
    /// RFC 3339 with the local offset, e.g. `2026-11-30T11:05:00+01:00`.
    pub created: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PinFile {
    version: u32,
    psd: String,
    pins: Vec<Pin>,
}

#[derive(Debug, thiserror::Error)]
pub enum PinsError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unreadable pins file: {0}")]
    Format(String),
    #[error("pins file version {0} is newer than this editor")]
    Version(u32),
}

/// The pins of one template, bound to their file.
#[derive(Debug, Clone)]
pub struct Pins {
    pub path: PathBuf,
    psd_name: String,
    pub pins: Vec<Pin>,
}

/// Where the pins of a PSD are kept.
pub fn pins_path(psd: &Path) -> PathBuf {
    let name = psd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file = format!(
        "{}.pins.json",
        name.strip_suffix(".psd")
            .or(name.strip_suffix(".PSD"))
            .unwrap_or(&name)
    );
    if in_game_folder(psd) {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        return base.join("LMUEditor").join("pins").join(file);
    }
    psd.parent().unwrap_or(Path::new(".")).join(file)
}

/// Inside an installed game: some ancestor folder is "Le Mans Ultimate".
pub fn in_game_folder(path: &Path) -> bool {
    path.ancestors()
        .filter_map(Path::file_name)
        .any(|n| n.to_string_lossy().eq_ignore_ascii_case("Le Mans Ultimate"))
}

/// Current local time as RFC 3339 with offset, to the second.
pub fn now() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

impl Pins {
    /// Reads the pins of a PSD; no file yet means no pins.
    pub fn load(psd: &Path) -> Result<Self, PinsError> {
        Self::load_from(pins_path(psd), psd)
    }

    pub fn load_from(path: PathBuf, psd: &Path) -> Result<Self, PinsError> {
        let psd_name = psd
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pins = match std::fs::read(&path) {
            Ok(bytes) => {
                let f: PinFile =
                    serde_json::from_slice(&bytes).map_err(|e| PinsError::Format(e.to_string()))?;
                if f.version > VERSION {
                    return Err(PinsError::Version(f.version));
                }
                f.pins
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        Ok(Pins {
            path,
            psd_name,
            pins,
        })
    }

    /// Pins that live in a livery project instead of their own file (never `save`d).
    pub fn in_project(pins: Vec<Pin>) -> Self {
        Pins {
            path: PathBuf::new(),
            psd_name: String::new(),
            pins,
        }
    }

    /// Writes the file (through a temporary file, so a crash never leaves half a file).
    /// With no pins left, the file is removed.
    pub fn save(&self) -> Result<(), PinsError> {
        if self.pins.is_empty() {
            match std::fs::remove_file(&self.path) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = PinFile {
            version: VERSION,
            psd: self.psd_name.clone(),
            pins: self.pins.clone(),
        };
        let json =
            serde_json::to_vec_pretty(&file).map_err(|e| PinsError::Format(e.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    fn next_id(&self) -> String {
        let n = self
            .pins
            .iter()
            .filter_map(|p| p.id.strip_prefix('p')?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("p{}", n + 1)
    }

    /// Adds a pin and returns its id.
    pub fn add(&mut self, x: u32, y: u32, piece: Option<u16>, comment: &str) -> String {
        let id = self.next_id();
        self.pins.push(Pin {
            id: id.clone(),
            x,
            y,
            piece,
            comment: comment.to_owned(),
            created: now(),
        });
        id
    }

    pub fn get(&self, id: &str) -> Option<&Pin> {
        self.pins.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Pin> {
        self.pins.iter_mut().find(|p| p.id == id)
    }

    pub fn move_to(&mut self, id: &str, x: u32, y: u32, piece: Option<u16>) -> bool {
        match self.get_mut(id) {
            Some(p) => {
                (p.x, p.y, p.piece) = (x, y, piece);
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.pins.len();
        self.pins.retain(|p| p.id != id);
        self.pins.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_psd(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lmueditor-pins-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("Template_GT3_BMWM4LMGT3_2025.psd")
    }

    #[test]
    fn file_sits_next_to_the_psd_except_in_the_game() {
        assert_eq!(
            pins_path(Path::new("D:/t/Template_X.psd")),
            Path::new("D:/t/Template_X.pins.json")
        );
        let game =
            Path::new("C:/Steam/steamapps/common/Le Mans Ultimate/Support/LiveryTemplates/T.psd");
        let p = pins_path(game);
        assert!(!p.starts_with("C:/Steam"));
        assert!(p.ends_with("T.pins.json"));
    }

    #[test]
    fn pins_survive_a_reload() {
        let psd = temp_psd("reload");
        let mut pins = Pins::load(&psd).unwrap();
        assert!(pins.pins.is_empty());
        let a = pins.add(
            446,
            3135,
            Some(38),
            "emblème elf ici, sous l'antibrouillard",
        );
        let b = pins.add(10, 20, None, "");
        assert_eq!((a.as_str(), b.as_str()), ("p1", "p2"));
        pins.move_to(&b, 2545, 3465, Some(84));
        pins.get_mut(&b).unwrap().comment = "ça déborde".into();
        pins.save().unwrap();

        let again = Pins::load(&psd).unwrap();
        assert_eq!(again.pins, pins.pins);
        assert_eq!(again.get("p2").unwrap().piece, Some(84));

        // Format of the architecture document.
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(pins_path(&psd)).unwrap()).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["psd"], "Template_GT3_BMWM4LMGT3_2025.psd");
        assert_eq!(json["pins"][0]["id"], "p1");
        assert_eq!(json["pins"][0]["piece"], 38);
        assert_eq!(json["pins"][1]["comment"], "ça déborde");
        let created = json["pins"][0]["created"].as_str().unwrap();
        assert_eq!(
            created.len(),
            "2026-11-30T11:05:00+01:00".len(),
            "{created}"
        );

        // Ids keep growing after a removal; an empty list removes the file.
        let mut again = again;
        again.remove("p1");
        assert_eq!(again.add(0, 0, None, ""), "p3");
        again.pins.clear();
        again.save().unwrap();
        assert!(!pins_path(&psd).exists());
        std::fs::remove_dir_all(psd.parent().unwrap()).unwrap();
    }

    #[test]
    fn reads_the_documented_example() {
        let psd = temp_psd("example");
        std::fs::write(
            pins_path(&psd),
            r#"{
  "version": 1,
  "psd": "Template_GT3_BMWM4LMGT3_2025.psd",
  "pins": [
    {"id": "p1", "x": 446, "y": 3135, "piece": 38,
     "comment": "emblème elf ici, sous l'antibrouillard", "created": "2026-11-30T11:05:00+01:00"}
  ]
}"#,
        )
        .unwrap();
        let pins = Pins::load(&psd).unwrap();
        assert_eq!(pins.pins[0].x, 446);
        assert_eq!(pins.pins[0].created, "2026-11-30T11:05:00+01:00");
        std::fs::write(pins_path(&psd), "{ not json").unwrap();
        assert!(matches!(Pins::load(&psd), Err(PinsError::Format(_))));
        std::fs::remove_dir_all(psd.parent().unwrap()).unwrap();
    }
}
