//! Readable French names for the template's layers. The PSDs of the game use English names,
//! often Photoshop's defaults ("Shape 30", "Rectangle 1 copy 3"), typos and variants
//! ("Number Plates - Don't move!", "Nimber Plates", "Maks(Disable for export)"): the editor
//! shows what the layer is for, and keeps the PSD's name in the layer's details.

/// The PSD name made comparable: lower case, punctuation as spaces, "copy" removed.
fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .replace(['(', ')', '-', '_', '!', '\'', '’', '.', ','], " ")
        .split_whitespace()
        .filter(|w| *w != "copy")
        .map(str::to_owned)
        .collect()
}

/// The last number of a name ("Triangle 1 copy 3" -> "3").
fn number(name: &str) -> Option<&str> {
    name.split(|c: char| !c.is_ascii_digit())
        .rfind(|s| !s.is_empty())
}

/// Name shown for a template layer or group.
pub fn label(name: &str) -> String {
    let w = words(name);
    let joined = w.join(" ");
    let has = |s: &str| joined.contains(s);
    let starts = |s: &str| joined.starts_with(s);
    let with_number = |base: &str| match number(name) {
        Some(n) => format!("{base} {n}"),
        None => base.to_owned(),
    };

    // Guides and the template's own structure.
    if matches!(
        joined.as_str(),
        "wire" | "wireframe" | "wireevo" | "uvw" | "body uv"
    ) {
        return "Maillage (lignes)".into();
    }
    if starts("mask") || starts("maks") {
        return "Masque hors des pièces".into();
    }
    if matches!(joined.as_str(), "region" | "regions") {
        return "Carte des matières".into();
    }
    if starts("region ") {
        return with_number("Zone de matière");
    }
    if starts("levels") {
        return "Réglage de luminosité".into();
    }
    if starts("brightness") || starts("hue") {
        return "Réglage de couleur".into();
    }
    if joined == "disable me" {
        return "À masquer".into();
    }
    if has("number plate")
        || has("numplate")
        || has("number board")
        || has("nimber plate")
        || has("numberplate")
        || has("numbersboard")
        || joined == "numplates"
    {
        return if has("don t move") || has("dont move") {
            "Plaques de numéro (ne pas déplacer)".into()
        } else {
            "Plaques de numéro".into()
        };
    }
    if has("display panel") || has("dsiplay panel") {
        return "Panneau de position (LED)".into();
    }
    if starts("class stickers") {
        return "Badges de catégorie".into();
    }
    if matches!(
        joined.as_str(),
        "class" | "class icon" | "class icons" | "class logo"
    ) {
        return "Badge de catégorie".into();
    }
    if starts("car stickers") {
        return "Stickers obligatoires".into();
    }
    if starts("car icon") {
        return "Logos du constructeur".into();
    }

    // Materials and paint.
    if matches!(
        joined.as_str(),
        "base" | "base colour" | "base color" | "paint"
    ) {
        return "Peinture de base".into();
    }
    if matches!(joined.as_str(), "background" | "layer 0" | "black") {
        return "Fond".into();
    }
    if joined == "albedo" {
        return "Couleurs (albedo)".into();
    }
    if has("carbon") {
        return if has("fine") {
            "Carbone fin".into()
        } else if has("alpha") {
            "Carbone (transparence)".into()
        } else {
            "Carbone".into()
        };
    }
    if has("steel") || has("metal") {
        return "Métal".into();
    }
    if has("plastic") {
        return if has("dark grey") {
            "Plastique gris foncé".into()
        } else if has("black") {
            "Plastique noir".into()
        } else {
            "Plastique".into()
        };
    }
    if joined == "exhaust" {
        return "Échappement".into();
    }
    if joined == "clamp" {
        return "Attaches".into();
    }
    if joined == "parts" {
        return "Pièces mécaniques".into();
    }
    if joined == "details" {
        return "Détails".into();
    }
    match joined.as_str() {
        "mirrors" => return "Rétroviseurs".into(),
        "door hinges" => return "Charnières de porte".into(),
        "hood" => return "Capot".into(),
        "front" => return "Avant".into(),
        "top" => return "Dessus".into(),
        "side" => return "Côté".into(),
        "left" | "l" | "lh side" => return "Gauche".into(),
        "right" | "r" | "rh side" => return "Droite".into(),
        "skirt" => return "Bas de caisse".into(),
        "decals" | "car decals/parts" | "car decals parts" => return "Stickers".into(),
        "safety decals" => return "Stickers de sécurité".into(),
        "additional stickers" => return "Stickers supplémentaires".into(),
        "logos" => return "Logos".into(),
        "mandatory" => return "Obligatoires".into(),
        "chrome" => return "Chrome".into(),
        "kevlar" => return "Kevlar".into(),
        "car wrap" => return "Covering".into(),
        "line" => return "Ligne".into(),
        "lines" => return "Lignes".into(),
        "red accents" => return "Touches rouges".into(),
        "lemans" | "le man" => return "Le Mans".into(),
        "new wec" => return "WEC".into(),
        "emblem" => return "Emblème".into(),
        _ => {}
    }
    if has("lift point") || has("left point circle") {
        return "Repère de levage".into();
    }

    // Series, seasons, sponsors.
    match joined.as_str() {
        "wec" => return "WEC".into(),
        "lm" | "le mans" => return "Le Mans".into(),
        "elms" => return "ELMS".into(),
        "fia aco" | "fiaaco" => return "FIA | ACO".into(),
        "safety" => return "Sécurité".into(),
        "mandatory left" => return "Obligatoires, côté gauche".into(),
        "mandatory right" => return "Obligatoires, côté droit".into(),
        "roof arrows" => return "Flèches de toit".into(),
        "banner" => return "Bandeau de pare-brise".into(),
        "backing board" => return "Fond des plaques".into(),
        _ => {}
    }
    if starts("lm gt3") || starts("lmgt3") || starts("gt3lm") || starts("gt lm") {
        return with_number("Badge LM GT3");
    }
    if starts("hypercar") || starts("hyper car") || starts("myper car") || joined == "hyper" {
        return "Badge Hypercar".into();
    }
    if w.len() == 1 && w[0].len() == 4 && w[0].chars().all(|c| c.is_ascii_digit()) {
        return format!("Saison {}", w[0]);
    }
    if has("michelin") {
        return if has("man") {
            "Bibendum Michelin".into()
        } else {
            "Michelin".into()
        };
    }
    if has("goodyear") {
        return "Goodyear".into();
    }
    if starts("fia aco l") {
        return "FIA | ACO gauche".into();
    }
    if starts("fia aco r") {
        return "FIA | ACO droit".into();
    }
    if has("emegerby") || has("emergency") {
        return "Flèche de secours".into();
    }
    if has("safety circle") {
        return with_number("Pastille de sécurité");
    }
    if has("safety triangle") {
        return with_number("Triangle de sécurité");
    }
    if has("racecarwarning") {
        return "Logo d'avertissement".into();
    }
    if has("latch") {
        return "Repère d'attache".into();
    }
    if starts("e sticker") || joined == "e" || starts("e ") {
        return "Sticker E (coupe-circuit)".into();
    }
    if starts("arrow") {
        // "Arrow FL": its code says where it goes; "Arrow Medium copy 3": a number.
        let rest: Vec<&str> = name
            .split_whitespace()
            .skip(1)
            .filter(|t| {
                let t = t.to_lowercase();
                !matches!(t.as_str(), "medium" | "etc" | "copy")
                    && !t.chars().all(|c| c.is_ascii_digit())
            })
            .collect();
        return match (number(name), rest.is_empty()) {
            (Some(n), _) => format!("Flèche {n}"),
            (None, false) => format!("Flèche {}", rest.join(" ")),
            (None, true) => "Flèche".into(),
        };
    }
    if joined == "shut off" {
        return "Coupe-circuit".into();
    }
    if joined == "push" {
        return "PUSH".into();
    }
    if joined == "open" {
        return "OPEN".into();
    }
    if joined == "neutral" {
        return "Neutre".into();
    }

    // Photoshop's default names: what kind of element, and its number.
    let generic: &[(&str, &str)] = &[
        ("vector smart object", "Logo"),
        ("color fill", "Aplat"),
        ("fill layer", "Aplat"),
        ("fill", "Aplat"),
        ("shape", "Forme"),
        ("rectangle", "Rectangle"),
        ("ellipse", "Cercle"),
        ("circle", "Cercle"),
        ("ring", "Anneau"),
        ("triangle", "Triangle"),
        ("untitled", "Élément"),
        ("layer", "Élément"),
        ("group", "Groupe"),
        ("folder", "Groupe"),
    ];
    for (en, fr) in generic {
        if starts(en) {
            return with_number(fr);
        }
    }
    // Anything else is a real name (a brand, a badge): kept, tidied.
    let tidy = name
        .replace(" copy", "")
        .replace("-logo", "")
        .replace("-Logo", "")
        .trim_matches(|c: char| c == '-' || c == ' ')
        .to_owned();
    if tidy.is_empty() {
        name.to_owned()
    } else {
        tidy
    }
}

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn template_names() {
        for (psd, shown) in [
            ("Wireframe", "Maillage (lignes)"),
            ("UVW", "Maillage (lignes)"),
            ("Mask(Disable for export)", "Masque hors des pièces"),
            ("Maks(Disable for export)", "Masque hors des pièces"),
            ("Region", "Carte des matières"),
            ("Region 2", "Zone de matière 2"),
            ("Levels 1", "Réglage de luminosité"),
            (
                "Number Plate (Don't Move)",
                "Plaques de numéro (ne pas déplacer)",
            ),
            (
                "Number Plates - Don't move!",
                "Plaques de numéro (ne pas déplacer)",
            ),
            (
                "Nimber Plates (Don't Move)",
                "Plaques de numéro (ne pas déplacer)",
            ),
            ("Numplates", "Plaques de numéro"),
            ("Display Panel Position", "Panneau de position (LED)"),
            ("Dsiplay Panel Position", "Panneau de position (LED)"),
            ("Class Stickers", "Badges de catégorie"),
            ("Car Stickers", "Stickers obligatoires"),
            ("carbon", "Carbone"),
            ("Carbon Fibre", "Carbone"),
            ("fine carbon", "Carbone fin"),
            ("steel", "Métal"),
            ("dark grey plastic", "Plastique gris foncé"),
            ("Clamp", "Attaches"),
            ("Base", "Peinture de base"),
            ("2024", "Saison 2024"),
            ("LM", "Le Mans"),
            ("Shape 30", "Forme 30"),
            ("Triangle 1 copy 3", "Triangle 3"),
            ("Vector Smart Object copy 2", "Logo 2"),
            ("Safety Circle Decal copy 4", "Pastille de sécurité 4"),
            ("blue emegerby arrow", "Flèche de secours"),
            ("Michelin Man copy", "Bibendum Michelin"),
            ("E Sticker Alt 2 copy 3", "Sticker E (coupe-circuit)"),
            ("Toyota Badge", "Toyota Badge"),
            ("Goodyear-Logo 2", "Goodyear"),
            ("Arrow FL", "Flèche FL"),
            ("Arrow Medium copy 3", "Flèche 3"),
            ("LM GT3 copy 2", "Badge LM GT3 2"),
            ("Numberplate WEC GTE", "Plaques de numéro"),
            ("Hue/Saturation 1", "Réglage de couleur"),
            ("MIRRORS", "Rétroviseurs"),
            ("Left Point Circle", "Repère de levage"),
            ("hypercar 1", "Badge Hypercar"),
        ] {
            assert_eq!(label(psd), shown, "{psd}");
        }
    }
}
