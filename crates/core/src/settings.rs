//! User settings, kept in `%APPDATA%\LMUEditor\settings.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::game::GameFolders;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub game: GameFolders,
    /// Where the user's liveries are kept (`None`: the default folder).
    pub library: Option<PathBuf>,
    /// The livery LMUEditor last sent to the game.
    pub sent: Option<crate::export::Sent>,
    /// The model of the Claude tab (Claude Code's alias: `opus`, `sonnet`...; `None`: its
    /// default).
    pub claude_model: Option<String>,
    /// The logo library (`None`: the default folder).
    pub logos: Option<PathBuf>,
    /// The user's own ready-made requests for the Claude tab.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<String>,
    /// A version the user chose not to install: the check at start-up does not offer it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_update: Option<String>,
}

impl Settings {
    /// Where the logo library is.
    pub fn logos_dir(&self) -> PathBuf {
        self.logos.clone().unwrap_or_else(crate::logos::default_dir)
    }
}

pub fn settings_path() -> PathBuf {
    let base = crate::dirs::config();
    base.join("LMUEditor").join("settings.json")
}

impl Settings {
    /// Reads the settings; missing or unreadable file gives the defaults.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(tmp, path)
    }

    /// Loads the settings; folders never set are filled by detecting the game.
    pub fn load() -> Self {
        let mut s = Self::load_from(&settings_path());
        if s.game.templates.is_none() || s.game.liveries.is_none() {
            let found = crate::game::detect();
            s.game.templates = s.game.templates.or(found.templates);
            s.game.liveries = s.game.liveries.or(found.liveries);
        }
        s
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&settings_path())
    }

    /// The folder of the user's liveries.
    pub fn library_dir(&self) -> PathBuf {
        self.library
            .clone()
            .unwrap_or_else(crate::library::default_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_defaults() {
        let dir = std::env::temp_dir().join(format!("lmueditor-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(Settings::load_from(&path), Settings::default());
        let s = Settings {
            game: GameFolders {
                templates: Some("D:/LMU/Support/LiveryTemplates".into()),
                liveries: None,
            },
            library: Some("D:/Livrées".into()),
            sent: None,
            claude_model: Some("sonnet".into()),
            logos: None,
            requests: vec!["Numéro 23 sur les portières".into()],
            skipped_update: Some("0.2.0".into()),
        };
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), s);
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
