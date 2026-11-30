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
    "Clic : pièce · Molette : zoom · Glisser : déplacer · Double-clic ou F : ajuster · 1 : 100 %";

// --- Overlays and pieces
pub const OVERLAY_WIRE: &str = "Lignes";
pub const OVERLAY_MATERIALS: &str = "Matières";
pub const OVERLAY_PIECES: &str = "Pièces";
pub const OVERLAY_AXIS: &str = "Axe";
pub const UNDER_CURSOR: &str = "SOUS LE CURSEUR";
pub const SELECTED_PIECE: &str = "PIÈCE SÉLECTIONNÉE";
pub const TEMPLATE: &str = "TEMPLATE";
pub const MOVE_OVER_TEXTURE: &str = "Passe la souris sur la texture.";
pub const CLICK_A_PIECE: &str = "Clique une pièce sur la texture pour la sélectionner.";
pub const PIECES_LOADING: &str = "Pièces en cours de calcul…";
pub const FIELD_POSITION: &str = "Position";
pub const FIELD_COLOR: &str = "Couleur";
pub const FIELD_PIECE: &str = "Pièce";
pub const FIELD_MATERIAL: &str = "Matière";
pub const FIELD_MIRROR_POINT: &str = "Point miroir";
pub const FIELD_AREA: &str = "Surface";
pub const FIELD_MIRROR: &str = "Symétrique";
pub const FIELD_PIECES: &str = "Pièces";
pub const FIELD_AXIS: &str = "Axe";
pub const FIELD_PIECES_FROM: &str = "Pièces lues dans";
pub const OUTSIDE_PIECES: &str = "hors pièce";
pub const MATERIALS: &str = "Matières";
pub const MIRROR_CENTERED: &str = "centrée (sur l'axe)";
pub const MIRROR_NONE: &str = "pas de symétrique";
pub const FRAME_PIECE: &str = "Cadrer";
pub const FIELD_NAME: &str = "Nom";
pub const FIELD_LAYERS_HERE: &str = "Calques";

pub fn mcp_listening(addr: &str) -> String {
    format!("Claude (MCP) : {addr}")
}

pub fn mcp_error(e: &str) -> String {
    format!("Claude (MCP) indisponible : {e}")
}
pub const TRAPS: &str = "Pièges connus";
pub const FIELD_PROFILE: &str = "Profil";
pub const FIELD_PROFILE_FILE: &str = "Fichier";
pub const NO_PROFILE: &str = "aucun profil pour ce template";
pub const FIELD_AXIS_CHECK: &str = "Vérification";
pub const AXIS_MATCHES: &str = "axe conforme au profil";
pub const NOT_IN_PROFILE: &str = "Pas encore décrite dans le profil";
pub const FIELD_ROLE: &str = "Rôle";

// --- Pins
pub const TAB_PINS: &str = "Épingles";
pub const OVERLAY_PINS: &str = "Épingles";
pub const PINS: &str = "Épingles";
pub const PINS_HELP: &str = "Clic droit sur la texture pour poser une épingle ; glisser sa tête pour la déplacer ; Suppr pour l'effacer.";
pub const NO_PINS: &str = "Aucune épingle sur ce template.";
pub const PIN_COMMENT_HINT: &str = "Commentaire (« logo ici », « ça déborde »…)";
pub const PIN_KEYS: &str = "Entrée : valider · Échap : annuler";
pub const DELETE: &str = "Supprimer";
pub const SHOW: &str = "Voir";
pub const OK: &str = "OK";

pub fn pin_title(id: &str) -> String {
    format!("Épingle {id}")
}

pub fn pins_file(path: &str) -> String {
    format!("Enregistrées dans {path}")
}

pub fn pins_error(e: &str) -> String {
    format!("Épingles illisibles : {e}")
}

pub fn mirror_declared(m: u16) -> String {
    format!("{m}  (déclarée dans le profil)")
}

pub fn profile_source(file: &str, path: Option<&std::path::Path>) -> String {
    match path {
        Some(p) => p.display().to_string(),
        None => format!("{file} (intégré)"),
    }
}

pub fn pieces_named(total: usize, named: usize) -> String {
    if named == 0 {
        total.to_string()
    } else {
        format!("{total} ({named} nommées)")
    }
}

pub fn axis_mismatch(expected: u32, computed: u32) -> String {
    format!("profil {expected}, calculé {computed} : vérifier le profil")
}

pub fn profile_error(e: &str) -> String {
    format!("Profil illisible : {e}")
}

/// Name of a layer role declared in a car profile (`[layers]`).
pub fn layer_role(key: &str) -> String {
    match key {
        "lm_gt3_badges" => "badge LM GT3".to_owned(),
        "fia_aco" => "FIA | ACO".to_owned(),
        "goodyear_front_blue" => "Goodyear avant (bleu)".to_owned(),
        "right_wing_panel_cover" => "couvre le panneau d'aile droit".to_owned(),
        "corvette_rear_lettering" => "lettrage CORVETTE".to_owned(),
        "chevrolet_bowtie" => "logo Chevrolet".to_owned(),
        "sun_strip_sticker" => "sticker pare-soleil".to_owned(),
        "roof_arrows" => "flèches de toit".to_owned(),
        other => other.replace('_', " "),
    }
}

pub fn shortcut(key: &str) -> String {
    format!("Raccourci : {key}")
}

pub fn axis_label(y: f32) -> String {
    format!("axe y = {y:.0}")
}

pub fn axis_value(axis2: u32, score: f64) -> String {
    format!(
        "y = {} ({:.0} % symétrique)",
        axis2 as f32 / 2.0,
        score * 100.0
    )
}

pub fn piece_title(id: u16) -> String {
    format!("Pièce {id}")
}

pub fn piece_short(id: u16) -> String {
    format!("pièce {id}")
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

pub fn mirror_pair(m: u16, share: f32) -> String {
    format!("{m}  ({:.0} % en miroir)", share * 100.0)
}

pub fn mirror_part_of(m: u16, share: f32) -> String {
    format!("{m}, une partie ({:.0} %)", share * 100.0)
}

pub fn go_to_mirror(m: u16) -> String {
    format!("Aller à {m}")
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

pub fn mask_source(s: &lmueditor_core::pieces::MaskSource) -> String {
    use lmueditor_core::pieces::MaskSource;
    match s {
        MaskSource::MaskLayer(i) => format!("calque masque #{i}"),
        MaskSource::Wire(i) => format!("lignes (wire) #{i}"),
    }
}

pub fn pieces_error(e: &str) -> String {
    format!("Pièces introuvables : {e}")
}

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
