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
pub const TIP_WIRE: &str =
    "Lignes du maillage par-dessus tout, pour dessiner en les suivant ; jamais dans la livrée (W)";
pub const TIP_MATERIALS: &str = "Matières : carbone en rouge, autre en vert, sticker en bleu (M)";
pub const TIP_OUTLINES: &str = "Contours des pièces (P)";
pub const TIP_PINS: &str = "Épingles (E)";
pub const VIEW_MENU: &str = "Affichage";
pub const VIEW_LIVERY: &str = "Livrée (L)";
pub const VIEW_MATERIALS: &str = "Matières (M)";
pub const VIEW_OUTLINES: &str = "Contours des pièces (P)";
pub const VIEW_WIRE: &str = "Maillage (W)";
pub const VIEW_PINS: &str = "Épingles (E)";
pub const LIVERY_HIDDEN: &str = "livrée masquée";
pub const MORE_MENU: &str = "Fichier";
pub const EXPORT_ONLY: &str = "Exporter sans envoyer au jeu";
pub const MENU_SETTINGS_LONG: &str = "Dossiers du jeu et des livrées…";
pub const OPEN_LIVERY: &str = "Ouvrir une livrée";
pub const OPEN_LIVERY_HINT: &str = "Afficher un customskin.tga (ou PNG) sur ce template. On peut aussi glisser le fichier sur la fenêtre.";
pub const CLOSE_LIVERY: &str = "Fermer la livrée";
pub const DIALOG_FILTER_LIVERY: &str = "Livrée (TGA, PNG, JPEG, BMP)";
pub const LIVERY_NEEDS_TEMPLATE: &str =
    "Ouvre d'abord le template de la voiture : la livrée s'affiche par-dessus.";
pub const FIELD_LIVERY: &str = "Livrée";
pub const FIELD_LIVERY_REGION: &str = "Matières";
pub const LIVERY_REGION_FOUND: &str = "carte des matières lue";
pub const LIVERY_REGION_MISSING: &str = "celles du template";

pub fn livery_error(path: &str, e: &str) -> String {
    format!("Impossible d'ouvrir la livrée {path} : {e}")
}

pub const ZOOM_IN: &str = "Zoomer";
pub const ZOOM_OUT: &str = "Dézoomer";
pub const ZOOM_FIT: &str = "Ajuster à la fenêtre (F)";
pub const HELP: &str = "Raccourcis";
pub const MENU_SETTINGS: &str = "Dossiers";

/// Shortcut list of the help popup: (keys, what they do).
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Clic", "Sélectionner une pièce"),
    ("Clic droit", "Poser une épingle"),
    ("Molette", "Zoomer"),
    ("Glisser", "Déplacer la vue"),
    ("Double-clic, F", "Ajuster à la fenêtre"),
    ("1", "Zoom 100 %"),
    ("W  M  P  E", "Lignes, matières, contours, épingles"),
    ("L", "Afficher / masquer la livrée"),
    (
        "Glisser un fichier",
        "Ouvrir un PSD, importer une image de livrée",
    ),
    ("Alt + clic sur un œil", "Isoler un calque"),
    ("Suppr", "Supprimer l'épingle ou le calque sélectionné"),
    ("Ctrl + Z, Ctrl + Y", "Annuler, rétablir"),
    ("Ctrl + D", "Dupliquer le calque"),
    ("Flèches", "Déplacer le calque (Maj : 10 px)"),
    ("Maj en tournant", "Par pas de 15°"),
    ("Ctrl + S", "Enregistrer la livrée"),
    ("Ctrl + N", "Nouvelle livrée (depuis l'accueil)"),
    ("Ctrl + O", "Ouvrir un PSD"),
];

pub fn zoom(pixel_zoom: f32) -> String {
    format!("{:.0} %", pixel_zoom * 100.0)
}

// --- Home: the library of liveries
pub const HOME: &str = "Accueil : mes livrées (la livrée ouverte est enregistrée)";
pub const MY_LIVERIES: &str = "Mes livrées";
pub const NEW_LIVERY: &str = "Nouvelle livrée";
pub const BROWSE_TEMPLATES: &str = "Templates";
pub const BROWSE_TEMPLATES_HINT: &str = "Regarder un template seul, sans créer de livrée";
pub const SEARCH_LIVERY_HINT: &str = "Rechercher une livrée ou une voiture";
pub const NO_LIVERY: &str = "Aucune livrée pour l'instant";
pub const NO_LIVERY_HELP: &str =
    "Choisis une voiture, donne un nom : la livrée est rangée dans son propre dossier.";
pub const NO_LIVERY_MATCH: &str = "Aucune livrée ne correspond.";
pub const OPEN: &str = "Ouvrir";
pub const RENAME: &str = "Renommer";
pub const DUPLICATE: &str = "Dupliquer";
pub const SHOW_IN_EXPLORER: &str = "Afficher dans l'Explorateur";
pub const OPEN_LIBRARY_FOLDER: &str = "Ouvrir le dossier de mes livrées";
pub const CANCEL: &str = "Annuler";
pub const CREATE: &str = "Créer";
pub const LIVERY_NAME: &str = "Nom";
pub const LIVERY_NAME_HINT: &str = "Nom de la livrée";
pub const LIVERY_CAR: &str = "Voiture";
pub const RENAME_TITLE: &str = "Renommer la livrée";
pub const DUPLICATE_TITLE: &str = "Dupliquer la livrée";
pub const DELETE_TITLE: &str = "Supprimer la livrée";
pub const SAVE: &str = "Enregistrer";
pub const IMPORT_LIVERY_HINT: &str = "Copier un customskin.tga (ou PNG) dans le dossier de la livrée et l'afficher. On peut aussi glisser le fichier sur la fenêtre.";
pub const OPEN_DOC_FOLDER: &str = "Ouvrir le dossier de la livrée";
pub const TEMPLATE_MISSING: &str =
    "Le template de cette livrée est introuvable : vérifie le dossier des templates.";
pub const LIBRARY_DIR: &str = "Mes livrées";
pub const LIBRARY_DIR_HELP: &str =
    "Là où LMUEditor range tes livrées : un dossier par voiture, puis un dossier par livrée.";

pub fn card_actions(name: &str) -> String {
    format!("Actions pour {name}")
}

pub fn delete_question(name: &str) -> String {
    format!("« {name} » et tout son dossier partent à la corbeille.")
}

pub fn copy_name(name: &str) -> String {
    format!("{name} (copie)")
}

/// Name of the copy of a layer on the other side of the car, once separated.
pub fn other_side_name(name: &str) -> String {
    format!("{name} (autre côté)")
}

pub fn livery_count(n: usize) -> String {
    match n {
        0 => "aucune livrée".to_owned(),
        1 => "1 livrée".to_owned(),
        n => format!("{n} livrées"),
    }
}

pub fn library_default(dir: &str, n: usize) -> String {
    format!("Dossier par défaut : {dir} ({})", livery_count(n))
}

/// "30 nov. 2026"
pub fn short_date(year: u32, month: u32, day: u32) -> String {
    const MONTHS: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let m = MONTHS[(month as usize).clamp(1, 12) - 1];
    format!("{day} {m} {year}")
}

pub fn modified_on(year: u32, month: u32, day: u32) -> String {
    format!("Modifiée le {}", short_date(year, month, day))
}

pub fn library_error(e: &str) -> String {
    format!("Opération impossible : {e}")
}

pub fn saved_in(dir: &str) -> String {
    format!("Livrée enregistrée dans {dir}")
}

pub fn save_error(e: &str) -> String {
    format!("Livrée non enregistrée : {e}")
}

// --- Livery editing
pub const TAB_LIVERY: &str = "Livrée";
pub const BASE_IMAGE: &str = "Image de base";
pub const IMPORT_BASE: &str = "Image de base (livrée existante)…";
pub const REPLACE_BASE: &str = "Remplacer l'image de base…";
pub const REMOVE_BASE: &str = "Retirer l'image de base (le fichier reste dans sources)";
pub const SPLITTING: &str = "Découpage…";
pub const SPLIT_BASE_HINT: &str = "Refaire l'image de base en calques modifiables : la couleur de chaque pièce devient un aplat, les bandes et disques unis des zones, les logos, numéros et motifs des images découpées à leur place (dans sources\\elements) ; un logo présent des deux côtés devient un seul calque avec sa copie en miroir. L'image de base est ensuite retirée ; Ctrl+Z annule tout le découpage.";

pub fn split_done(fills: usize, elements: usize, mirrored: usize, fidelity: f32) -> String {
    let mirrored = match mirrored {
        0 => String::new(),
        1 => ", dont 1 avec sa copie de l'autre côté".to_owned(),
        n => format!(", dont {n} avec leur copie de l'autre côté"),
    };
    format!(
        "Image découpée : {fills} aplats et {elements} éléments ajoutés{mirrored} ({:.1} % de la livrée redonnés à l'identique)",
        fidelity * 100.0
    )
}

/// Name of a plain rectangle or ellipse cut out of the base image.
pub fn zone_name(piece: &str, n: usize) -> String {
    format!("{piece} – zone {n}")
}

pub const SPLIT_NEEDS_BASE: &str =
    "Rien à découper : ouvre une livrée qui a une image de base (onglet Livrée).";
pub const SPLIT_LIVERY_CLOSED: &str = "la livrée a été fermée avant la fin du découpage";

pub fn split_error(e: &str) -> String {
    format!("Découpage impossible : {e}")
}

/// Name of a layer cut out of the base image.
pub fn element_name(piece: &str, n: usize) -> String {
    format!("{piece} – élément {n}")
}

pub fn whole_piece_name(piece: &str) -> String {
    format!("{piece} – image")
}

pub fn piece_number(id: u16) -> String {
    format!("Pièce {id}")
}
pub const LIVERY_LAYERS: &str = "Calques";
pub const ADD_LAYER: &str = "Ajouter un calque";
pub const ADD_ZONE: &str = "Zone rectangulaire";
pub const ZONE_NAME: &str = "Zone";
pub const ADD_ZONE_HINT: &str =
    "Un rectangle de couleur, à placer et étirer : une partie de pièce, un fond de logo";
pub const ADD_ELLIPSE: &str = "Zone ronde";
pub const ELLIPSE_NAME: &str = "Ellipse";
pub const ADD_ELLIPSE_HINT: &str = "Un rond ou une ellipse de couleur (un fond de numéro)";
pub const ADD_BAND: &str = "Bande";
pub const BAND_NAME: &str = "Bande";
pub const ADD_BAND_HINT: &str =
    "Une bande le long de la voiture, sur son axe, avec un liseré de chaque côté";
pub const ADD_FILL: &str = "Aplat";
pub const ADD_FILL_HINT: &str =
    "Peindre d'une couleur la pièce sélectionnée, ou toutes les pièces si aucune ne l'est";
pub const ADD_IMAGE: &str = "Image";
pub const ADD_IMAGE_HINT: &str =
    "Ajouter un logo (PNG, JPEG, TGA) : il est copié dans le dossier sources de la livrée";
pub const ADD_TEXT: &str = "Texte";
pub const ADD_TEXT_HINT: &str = "Ajouter du texte";
pub const NEW_TEXT: &str = "TEXTE";
pub const BASE_COLOR: &str = "Couleur de base";
pub const PAINT_PIECE: &str = "Peindre cette pièce";
pub const PAINT_PIECE_HINT: &str = "Un aplat de cette pièce, sélectionné pour choisir sa couleur";
pub const NOTHING_SELECTED_HELP: &str =
    "Cliquez une pièce sur la texture, ou un calque dans la liste.";

pub fn piece_facts(x: u32, y: u32, size: &str, area: &str) -> String {
    format!("Position {x}, {y} · {size} · {area}")
}

pub const REMOVE_CARBON: &str = "Retirer le carbone";
pub const REMOVE_CARBON_HINT: &str = "Le carbone du template sur cette pièce devient de la peinture (un calque « matière seule » invisible, qui s'annule avec Ctrl+Z). Pour un bout de pièce seulement : Ajouter un calque › Gomme à carbone.";
pub const ADD_BORDER: &str = "Liseré de bord";
pub const ADD_BORDER_HINT: &str = "Des bandes de couleur le long des bords de la pièce choisie ou autour de ses ouvertures (vitres, prises d'air), au pixel près : même largeur partout, sans trou";
pub const BORDER_NAME: &str = "Liseré";
pub const BORDER_NEEDS_PIECE: &str =
    "Choisissez d'abord la pièce (cliquez-la sur la texture), puis ajoutez le liseré.";
pub const FIELD_EDGES: &str = "Bords";
pub const EDGES_ALL: &str = "Tous les bords";
pub const EDGES_ALL_HINT: &str = "Le contour de la pièce et ses ouvertures";
pub const EDGES_OUTER: &str = "Contour extérieur";
pub const EDGES_OUTER_HINT: &str = "Le contour extérieur de la pièce seulement";
pub const EDGES_HOLES: &str = "Ouvertures (vitres…)";
pub const EDGES_HOLES_HINT: &str =
    "Seulement autour des ouvertures dans la pièce : vitres, prises d'air, feux";
pub const FIELD_BANDS: &str = "Bandes";
pub const REMOVE_BAND: &str = "Retirer cette bande";
pub const ADD_BORDER_BAND: &str = "+ Bande";
pub const ADD_BORDER_BAND_HINT: &str =
    "Une bande de plus, à l'intérieur des autres (la première longe le bord)";
pub const ADD_ERASER: &str = "Gomme à carbone";
pub const ADD_ERASER_HINT: &str = "Une zone invisible à placer et étirer : sous elle, le carbone du template devient de la peinture (à l'export et dans la vue Matières)";
pub const ERASER_NAME: &str = "Gomme à carbone";
pub const MATERIAL_ONLY: &str = "Matière seule";
pub const MATERIAL_ONLY_HINT: &str = "Ne dessine rien sur la texture : le calque ne change que la carte des matières, là où il serait dessiné (une gomme à carbone).";

pub fn no_carbon_name(piece: &str) -> String {
    format!("Sans carbone – {piece}")
}

pub const NEW_FOLDER: &str = "Nouveau dossier";
pub const FOLDER_NAME: &str = "Nom du dossier";
pub const NEW_FOLDER_HINT: &str =
    "Nouveau dossier (le calque sélectionné y va ; glisse d'autres calques dessus)";
pub const DELETE_FOLDER: &str = "Supprimer le dossier (garder ses calques)";
pub const DELETE_FOLDER_AND_LAYERS: &str = "Supprimer le dossier et ses calques";
pub const MOVE_TO_FOLDER: &str = "Ranger dans le dossier";
pub const OUT_OF_FOLDER: &str = "Sortir du dossier";
pub const FOLDER_FLATS: &str = "Aplats";
pub const FOLDER_ZONES: &str = "Zones";
pub const FOLDER_ELEMENTS: &str = "Logos et motifs";

pub fn folder_name(n: u32) -> String {
    format!("Dossier {n}")
}

pub fn folder_open(name: &str) -> String {
    format!("Ouvrir / fermer {name}")
}

pub const ADD: &str = "Ajouter";
pub const SPLIT_SHORT: &str = "Découper";
pub const DESELECT: &str = "Fermer (Échap)";
pub const LAYER_NAME: &str = "Nom du calque";
pub const PICK_COLOR: &str = "Choisir la couleur";
pub const ALL_PIECES: &str = "Toutes les pièces";
pub const PICK_PIECE: &str = "Choisir la pièce en cliquant sur la texture";
pub const PICKING: &str = "Clique une pièce sur la texture (Échap pour annuler)";
pub const FIELD_ROTATION: &str = "Rotation";
pub const FIELD_OUTLINE: &str = "Contour";
pub const FIELD_SHADOW: &str = "Ombre";
pub const FIELD_PART: &str = "Partie";
pub const WHOLE_PIECE: &str = "Pièce entière";
pub const CUSTOM_PART: &str = "Partie personnalisée";
pub const FIELD_SHAPE: &str = "Forme";
pub const SHAPE_RECTANGLE: &str = "Rectangle";
pub const SHAPE_ELLIPSE: &str = "Ellipse";
pub const FIELD_ZONE_SIZE: &str = "Taille";
pub const FIELD_EDGE: &str = "Liseré";
pub const FIELD_BACKGROUND: &str = "Fond";
pub const REMOVE_BACKGROUND: &str = "Retirer le fond";
pub const REMOVE_BACKGROUND_HINT: &str =
    "Rend transparent le fond uni autour du logo (la couleur de ses bords)";
pub const FIELD_RECOLOR: &str = "Couleur";
pub const RECOLOR_ON: &str = "Une seule couleur";
pub const ADD_OUTLINE: &str = "Ajouter un contour";
pub const ADD_SHADOW: &str = "Ajouter une ombre";
pub const REUSE_COLOR: &str = "Reprendre cette couleur de la livrée";
pub const MATERIAL_UNCHANGED: &str = "Inchangée";
pub const MATERIAL_PAINT: &str = "Peinture";
pub const MATERIAL_CARBON: &str = "Carbone";
pub const MATERIAL_OTHER: &str = "Autre (chrome, mat…)";
pub const MATERIAL_STICKER: &str = "Sticker";
pub const MATERIAL_HINT: &str = "Matière écrite dans customskin_region.tga là où ce calque dessine. Peinture repasse une pièce carbone du template en peinture (masque aussi son carbone dans l'onglet Calques).";
pub const FIELD_COLORS: &str = "Couleurs";
pub const ADD_COLOR: &str = "+ Couleur";
pub const ADD_COLOR_HINT: &str =
    "Une couleur de plus : elles se partagent la longueur du tracé à parts égales (un tricolore)";
pub const REMOVE_COLOR: &str = "Retirer cette couleur";
pub const FIELD_THICKNESS: &str = "Épaisseur";
pub const PATH_SMOOTH: &str = "Courbe lisse";
pub const PATH_CLOSED: &str = "Fermé (revient au départ)";
pub const FIELD_POINTS: &str = "Points";
pub const POINTS_HINT: &str = "Les points du tracé : Claude les place (par exemple le long du bord d'une pièce, avec piece_edge). Le tracé se déplace, tourne et s'agrandit avec ses poignées.";
pub const PATH_NAME: &str = "Tracé";
pub const TRACE_EDGE: &str = "Tracer le bord";
pub const TRACE_EDGE_HINT: &str = "Un liseré qui fait le tour de la pièce, juste à l'intérieur, en un seul calque : règle ensuite son épaisseur et ses couleurs (plusieurs couleurs : un tricolore)";

pub fn path_name(piece: &str) -> String {
    format!("{PATH_NAME} – {piece}")
}

pub fn points(n: usize) -> String {
    format!("{n} points")
}

pub const QUARTER_LEFT: &str = "Un quart de tour à gauche";
pub const QUARTER_RIGHT: &str = "Un quart de tour à droite";
pub const FIELD_MIRROR: &str = "Autre côté";
pub const MIRROR_COPY: &str = "Copie en miroir";
pub const MIRROR_HINT: &str = "Dessine aussi ce calque de l'autre côté de la voiture. La copie suit chaque modification du calque.";
pub const MIRROR_NOWHERE: &str = "Pas de copie possible : la pièce est déjà centrée sur l'axe, ou n'a pas d'équivalent de l'autre côté.";
pub const FIELD_MIRROR_TURN: &str = "Sens";
pub const TURN_AUTO: &str = "Automatique";
pub const TURN_TURNED: &str = "Retournée";
pub const TURN_SAME: &str = "Identique";
pub const TURN_HINT: &str = "Automatique : retournée sur les flancs pour rester lisible, identique sur le nez, le capot, le toit et les pare-chocs. Vérifie dans le jeu, et change si elle se lit à l'envers.";
pub const DETACH_MIRROR: &str = "Séparer la copie";
pub const DETACH_MIRROR_HINT: &str = "Fait de la copie un calque à part, à placer et régler à la main";
pub const FIELD_CLIP: &str = "Limité à";
pub const FIELD_FILE: &str = "Fichier";
pub const FIELD_WIDTH: &str = "Largeur";
pub const FIELD_TEXT: &str = "Texte";
pub const FIELD_FONT: &str = "Police";
pub const FIELD_FONT_SIZE: &str = "Taille";
pub const DUPLICATE_LAYER: &str = "Dupliquer (Ctrl+D)";
pub const UNDO: &str = "Annuler (Ctrl+Z)";
pub const REDO: &str = "Rétablir (Ctrl+Y)";
pub const EXPORTING: &str = "Export…";
pub const DIALOG_FILTER_IMAGE: &str = "Image (PNG, JPEG, TGA, BMP)";

pub fn stickers_hidden(n: usize) -> String {
    format!("{n} stickers du template absents de l'image masqués (onglet Calques)")
}

pub const SEND_TO_GAME: &str = "Envoyer au jeu";
pub const GAME_FOLDER_NEEDED: &str =
    "Indique d'abord le dossier UserData\\Liveries du jeu dans « Dossiers ».";

pub fn send_hint(dir: &str) -> String {
    format!(
        "Exporter puis copier customskin.tga et customskin_region.tga à la racine de {dir}, où le jeu lit la livrée active (le Showroom la recharge tout seul)"
    )
}

pub fn sent(dir: &str, backup: Option<&str>) -> String {
    match backup {
        Some(b) => format!("Livrée envoyée au jeu ({dir}) ; la précédente est rangée dans {b}"),
        None => format!("Livrée envoyée au jeu ({dir})"),
    }
}

pub fn send_error(e: &str) -> String {
    format!("envoi au jeu impossible : {e} (le jeu utilise peut-être le fichier)")
}

pub fn in_game_since(date: &str) -> String {
    format!("Dans le jeu depuis le {date}")
}

pub fn fill_name(piece: &str) -> String {
    format!("Aplat – {piece}")
}

pub fn layer_eye(name: &str) -> String {
    format!("Afficher / masquer {name}")
}

pub fn layer_error(e: &str) -> String {
    format!("Calque impossible à dessiner : {e}")
}

pub fn exported(dir: &str) -> String {
    format!("Livrée exportée dans {dir}")
}

pub fn export_error(e: &str) -> String {
    format!("Export impossible : {e}")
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
pub const SETTINGS_TITLE: &str = "Dossiers";
pub const TEMPLATES_DIR: &str = "Templates de livrées";
pub const TEMPLATES_DIR_HELP: &str = r"Le dossier Support\LiveryTemplates du jeu, ou une copie : ses voitures apparaissent dans la liste.";
pub const LIVERIES_DIR: &str = r"Livrées perso (UserData\Liveries)";
pub const LIVERIES_DIR_HELP: &str = "Là où le jeu lit la livrée active : « Envoyer au jeu » y copie customskin.tga et sa carte des matières (une livrée qui n'y a pas été mise par LMUEditor est d'abord rangée dans ancienne_livree).";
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

// --- Claude tab
pub const TAB_CLAUDE: &str = "Claude";
pub const CHAT_CLEAR: &str = "Nouvelle discussion (Claude oublie celle-ci)";
pub const CHAT_HINT: &str = "Demande à Claude…";
pub const CHAT_SEND: &str = "Envoyer (Entrée ; Maj+Entrée pour aller à la ligne)";
pub const CHAT_STOP: &str = "Arrêter la réponse";
pub const CHAT_WORKING: &str = "Claude travaille…";
pub const CHAT_EMPTY_TITLE: &str = "Demande à Claude";
pub const CHAT_EMPTY_HELP: &str = "Il voit ce qui est ouvert et modifie la livrée. Ctrl+Z annule ses changements. Écris ta demande, ou pars d'une de celles-ci :";
pub const CHAT_INTERRUPTED: &str = "Interrompu.";
pub const CHAT_NOT_LOGGED_IN: &str = "Claude Code n'est pas connecté à ton compte Claude. Dans un terminal (PowerShell), lance « claude auth login » et suis la page qui s'ouvre, puis renvoie ton message ici.";
pub const CHAT_NO_COMMANDS: &str = "Les commandes de Claude Code (/login, /model…) ne marchent que dans son terminal. Pour te connecter : « claude auth login » dans PowerShell.";
pub const CHAT_NO_CLAUDE: &str = "Claude Code est introuvable sur ce PC. Installe-le (claude.com/claude-code), lance « claude » une fois dans un terminal pour te connecter, puis réessaie. Un autre emplacement se donne dans la variable LMUEDITOR_CLAUDE.";
pub const CHAT_NO_EDITOR: &str = "Claude n'a pas pu joindre les outils de l'éditeur (serveur MCP) : il ne peut pas agir sur la livrée.";

pub const CHAT_ATTACH: &str = "Joindre une image (logo, capture) : Claude la voit et peut la poser sur la livrée. On peut aussi la coller (Ctrl+V) ou la glisser sur l'onglet.";
pub const CHAT_MODEL: &str = "Modèle";
pub const CHAT_MODEL_DEFAULT: &str = "Par défaut";
pub const CHAT_MODEL_HINT: &str = "Le modèle de Claude pour cette discussion : Opus pour le plus soigné, Sonnet plus rapide, Haiku le plus rapide. Par défaut : celui de Claude Code.";

/// What a message says of an image attached to it.
pub const PASTED_IMAGE: &str = "image collée";

pub fn chat_attached(path: &str) -> String {
    format!("\n[Image jointe : {path}]")
}

pub fn chat_attach_error(path: &str, e: &str) -> String {
    format!("Image non envoyée ({path}) : {e}")
}

pub fn chat_remove_attachment(name: &str) -> String {
    format!("Retirer {name}")
}

pub fn chat_error(e: &str) -> String {
    format!("Erreur de Claude : {e}")
}

pub fn chat_stopped(why: &str) -> String {
    if why.trim().is_empty() {
        "Claude Code s'est arrêté. Vérifie qu'il est connecté (lance « claude » dans un terminal)."
            .to_owned()
    } else {
        format!("Claude Code s'est arrêté : {why}")
    }
}

pub fn chat_start_error(program: &str, e: &str) -> String {
    format!("Impossible de lancer Claude Code ({program}) : {e}")
}

pub fn chat_unavailable(e: &str) -> String {
    format!("Claude ne peut pas joindre l'éditeur : {e}")
}

// --- Sharing a livery with a friend
pub const SHARE: &str = "Envoyer à un ami…";
pub const OPEN_SHARED: &str = "Ouvrir une livrée reçue";
pub const OPEN_SHARED_HINT: &str = "Ouvrir le fichier .zip d'une livrée qu'un ami t'a envoyée (avec « Envoyer à un ami… ») : elle rejoint tes livrées";
pub const DIALOG_FILTER_SHARE: &str = "Livrée LMUEditor partagée";

pub fn shared(file: &str, missing: &[String]) -> String {
    if missing.is_empty() {
        format!("Livrée prête à envoyer : {file}")
    } else {
        format!(
            "Livrée prête à envoyer : {file} (introuvables ici, ton ami ne les aura pas non plus : {})",
            missing.join(", ")
        )
    }
}

pub fn shared_opened(name: &str) -> String {
    format!("Livrée reçue ajoutée à tes livrées : {name}")
}

pub fn shared_error(e: &str) -> String {
    format!("Livrée non partagée : {e}")
}

pub fn open_shared_error(e: &str) -> String {
    format!("Ce fichier ne s'ouvre pas comme une livrée : {e}")
}

// --- Import from the game
pub const IMPORT_FROM_GAME: &str = "Importer du jeu";
pub const IMPORT_FROM_GAME_HINT: &str = "Créer une livrée à partir d'une livrée du dossier UserData\\Liveries du jeu (customskin.tga et sa carte des matières)";
pub const IMPORT_TITLE: &str = "Importer une livrée du jeu";
pub const IMPORT: &str = "Importer";
pub const IMPORT_FILE: &str = "Livrée trouvée";
pub const IMPORT_NONE: &str = "Aucune livrée (TGA, PNG…) dans ce dossier ni ses sous-dossiers.";
pub const IMPORT_NO_FOLDER: &str = "Le dossier UserData\\Liveries du jeu n'est pas défini.";
pub const IMPORT_CAR_HELP: &str =
    "Le fichier ne dit pas pour quelle voiture il est fait : choisis-la.";
pub const IMPORT_CAR_GUESSING: &str = "Recherche de la voiture d'après l'image…";

pub fn import_car_guessed(car: &str) -> String {
    format!("Reconnue d'après l'image : {car}. Vérifie-la.")
}

pub const IMPORT_SPLIT: &str = "Découper en calques modifiables (aplats, logos, numéros)";
pub const ACTIVE_IN_GAME: &str = "active dans le jeu";
pub const WITH_REGION: &str = "avec carte des matières";
pub const GAME_LIVERY_NAME: &str = "Livrée du jeu";

pub fn old_livery_name(stamp: &str) -> String {
    format!("Ancienne livrée {stamp}")
}

pub fn liveries_found(n: usize) -> String {
    format!("Dossier présent ({n} éléments)")
}

// --- Layers
pub const TAB_LAYERS: &str = "Template";
pub const SEARCH_HINT: &str = "Rechercher un calque";
pub const NO_MATCH: &str = "Aucun calque ne correspond.";
pub const EYE_HINT: &str = "Afficher / masquer · Alt + clic : isoler";
pub const HIDDEN: &str = "masqué";
pub const VISIBLE: &str = "visible";
pub const HIDDEN_BY_GROUP: &str = "masqué par son groupe";
pub const FIELD_ROLE: &str = "Rôle";
pub const FIELD_GROUP: &str = "Groupe";
pub const FIELD_PSD_NAME: &str = "Nom d'origine";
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
pub const SELECTED_PIECE: &str = "Pièce sélectionnée";
pub const TEMPLATE: &str = "Template";
pub const PIECES_LOADING: &str = "Pièces en cours de calcul…";
pub const FIELD_POSITION: &str = "Position";
pub const FIELD_COLOR: &str = "Couleur";
pub const FIELD_PIECE: &str = "Pièce";
pub const FIELD_MATERIAL: &str = "Matière";
pub const FIELD_PIECES: &str = "Pièces";
pub const FIELD_PROFILE: &str = "Profil";
pub const FIELD_PROFILE_FILE: &str = "Fichier";
pub const OUTSIDE_PIECES: &str = "hors pièce";
pub const UNNAMED_PIECE: &str = "Pièce sans nom";
pub const BORDER_OTHER_CAR: &str = "Un liseré suit les bords d'une pièce de sa voiture : il ne se colle pas sur une autre voiture.";
pub const MATERIALS: &str = "Matières";
pub const FRAME_PIECE: &str = "Cadrer";
pub const NO_PROFILE: &str = "aucun pour ce template";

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

pub const FIT_LARGEST: &str = "Taille maximale : agrandit le calque autant que sa pièce le permet autour de sa position, avec une marge, sans passer sous un sticker du template";

/// Why the largest size could not be found.
pub fn fit_error(e: &lmueditor_core::fit::FitError) -> String {
    use lmueditor_core::fit::FitError as F;
    match e {
        F::NotPlaced => "Ce calque n'a pas de taille à ajuster.".to_owned(),
        F::NoPiece => "Taille maximale : le calque n'est sur aucune pièce.".to_owned(),
        F::NoRoom => {
            "Taille maximale : pas de place libre dans la pièce autour du calque.".to_owned()
        }
        F::Edit(e) => format!("Taille maximale impossible : {e}"),
    }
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

// ------------------------------------------------------------------ drawing tools

pub const TOOL_SELECT: &str = "Sélection";
pub const TOOL_SELECT_HINT: &str =
    "Choisir une pièce ou un calque, déplacer la vue, régler un calque avec ses poignées";
pub const TOOL_PENCIL: &str = "Crayon";
pub const TOOL_PENCIL_HINT: &str =
    "Peint des pixels entiers, sans adoucissement : au pixel près (taille 1 = un pixel)";
pub const TOOL_BRUSH: &str = "Pinceau";
pub const TOOL_BRUSH_HINT: &str = "Un trait rond aux bords adoucis";
pub const TOOL_ERASER: &str = "Gomme";
pub const TOOL_ERASER_HINT: &str = "Efface sur le calque de dessin sélectionné : là où elle passe, on revoit les calques du dessous (la couleur de base…), pas le template nu";
pub const TOOL_BUCKET: &str = "Pot de peinture";
pub const TOOL_BUCKET_HINT: &str = "Remplit d'un clic la zone cliquée, délimitée par les lignes du maillage (wire), une couleur ou la pièce";
pub const TOOL_PICKER: &str = "Pipette";
pub const TOOL_PICKER_HINT: &str =
    "Prend la couleur d'un pixel de la texture (Alt + clic avec les autres outils)";
pub const TOOL_ANNOTATE: &str = "Annoter pour Claude";
pub const TOOL_ANNOTATE_HINT: &str = "Tracez des traits droits (ou à main levée) pour montrer quelque chose à Claude (« un liseré le long de mon trait », « le logo ici ») : il voit et lit vos traits. Ils ne font pas partie de la livrée et ne sont jamais exportés.";
pub const ANNOTATION_UNDO: &str = "Retirer le dernier";
pub const ANNOTATE_FREEHAND: &str = "Main levée";
pub const ANNOTATE_FREEHAND_HINT: &str = "Tracer librement. Sans : un trait droit, comme à la règle, du point où vous appuyez à celui où vous relâchez (Maj : par pas de 15°).";
pub const PAINT_RULER: &str = "Règle";
pub const PAINT_RULER_HINT: &str =
    "Des traits droits : du point où vous appuyez à celui où vous relâchez (Maj : par pas de 15°).";
pub const ANNOTATIONS_CLEAR: &str = "Tout effacer";
pub fn annotations(n: usize) -> String {
    match n {
        0 => "Aucun trait : tracez sur la texture, Claude les verra".to_owned(),
        1 => "1 trait visible par Claude".to_owned(),
        n => format!("{n} traits visibles par Claude"),
    }
}
pub const PAINT_COLOR: &str = "Couleur de peinture";
pub const PAINT_SIZE: &str = "Taille";
pub const PAINT_SIZE_HINT: &str = "En pixels de texture ; [ et ] pour la changer";
pub const PAINT_OPACITY: &str = "Opacité";
pub const PAINT_IN_PIECE: &str = "Rester dans la pièce";
pub const PAINT_IN_PIECE_HINT: &str = "Le trait ne déborde pas sur les pièces voisines de la texture (elles sont ailleurs sur la voiture)";
pub const BUCKET_STOP: &str = "Limite";
pub const BUCKET_INSIDE: &str = "Dans les lignes";
pub const BUCKET_INSIDE_HINT: &str = "Remplit jusqu'aux lignes du maillage, sans les peindre";
pub const BUCKET_WITH_LINES: &str = "Lignes comprises";
pub const BUCKET_WITH_LINES_HINT: &str = "Remplit la zone et peint aussi les lignes du maillage qui l'entourent (une ligne épaisse est partagée avec la zone d'en face)";
pub const BUCKET_COLOR: &str = "Même couleur";
pub const BUCKET_COLOR_HINT: &str = "Remplit les pixels voisins de la couleur cliquée (tolérance)";
pub const BUCKET_PIECE: &str = "Pièce entière";
pub const BUCKET_PIECE_HINT: &str = "Remplit toute la pièce cliquée";
pub const BUCKET_TOLERANCE: &str = "Tolérance";
pub const ERASER_SOFT: &str = "Bords doux";
pub const ERASER_SOFT_HINT: &str = "Efface avec un bord en dégradé. Sans : des pixels entiers, rien n'est laissé à moitié effacé.";
pub const BUCKET_SOFT: &str = "Bords adoucis";
pub const BUCKET_SOFT_HINT: &str = "Un dégradé sur les bords en biais au lieu d'un escalier de pixels, qui se voit en jeu. Les bords droits restent nets.";
pub const BUCKET_NO_WIRE: &str = "Ce template n'a pas de calque de maillage (wire)";
pub const PAINT_HELP: &str = "Molette : zoom · Espace + glisser ou clic molette : déplacer · Maj + clic : ligne droite · Alt + clic : pipette";
pub const DRAWING_NAME: &str = "Dessin";
pub const ERASER_NEEDS_DRAWING: &str =
    "La gomme efface sur un calque de dessin : sélectionnez-en un dans la liste des calques.";
pub const BUCKET_OFF_PIECE: &str = "Cliquez sur une pièce de la voiture.";
pub const PAINT_NEEDS_LIVERY: &str =
    "Les outils de dessin peignent dans une livrée : ouvrez ou créez-en une depuis l'accueil.";

// ------------------------------------------------------------------ layer style

pub const FIELD_GRADIENT: &str = "Dégradé";
pub const GRADIENT_ON: &str = "Couleurs en dégradé";
pub const GRADIENT_HINT: &str = "Remplace les couleurs du calque par un dégradé (sa forme reste) : d'une couleur à une autre, ou vers le transparent pour un fondu";
pub const GRADIENT_LINEAR: &str = "Linéaire";
pub const GRADIENT_RADIAL: &str = "Radial";
pub const GRADIENT_ANGLE_HINT: &str = "Sens du dégradé : 0° de gauche à droite, 90° de haut en bas";
pub const FIELD_GRADIENT_STOPS: &str = "Couleurs";
pub const GRADIENT_AT_HINT: &str =
    "Où est cette couleur le long du dégradé (0 % au début, 100 % à la fin)";
pub const GRADIENT_ALPHA_HINT: &str =
    "Opacité de cette couleur : 0 % pour un fondu vers le transparent";
pub const CLIP_BELOW: &str = "Limiter au calque du dessous";
pub const CLIP_BELOW_HINT: &str = "Masque d'écrêtage : ce calque n'apparaît que là où le calque juste en dessous dessine (un motif ou un dégradé dans une bande, un logo coupé à une zone)";

// ------------------------------------------------------------------ logo library

pub const TAB_LOGOS: &str = "Logos";
pub const LOGOS_TITLE: &str = "Mes logos";
pub const LOGOS_NEW_CATEGORY: &str = "Nouvelle catégorie (un dossier de la bibliothèque)";
pub const LOGOS_OPEN_FOLDER: &str = "Ouvrir le dossier de la bibliothèque";
pub const LOGOS_CATEGORY_NAME: &str = "Nom de la catégorie (Sponsors, Constructeurs, Drapeaux…)";
pub const LOGOS_SEARCH: &str = "Chercher un logo";
pub const LOGOS_UNSORTED: &str = "Sans catégorie";
pub const LOGOS_EMPTY: &str = "Ajoutez vos logos (SVG de préférence, nets à toutes les tailles ; sinon PNG transparent) avec « Ajouter » ou en les glissant ici. Ils servent à toutes vos livrées, et le Claude intégré peut les chercher, les voir et les poser. Les sous-dossiers deviennent des catégories.";
pub const LOGOS_NONE_FOUND: &str = "Aucun logo ne correspond.";
pub const LOGOS_HOW: &str = "Double-clic sur un logo : il est posé sur la pièce sélectionnée.";
pub const LOGO_PLACE: &str = "Poser sur la livrée";
pub const LOGO_PLACE_HINT: &str =
    "Un calque image sur la pièce sélectionnée (le logo est copié dans la livrée)";
pub const LOGO_DELETE: &str = "Supprimer de la bibliothèque (corbeille)";
pub const LOGO_NEEDS_LIVERY: &str = "Ouvrez une livrée pour y poser ce logo.";
pub const SAVE_TO_LOGOS_HINT: &str =
    "Copie cette image dans la bibliothèque de logos, pour toutes vos livrées (et pour Claude)";
pub fn logos_all(n: usize) -> String {
    format!("Tous {n}")
}
pub fn logos_add_hint(category: &str) -> String {
    if category.is_empty() {
        "Ajouter des logos à la bibliothèque (vous pouvez aussi les glisser ici)".to_owned()
    } else {
        format!("Ajouter des logos dans « {category} » (vous pouvez aussi les glisser ici)")
    }
}
pub fn logo_hint(name: &str, category: &str, vector: bool, can_place: bool) -> String {
    let kind = if vector {
        "SVG, net à toutes les tailles"
    } else {
        "image"
    };
    let cat = if category.is_empty() {
        String::new()
    } else {
        format!(" · {category}")
    };
    let how = if can_place {
        "\nDouble-clic : poser sur la pièce sélectionnée · clic droit : plus"
    } else {
        "\nClic droit : plus"
    };
    format!("{name}{cat}\n{kind}{how}")
}
pub fn logos_added(n: usize) -> String {
    match n {
        1 => "1 logo ajouté à la bibliothèque".to_owned(),
        n => format!("{n} logos ajoutés à la bibliothèque"),
    }
}

pub const FIELD_PATTERN: &str = "Motif";
pub const PATTERN_ON: &str = "Couleurs en motif";
pub const PATTERN_HINT: &str = "Remplace les couleurs du calque par un motif dans sa forme : rayures, damier, chevrons, trame de points, camouflage. Avec « Limiter au calque du dessous », un motif dans une bande.";
pub const FIELD_PATTERN_SIZE: &str = "Taille";
pub const PATTERN_ANGLE_HINT: &str = "Rotation du motif";
pub const FIELD_PATTERN_RATIO: &str = "Épaisseur";
pub const PATTERN_RATIO_HINT: &str =
    "Part de la première couleur : largeur des rayures, diamètre des points";
pub const PATTERN_FADE: &str = "Fondu (trame qui s'amincit)";
pub const PATTERN_FADE_HINT: &str = "Les rayures ou les points s'amincissent d'un bord à l'autre du calque : le fondu tramé des livrées de course";
pub const FIELD_PATTERN_INKS: &str = "Couleurs";
pub const PATTERN_ALPHA_HINT: &str =
    "Opacité de cette couleur : 0 % pour laisser voir le dessous entre les motifs";
pub const PATTERN_RESEED: &str = "Autre tirage";
pub const PATTERN_RESEED_HINT: &str = "D'autres taches de camouflage, mêmes couleurs";
pub const FIELD_LAYER_BLEND: &str = "Fusion";
pub fn pattern_name(k: lmueditor_core::pattern::PatternKind) -> &'static str {
    use lmueditor_core::pattern::PatternKind as K;
    match k {
        K::Stripes => "Rayures",
        K::Checker => "Damier",
        K::Chevrons => "Chevrons",
        K::Dots => "Trame de points",
        K::Camo => "Camouflage",
    }
}
pub fn layer_blend_name(m: lmueditor_core::edit::BlendMode) -> &'static str {
    use lmueditor_core::edit::BlendMode as B;
    match m {
        B::Normal => "Normal",
        B::Multiply => "Produit",
        B::Screen => "Écran",
        B::Overlay => "Superposition",
        B::Darken => "Obscurcir",
        B::Lighten => "Éclaircir",
    }
}
pub fn layer_blend_hint(m: lmueditor_core::edit::BlendMode) -> &'static str {
    use lmueditor_core::edit::BlendMode as B;
    match m {
        B::Normal => "Le calque recouvre ce qui est dessous",
        B::Multiply => {
            "Assombrit le dessous : ombre, salissure, texture foncée ; le blanc ne change rien"
        }
        B::Screen => "Éclaircit le dessous : reflet, lueur ; le noir ne change rien",
        B::Overlay => "Renforce le contraste du dessous : une texture qui garde les couleurs",
        B::Darken => "Garde la plus foncée des deux couleurs",
        B::Lighten => "Garde la plus claire des deux couleurs",
    }
}
pub const FIELD_ALIGN: &str = "Aligner";
pub const CENTER_ACROSS: &str = "Centrer de gauche à droite dans sa pièce (en déplaçant à la souris, le calque s'aimante aussi au centre et aux bords de la pièce, à l'axe et aux autres calques ; Alt pour le placer librement)";
pub const CENTER_DOWN: &str = "Centrer de haut en bas dans sa pièce";
pub const ON_AXIS: &str = "Axe";
pub const ON_AXIS_HINT: &str =
    "Sur l'axe de la voiture (le milieu du toit, du capot, de l'aileron)";

// ------------------------------------------------------------------ history, autosave

pub const HISTORY: &str = "Historique";
pub const HISTORY_HINT: &str = "Les dernières modifications : cliquez sur une étape pour y revenir (Ctrl+Z / Ctrl+Y pas à pas)";
pub const HISTORY_START: &str = "Ouverture de la livrée";
pub const HISTORY_ORDER: &str = "Ordre des calques";
pub const HISTORY_FOLDERS: &str = "Dossiers";
pub const HISTORY_BASE: &str = "Image de base";
pub const HISTORY_TEMPLATE: &str = "Calques du template";
pub const HISTORY_ANNOTATIONS: &str = "Annotations pour Claude";
pub const HISTORY_OTHER: &str = "Modification";
pub const AUTOSAVED: &str = "Enregistré automatiquement";
pub fn history_added(name: &str) -> String {
    format!("Ajout : {name}")
}
pub fn history_added_many(n: usize) -> String {
    format!("Ajout de {n} calques")
}
pub fn history_removed(name: &str) -> String {
    format!("Suppression : {name}")
}
pub fn history_removed_many(n: usize) -> String {
    format!("Suppression de {n} calques")
}
pub fn history_moved(name: &str) -> String {
    format!("Déplacement : {name}")
}
pub fn history_renamed(name: &str) -> String {
    format!("Renommage : {name}")
}
pub fn history_shown(name: &str, shown: bool) -> String {
    if shown {
        format!("Affiché : {name}")
    } else {
        format!("Masqué : {name}")
    }
}
pub fn history_changed(name: &str) -> String {
    format!("Modification : {name}")
}
pub fn history_changed_many(n: usize) -> String {
    format!("{n} calques modifiés")
}
pub const FIELD_PATH_FILL: &str = "Remplissage";

pub const TOOL_PEN: &str = "Plume";
pub const TOOL_PEN_HINT: &str = "Des lignes et des formes point par point : un clic par point, un clic sur le premier point pour fermer la forme, un double-clic ou Entrée pour finir, Retour arrière retire le dernier point, Échap annule. Ensuite, avec la sélection, ses points se déplacent à la souris (double-clic ou Alt + clic sur un trait : un point de plus, clic droit sur un point : le retirer).";
pub const PEN_LINE: &str = "Trait";
pub const PEN_WIDTH_HINT: &str = "Épaisseur du trait (0 : pas de trait, la forme seule)";
pub const PEN_FILL: &str = "Remplir";
pub const PEN_FILL_HINT: &str = "Remplit l'intérieur de la forme (elle se ferme)";
pub const PEN_SMOOTH: &str = "Courbe";
pub const PEN_SMOOTH_HINT: &str =
    "Une courbe lisse qui passe par les points ; sinon des segments droits";
pub const PEN_HELP: &str = "Clic : un point · clic sur le premier : fermer · double-clic ou Entrée : finir · Retour arrière : retirer · Échap : annuler";
pub const SHAPE_NAME: &str = "Forme";

pub const TOOL_LASSO: &str = "Lasso";
pub const TOOL_LASSO_HINT: &str = "Sélectionne une zone tracée à la main : la peinture, le pot de peinture et la gomme restent dedans. Maj : ajouter à la sélection · Alt : en retirer · Échap : tout désélectionner.";
pub const TOOL_WAND: &str = "Baguette magique";
pub const TOOL_WAND_HINT: &str = "Sélectionne d'un clic la zone cliquée : une face du maillage, une couleur ou une pièce. Maj : ajouter · Alt : retirer · Échap : tout désélectionner.";
pub const SEL_FILL: &str = "Remplir";
pub const SEL_FILL_HINT: &str = "Peint la sélection dans la couleur choisie (dans le calque de dessin sélectionné, sinon un nouveau)";
pub const SEL_ERASE: &str = "Effacer";
pub const SEL_ERASE_HINT: &str = "Efface la sélection du calque de dessin sélectionné";
pub const SEL_COPY: &str = "Copier en calque";
pub const SEL_COPY_HINT: &str = "Ce que la texture montre dans la sélection devient un calque à part (pour le déplacer, le copier de l'autre côté...)";
pub const SEL_CLEAR: &str = "Désélectionner";
pub const SEL_CLEAR_HINT: &str = "Plus rien de sélectionné (Échap)";
pub const SEL_COPY_NAME: &str = "Copie";
pub const SEL_NONE: &str =
    "Tracez (lasso) ou cliquez (baguette) une zone : Maj ajoute, Alt retire.";

// ------------------------------------------------------------------ menu bar

pub const MENU_EDIT: &str = "Édition";
pub const MENU_HELP: &str = "Aide";
pub const MENU_HOME: &str = "Mes livrées";
pub const MENU_OPEN_TEMPLATE: &str = "Ouvrir un template…";
pub const MENU_UNDO: &str = "Annuler";
pub const MENU_REDO: &str = "Rétablir";
pub const MENU_DUPLICATE: &str = "Dupliquer le calque";
pub const MENU_DELETE: &str = "Supprimer le calque";
pub const MENU_ZOOM_FIT: &str = "Ajuster à la fenêtre";
pub const UNSAVED_HINT: &str =
    "Modifications non enregistrées (Ctrl+S ; enregistrement automatique après 30 s)";

// ------------------------------------------------------------------ inspector sections

pub const SECTION_PLACE: &str = "Position";
pub const SECTION_LOOK: &str = "Apparence";
pub const SECTION_MIRROR: &str = "Miroir et matière";
pub fn layer_kind_name(kind: &lmueditor_core::edit::Kind) -> &'static str {
    use lmueditor_core::edit::Kind as K;
    match kind {
        K::Fill { .. } => "Aplat",
        K::Zone { .. } => "Zone",
        K::Image { .. } => "Image",
        K::Text { .. } => "Texte",
        K::Path { fill: Some(_), .. } => "Forme",
        K::Path { .. } => "Tracé",
        K::Border { .. } => "Liseré de bord",
    }
}

pub const NAVIGATOR: &str = "Navigateur";
pub const LIVERY_COLORS: &str = "Couleurs de la livrée";
pub const QUICK_ADD: &str = "Ajouter";
pub fn livery_color_hint(hex: &str) -> String {
    format!("{hex} · clic : peindre avec cette couleur")
}
pub const QUICK_ZONE: &str = "Zone";
pub const HOME_TAGLINE: &str = "Livrées Le Mans Ultimate";

// ------------------------------------------------------------------ ease of use

pub const MENU_LAYER: &str = "Calque";
pub fn menu_add(what: &str) -> String {
    format!("Ajouter : {what}")
}
pub const START_TITLE: &str = "Pour commencer";
pub const START_BASE: &str = "Choisir la couleur de base";
pub const START_BASE_HINT: &str = "Un aplat sur toute la voiture, à recolorer";
pub const START_LOGO: &str = "Ajouter un logo";
pub const START_LOGO_HINT: &str = "Une image (SVG, PNG…) posée sur la pièce cliquée";
pub const START_IMPORT: &str = "Reprendre une livrée existante";
pub const START_IMPORT_HINT: &str = "Un customskin.tga comme image de base, à découper";
pub const START_CLAUDE: &str =
    "Ou cliquez une pièce sur la texture pour la peindre, ou demandez à Claude dans son onglet.";
pub const GETTING_STARTED_TITLE: &str = "Prise en main";
pub const GETTING_STARTED: &[&str] = &[
    "Cliquez une pièce sur la texture, puis « Peindre cette pièce » à droite.",
    "« Ajouter » (à gauche) ou le menu Calque : logo, texte, zone, liseré.",
    "Le calque sélectionné se déplace à la souris ; ses réglages sont à droite.",
    "Les outils à gauche de la texture peignent à la main ; Échap revient à la sélection.",
    "« Envoyer au jeu » en haut à droite : la livrée apparaît dans le Showroom.",
];

// Text along a curve, warped corners.
pub const FIELD_CURVE: &str = "Courbe";
pub const CURVE_BEND_HINT: &str = "Arc : de combien le milieu du texte monte au-dessus de ses extrémités (négatif : il descend). 0 : texte droit.";
pub const FOLLOW_PATH: &str = "Suivre un tracé";
pub const FOLLOW_PATH_HINT: &str = "Pose le texte le long d'un tracé de la livrée : une ligne faite à la plume, ou le bord d'une pièce (« Suivre le bord » dans l'onglet Infos d'une pièce).";
pub const NO_PATH_TO_FOLLOW: &str = "Aucun tracé dans cette livrée. Dessinez-en un avec la plume (C), ou cliquez une pièce puis « Suivre le bord ».";
pub const CURVE_SMOOTH: &str = "Lissé";
pub const CURVE_STRAIGHT: &str = "Remettre le texte droit";
pub const CURVE_POINTS_HINT: &str = "Le texte suit cette ligne. Ses points se déplacent dans la vue avec l'outil Sélection ; Alt + clic sur la ligne en ajoute un, clic droit sur un point l'enlève.";
pub const FIELD_CURVE_OFFSET: &str = "Écart";
pub const CURVE_OFFSET_HINT: &str = "Distance entre la ligne et le milieu du texte, vers le haut des lettres (négatif : sous la ligne).";
pub const FIELD_SLANT: &str = "Inclinaison";
pub const SLANT_X_HINT: &str = "Le haut glisse vers la droite, le bas vers la gauche (un italique ; une zone devient un parallélogramme).";
pub const SLANT_Y_HINT: &str = "Le côté droit descend, le gauche monte.";
pub const FIELD_PERSPECTIVE: &str = "Perspective";
pub const PERSPECTIVE_H_HINT: &str = "Le côté droit plus court, le gauche plus haut : comme vu depuis la gauche (négatif : l'inverse).";
pub const PERSPECTIVE_V_HINT: &str =
    "Le haut plus étroit, le bas plus large : comme vu d'en bas (négatif : l'inverse).";
pub const FIELD_CORNERS: &str = "Coins";
pub const WARP_CORNERS: &str = "Déplacer";
pub const WARP_CORNERS_HINT: &str = "Affiche les quatre coins dans la vue : faites-les glisser un par un pour poser l'image sur une surface fuyante.";
pub const WARP_RESET: &str = "Annuler la déformation";

pub fn curve_points(n: usize) -> String {
    format!("Tracé · {n} points")
}

// Colour palettes.
pub const PALETTES: &str = "Palettes";
pub const NO_PALETTE: &str = "Aucune palette";
pub const PALETTES_EMPTY: &str = "Vos couleurs d'équipe ou de sponsor, gardées pour toutes vos livrées. « + » en crée une avec les couleurs de cette livrée.";
pub const NEW_PALETTE: &str = "Palette";
pub const NEW_PALETTE_HINT: &str = "Nouvelle palette, avec les couleurs de cette livrée";
pub const PALETTE_NAME: &str = "Nom de la palette";
pub const RENAME_PALETTE: &str = "Renommer la palette";
pub const DELETE_PALETTE: &str = "Supprimer la palette";
pub const DELETE_PALETTE_CONFIRM: &str = "Confirmer la suppression de la palette";
pub const SWATCH_NAME: &str = "Nom de la couleur";
pub const REMOVE_SWATCH: &str = "Retirer de la palette";
pub const ADD_SWATCH: &str = "Ajouter la couleur de dessin";
pub const PALETTES_PICK: &str = "Mes palettes";

pub fn palette_swatch_hint(what: &str) -> String {
    format!("{what}\nClic : couleur de dessin. Clic droit : nommer ou retirer.")
}

pub fn add_swatch_hint(hex: &str) -> String {
    format!("Ajouter la couleur de dessin ({hex}) à la palette")
}

pub fn palette_not_saved(why: &str) -> String {
    format!("Palette non enregistrée : {why}")
}

// Concepts: design directions Claude proposes, one shown at a time.
pub const CONCEPTS: &str = "Concepts";
pub const CONCEPTS_HINT: &str = "Les pistes proposées pour cette livrée (par le générateur ou par Claude). Une seule est affichée à la fois : compare-les, puis garde celle que tu préfères.";
pub const CONCEPT_SHOW_HINT: &str = "Afficher ce concept (les autres sont masqués)";
pub const CONCEPT_KEEP: &str = "Garder celui-ci";
pub const CONCEPT_KEEP_HINT: &str = "Ce concept devient la livrée : les autres sont supprimés avec leurs calques (Ctrl+Z pour revenir en arrière).";

// Review: what Claude found, numbered on the plan.
pub const REVIEW: &str = "Relecture";
pub const REVIEW_FOLD: &str = "Replier la liste";
pub const REVIEW_UNFOLD: &str = "Déplier la liste";
pub const REVIEW_CLEAR: &str = "Effacer toutes les remarques";
pub const REMARK_SHOW_HINT: &str = "Aller à cet endroit du plan";

pub fn remarks_count(n: usize) -> String {
    if n > 1 {
        format!("{n} remarques")
    } else {
        format!("{n} remarque")
    }
}

/// A remark in the list, for a screen reader: its number and what it is about.
pub fn remark_label(id: u32, about: &str) -> String {
    format!("Remarque {id} : {about}")
}

pub fn remark_done(id: u32) -> String {
    format!("C'est réglé : retirer la remarque {id}")
}

// Ready-made requests of the Claude tab.
pub const QUICK_MENU: &str = "Demandes toutes prêtes";
pub const QUICK_KEEP: &str = "Garder ma demande";
pub const QUICK_KEEP_HINT: &str =
    "Garde ce qui est écrit dans le champ comme demande toute prête, pour toutes tes livrées.";
/// Most requests of their own a user keeps.
pub const QUICK_MAX_OWN: usize = 12;

pub fn quick_forget(label: &str) -> String {
    format!("Oublier « {label} »")
}

pub const QUICK_CONCEPTS: &str = "Propose trois concepts";
pub const QUICK_CONCEPTS_HINT: &str =
    "Écris ton brief : Claude prépare trois pistes à comparer, tu gardes celle que tu préfères.";
pub const QUICK_CONCEPTS_TEXT: &str = "Propose-moi trois concepts de livrée. Mon brief : ";
pub const QUICK_SPONSORS: &str = "Ajoute les sponsors";
pub const QUICK_SPONSORS_HINT: &str =
    "Les logos de ta bibliothèque, posés aux emplacements habituels.";
pub const QUICK_SPONSORS_TEXT: &str = "Ajoute les sponsors : prends les logos de ma bibliothèque et pose-les aux emplacements habituels (portières, capot, ailes, aileron arrière), bien lisibles sur leur fond, alignés entre eux et en miroir des deux côtés. Range-les dans un dossier « Sponsors ».";
pub const QUICK_EDGE: &str = "Fais un liseré sur cette pièce";
pub const QUICK_EDGE_HINT: &str = "Sélectionne d'abord la pièce sur le plan.";
pub const QUICK_EDGE_TEXT: &str = "Fais un liseré sur le bord de la pièce que j'ai sélectionnée, dans une couleur de la livrée qui ressort sur son fond. Si aucune pièce n'est sélectionnée, demande-moi laquelle.";
pub const QUICK_NIGHT: &str = "Décline en version nuit";
pub const QUICK_NIGHT_HINT: &str =
    "La même livrée en sombre, dans un dossier à part que tu peux masquer.";
pub const QUICK_NIGHT_TEXT: &str = "Décline cette livrée en version nuit : mêmes formes et mêmes sponsors, mais une base sombre, des accents qui ressortent et des logos qui restent lisibles. Fais-la dans un dossier « Version nuit » au-dessus des calques actuels, sans rien supprimer, pour que je puisse le masquer et revenir à la version de jour.";
pub const QUICK_REVIEW: &str = "Relis ma livrée";
pub const QUICK_REVIEW_HINT: &str =
    "Lisibilité, alignements, raccords entre les pièces : ses remarques s'affichent sur le plan.";
pub const QUICK_REVIEW_TEXT: &str = "Relis ma livrée et note tes remarques sur le plan : lisibilité des logos et des textes, alignements, raccords entre les pièces, miroir gauche / droite, matières.";

// --- Ready-made actions (plain rules, no Claude)
pub const MENU_ACTIONS: &str = "Actions";
pub const ACTIONS_TITLE: &str = "Actions toutes prêtes";
pub const ACTION_RECOLOR: &str = "Couleur";
pub const ACTION_BORDER: &str = "Liseré";
pub const ACTION_NUMBER: &str = "Numéro";
pub const ACTION_SPONSORS: &str = "Sponsors";
pub const ACTION_RECOLOR_MENU: &str = "Changer une couleur partout…";
pub const ACTION_BORDER_MENU: &str = "Liseré autour de la pièce…";
pub const ACTION_NUMBER_MENU: &str = "Placer le numéro…";
pub const ACTION_SPONSORS_MENU: &str = "Placer les sponsors…";
pub const ACTION_APPLY: &str = "Appliquer";
pub const ACTION_RECOLOR_HINT: &str = "Remplace une couleur de la livrée par une autre dans tous les calques : aplats, zones, liserés, textes, contours, dégradés, motifs. Un seul Ctrl+Z annule tout.";
pub const ACTION_RECOLOR_EMPTY: &str = "La livrée n'a encore aucune couleur à changer.";
pub const ACTION_RECOLOR_FROM: &str = "Couleur à remplacer";
pub const ACTION_RECOLOR_TO: &str = "Nouvelle couleur";
pub const ACTION_RECOLOR_TOLERANCE: &str = "Couleurs proches";
pub const ACTION_RECOLOR_TOLERANCE_HINT: &str = "0 : cette couleur exactement. Plus haut, les nuances proches changent aussi et gardent leur écart (une teinte plus claire reste plus claire).";
pub const ACTION_BORDER_HINT: &str = "Un liseré le long des bords de la pièce sélectionnée, dans la couleur de la livrée qui ressort le mieux sur la pièce.";
pub const ACTION_STYLE: &str = "Style";
pub const ACTION_BORDER_SIMPLE: &str = "Simple";
pub const ACTION_BORDER_DOUBLE: &str = "Double";
pub const ACTION_BORDER_WIDE: &str = "Large avec filet";
pub const ACTION_WIDTH: &str = "Épaisseur";
pub const ACTION_EDGES: &str = "Bords suivis";
pub const ACTION_EDGES_OUTER: &str = "Contour";
pub const ACTION_EDGES_ALL: &str = "Tous";
pub const ACTION_EDGES_HOLES: &str = "Ouvertures";
pub const ACTION_COLOR_AUTO: &str = "Couleur automatique";
pub const ACTION_COLOR_AUTO_HINT: &str = "La couleur de la livrée qui ressort le plus sur son fond (blanc ou noir si aucune ne ressort assez).";
pub const ACTION_BOTH_SIDES: &str = "Des deux côtés de la voiture";
pub const ACTION_NUMBER_HINT: &str = "Le numéro sur la plus grande place libre du flanc (la portière en général), copié de l'autre côté, et sur le dessus (toit ou capot), lisible depuis la gauche. Il évite les logos et les stickers du template.";
pub const ACTION_NUMBER_FIELD: &str = "Numéro";
pub const ACTION_FONT: &str = "Police";
pub const ACTION_NUMBER_BACK: &str = "Fond";
pub const ACTION_BACK_PLATE: &str = "Plaque";
pub const ACTION_BACK_DISC: &str = "Rond";
pub const ACTION_BACK_NONE: &str = "Aucun";
pub const ACTION_NUMBER_SIDES: &str = "Sur les flancs";
pub const ACTION_NUMBER_TOP: &str = "Sur le dessus (toit ou capot)";
pub const ACTION_SPONSORS_HINT: &str = "Cochez les logos dans l'ordre d'importance : le premier prend la plus grande place libre, les suivants les places qui restent, chacun aussi grand qu'il tient. Ceux des flancs sont copiés de l'autre côté.";
pub const ACTION_SPONSORS_EMPTY: &str = "Votre bibliothèque de logos est vide : ajoutez-en dans l'onglet « Logos », ou choisissez des fichiers.";
pub const ACTION_SPONSORS_FILES: &str = "Choisir des fichiers…";
pub const NUMBER_FOLDER: &str = "Numéro";
pub const SPONSORS_FOLDER: &str = "Sponsors";
pub const ACTION_NO_ROOM: &str = "Aucune place libre assez grande : déplacez ou réduisez des logos, puis réessayez.";

pub fn action_piece(name: &str) -> String {
    format!("Pièce : {name}")
}

pub fn sponsor_main(name: &str) -> String {
    format!("1. {name} (principal)")
}

pub fn sponsors_apply(n: usize) -> String {
    match n {
        0 => "Placer les sponsors".to_owned(),
        1 => "Placer 1 logo".to_owned(),
        n => format!("Placer {n} logos"),
    }
}

pub fn recolored(n: usize) -> String {
    match n {
        0 => "Aucun calque n'utilise cette couleur.".to_owned(),
        1 => "Couleur changée dans 1 calque.".to_owned(),
        n => format!("Couleur changée dans {n} calques."),
    }
}

pub fn sponsors_placed(placed: usize, skipped: usize) -> String {
    let mut s = match placed {
        0 => "Aucun logo posé.".to_owned(),
        1 => "1 logo posé, dans le dossier « Sponsors ».".to_owned(),
        n => format!("{n} logos posés, dans le dossier « Sponsors »."),
    };
    if skipped > 0 {
        s.push_str(&format!(" {skipped} sans place libre assez grande."));
    }
    s
}

pub fn action_error(e: &str) -> String {
    format!("L'action n'a pas pu se faire : {e}")
}

// --- Updates
pub const MENU_CHECK_UPDATES: &str = "Rechercher les mises à jour…";
pub const UPDATE_CHECKING: &str = "Recherche d'une nouvelle version…";
pub const UPDATE_INSTALL: &str = "Mettre à jour";
pub const UPDATE_DOWNLOAD: &str = "Télécharger";
pub const UPDATE_NOTES: &str = "Nouveautés";
pub const UPDATE_LATER: &str = "Plus tard";
pub const UPDATE_SKIP: &str = "Ne plus proposer cette version";
pub const UPDATE_DOWNLOADING: &str = "Téléchargement…";
pub const UPDATE_INSTALLING: &str = "Installation…";
pub const UPDATE_AT_EXIT: &str =
    "Elle s'installe à la fermeture de LMUEditor. La livrée ouverte est enregistrée avant.";
pub const UPDATE_AT_RESTART: &str =
    "Elle démarre au prochain lancement. La livrée ouverte est enregistrée avant de redémarrer.";
pub const UPDATE_RESTART: &str = "Redémarrer maintenant";
pub const UPDATE_FAILED: &str = "Mise à jour impossible";
pub const UPDATE_OPEN_PAGE: &str = "Page de la version";
pub const UPDATE_NO_RELEASE: &str = "aucune version publiée";
pub const UPDATE_TRUNCATED: &str = "le téléchargement s'est interrompu, réessaie plus tard";
pub const UPDATE_BAD_CHECKSUM: &str =
    "le fichier téléchargé ne correspond pas à celui de la version (somme de contrôle)";
pub const UPDATE_BAD_ARCHIVE: &str = "l'archive téléchargée n'a pas le contenu attendu";

pub fn update_available(version: &str) -> String {
    format!("LMUEditor {version} est disponible")
}

pub fn update_installed(version: &str) -> String {
    format!("Version installée : {version}")
}

pub fn update_ready(version: &str) -> String {
    format!("LMUEditor {version} est prêt")
}

pub fn up_to_date(version: &str) -> String {
    format!("LMUEditor est à jour (version {version})")
}

pub fn update_check_failed(error: &str) -> String {
    format!("La recherche a échoué : {error}")
}

pub fn deb_manual(file: &std::path::Path) -> String {
    format!(
        "Installe-la dans un terminal : sudo apt install {}",
        file.display()
    )
}

// The livery generator: colours and a look, variants as concepts (no AI, nothing online).
pub const MENU_GENERATE: &str = "Générer une livrée…";
pub const START_GENERATE: &str = "Générer une livrée";
pub const START_GENERATE_HINT: &str = "Tes couleurs et un style : quatre variantes à comparer";
pub const GEN_TITLE: &str = "Générer une livrée";
pub const GEN_INTRO: &str = "Choisis tes couleurs et un style : LMUEditor compose quatre variantes en calques modifiables, sur les deux côtés de la voiture. Tout se fait dans l'appli, sans IA ni connexion.";
pub const GEN_COLORS: &str = "Couleurs";
pub const GEN_BASE: &str = "Couleur de base";
pub const GEN_SECOND: &str = "Deuxième couleur";
pub const GEN_ACCENT: &str = "Accent";
pub const GEN_AUTO: &str = "auto";
pub const GEN_AUTO_HINT: &str =
    "Choisie pour aller avec les autres. Clique pour la fixer toi-même.";
pub const GEN_COLOR_AUTO_HINT: &str = "Laisser le générateur choisir cette couleur";
pub const GEN_RANDOM_COLORS: &str = "Couleurs au hasard";
pub const GEN_RANDOM_COLORS_HINT: &str = "Trois couleurs qui vont ensemble";
pub const GEN_FROM_PALETTE: &str = "Palette";
pub const GEN_LOOK: &str = "Style";
pub const GEN_LOOK_MIXED: &str = "Un style différent pour chaque variante.";
pub const GEN_LOOK_CLASSIC: &str =
    "Une couleur unie, un filet le long des flancs, le tour des vitres souligné.";
pub const GEN_LOOK_STRIPES: &str =
    "Des bandes au centre de la voiture (capot, toit, coffre) et une bande basse sur les flancs.";
pub const GEN_LOOK_GRADIENT: &str =
    "Les flancs passent d'une couleur à l'autre, traversés d'un filet.";
pub const GEN_LOOK_SLASHES: &str = "De grandes diagonales en travers des flancs.";
pub const GEN_LOOK_TWO_TONE: &str =
    "Le bas des flancs d'une autre couleur, sous un filet légèrement incliné.";
pub const GEN_LOOK_PATTERN: &str =
    "Un bout des flancs en motif : chevrons, damier, rayures, camouflage ou points.";
pub const GEN_GO: &str = "Générer 4 variantes";
pub const GEN_AGAIN: &str = "Autres variantes";
pub const GEN_GO_HINT: &str =
    "Les variantes arrivent comme concepts, sous tes propres calques. Ctrl+Z les retire.";
pub const GEN_DONE_HINT: &str = "Compare les variantes avec la barre « Concepts » en haut de la vue, puis « Garder celui-ci ». « Autres variantes » remplace celles que tu n'as pas gardées.";
pub const GEN_NO_PIECES: &str =
    "Les pièces de la voiture ne sont pas encore prêtes : réessaie dans un instant.";

pub fn generated(n: usize) -> String {
    format!("{n} variantes générées : compare-les avec la barre « Concepts »")
}
