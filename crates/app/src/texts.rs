//! Every user-facing string of the interface, in one place for later translation.

use lmueditor_core::PsdError;

pub const WINDOW_TITLE: &str = "LMUEditor";
pub const OPEN_PSD: &str = "Ouvrir un PSD…";
pub const OPEN_PSD_HINT: &str = "Ouvrir un fichier PSD (Ctrl+O)";
pub const DIALOG_FILTER_PSD: &str = "Template Photoshop";
pub const NO_PROJECT_TITLE: &str = "Aucun template ouvert";
pub const NO_PROJECT_HELP: &str =
    "Choisis une voiture dans la liste à gauche, ou ouvre un PSD avec Ctrl+O.";
pub const LOADING: &str = "Ouverture du template…";
pub const LOADING_FIRST: &str =
    "La première ouverture décode les calques (environ une seconde), ensuite c'est immédiat.";
pub const VIEW_HELP: &str =
    "Molette : zoom · Glisser : déplacer · Double-clic ou F : ajuster · 1 : 100 %";

// --- Layers
pub const LAYERS: &str = "Calques";
pub const SEARCH_HINT: &str = "Rechercher un calque…";
pub const NO_MATCH: &str = "Aucun calque ne correspond.";
pub const EYE_HINT: &str = "Afficher / masquer · Alt+clic : solo";
pub const HIDDEN: &str = "masqué";
pub const HIDDEN_IN_PSD: &str = "Masqué dans le PSD";
pub const NO_PIXELS: &str = "Sans pixels";
pub const FIELD_INDEX: &str = "Index";
pub const FIELD_GROUP: &str = "Groupe";
pub const FIELD_BOX: &str = "Boîte";
pub const FIELD_SIZE: &str = "Taille";
pub const FIELD_BLEND: &str = "Fusion";
pub const FIELD_OPACITY: &str = "Opacité";
pub const FIELD_MASK: &str = "Masque";
pub const FIELD_IN_PSD: &str = "Dans le PSD";
pub const FIELD_IN_VIEW: &str = "À l'écran";
pub const VISIBLE: &str = "visible";
pub const HIDDEN_BY_GROUP: &str = "masqué par son groupe";
pub const NONE: &str = "—";
pub const MASK_DISABLED: &str = "désactivé";

pub fn visible_count(shown: usize, total: usize) -> String {
    format!("{shown} / {total} affichés")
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

// --- Status bar
pub fn opened(layers: usize, from_cache: bool, secs: f32) -> String {
    let how = if from_cache {
        "depuis le cache"
    } else {
        "décodé et mis en cache"
    };
    format!("{layers} calques · ouvert en {secs:.2} s ({how})")
}

pub fn zoom(pixel_zoom: f32) -> String {
    format!("{:.0} %", pixel_zoom * 100.0)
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

// --- Game folders (settings window) and template browser
pub const MENU_SETTINGS: &str = "Dossiers du jeu";
pub const SETTINGS_TITLE: &str = "Dossiers du jeu";
pub const TEMPLATES_DIR: &str = "Templates de livrées";
pub const TEMPLATES_DIR_HELP: &str = r"Le dossier Support\LiveryTemplates du jeu (ou une copie) : ses PSD apparaissent dans l'onglet Templates.";
pub const LIVERIES_DIR: &str = r"Livrées perso (UserData\Liveries)";
pub const LIVERIES_DIR_HELP: &str = "Là où le jeu lit tes livrées. Servira à l'export en v1 : pour l'instant, LMUEditor n'y écrit rien.";
pub const BROWSE: &str = "Parcourir…";
pub const CLEAR: &str = "Effacer";
pub const NOT_SET: &str = "non défini";
pub const DETECT_GAME: &str = "Détecter le jeu (Steam)";
pub const GAME_FOUND: &str = "Le Mans Ultimate trouvé : dossiers remplis.";
pub const GAME_NOT_FOUND: &str = "Le Mans Ultimate introuvable dans les bibliothèques Steam.";
pub const DIR_MISSING: &str = "Dossier introuvable.";
pub const NO_TEMPLATE_IN_DIR: &str = "Aucun fichier PSD dans ce dossier.";
pub const LIVERIES_NOT_CREATED: &str =
    "Ce dossier n'existe pas encore (normal avant la première livrée perso).";
pub const TAB_TEMPLATES: &str = "Templates";
pub const TAB_LAYERS: &str = "Calques";
pub const TEMPLATES_NOT_SET: &str =
    "Dossier des templates non défini : bouton « Dossiers du jeu » en haut à droite.";
pub const SEARCH_CAR_HINT: &str = "Rechercher une voiture…";
pub const CLASS_HYPERCAR: &str = "HYPERCAR";
pub const CLASS_LMP2: &str = "LMP2";
pub const CLASS_LMP3: &str = "LMP3";
pub const CLASS_GTE: &str = "GTE";
pub const CLASS_GT3: &str = "LMGT3";
pub const CLASS_OTHER: &str = "AUTRES";
pub const SETTINGS_SAVE_FAILED: &str = "Impossible d'enregistrer les réglages";

pub fn templates_found(n: usize) -> String {
    format!("{n} templates trouvés")
}

pub fn liveries_found(n: usize) -> String {
    format!("Dossier présent ({n} éléments)")
}

pub fn template_hover(path: &str, cached: bool) -> String {
    if cached {
        format!("{path}\nDéjà en cache : ouverture immédiate")
    } else {
        format!("{path}\nPremière ouverture : les calques seront décodés (environ une seconde)")
    }
}
