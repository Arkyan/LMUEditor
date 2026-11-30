//! Every user-facing string of the interface, in one place for later translation.

use lmueditor_core::PsdError;

pub const WINDOW_TITLE: &str = "LMUEditor";
pub const DIALOG_FILTER_PSD: &str = "Template Photoshop";
pub const LOADING: &str = "Ouverture du template…";
pub const LOADING_FIRST: &str =
    "La première ouverture décode les calques (environ une seconde), ensuite c'est immédiat.";
pub const CLOSE: &str = "Fermer";
pub const DONE: &str = "Terminé";
pub const OK: &str = "OK";
pub const DELETE: &str = "Supprimer";
pub const NONE: &str = "—";

// --- Toolbar
pub const APP_NAME: &str = "LMUEditor";
pub const CHOOSE_TEMPLATE_HINT: &str = "Changer de template";
pub const OVERLAY_WIRE: &str = "Lignes";
pub const OVERLAY_MATERIALS: &str = "Matières";
pub const OVERLAY_OUTLINES: &str = "Contours";
pub const OVERLAY_AXIS: &str = "Axe";
pub const OVERLAY_PINS: &str = "Épingles";
pub const TIP_WIRE: &str = "Lignes du maillage de la voiture (W)";
pub const TIP_MATERIALS: &str = "Matières : carbone en rouge, autre en vert, sticker en bleu (M)";
pub const TIP_OUTLINES: &str = "Contours des pièces (P)";
pub const TIP_AXIS: &str = "Axe de symétrie gauche / droite (A)";
pub const TIP_PINS: &str = "Épingles (E)";
pub const ZOOM_IN: &str = "Zoomer";
pub const ZOOM_OUT: &str = "Dézoomer";
pub const ZOOM_FIT: &str = "Ajuster à la fenêtre (F)";
pub const HELP: &str = "Raccourcis";
pub const MENU_SETTINGS: &str = "Dossiers du jeu";

/// Shortcut list of the help popup: (keys, what they do).
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Clic", "Sélectionner une pièce"),
    ("Clic droit", "Poser une épingle"),
    ("Molette", "Zoomer"),
    ("Glisser", "Déplacer la vue"),
    ("Double-clic, F", "Ajuster à la fenêtre"),
    ("1", "Zoom 100 %"),
    ("W  M  P  A  E", "Lignes, matières, contours, axe, épingles"),
    ("Alt + clic sur un œil", "Isoler un calque"),
    ("Suppr", "Supprimer l'épingle sélectionnée"),
    ("Ctrl + O", "Ouvrir un PSD"),
];

pub fn zoom(pixel_zoom: f32) -> String {
    format!("{:.0} %", pixel_zoom * 100.0)
}

// --- Template browser
pub const BROWSER_TITLE: &str = "Templates";
pub const OPEN_PSD: &str = "Ouvrir un PSD…";
pub const OPEN_PSD_HINT: &str = "Ouvrir un fichier PSD hors de la liste (Ctrl+O)";
pub const SEARCH_CAR_HINT: &str = "Rechercher une voiture";
pub const CLASS_ALL: &str = "Toutes";
pub const CLASS_HYPERCAR: &str = "Hypercar";
pub const CLASS_LMP2: &str = "LMP2";
pub const CLASS_LMP3: &str = "LMP3";
pub const CLASS_GTE: &str = "GTE";
pub const CLASS_GT3: &str = "LMGT3";
pub const CLASS_OTHER: &str = "Autres";
pub const NO_CAR_MATCH: &str = "Aucune voiture ne correspond.";
pub const TEMPLATES_NOT_SET: &str = "Dossier des templates non défini";
pub const TEMPLATES_NOT_SET_HELP: &str =
    "Indique le dossier Support\\LiveryTemplates du jeu pour voir ses voitures ici.";
pub const CHOOSE_FOLDER: &str = "Choisir le dossier";
pub const DIR_MISSING: &str = "Dossier introuvable";

// --- Game folders dialog
pub const SETTINGS_TITLE: &str = "Dossiers du jeu";
pub const TEMPLATES_DIR: &str = "Templates de livrées";
pub const TEMPLATES_DIR_HELP: &str = r"Le dossier Support\LiveryTemplates du jeu, ou une copie : ses voitures apparaissent dans la liste.";
pub const LIVERIES_DIR: &str = r"Livrées perso (UserData\Liveries)";
pub const LIVERIES_DIR_HELP: &str =
    "Là où le jeu lit tes livrées. Servira à l'export ; pour l'instant, LMUEditor n'y écrit rien.";
pub const BROWSE: &str = "Parcourir…";
pub const CLEAR: &str = "Effacer";
pub const NOT_SET: &str = "non défini";
pub const DETECT_GAME: &str = "Détecter le jeu (Steam)";
pub const GAME_FOUND: &str = "Le Mans Ultimate trouvé : dossiers remplis.";
pub const GAME_NOT_FOUND: &str = "Le Mans Ultimate introuvable dans les bibliothèques Steam.";
pub const NO_TEMPLATE_IN_DIR: &str = "Aucun fichier PSD dans ce dossier";
pub const LIVERIES_NOT_CREATED: &str =
    "Ce dossier n'existe pas encore (normal avant la première livrée perso)";
pub const SETTINGS_SAVE_FAILED: &str = "Impossible d'enregistrer les réglages";

pub fn templates_found(n: usize) -> String {
    format!("{n} templates trouvés")
}

pub fn liveries_found(n: usize) -> String {
    format!("Dossier présent ({n} éléments)")
}

// --- Layers
pub const TAB_LAYERS: &str = "Calques";
pub const SEARCH_HINT: &str = "Rechercher un calque";
pub const NO_MATCH: &str = "Aucun calque ne correspond.";
pub const EYE_HINT: &str = "Afficher / masquer · Alt + clic : isoler";
pub const HIDDEN: &str = "masqué";
pub const VISIBLE: &str = "visible";
pub const HIDDEN_BY_GROUP: &str = "masqué par son groupe";
pub const FIELD_ROLE: &str = "Rôle";
pub const FIELD_GROUP: &str = "Groupe";
pub const FIELD_BOX: &str = "Boîte";
pub const FIELD_SIZE: &str = "Taille";
pub const FIELD_BLEND: &str = "Fusion";
pub const FIELD_OPACITY: &str = "Opacité";
pub const FIELD_IN_PSD: &str = "Dans le PSD";
pub const FIELD_IN_VIEW: &str = "À l'écran";

pub fn bbox(b: [i32; 4]) -> String {
    format!("{}, {} → {}, {}", b[0], b[1], b[2], b[3])
}

pub fn size(w: u32, h: u32) -> String {
    format!("{w} × {h} px")
}

pub fn blend_name(key: &str) -> String {
    match key {
        "norm" => "normal".to_owned(),
        "scrn" => "superposition (écran)".to_owned(),
        "mul " => "produit".to_owned(),
        "over" => "incrustation".to_owned(),
        "pass" => "transfert".to_owned(),
        _ => key.trim().to_owned(),
    }
}

/// Name of a layer role declared in a car profile (`[layers]`).
pub fn layer_role(key: &str) -> String {
    match key {
        "lm_gt3_badges" => "badge LM GT3".to_owned(),
        "fia_aco" => "FIA | ACO".to_owned(),
        "goodyear_front_blue" => "Goodyear avant (bleu)".to_owned(),
        "right_wing_panel_cover" => "couvre l'aile droite".to_owned(),
        "corvette_rear_lettering" => "lettrage CORVETTE".to_owned(),
        "chevrolet_bowtie" => "logo Chevrolet".to_owned(),
        "sun_strip_sticker" => "sticker pare-soleil".to_owned(),
        "roof_arrows" => "flèches de toit".to_owned(),
        other => other.replace('_', " "),
    }
}

// --- Inspector
pub const UNDER_CURSOR: &str = "Sous le curseur";
pub const SELECTED_PIECE: &str = "Pièce sélectionnée";
pub const TEMPLATE: &str = "Template";
pub const CLICK_A_PIECE: &str = "Clique une pièce sur la texture pour la sélectionner.";
pub const PIECES_LOADING: &str = "Pièces en cours de calcul…";
pub const FIELD_POSITION: &str = "Position";
pub const FIELD_COLOR: &str = "Couleur";
pub const FIELD_PIECE: &str = "Pièce";
pub const FIELD_MATERIAL: &str = "Matière";
pub const FIELD_LAYERS_HERE: &str = "Calques";
pub const FIELD_MIRROR_POINT: &str = "Point miroir";
pub const FIELD_AREA: &str = "Surface";
pub const FIELD_MIRROR: &str = "Symétrique";
pub const FIELD_PIECES: &str = "Pièces";
pub const FIELD_AXIS: &str = "Axe";
pub const FIELD_AXIS_CHECK: &str = "Attention";
pub const FIELD_PROFILE: &str = "Profil";
pub const FIELD_PROFILE_FILE: &str = "Fichier";
pub const OUTSIDE_PIECES: &str = "hors pièce";
pub const UNNAMED_PIECE: &str = "Pièce sans nom";
pub const MATERIALS: &str = "Matières";
pub const TRAPS: &str = "Pièges connus";
pub const MIRROR_CENTERED: &str = "centrée sur l'axe";
pub const MIRROR_NONE: &str = "aucune";
pub const MIRROR_TAG: &str = "Symétrique";
pub const FRAME_PIECE: &str = "Cadrer";
pub const GO_TO_MIRROR: &str = "Voir la symétrique";
pub const NO_PROFILE: &str = "aucun pour ce template";

pub fn mirror_pair(name: Option<&str>, share: Option<f32>) -> String {
    let who = name.unwrap_or("oui");
    match share {
        Some(s) => format!("{who} · {:.0} %", s * 100.0),
        None => who.to_owned(),
    }
}

pub fn mirror_part_of(name: Option<&str>) -> String {
    match name {
        Some(n) => format!("dans une partie de « {n} »"),
        None => "dans une partie d'une autre pièce".to_owned(),
    }
}

pub fn pixels(n: u64) -> String {
    // 1833186 -> "1 833 186 px" (narrow no-break spaces)
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    format!("{out} px")
}

pub fn material(m: lmueditor_core::pieces::Material) -> &'static str {
    use lmueditor_core::pieces::Material;
    match m {
        Material::Paint => "peinture",
        Material::Carbon => "carbone",
        Material::Other => "autre matière",
        Material::Sticker => "sticker",
    }
}

pub fn axis_label(y: f32) -> String {
    format!("axe y = {y:.0}")
}

pub fn axis_value(axis2: u32, score: f64) -> String {
    format!(
        "y = {} · {:.0} % symétrique",
        axis2 as f32 / 2.0,
        score * 100.0
    )
}

pub fn axis_mismatch(expected: u32, computed: u32) -> String {
    format!("axe du profil {expected}, calculé {computed}")
}

pub fn pieces_named(total: usize, named: usize) -> String {
    if named == 0 {
        total.to_string()
    } else {
        format!("{total}, dont {named} nommées")
    }
}

pub fn profile_source(file: &str, path: Option<&std::path::Path>) -> String {
    match path {
        Some(p) => p.display().to_string(),
        None => format!("{file} (intégré)"),
    }
}

pub fn pieces_error(e: &str) -> String {
    format!("Pièces introuvables : {e}")
}

pub fn profile_error(e: &str) -> String {
    format!("Profil illisible : {e}")
}

// --- Pins
pub const TAB_PINS: &str = "Épingles";
pub const NO_PINS: &str = "Aucune épingle";
pub const PINS_HELP: &str = "Clic droit sur la texture pour en poser une.";
pub const PIN_COMMENT_HINT: &str = "Commentaire (« logo ici », « ça déborde »…)";
pub const PIN_KEYS: &str = "Entrée : valider · Échap : annuler";
pub const SHOW: &str = "Voir dans la texture";

pub fn pin_title(id: &str) -> String {
    format!("Épingle {id}")
}

pub fn pins_file(path: &str) -> String {
    format!("Enregistrées dans {path}")
}

pub fn pins_error(e: &str) -> String {
    format!("Épingles illisibles : {e}")
}

// --- Status bar
pub const MCP_ON: &str = "Claude connecté";
pub const MCP_OFF: &str = "Claude indisponible";

pub fn opened(layers: usize, from_cache: bool, secs: f32) -> String {
    let how = if from_cache {
        "depuis le cache"
    } else {
        "décodé et mis en cache"
    };
    format!("{layers} calques · ouvert en {secs:.2} s ({how})")
}

pub fn mcp_listening(addr: &str) -> String {
    format!(
        "Les outils MCP de LMUEditor répondent sur {addr} : Claude peut lire ce que tu regardes."
    )
}

pub fn mcp_error(e: &str) -> String {
    format!("Le serveur MCP n'a pas démarré : {e}")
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
