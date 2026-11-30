//! Every user-facing string of the interface, in one place for later translation.

use lmueditor_core::PsdError;

pub const WINDOW_TITLE: &str = "LMUEditor";
pub const MENU_FILE: &str = "Fichier";
pub const OPEN_PSD: &str = "Ouvrir un PSD…";
pub const QUIT: &str = "Quitter";
pub const DIALOG_FILTER_PSD: &str = "Template Photoshop";
pub const NO_PROJECT: &str = "Aucun template ouvert. Fichier ▸ Ouvrir un PSD… (Ctrl+O)";
pub const LAYERS: &str = "Calques";
pub const SEARCH_HINT: &str = "Rechercher un calque…";
pub const NO_MATCH: &str = "Aucun calque ne correspond.";
pub const HIDDEN: &str = "masqué";
pub const NO_PIXELS: &str = "sans pixels";
pub const SELECTED_LAYER: &str = "Calque sélectionné";
pub const FIELD_INDEX: &str = "Index";
pub const FIELD_GROUP: &str = "Groupe";
pub const FIELD_BOX: &str = "Boîte";
pub const FIELD_SIZE: &str = "Taille";
pub const FIELD_BLEND: &str = "Fusion";
pub const FIELD_OPACITY: &str = "Opacité";
pub const FIELD_MASK: &str = "Masque";
pub const FIELD_VISIBILITY: &str = "Visibilité";
pub const VISIBLE: &str = "visible";
pub const HIDDEN_BY_GROUP: &str = "masqué par son groupe";
pub const NONE: &str = "—";
pub const MASK_DISABLED: &str = "désactivé";

pub fn opening(path: &str) -> String {
    format!("Ouverture de {path}… (la première fois, les calques sont décodés : quelques secondes)")
}

pub fn opened(path: &str, layers: usize, from_cache: bool, secs: f32) -> String {
    let how = if from_cache {
        "depuis le cache"
    } else {
        "calques décodés et mis en cache"
    };
    format!("{path} — {layers} calques, ouvert en {secs:.2} s ({how})")
}

pub fn project_summary(w: u32, h: u32, layers: usize, with_pixels: usize) -> String {
    format!(
        "Texture {w} × {h} — {layers} calques, dont {with_pixels} avec des pixels.\n\
         L'affichage de la texture arrive à l'étape suivante."
    )
}

pub fn bbox(b: [i32; 4]) -> String {
    format!("({}, {}, {}, {})", b[0], b[1], b[2], b[3])
}

pub fn size(w: u32, h: u32) -> String {
    format!("{w} × {h} px")
}

pub fn blend_name(key: &str) -> String {
    let name = match key {
        "norm" => "normal",
        "scrn" => "superposition (écran)",
        "mul " => "produit",
        "over" => "incrustation",
        "pass" => "transfert",
        _ => return key.trim().to_owned(),
    };
    format!("{name} ({})", key.trim())
}

pub fn open_error(path: &str, err: &PsdError) -> String {
    let why = match err {
        PsdError::Io(e) => format!("lecture impossible ({e})"),
        PsdError::NotPsd => "ce n'est pas un fichier PSD".to_owned(),
        PsdError::Psb => "format PSB (grand document) non pris en charge".to_owned(),
        PsdError::Version(v) => format!("version de PSD {v} non prise en charge"),
        PsdError::Depth(d) => format!("profondeur {d} bits non prise en charge (8 bits attendus)"),
        PsdError::ColorMode(m) => format!("mode couleur {m} non pris en charge (RVB attendu)"),
        PsdError::Compression(c) => format!("compression de canal {c} non prise en charge"),
        PsdError::Corrupt(what) => format!("fichier tronqué ou abîmé ({what})"),
    };
    format!("Impossible d'ouvrir {path} : {why}")
}
