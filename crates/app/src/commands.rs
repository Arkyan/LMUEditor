//! Changes asked by Claude through MCP (add, change, remove a layer), turned into livery
//! layers. They are checked before they are applied: a layer that cannot be drawn is refused
//! with the reason, so Claude can fix its call.

use lmueditor_core::edit::{self, Assets, Clip, EditLayer, Kind};
use lmueditor_core::library;
use lmueditor_core::pieces::Pieces;
use lmueditor_mcp::LayerArgs;

use crate::editing;

/// "#rrggbb" (or without '#').
pub fn parse_color(s: &str) -> Result<[u8; 3], String> {
    let h = s.trim().trim_start_matches('#');
    let bad = || format!("colour {s:?}: expected \"#rrggbb\"");
    if h.len() != 6 || !h.is_ascii() {
        return Err(bad());
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| bad());
    Ok([c(0)?, c(2)?, c(4)?])
}

/// A font given by its name in the editor's list ("Arial Black") or by file.
pub fn font_file(name: &str, fonts: &[(&str, &str)]) -> String {
    fonts
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map_or_else(|| name.to_owned(), |(_, f)| (*f).to_owned())
}

/// What a command needs from the open livery.
pub struct Target<'a> {
    pub dir: &'a std::path::Path,
    pub pieces: &'a Pieces,
    pub assets: &'a mut Assets,
    pub fonts: &'a [(&'static str, &'static str)],
}

fn check_piece(pieces: &Pieces, piece: u16) -> Result<Option<u16>, String> {
    match piece {
        0 => Ok(None),
        id if pieces.piece(id).is_some() => Ok(Some(id)),
        id => Err(format!("no piece {id} (1 to {})", pieces.pieces.len())),
    }
}

/// Applies the fields given to a layer (an update, or the details of a new layer).
pub fn apply(layer: &mut EditLayer, a: &LayerArgs, t: &mut Target) -> Result<(), String> {
    if let Some(n) = &a.name {
        layer.name = n.clone();
    }
    if let Some(v) = a.visible {
        layer.visible = v;
    }
    if let Some(o) = a.opacity {
        layer.opacity = o.clamp(0.0, 1.0);
    }
    let color = a.color.as_deref().map(parse_color).transpose()?;
    let piece = a.piece.map(|p| check_piece(t.pieces, p)).transpose()?;
    match &mut layer.kind {
        Kind::Fill { color: c, piece: p } => {
            if let Some(v) = color {
                *c = v;
            }
            if let Some(v) = piece {
                *p = v;
            }
        }
        Kind::Image { file, width, place } => {
            if let Some(f) = &a.file {
                *file = library::import_source(t.dir, std::path::Path::new(f))
                    .map_err(|e| format!("image {f}: {e}"))?;
            }
            if let Some(w) = a.width {
                *width = w.clamp(4.0, 8192.0);
            }
            if let Some(v) = piece {
                place.clip = v.map_or(Clip::Pieces, Clip::Piece);
            }
        }
        Kind::Text {
            text,
            font,
            size,
            color: c,
            ..
        } => {
            if let Some(v) = &a.text {
                *text = v.clone();
            }
            if let Some(f) = &a.font {
                *font = font_file(f, t.fonts);
            }
            if let Some(s) = a.size {
                *size = s.clamp(4.0, 2048.0);
            }
            if let Some(v) = color {
                *c = v;
            }
        }
    }
    if let Kind::Text { place, .. } = &mut layer.kind
        && let Some(v) = piece
    {
        place.clip = v.map_or(Clip::Pieces, Clip::Piece);
    }
    if let Some(p) = layer.placement_mut() {
        if let Some(x) = a.x {
            p.x = x;
        }
        if let Some(y) = a.y {
            p.y = y;
        }
        if let Some(r) = a.rotation {
            p.rotation = editing::normalize_angle(r);
        }
        if let Some(s) = a.sticker {
            p.sticker = s;
        }
    }
    // Refused here rather than shown broken in the editor.
    edit::rasterize(layer, t.pieces, t.assets).map_err(|e| e.to_string())?;
    Ok(())
}

/// A new layer from add_layer's fields.
pub fn new_layer(
    a: &LayerArgs,
    t: &mut Target,
    view: Option<[u32; 4]>,
) -> Result<EditLayer, String> {
    let kind = a.kind.as_deref().unwrap_or("").to_ascii_lowercase();
    let piece = a
        .piece
        .map(|p| check_piece(t.pieces, p))
        .transpose()?
        .flatten();
    let (place, room) = editing::spot(t.pieces, piece, view);
    let (name, kind) = match kind.as_str() {
        "fill" => (
            "Aplat".to_owned(),
            Kind::Fill {
                color: [200, 32, 44],
                piece,
            },
        ),
        "image" => {
            let f = a.file.as_deref().ok_or("an image layer needs `file`")?;
            let file = library::import_source(t.dir, std::path::Path::new(f))
                .map_err(|e| format!("image {f}: {e}"))?;
            let img = t.assets.image(&file).map_err(|e| e.to_string())?;
            let name = std::path::Path::new(f)
                .file_stem()
                .map_or_else(|| "Image".to_owned(), |s| s.to_string_lossy().into_owned());
            let width = (img.width() as f32).min(room).round();
            (name, Kind::Image { file, width, place })
        }
        "text" => {
            let text = a.text.clone().ok_or("a text layer needs `text`")?;
            let font = t.fonts.first().map_or("arialbd.ttf", |f| f.1).to_owned();
            (
                text.lines().next().unwrap_or("Texte").to_owned(),
                Kind::Text {
                    text,
                    font,
                    size: (room / 4.0).clamp(24.0, 160.0).round(),
                    color: [245, 245, 245],
                    place,
                },
            )
        }
        other => {
            return Err(format!(
                "type {other:?}: expected \"fill\", \"image\" or \"text\""
            ));
        }
    };
    let mut layer = EditLayer {
        id: 0,
        name,
        visible: true,
        opacity: 1.0,
        kind,
    };
    // The piece is already applied; the rest of the fields are details.
    let details = LayerArgs {
        piece: None,
        file: None,
        ..a.clone()
    };
    apply(&mut layer, &details, t)?;
    Ok(layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_fonts() {
        assert_eq!(parse_color("#C8202C"), Ok([200, 32, 44]));
        assert_eq!(parse_color("ffffff"), Ok([255, 255, 255]));
        assert!(parse_color("red").is_err() && parse_color("#12345").is_err());
        let fonts = [("Arial Black", "ariblk.ttf")];
        assert_eq!(font_file("arial black", &fonts), "ariblk.ttf");
        assert_eq!(font_file("impact.ttf", &fonts), "impact.ttf");
    }
}
