//! Changes asked by Claude through MCP (add, change, remove a layer), turned into livery
//! layers. They are checked before they are applied: a layer that cannot be drawn is refused
//! with the reason, so Claude can fix its call.

use lmueditor_core::edit::{
    self, Assets, Clip, Edge, EditLayer, Kind, MirrorCopy, Outline, Shadow, Turn, ZoneShape,
};
use lmueditor_core::library;
use lmueditor_core::pieces::{Material, Pieces};
use lmueditor_core::profile::Profile;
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

/// "paint", "carbon", "other", "sticker", "unchanged".
fn parse_material(s: &str) -> Result<Option<Material>, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "paint" => Ok(Some(Material::Paint)),
        "carbon" => Ok(Some(Material::Carbon)),
        "other" | "chrome" => Ok(Some(Material::Other)),
        "sticker" => Ok(Some(Material::Sticker)),
        "unchanged" | "" => Ok(None),
        other => Err(format!(
            "material {other:?}: expected paint, carbon, other, sticker or unchanged"
        )),
    }
}

/// "auto", "turned", "same".
fn parse_turn(s: &str) -> Result<Turn, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "auto" | "" => Ok(Turn::Auto),
        "turned" => Ok(Turn::Turned),
        "same" => Ok(Turn::Same),
        other => Err(format!("mirror_turn {other:?}: expected auto, turned or same")),
    }
}

/// What a command needs from the open livery.
pub struct Target<'a> {
    pub dir: &'a std::path::Path,
    pub pieces: &'a Pieces,
    pub assets: &'a mut Assets,
    pub fonts: &'a [(&'static str, &'static str)],
    pub profile: Option<&'a Profile>,
}

fn check_piece(pieces: &Pieces, piece: u16) -> Result<Option<u16>, String> {
    match piece {
        0 => Ok(None),
        id if pieces.piece(id).is_some() => Ok(Some(id)),
        id => Err(format!("no piece {id} (1 to {})", pieces.pieces.len())),
    }
}

/// An optional colour field: "" turns it off.
fn optional_color(s: &Option<String>) -> Result<Option<Option<[u8; 3]>>, String> {
    match s.as_deref().map(str::trim) {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(c) => Ok(Some(Some(parse_color(c)?))),
    }
}

fn apply_outline(o: &mut Option<Outline>, a: &LayerArgs) -> Result<(), String> {
    if let Some(w) = a.outline_width {
        *o = (w > 0.0).then(|| Outline {
            width: w.min(200.0),
            color: o.map_or([255, 255, 255], |o| o.color),
        });
    }
    if let (Some(c), Some(o)) = (&a.outline_color, o.as_mut()) {
        o.color = parse_color(c)?;
    }
    Ok(())
}

fn apply_shadow(s: &mut Option<Shadow>, a: &LayerArgs) -> Result<(), String> {
    let asked = a.shadow_dx.is_some() || a.shadow_dy.is_some() || a.shadow_opacity.is_some();
    if asked && s.is_none() {
        *s = Some(Shadow {
            dx: 6.0,
            dy: 6.0,
            color: [0, 0, 0],
            opacity: 0.6,
        });
    }
    if let Some(sh) = s.as_mut() {
        if let Some(v) = a.shadow_dx {
            sh.dx = v;
        }
        if let Some(v) = a.shadow_dy {
            sh.dy = v;
        }
        if let Some(v) = a.shadow_opacity {
            sh.opacity = v.clamp(0.0, 1.0);
        }
        if let Some(c) = &a.shadow_color {
            sh.color = parse_color(c)?;
        }
    }
    if s.is_some_and(|sh| sh.opacity <= 0.0) {
        *s = None;
    }
    Ok(())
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
    let clip_of = |v: Option<u16>| v.map_or(Clip::Pieces, Clip::Piece);
    match &mut layer.kind {
        Kind::Fill {
            color: c,
            piece: p,
            area,
        } => {
            if let Some(v) = color {
                *c = v;
            }
            if let Some(v) = piece {
                *p = v;
                *area = None;
            }
            if let Some(name) = &a.part {
                *area = if name.trim().is_empty() {
                    None
                } else {
                    let part = p
                        .and_then(|pc| {
                            t.profile?
                                .parts_of(pc)
                                .find(|x| x.name.eq_ignore_ascii_case(name.trim()))
                        })
                        .ok_or_else(|| format!("no part {name:?} on this piece"))?;
                    Some(part.area)
                };
            }
        }
        Kind::Zone {
            color: c,
            width,
            height,
            shape,
            edge,
            place,
        } => {
            if let Some(v) = color {
                *c = v;
            }
            if let Some(w) = a.width {
                *width = w.clamp(1.0, 8192.0);
            }
            if let Some(h) = a.height {
                *height = h.clamp(1.0, 8192.0);
            }
            if let Some(sh) = &a.shape {
                *shape = match sh.trim().to_ascii_lowercase().as_str() {
                    "rectangle" | "rect" => ZoneShape::Rectangle,
                    "ellipse" | "circle" => ZoneShape::Ellipse,
                    other => return Err(format!("shape {other:?}: rectangle or ellipse")),
                };
            }
            if let Some(w) = a.edge_width {
                *edge = (w > 0.0).then(|| Edge {
                    width: w,
                    gap: edge.map_or(18.0, |e| e.gap),
                    color: edge.map_or([200, 24, 38], |e| e.color),
                });
            }
            if let Some(e) = edge.as_mut() {
                if let Some(g) = a.edge_gap {
                    e.gap = g.max(0.0);
                }
                if let Some(c) = &a.edge_color {
                    e.color = parse_color(c)?;
                }
            }
            if let Some(v) = piece {
                place.clip = clip_of(v);
            }
        }
        Kind::Path {
            points,
            width,
            colors,
            smooth,
            closed,
            place,
        } => {
            if let Some(v) = color {
                *colors = vec![v];
            }
            if let Some(list) = &a.colors {
                let parsed = list
                    .iter()
                    .map(|c| parse_color(c))
                    .collect::<Result<Vec<_>, _>>()?;
                if parsed.is_empty() {
                    return Err("colors: at least one".into());
                }
                *colors = parsed;
            }
            if let Some(w) = a.width {
                *width = w.clamp(0.5, 2048.0);
            }
            if let Some(v) = a.smooth {
                *smooth = v;
            }
            if let Some(v) = a.closed {
                *closed = v;
            }
            if let Some(abs) = &a.points {
                let (centre, rel) = path_points(abs)?;
                *points = rel;
                place.x = centre[0];
                place.y = centre[1];
                place.rotation = 0.0;
            }
            if let Some(v) = piece {
                place.clip = clip_of(v);
            }
        }
        Kind::Image {
            file,
            width,
            place,
            remove_background,
            recolor,
            outline,
            shadow,
        } => {
            if let Some(f) = &a.file {
                *file = library::import_source(t.dir, std::path::Path::new(f))
                    .map_err(|e| format!("image {f}: {e}"))?;
            }
            if let Some(w) = a.width {
                *width = w.clamp(4.0, 8192.0);
            }
            if let Some(v) = a.remove_background {
                *remove_background = v;
            }
            if let Some(v) = optional_color(&a.recolor)? {
                *recolor = v;
            }
            apply_outline(outline, a)?;
            apply_shadow(shadow, a)?;
            if let Some(v) = piece {
                place.clip = clip_of(v);
            }
        }
        Kind::Text {
            text,
            font,
            size,
            color: c,
            place,
            outline,
            shadow,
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
            apply_outline(outline, a)?;
            apply_shadow(shadow, a)?;
            if let Some(v) = piece {
                place.clip = clip_of(v);
            }
        }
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
    if let Some(only) = a.material_only {
        layer.material_only = only;
    }
    if let Some(m) = &a.material {
        layer.set_region_material(parse_material(m)?);
    }
    if let Some(on) = a.mirror {
        layer.mirror = on.then(|| layer.mirror.unwrap_or_default());
    }
    if let Some(turn) = &a.mirror_turn {
        let turn = parse_turn(turn)?;
        layer.mirror = Some(MirrorCopy { turn });
    }
    if layer.mirror.is_some() && layer.mirror_copy(t.pieces, t.profile).is_none() {
        return Err(
            "mirror: no copy possible, the piece is centred on the axis or has no counterpart"
                .to_owned(),
        );
    }
    // Refused here rather than shown broken in the editor.
    edit::rasterize_with_copy(layer, t.pieces, t.profile, t.assets).map_err(|e| e.to_string())?;
    Ok(())
}

/// A path's points given on the texture: its centre (the middle of their box) and the points
/// from it.
fn path_points(abs: &[[f32; 2]]) -> Result<([f32; 2], Vec<[f32; 2]>), String> {
    if abs.len() < 2 {
        return Err("points: at least two".into());
    }
    if abs.len() > 20_000 {
        return Err("points: at most 20000".into());
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in abs {
        if !p[0].is_finite() || !p[1].is_finite() {
            return Err("points: numbers only".into());
        }
        (x0, y0, x1, y1) = (x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1]));
    }
    let c = [((x0 + x1) / 2.0).round(), ((y0 + y1) / 2.0).round()];
    Ok((c, abs.iter().map(|p| [p[0] - c[0], p[1] - c[1]]).collect()))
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
    let (mut place, room) = editing::spot(t.pieces, piece, view);
    let (name, kind) = match kind.as_str() {
        "fill" => (
            "Aplat".to_owned(),
            Kind::Fill {
                color: [200, 32, 44],
                piece,
                area: None,
            },
        ),
        "zone" | "band" => {
            place.sticker = false;
            let band = kind == "band";
            if band {
                place.y = t.pieces.axis2 as f32 / 2.0;
            }
            (
                if band { "Bande" } else { "Zone" }.to_owned(),
                Kind::Zone {
                    color: if band { [242, 242, 240] } else { [20, 20, 22] },
                    width: if band {
                        t.pieces.size as f32
                    } else {
                        (room * 0.8).round()
                    },
                    height: if band { 330.0 } else { (room * 0.3).round() },
                    shape: ZoneShape::Rectangle,
                    edge: band.then_some(Edge {
                        width: 42.0,
                        gap: 18.0,
                        color: [200, 24, 38],
                    }),
                    place,
                },
            )
        }
        "path" => {
            let abs = a
                .points
                .as_deref()
                .ok_or("a path layer needs `points` (piece_edge gives a piece's edge)")?;
            let (centre, points) = path_points(abs)?;
            place.x = centre[0];
            place.y = centre[1];
            place.sticker = false;
            (
                "Tracé".to_owned(),
                Kind::Path {
                    points,
                    width: 12.0,
                    colors: vec![[245, 245, 245]],
                    smooth: true,
                    closed: false,
                    place,
                },
            )
        }
        "image" => {
            let f = a.file.as_deref().ok_or("an image layer needs `file`")?;
            let file = library::import_source(t.dir, std::path::Path::new(f))
                .map_err(|e| format!("image {f}: {e}"))?;
            let img = t.assets.image(&file).map_err(|e| e.to_string())?;
            let name = std::path::Path::new(f)
                .file_stem()
                .map_or_else(|| "Image".to_owned(), |s| s.to_string_lossy().into_owned());
            let width = (img.width() as f32).min(room).round();
            (
                name,
                Kind::Image {
                    file,
                    width,
                    place,
                    remove_background: false,
                    recolor: None,
                    outline: None,
                    shadow: None,
                },
            )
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
                    outline: None,
                    shadow: None,
                },
            )
        }
        other => {
            return Err(format!(
                "type {other:?}: expected \"fill\", \"zone\", \"band\", \"path\", \"image\" or \"text\""
            ));
        }
    };
    let mut layer = EditLayer {
        id: 0,
        name,
        visible: true,
        opacity: 1.0,
        kind,
        material: None,
        mirror: None,
        material_only: false,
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
    fn colours_fonts_and_materials() {
        assert_eq!(parse_color("#C8202C"), Ok([200, 32, 44]));
        assert_eq!(parse_color("ffffff"), Ok([255, 255, 255]));
        assert!(parse_color("red").is_err() && parse_color("#12345").is_err());
        let fonts = [("Arial Black", "ariblk.ttf")];
        assert_eq!(font_file("arial black", &fonts), "ariblk.ttf");
        assert_eq!(font_file("impact.ttf", &fonts), "impact.ttf");
        assert_eq!(parse_material("Paint"), Ok(Some(Material::Paint)));
        assert_eq!(parse_material("unchanged"), Ok(None));
        assert!(parse_material("gold").is_err());
        assert_eq!(optional_color(&Some(String::new())), Ok(Some(None)));
        assert_eq!(optional_color(&None), Ok(None));
        assert_eq!(parse_turn("Turned"), Ok(Turn::Turned));
        assert_eq!(parse_turn("auto"), Ok(Turn::Auto));
        assert!(parse_turn("flipped").is_err());
    }
}
