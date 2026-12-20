//! Changes asked by Claude through MCP (add, change, remove a layer), turned into livery
//! layers. They are checked before they are applied: a layer that cannot be drawn is refused
//! with the reason, so Claude can fix its call.

use lmueditor_core::border::{Band, Edges};
use lmueditor_core::{draw, fill};
use lmueditor_core::edit::{
    self, Assets, Clip, Edge, EditLayer, Kind, MirrorCopy, Outline, Placement, Shadow, Turn,
    ZoneShape,
};
use lmueditor_core::library;
use lmueditor_core::pieces::{Material, Pieces};
use lmueditor_core::profile::Profile;
use lmueditor_mcp::{DrawArgs, LayerArgs};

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
    /// The mesh lines' opacity, texel by texel (the bucket stops at them).
    pub wire: Option<&'a [u8]>,
    /// The texture as shown (the bucket by colour).
    pub color_at: Option<&'a dyn Fn(u32, u32) -> [u8; 4]>,
    /// What the user selected (lasso, magic wand).
    pub selection: Option<&'a fill::Area>,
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

/// "all", "outer", "holes".
fn parse_edges(s: &str) -> Result<Edges, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "all" | "" => Ok(Edges::All),
        "outer" | "outline" => Ok(Edges::Outer),
        "holes" | "openings" | "inner" => Ok(Edges::Holes),
        other => Err(format!("edges {other:?}: expected all, outer or holes")),
    }
}

/// A box [x0, y0, x1, y1] ([] = none).
fn parse_area(v: &[u32]) -> Result<Option<[u32; 4]>, String> {
    match v {
        [] => Ok(None),
        [x0, y0, x1, y1] if x1 > x0 && y1 > y0 => Ok(Some([*x0, *y0, *x1, *y1])),
        _ => Err("area: [x0, y0, x1, y1] with x1 > x0 and y1 > y0, or [] for none".into()),
    }
}

/// A text along a line, or straight again.
fn apply_curve(layer: &mut EditLayer, c: &lmueditor_mcp::tools::CurveArgs) -> Result<(), String> {
    let Kind::Text { curve, place, .. } = &mut layer.kind else {
        return Err("curve: a text only".into());
    };
    let mut now = curve.clone().unwrap_or(edit::Curve::arc(0.0));
    if let Some(abs) = &c.points {
        if abs.is_empty() {
            now.points.clear();
        } else {
            let (centre, rel) = path_points(abs)?;
            now.points = rel;
            now.bend = 0.0;
            place.x = centre[0];
            place.y = centre[1];
            place.rotation = 0.0;
        }
    }
    if let Some(b) = c.bend {
        if !b.is_finite() {
            return Err("curve: bend is a number of texels".into());
        }
        now.bend = b;
        now.points.clear();
    }
    if let Some(v) = c.smooth {
        now.smooth = v;
    }
    if let Some(v) = c.offset {
        now.offset = if v.is_finite() {
            v.clamp(-4096.0, 4096.0)
        } else {
            0.0
        };
    }
    *curve = (!now.is_straight()).then_some(now);
    Ok(())
}

/// An image, a text or a zone out of its rectangle.
fn apply_warp(
    layer: &mut EditLayer,
    w: &lmueditor_mcp::tools::WarpArgs,
    assets: &mut edit::Assets,
) -> Result<(), String> {
    use lmueditor_core::warp::{Move, Warp};
    if matches!(layer.kind, Kind::Path { .. }) {
        return Err("warp: an image, a text or a zone (move a path's points instead)".into());
    }
    // A slant is measured against the layer's own size.
    let size = edit::natural_size(layer, assets).map_or([1.0, 1.0], |(w, h)| [w, h]);
    let Some(place) = layer.placement_mut() else {
        return Err("warp: an image, a text or a zone".into());
    };
    if let Some(c) = &w.corners {
        place.warp = match c.as_slice() {
            [] => Warp::default(),
            [a, b, c, d] => Warp([*a, *b, *c, *d]).checked(),
            _ => return Err("warp corners: four [dx, dy], or [] for none".into()),
        };
    }
    for (m, v) in [
        (Move::SlantX, w.slant_x),
        (Move::SlantY, w.slant_y),
        (Move::PerspectiveH, w.perspective_h),
        (Move::PerspectiveV, w.perspective_v),
    ] {
        if let Some(v) = v {
            if !v.is_finite() {
                return Err("warp: numbers only".into());
            }
            place.warp.set(m, v.clamp(-2.0, 2.0), size);
        }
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
            if let Some(v) = &a.area {
                *area = parse_area(v)?;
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
        Kind::Border {
            piece: p,
            bands,
            edges,
            area,
        } => {
            if let Some(v) = piece {
                *p = v.ok_or("a border follows one piece's edges: piece 1 or more")?;
                *area = None;
            }
            if let Some(list) = &a.bands {
                if list.is_empty() || list.len() > 16 {
                    return Err("bands: 1 to 16".into());
                }
                *bands = list
                    .iter()
                    .map(|b| {
                        Ok(Band {
                            width: b.width.clamp(0.25, 512.0),
                            color: parse_color(&b.color)?,
                        })
                    })
                    .collect::<Result<_, String>>()?;
            } else if color.is_some() || a.width.is_some() {
                // One band: the colour and width given, the rest kept from the first.
                let first = bands.first().copied().unwrap_or(Band {
                    width: 8.0,
                    color: [245, 245, 245],
                });
                *bands = vec![Band {
                    width: a.width.map_or(first.width, |w| w.clamp(0.25, 512.0)),
                    color: color.unwrap_or(first.color),
                }];
            }
            if let Some(e) = &a.edges {
                *edges = parse_edges(e)?;
            }
            if let Some(v) = &a.area {
                *area = parse_area(v)?;
            }
        }
        Kind::Path {
            points,
            width,
            colors,
            smooth,
            closed,
            place,
            fill,
        } => {
            if let Some(v) = optional_color(&a.fill)? {
                *fill = v;
            }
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
                *width = w.clamp(0.0, 2048.0);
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
            curve: _,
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
    if let Some(c) = &a.curve {
        apply_curve(layer, c)?;
    }
    if let Some(w) = &a.warp {
        apply_warp(layer, w, t.assets)?;
    }
    if let Some(only) = a.material_only {
        layer.material_only = only;
    }
    if let Some(g) = &a.gradient {
        layer.style.gradient = if g.stops.is_empty() {
            None
        } else {
            let kind = match g.kind.as_deref().map(str::trim).unwrap_or("linear") {
                "linear" | "" => edit::GradientKind::Linear,
                "radial" => edit::GradientKind::Radial,
                other => return Err(format!("gradient type {other:?}: linear or radial")),
            };
            let mut stops = g
                .stops
                .iter()
                .map(|s| {
                    Ok(edit::Stop {
                        at: s.at.clamp(0.0, 1.0),
                        color: parse_color(&s.color)?,
                        alpha: s.alpha.unwrap_or(1.0).clamp(0.0, 1.0),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            stops.sort_by(|a, b| a.at.total_cmp(&b.at));
            Some(edit::Gradient {
                kind,
                angle: g.angle.unwrap_or(0.0),
                stops,
            })
        };
    }
    if let Some(c) = a.clip_below {
        layer.style.clip_below = c;
    }
    if let Some(p) = &a.pattern {
        use lmueditor_core::pattern::{Ink, Pattern, PatternKind};
        layer.style.pattern = if p.colors.is_empty() {
            None
        } else {
            let kind = match p.kind.as_deref().map(str::trim).unwrap_or("stripes") {
                "stripes" | "" => PatternKind::Stripes,
                "checker" | "checks" => PatternKind::Checker,
                "chevrons" => PatternKind::Chevrons,
                "dots" | "halftone" => PatternKind::Dots,
                "camo" | "camouflage" => PatternKind::Camo,
                other => {
                    return Err(format!(
                        "pattern type {other:?}: stripes, checker, chevrons, dots or camo"
                    ));
                }
            };
            let inks = p
                .colors
                .iter()
                .map(|c| {
                    Ok(Ink {
                        color: parse_color(&c.color)?,
                        alpha: c.alpha.unwrap_or(1.0).clamp(0.0, 1.0),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Some(Pattern {
                kind,
                size: p.size.unwrap_or(40.0).clamp(2.0, 2048.0),
                angle: p.angle.unwrap_or(0.0),
                ratio: p.ratio.unwrap_or(0.5).clamp(0.0, 1.0),
                inks,
                fade: p.fade.unwrap_or(false),
                seed: p.seed.unwrap_or(0),
            })
        };
    }
    if let Some(b) = &a.blend {
        use lmueditor_core::edit::BlendMode as B;
        layer.style.blend = match b.trim().to_ascii_lowercase().as_str() {
            "normal" | "" => B::Normal,
            "multiply" => B::Multiply,
            "screen" => B::Screen,
            "overlay" => B::Overlay,
            "darken" => B::Darken,
            "lighten" => B::Lighten,
            other => {
                return Err(format!(
                    "blend {other:?}: normal, multiply, screen, overlay, darken or lighten"
                ));
            }
        };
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

/// A logo of the library given by name (`logo`): its file, and its name for a new layer.
pub fn resolve_logo(a: &mut LayerArgs, logos_dir: &std::path::Path) -> Result<(), String> {
    let Some(name) = &a.logo else {
        return Ok(());
    };
    let all = lmueditor_core::logos::list(logos_dir);
    let logo = lmueditor_core::logos::find(&all, name)
        .ok_or_else(|| format!("no logo {name:?} in the library (list_logos)"))?;
    a.file = Some(logo.path.to_string_lossy().into_owned());
    // A new layer takes the logo's name; a layer changed keeps its own.
    if a.name.is_none() && a.kind.is_some() {
        a.name = Some(logo.name.clone());
    }
    Ok(())
}

/// A path's points given on the texture: its centre (the middle of their box) and the points
/// from it.
pub fn path_points(abs: &[[f32; 2]]) -> Result<([f32; 2], Vec<[f32; 2]>), String> {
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
        "border" => {
            let p = piece.ok_or(
                "a border layer needs `piece` (the piece whose edges it follows, 1 or more)",
            )?;
            (
                "Liseré".to_owned(),
                Kind::Border {
                    piece: p,
                    bands: vec![Band {
                        width: 8.0,
                        color: [245, 245, 245],
                    }],
                    edges: Edges::All,
                    area: None,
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
                    fill: None,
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
                    curve: None,
                },
            )
        }
        other => {
            return Err(format!(
                "type {other:?}: expected \"fill\", \"zone\", \"band\", \"border\", \"path\", \"image\" or \"text\""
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
        style: Default::default(),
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

/// The bucket's bounds by name.
pub fn parse_bounds(s: &str, tolerance: u8) -> Result<fill::Bounds, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "lines" | "wire" | "" => Ok(fill::Bounds::Wire { lines: false }),
        "lines_included" | "wire_lines" => Ok(fill::Bounds::Wire { lines: true }),
        "color" | "colour" => Ok(fill::Bounds::Color { tolerance }),
        "piece" => Ok(fill::Bounds::Piece),
        other => Err(format!(
            "bounds {other:?}: expected lines, lines_included, color or piece"
        )),
    }
}

/// The draw tool's operations.
fn draw_ops(a: &DrawArgs, t: &Target) -> Result<Vec<draw::Op>, String> {
    if a.ops.is_empty() || a.ops.len() > 20_000 {
        return Err("ops: 1 to 20000".into());
    }
    let total: usize = a.ops.iter().map(|o| o.points.len()).sum();
    if total > 2_000_000 {
        return Err("ops: at most 2000000 points in all".into());
    }
    a.ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let at = |e: String| format!("ops[{i}]: {e}");
            if o.points
                .iter()
                .any(|p| !p[0].is_finite() || !p[1].is_finite())
            {
                return Err(at("points: numbers only".into()));
            }
            let color = o
                .color
                .as_deref()
                .map(parse_color)
                .transpose()
                .map_err(at)?
                .unwrap_or([255, 255, 255]);
            let px = |p: &[f32; 2]| [p[0].round() as i32, p[1].round() as i32];
            let shape = match o.shape.trim().to_ascii_lowercase().as_str() {
                "pixels" | "pixel" => draw::Shape::Pixels {
                    points: o.points.iter().map(px).collect(),
                    colors: o
                        .colors
                        .iter()
                        .flatten()
                        .map(|c| parse_color(c))
                        .collect::<Result<_, _>>()
                        .map_err(at)?,
                },
                "rect" | "rectangle" => {
                    let [a, b] = o.points.as_slice() else {
                        return Err(at("rect: two corners [x0, y0], [x1, y1]".into()));
                    };
                    let (a, b) = (px(a), px(b));
                    draw::Shape::Rect {
                        x0: a[0].min(b[0]),
                        y0: a[1].min(b[1]),
                        x1: a[0].max(b[0]),
                        y1: a[1].max(b[1]),
                    }
                }
                "line" => {
                    if o.points.is_empty() {
                        return Err(at("line: at least one point".into()));
                    }
                    draw::Shape::Line {
                        points: o.points.clone(),
                        width: o.width.unwrap_or(1.0).clamp(0.5, 512.0),
                    }
                }
                "polygon" => {
                    if o.points.len() < 3 {
                        return Err(at("polygon: at least three corners".into()));
                    }
                    draw::Shape::Polygon {
                        points: o.points.clone(),
                    }
                }
                "selection" => {
                    let (rect, cover) = t
                        .selection
                        .cloned()
                        .ok_or_else(|| at("selection: the user has selected nothing".into()))?;
                    draw::Shape::Mask { rect, cover }
                }
                "bucket" | "fill" => {
                    let [p] = o.points.as_slice() else {
                        return Err(at("bucket: one point, where to fill from".into()));
                    };
                    let bounds =
                        parse_bounds(o.bounds.as_deref().unwrap_or(""), o.tolerance.unwrap_or(24))
                            .map_err(at)?;
                    if matches!(bounds, fill::Bounds::Wire { .. }) && t.wire.is_none() {
                        return Err(at(
                            "this template has no mesh lines: bounds piece or color".into()
                        ));
                    }
                    let none = |_: u32, _: u32| [0u8; 4];
                    let color_at = t.color_at.unwrap_or(&none);
                    let (x, y) = (p[0].max(0.0) as u32, p[1].max(0.0) as u32);
                    let mut area = fill::area(t.pieces, t.wire, color_at, (x, y), bounds)
                        .ok_or_else(|| at("bucket: not on a piece".into()))?;
                    if o.antialias.unwrap_or(true) {
                        area = fill::soften(t.pieces, &area);
                    }
                    let (rect, cover) = area;
                    draw::Shape::Mask { rect, cover }
                }
                other => {
                    return Err(at(format!(
                        "shape {other:?}: expected pixels, rect, line, polygon or bucket"
                    )));
                }
            };
            Ok(draw::Op {
                shape,
                color,
                opacity: o.opacity.unwrap_or(1.0),
                // Smooth edges unless asked: in game, a staircase of texels shows.
                antialias: o.antialias.unwrap_or(true),
                erase: o.erase.unwrap_or(false),
            })
        })
        .collect()
}

/// The answer when a drawing would have nothing left.
pub const EMPTY_DRAWING: &str = "the drawing would be empty (remove_layer removes a layer)";

/// Folder of the livery where drawings are kept.
pub const DRAWINGS: &str = "dessins";

/// A layer painted with the drawing tools: an image of the drawings folder, at 1:1.
pub fn is_drawing(layer: &EditLayer, assets: &mut Assets) -> bool {
    matches!(&layer.kind, Kind::Image { file, .. }
        if file.starts_with(&format!("{}/{DRAWINGS}/", library::SOURCES_DIR)))
        && canvas_of(layer, assets).is_ok()
}

/// A drawing layer's canvas: an image layer shown 1:1, unturned, as it is.
pub fn canvas_of(layer: &EditLayer, assets: &mut Assets) -> Result<draw::Canvas, String> {
    let not = || {
        format!(
            "layer {} is not a drawing (an image at its own size, not turned, recoloured nor \
             cut out): draw without `layer` for a new one",
            layer.id
        )
    };
    let Kind::Image {
        file,
        width,
        place,
        remove_background: false,
        recolor: None,
        ..
    } = &layer.kind
    else {
        return Err(not());
    };
    let img = assets.image(file).map_err(|e| e.to_string())?;
    if img.width() as f32 != width.round() || editing::normalize_angle(place.rotation) != 0.0 {
        return Err(not());
    }
    let (w, h) = (img.width() as f32, img.height() as f32);
    Ok(draw::Canvas {
        origin: [
            (place.x - w / 2.0).round() as i32,
            (place.y - h / 2.0).round() as i32,
        ],
        image: (*img).clone(),
    })
}

/// Draws on a drawing layer (`layer`) or a new one: the canvas is saved as a new PNG of the
/// livery's sources (the old one stays for undo) and the layer placed on it 1:1.
pub fn draw(a: &DrawArgs, layer: Option<&EditLayer>, t: &mut Target) -> Result<EditLayer, String> {
    let ops = draw_ops(a, t)?;
    draw_on(&ops, layer, a.name.as_deref(), a.piece, t)
}

/// Draws `ops` on a drawing layer (`layer`) or a new one (named `name`, cut to `piece`).
pub fn draw_on(
    ops: &[draw::Op],
    layer: Option<&EditLayer>,
    name: Option<&str>,
    piece: Option<u16>,
    t: &mut Target,
) -> Result<EditLayer, String> {
    let mut canvas = match layer {
        Some(l) => canvas_of(l, t.assets)?,
        None => draw::Canvas {
            origin: [0, 0],
            image: image::RgbaImage::new(0, 0),
        },
    };
    canvas.draw(ops, t.pieces.size);
    save_drawing(canvas, layer, name, piece, t)
}

/// A drawing saved as a new PNG of the livery's sources, and its layer placed on it 1:1: `layer`
/// drawn again, or a new one (named `name`, cut to `piece`).
pub fn save_drawing(
    canvas: draw::Canvas,
    layer: Option<&EditLayer>,
    name: Option<&str>,
    piece: Option<u16>,
    t: &mut Target,
) -> Result<EditLayer, String> {
    let (w, h) = canvas.image.dimensions();
    if w == 0 || h == 0 {
        return Err(EMPTY_DRAWING.into());
    }
    let folder = t.dir.join(library::SOURCES_DIR).join(DRAWINGS);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut n = 1;
    let png = loop {
        let png = format!("dessin-{n}.png");
        if !folder.join(&png).exists() {
            break png;
        }
        n += 1;
    };
    save_png(&canvas.image, &folder.join(&png))?;
    let file = format!("{}/{DRAWINGS}/{png}", library::SOURCES_DIR);
    // Read from memory, not decoded again.
    t.assets
        .put_image(&file, std::sync::Arc::new(canvas.image.clone()));
    let centre = [
        canvas.origin[0] as f32 + w as f32 / 2.0,
        canvas.origin[1] as f32 + h as f32 / 2.0,
    ];
    let mut out = match layer {
        Some(l) => l.clone(),
        None => EditLayer {
            id: 0,
            name: name.map_or_else(|| "Dessin".to_owned(), str::to_owned),
            visible: true,
            opacity: 1.0,
            kind: Kind::Image {
                file: String::new(),
                width: 0.0,
                place: Placement {
                    x: 0.0,
                    y: 0.0,
                    rotation: 0.0,
                    clip: match piece {
                        Some(p) => check_piece(t.pieces, p)?.map_or(Clip::Pieces, Clip::Piece),
                        None => Clip::Pieces,
                    },
                    sticker: false,
                    warp: Default::default(),
                },
                remove_background: false,
                recolor: None,
                outline: None,
                shadow: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        },
    };
    if let Kind::Image {
        file: f,
        width,
        place,
        ..
    } = &mut out.kind
    {
        *f = file;
        *width = w as f32;
        place.x = centre[0];
        place.y = centre[1];
        place.rotation = 0.0;
    }
    if layer.is_some()
        && let Some(n) = name
    {
        out.name = n.to_owned();
    }
    edit::rasterize_with_copy(&out, t.pieces, t.profile, t.assets).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Removes the drawings no layer uses: each stroke saves its drawing anew, the old ones are
/// kept only for undo while the livery is open.
pub fn prune_drawings(dir: &std::path::Path, layers: &[EditLayer]) {
    let used: std::collections::HashSet<&str> = layers
        .iter()
        .filter_map(|l| match &l.kind {
            Kind::Image { file, .. } => Some(file.as_str()),
            _ => None,
        })
        .collect();
    let Ok(entries) = std::fs::read_dir(dir.join(library::SOURCES_DIR).join(DRAWINGS)) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let file = format!("{}/{DRAWINGS}/{name}", library::SOURCES_DIR);
        if name.starts_with("dessin-") && name.ends_with(".png") && !used.contains(file.as_str()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// A PNG written fast (a drawing is saved at each stroke).
fn save_png(img: &image::RgbaImage, path: &std::path::Path) -> Result<(), String> {
    use image::ImageEncoder;
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    image::codecs::png::PngEncoder::new_with_quality(
        std::io::BufWriter::new(file),
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Sub,
    )
    .write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|e| e.to_string())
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
