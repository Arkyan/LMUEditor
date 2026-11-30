//! Every user-facing string of the interface, in one place for later translation.

use lmueditor_core::PsdError;

pub const WINDOW_TITLE: &str = "LMUEditor";
pub const MENU_FILE: &str = "Fichier";
pub const OPEN_PSD: &str = "Ouvrir un PSD…";
pub const QUIT: &str = "Quitter";
pub const DIALOG_FILTER_PSD: &str = "Template Photoshop";
pub const NO_PROJECT: &str = "Aucun template ouvert. Fichier ▸ Ouvrir un PSD… (Ctrl+O)";

pub fn opened(path: &str, w: u32, h: u32) -> String {
    format!("Template ouvert : {path} ({w} × {h})")
}

pub fn open_error(path: &str, err: &PsdError) -> String {
    let why = match err {
        PsdError::Io(e) => format!("lecture impossible ({e})"),
        PsdError::NotPsd => "ce n'est pas un fichier PSD".to_owned(),
        PsdError::Psb => "format PSB (grand document) non pris en charge".to_owned(),
        PsdError::Version(v) => format!("version de PSD {v} non prise en charge"),
        PsdError::Depth(d) => format!("profondeur {d} bits non prise en charge (8 bits attendus)"),
        PsdError::ColorMode(m) => format!("mode couleur {m} non pris en charge (RVB attendu)"),
    };
    format!("Impossible d'ouvrir {path} : {why}")
}
