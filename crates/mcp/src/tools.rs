//! The MCP tools: nine that read, the others change the livery open in the editor (its own
//! layers, never the template). One tool set, two backends:
//! * `Local`: inside the editor, reads the shared state directly (served over HTTP);
//! * `Remote`: in the `lmueditor-mcp` stdio bridge, forwards each call to the editor and
//!   answers `editor_not_running` when it is closed.

use std::sync::Arc;

use base64::Engine;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientConfig, ContentBlock, Implementation,
    ServerCapabilities, ServerConfig,
};
use rmcp::service::RunningService;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{
    ErrorData as McpError, RoleClient, ServerHandler, ServiceExt, schemars, tool, tool_handler,
    tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use lmueditor_core::pieces::{Material, Mirror};
use lmueditor_core::profile;

use crate::render::{Overlays, RenderInput, render_region};
use crate::state::{ProjectState, Shared};

pub const INSTRUCTIONS: &str = "LMUEditor: the Le Mans Ultimate livery template open in the \
user's editor, and the livery of their library being made on it. Coordinates are texture pixels \
(0-4095), origin top-left; boxes are (x0, y0, x1, y1) with x1, y1 excluded. Pieces are UV islands \
numbered like the livery skill; the mirror of (x, y) is (x, axis2 - y). When the user says 'look \
at my pin', 'my line', 'what I drew' or points at something, call list_pins / list_annotations / \
get_selection / get_view first (annotations are strokes the user drew for you, see them with \
render_region overlay annotations), then probe or \
render_region for details. A livery is built from layers (list_livery_layers): fill_piece paints \
a piece, add_layer adds an image (logo) or a text, update_layer / remove_layer change them; fit_layer gives a \
logo the largest size its piece allows; split_base turns an existing livery image (the base \
image) into such layers, to rework a livery made elsewhere; mirror: true \
copies a layer on the other side of the car (left door -> right door) and keeps it in step. The \
template's stickers stay on top, as in the game; set_template_layers hides one the livery should \
not have (find it with list_layers or probe). To remove the template's carbon somewhere, add a \
zone (or a fill of the piece) with material \"paint\" and material_only true: a carbon eraser that \
draws nothing; render_region with the materials overlay shows the result at once. For a logo, look in the user's \
logo library first (list_logos, view_logos; add_layer type image with logo: its name); save_logo \
keeps an image there for all their liveries. Their colour \
palettes (a team's, a sponsor's colours) are in list_palettes: use those exact colours when they \
name one; save_palette keeps one. A text can follow a curve (curve: a bend, or the points of a \
line such as piece_edge gives), and a zone, an image or a text can be slanted or put in \
perspective (warp) to follow the body's lines. Keep a long \
layer list tidy with folders (the folder tool, or the folder field of add_layer). To propose \
several design directions, build each in a concept folder (folder create with concept: true); \
the user compares them and keeps one. To review a livery, write what you find on the plan with \
add_remarks. A stripe or a \
liseré along a piece's edge or round its openings (windows, vents) is one border layer (add_layer \
type border: bands of colour from the edge inwards, exact to the texel, no gap); a stripe across a \
piece is one path layer; never a chain of zones. For details to the texel, draw paints pixels, \
rectangles, lines, polygons and paint-bucket fills (a face of the mesh up to its lines) on a \
drawing layer, placed 1:1, with smooth edges by default (a staircase of texels shows in game). Check the result with render_region, then \
export writes customskin.tga and customskin_region.tga. The user can undo any change (Ctrl+Z).";

// ---------------------------------------------------------------- arguments

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListLayersArgs {
    /// Only layers shown in the editor right now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_visible: Option<bool>,
    /// Case-insensitive substring of the layer name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_filter: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProbeArgs {
    /// Texture x (0 = left).
    pub x: u32,
    /// Texture y (0 = top).
    pub y: u32,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PieceEdgeArgs {
    pub piece: u16,
    /// Where the line starts, near the edge ([x, y]); with `to`. Without them: all round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<[f32; 2]>,
    /// Where it ends, near the edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f32; 2]>,
    /// The longer way round from `from` to `to` (default: the shorter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long: Option<bool>,
    /// Texels inside the piece (negative: outside). For a stripe flush with the edge: inset
    /// = half its width; or 0 and a width twice the stripe's, the piece cutting the outer half.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset: Option<f32>,
    /// Texels between points (default 16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f32>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RenderRegionArgs {
    pub x0: u32,
    pub y0: u32,
    /// Excluded.
    pub x1: u32,
    /// Excluded.
    pub y1: u32,
    /// Any of "wire", "materials", "pieces", "pins", "axis", "annotations" (the strokes the
    /// user drew to show you something).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlays: Option<Vec<String>>,
    /// Longest side of the PNG in pixels (default 1024). A region of 256 texels or less is
    /// enlarged by a whole factor (up to 16), each texel a sharp square: zoom on a small
    /// region to check a drawing to the texel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct NoArgs {}

/// Fields of a livery layer. Every field is optional in update_layer.
#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LayerArgs {
    /// add_layer: "fill", "zone" (rectangle or ellipse), "band" (a zone along the car, on its
    /// axis, with pinstripes), "border" (bands of colour along the edges of `piece`, exact to
    /// the texel: a liseré round a window, an opening or the piece's outline), "path" (a smooth
    /// line through `points`: a stripe or a curve across the piece; one layer however long),
    /// "image" or "text".
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Name shown in the editor's layer list ("TOTAL left door").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Folder of the layer list it goes in, by name (made if there is none of that name; ""
    /// takes it out of its folder). Folders group the livery's layers ("Sponsors", "Number").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Colour of a fill or a text, "#rrggbb".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Fill: the piece it paints. Image or text: the piece it is limited to (it is cut at the
    /// piece's edges). 0 = every piece. Default for a new image or text: none (any piece).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<u16>,
    /// Image: path of an SVG (vector: sharp at any size, the best for a logo), PNG, JPEG,
    /// TGA or BMP on this computer; it is copied into the livery's sources folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Image: a logo of the user's logo library, by its name (list_logos), instead of `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// Text: what it says (several lines with \n, centred).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Text: a Windows font file ("ariblk.ttf", "impact.ttf", "bahnschrift.ttf") or a font
    /// file path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Text: font size in texture pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// Image: width in texture pixels (height follows the image's proportions). Zone: its
    /// width. Path: the line's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// Path: its points, texture pixels [x, y] (piece_edge gives the points of a piece's edge).
    /// Given again, they replace the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<[f32; 2]>>,
    /// Path: its colours, "#rrggbb", in equal parts along its length (["#0055a4", "#ffffff",
    /// "#ef4135"]: a French tricolour in one layer). One colour: `color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
    /// Path: a smooth curve through its points (true, the default for a new path) or straight
    /// segments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth: Option<bool>,
    /// Path: back to its first point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    /// Path: its inside filled with this colour, "#rrggbb" (a shape of any outline: a swoosh,
    /// a flame, a shark fin; "" = not filled). width 0 = no line around it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Border: its bands from the piece's edge inwards, each `width` texels of `color`
    /// ([{"width": 6, "color": "#a0a0a0"}, {"width": 8, "color": "#d01010"}]: 6 px of grey
    /// along the edge, then 8 px of red). Exact to the texel, the same width all round, no gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bands: Option<Vec<BandArgs>>,
    /// Border: which edges of `piece` it follows: "all" (default), "outer" (its outline) or
    /// "holes" (the openings inside it: windows, vents, light holes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edges: Option<String>,
    /// Border or fill: only within this box [x0, y0, x1, y1] (ends excluded), e.g. around one
    /// window of a piece with several; [] = the whole piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Vec<u32>>,
    /// Image or text: centre x. Default for a new layer: the roomiest point of `piece`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    /// Image or text: centre y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Image or text: clockwise rotation in degrees (-90 on the roof reads from the front).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    /// 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    /// Image or text: sticker material in the region map (default true, like the skill's logos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker: Option<bool>,
    /// add_layer: put it just above this layer id (default: on top; a fill of every piece
    /// goes at the bottom).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<u32>,
    /// Fill: a named part of the piece from the car profile ("Toit"), "" for the whole piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Zone: "rectangle" (default) or "ellipse".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Zone: height in texture pixels (its width is `width`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// Zone: pinstripes along its long sides, this wide (0 = none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_width: Option<f32>,
    /// Zone: space between the zone and its pinstripes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_gap: Option<f32>,
    /// Zone: pinstripe colour, "#rrggbb".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_color: Option<String>,
    /// Image: make its plain background transparent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_background: Option<bool>,
    /// Image: draw it all in this colour, "#rrggbb" ("" = its own colours).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recolor: Option<String>,
    /// Image or text: a contour this wide (0 = none), like a sticker's white border.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
    /// Image or text: a drop shadow offset by (shadow_dx, shadow_dy); opacity 0 = none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_dx: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_dy: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_opacity: Option<f32>,
    /// Material written into the region map where the layer draws: "paint" (also over the
    /// template's carbon), "carbon", "other" (chrome, matte...), "sticker", or "unchanged".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// true: the layer draws nothing on the texture and only writes its material where it
    /// would draw. A carbon eraser: a zone (or a fill of a piece) with material "paint" and
    /// material_only true turns the template's carbon under it into paint, the livery's colours
    /// left as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_only: Option<bool>,
    /// Also draw the layer on the other side of the car, across the mirror axis, kept in step
    /// with it (a logo on the left door appears on the right one). Fills and zones are
    /// reflected onto the mirror piece; images and texts stay readable (see mirror_turn).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<bool>,
    /// How the copy of an image or a text is turned: "auto" (default: turned on another
    /// piece, like the sides; the same on a piece that wraps around the car or sits on its
    /// axis, like the nose, bumpers, bonnet, roof), "turned" (180 - rotation) or "same".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_turn: Option<String>,
    /// The layer's colours replaced by a gradient (its shape kept): {"type": "linear" or
    /// "radial", "angle": degrees (0 = left to right, 90 = top to bottom), "stops": [{"at": 0 to
    /// 1, "color": "#rrggbb", "alpha": 0 to 1}]} across the box of what it draws. A stop with
    /// alpha 0 makes a fade to transparent. "stops": [] removes the gradient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<GradientArgs>,
    /// Drawn only where the layer just below it draws (a clipping mask): a gradient or a
    /// pattern inside a stripe, a logo cut to a band. Put it just above that layer (`above`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_below: Option<bool>,
    /// The layer's colours replaced by a pattern in its shape: {"type": "stripes", "checker",
    /// "chevrons", "dots" (a halftone) or "camo", "size": period in texels (default 40),
    /// "angle": degrees, "ratio": 0 to 1 (stripe width, dot diameter; default 0.5), "colors":
    /// [{"color": "#rrggbb", "alpha": 0 to 1}] (the pattern's colour then the one between,
    /// alpha 0 to see what is under; camo: one per shade), "fade": true (stripes or dots thin
    /// out across the layer: a halftone fade), "seed": another camo}. "colors": [] removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<PatternArgs>,
    /// How the layer mixes with what is under it: "normal", "multiply" (darkens: shadow, grime),
    /// "screen" (lightens: shine), "overlay" (a texture keeping the colours), "darken",
    /// "lighten".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
    /// Text: laid along a line instead of standing straight. {"bend": 60} is an arc as long
    /// as the text, its middle 60 texels above its ends (negative: below). {"points": [[x, y],
    /// ...]} follows a line through texture points in reading order (piece_edge gives those
    /// of a piece's edge), the middle of the text on the middle of the line; "smooth": false
    /// for straight segments; "offset": texels between the line and the middle of the text,
    /// towards its top (negative: under the line; half the font size and a bit puts it
    /// against the line). {"bend": 0} = straight again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurveArgs>,
    /// Image, text or zone: out of its rectangle, as on a surface seen at an angle.
    /// {"slant_x": 0.3} leans it like an italic: the top slides right and the bottom left,
    /// 0.3 of its height between them (negative: the other way; a zone becomes a
    /// parallelogram); "slant_y": the right side slides down and the left up, by that part
    /// of its width (a text going downhill, its letters upright); "perspective_h": the right
    /// side shorter and the left taller, by that part of its height at each end (negative:
    /// the other way); "perspective_v": the top narrower and the bottom wider; "corners":
    /// [[dx, dy] x 4] each corner moved by parts of its width and height (top left, top
    /// right, bottom right, bottom left), replacing the rest. {"corners": []} = as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp: Option<WarpArgs>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CurveArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<[f32; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<f32>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct WarpArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slant_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slant_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective_h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective_v: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<Vec<[f32; 2]>>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PatternArgs {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f32>,
    pub colors: Vec<InkArgs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct InkArgs {
    /// "#rrggbb"
    pub color: String,
    /// 0 to 1 (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f32>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GradientArgs {
    /// "linear" (default) or "radial".
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f32>,
    pub stops: Vec<StopArgs>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StopArgs {
    /// 0 to 1 along the gradient.
    pub at: f32,
    /// "#rrggbb"
    pub color: String,
    /// 0 to 1 (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f32>,
}

/// One band of a border.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BandArgs {
    /// Texels (fractions allowed: 2.5 gives a soft last texel).
    pub width: f32,
    /// "#rrggbb"
    pub color: String,
}

/// One drawing operation of the draw tool.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DrawOpArgs {
    /// "pixels" (each point is one texel), "rect" (points: two corners [x0, y0], [x1, y1],
    /// texels x0..x1-1, y0..y1-1), "line" (through the points' texels, `width` thick; 1 without
    /// antialias = one texel, no gap), "polygon" (filled; its corners in texel-corner
    /// coordinates, a texel is in when its centre is) or "bucket" (a paint bucket from the one
    /// point: the area of its piece up to the mesh lines, see `bounds`) or "selection" (what
    /// the user selected with the lasso or the magic wand; no points).
    pub shape: String,
    /// Texture texels [x, y].
    #[serde(default)]
    pub points: Vec<[f32; 2]>,
    /// "#rrggbb" (default white).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// pixels: a colour per point, "#rrggbb" (else `color`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
    /// line: thickness in texels (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// Smooth edges, a gradient over the edge texels, for lines, polygons and bucket fills
    /// (default true: in game a staircase of texels shows). false: whole texels, for pixel art
    /// asked for; pixels and rect are always whole texels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antialias: Option<bool>,
    /// 0 to 1 (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// Makes what it covers transparent again (an eraser for the drawing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erase: Option<bool>,
    /// bucket: what stops the fill, "lines" (default: the template's mesh lines, the fill
    /// stays inside them), "lines_included" (the lines around the area too), "color" (texels
    /// of about the colour clicked, within `tolerance`) or "piece" (the whole piece).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<String>,
    /// bucket with bounds "color": how far a channel may differ (0-255, default 24).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DrawArgs {
    /// A drawing layer to draw on again (its id); without it, a new drawing layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
    /// The operations, in order.
    pub ops: Vec<DrawOpArgs>,
    /// New layer: its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New layer: the piece it is cut to (nothing drawn outside it), 0 or none = not cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<u16>,
    /// New layer: its folder, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// New layer: just above this layer id (default: on top).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpdateLayerArgs {
    /// Layer id (list_livery_layers).
    pub id: u32,
    #[serde(flatten)]
    pub fields: LayerArgs,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FolderArgs {
    /// "create" (a folder named `name`, with `layers` in it), "rename" (`folder` to `name`),
    /// "show" / "hide" (a hidden folder hides its layers on screen and in the export), "delete"
    /// (`with_layers`: its layers too; else they stay, out of any folder), "put" (`layers` into
    /// `folder`; folder "" takes them out of theirs), "move" (the folder's layers, together,
    /// just above the layer `above`; without it, to the top of the list) or "keep" (this
    /// concept is the one chosen: the other concepts go with their layers and it becomes an
    /// ordinary folder).
    pub action: String,
    /// The folder, by name (or its id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// create, rename: its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// create, put: ids of livery layers (list_livery_layers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<u32>>,
    /// delete: its layers too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_layers: Option<bool>,
    /// move: the layer the folder goes just above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<u32>,
    /// create: the folder is a concept, one of several design directions proposed for the
    /// livery (name it by its idea: "A · Héritage"). Only one concept is shown at a time: the
    /// new one is shown and the others hidden, "show" on a concept hides the others, and the
    /// user compares and keeps one from the bar above the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept: Option<bool>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RemarkArgs {
    /// Texture point the remark is about: where its numbered mark goes on the plan.
    pub x: f32,
    pub y: f32,
    /// What it is about, in a word or two, in the user's language ("Lisibilité", "Alignement",
    /// "Couture", "Contraste", "Miroir").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What is wrong and what to do about it, in a sentence or two, in the user's language.
    pub text: String,
    /// The livery layer it is about (list_livery_layers): the user's click on the remark
    /// selects it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AddRemarksArgs {
    pub remarks: Vec<RemarkArgs>,
    /// Start a new review: the remarks already there go first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<bool>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RemoveRemarksArgs {
    /// Remark ids (list_remarks); none: all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<u32>>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListLogosArgs {
    /// Words the name or category must hold ("total blanc"), case and accents aside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Only this category (a folder of the library: "Sponsors").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ViewLogosArgs {
    /// Logo names (list_logos), or
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<String>>,
    /// words to find them by. At most 12 logos are shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SaveLogoArgs {
    /// An image file on this computer (an image the user attached: its path).
    pub file: String,
    /// Its name in the library (default: the file's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its category, a folder of the library ("Sponsors", "Constructeurs", "Drapeaux"; made
    /// if there is none; default: none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SavePaletteArgs {
    /// Its name ("Alpine 2024"). A palette of that name is replaced.
    pub name: String,
    /// Its colours, in order; [] deletes the palette.
    pub colors: Vec<SwatchArgs>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SwatchArgs {
    /// "#rrggbb"
    pub color: String,
    /// What the colour is ("Bleu Alpine", "Jaune sponsor").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RemoveAnnotationsArgs {
    /// Annotation ids (list_annotations); none: all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<u32>>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SetTemplateLayersArgs {
    /// Indexes of template layers (list_layers). A group shows or hides every layer in it.
    pub layers: Vec<usize>,
    /// true to show them, false to hide them.
    pub visible: bool,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LayerIdArgs {
    /// Layer id (list_livery_layers).
    pub id: u32,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FitLayerArgs {
    /// Layer id (list_livery_layers): an image, a text or a zone.
    pub id: u32,
    /// Space kept between the drawing and the piece's edge, in texture pixels (default 12:
    /// 6 looked like it touched the edge in game).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<f32>,
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportArgs {
    /// Also copy the two files to the root of the game's UserData/Liveries, where the game
    /// reads the active livery (a livery LMUEditor did not put there is moved to
    /// ancienne_livree first). Do it when the user asks to see it in the game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_game: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FillPieceArgs {
    /// The piece to paint (0 = every piece: the base colour).
    pub piece: u16,
    /// "#rrggbb"
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

// ---------------------------------------------------------------- backend

pub struct Remote {
    url: String,
    client: tokio::sync::Mutex<Option<RunningService<RoleClient, ClientConfig>>>,
}

impl Remote {
    pub fn new(url: String) -> Self {
        Remote {
            url,
            client: tokio::sync::Mutex::new(None),
        }
    }

    async fn connect(&self) -> Option<RunningService<RoleClient, ClientConfig>> {
        let transport = StreamableHttpClientTransport::from_config(
            StreamableHttpClientTransportConfig::with_uri(self.url.clone()),
        );
        ClientConfig::default().serve(transport).await.ok()
    }

    /// Forwards a call; reconnects once (the editor may have been restarted).
    pub async fn call(&self, name: &str, args: Value) -> CallToolResult {
        let arguments = match args {
            Value::Object(m) => Some(m),
            _ => None,
        };
        let mut guard = self.client.lock().await;
        for _ in 0..2 {
            if guard.is_none() {
                *guard = self.connect().await;
            }
            let Some(client) = guard.as_ref() else {
                break;
            };
            let mut params = CallToolRequestParams::new(name.to_owned());
            if let Some(a) = arguments.clone() {
                params = params.with_arguments(a);
            }
            match client.call_tool(params).await {
                Ok(r) => return r,
                Err(e) => {
                    tracing::warn!(error = %e, "editor call failed, reconnecting");
                    *guard = None;
                }
            }
        }
        tool_error(
            "editor_not_running",
            &format!(
                "LMUEditor is not running (nothing answers on {}). Ask the user to open the editor and a template.",
                self.url
            ),
        )
    }
}

#[derive(Clone)]
pub enum Backend {
    Local(Shared),
    Remote(Arc<Remote>),
}

fn tool_error(code: &str, message: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(
        json!({ "error": code, "message": message }).to_string(),
    )])
}

fn ok_json(v: Value) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(
        serde_json::to_string_pretty(&v).unwrap_or_default(),
    )])
}

fn material_name(m: Material) -> &'static str {
    match m {
        Material::Paint => "paint",
        Material::Carbon => "carbon",
        Material::Other => "other",
        Material::Sticker => "sticker",
    }
}

// ---------------------------------------------------------------- server

#[derive(Clone)]
pub struct LmuTools {
    backend: Backend,
    tool_router: ToolRouter<Self>,
}

impl LmuTools {
    pub fn new(backend: Backend) -> Self {
        LmuTools {
            backend,
            tool_router: Self::tool_router(),
        }
    }

    /// Runs a tool: on the shared state, or on the editor through the bridge.
    async fn run(
        &self,
        name: &str,
        args: Value,
        local: impl FnOnce(&ProjectState) -> CallToolResult,
    ) -> Result<CallToolResult, McpError> {
        match &self.backend {
            Backend::Remote(r) => Ok(r.call(name, args).await),
            Backend::Local(shared) => {
                let state = shared
                    .read()
                    .map_err(|_| McpError::internal_error("state lock poisoned", None))?;
                Ok(match &state.project {
                    None => tool_error(
                        "no_project",
                        "No template is open in LMUEditor. Ask the user to open one.",
                    ),
                    Some(p) => local(p),
                })
            }
        }
    }

    /// Runs a tool on the logo library (no template needed).
    async fn run_logos(
        &self,
        name: &str,
        args: Value,
        local: impl FnOnce(&std::path::Path) -> CallToolResult,
    ) -> Result<CallToolResult, McpError> {
        match &self.backend {
            Backend::Remote(r) => Ok(r.call(name, args).await),
            Backend::Local(shared) => {
                let dir = shared
                    .read()
                    .map_err(|_| McpError::internal_error("state lock poisoned", None))?
                    .logos_dir
                    .clone()
                    .unwrap_or_else(lmueditor_core::logos::default_dir);
                Ok(local(&dir))
            }
        }
    }

    /// Hands a change to the editor and waits for its answer.
    async fn command(&self, name: &str, args: Value) -> Result<CallToolResult, McpError> {
        let shared = match &self.backend {
            Backend::Remote(r) => return Ok(r.call(name, args).await),
            Backend::Local(shared) => shared,
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        let waker = {
            let mut state = shared
                .write()
                .map_err(|_| McpError::internal_error("state lock poisoned", None))?;
            match &state.project {
                None => {
                    return Ok(tool_error(
                        "no_project",
                        "No template is open in LMUEditor. Ask the user to open one.",
                    ));
                }
                Some(p) if p.document.is_none() => {
                    return Ok(tool_error(
                        "no_livery",
                        "Only a template is open. Ask the user to create or open a livery from \
                         LMUEditor's home screen (Mes livrées): changes go into a livery, never \
                         into the template.",
                    ));
                }
                Some(_) => {}
            }
            state.commands.push(crate::state::Command {
                tool: name.to_owned(),
                args,
                reply: tx,
            });
            state.waker.clone()
        };
        if let Some(wake) = waker {
            wake();
        }
        Ok(
            match tokio::time::timeout(std::time::Duration::from_secs(120), rx).await {
                Ok(Ok(Ok(v))) => ok_json(v),
                Ok(Ok(Err(e))) => tool_error("rejected", &e),
                _ => tool_error(
                    "editor_busy",
                    "LMUEditor did not answer (a dialog may be open, or it was closed).",
                ),
            },
        )
    }
}

#[tool_router]
impl LmuTools {
    #[tool(
        description = "Template open in the editor: PSD path, car profile, texture size, mirror axis (axis2 = 2*AX), layer and piece counts, the livery file shown over it (null if none; when set, colours, materials and render_region are the livery's), and livery_project: the livery of the user's library being worked on (null if only a template is open). Its dir is where its files belong: write customskin.tga and customskin_region.tga there and the editor shows them at once; logos and scripts go in its sources folder."
    )]
    async fn get_project(&self) -> Result<CallToolResult, McpError> {
        self.run("get_project", json!({}), |p| {
            ok_json(json!({
                "psd_path": p.psd_path.display().to_string(),
                "car_profile": p.profile.as_ref().map(|lp| lp.profile.car.clone()),
                "size": p.size,
                "axis2": p.pieces.as_ref().map(|pc| pc.axis2),
                "layer_count": p.layers().len(),
                "piece_count": p.pieces.as_ref().map(|pc| pc.pieces.len()),
                "livery": p.livery.as_ref().map(|l| l.display().to_string()),
                "livery_project": p.document.as_ref().map(|d| json!({
                    "name": d.name,
                    "dir": d.dir.display().to_string(),
                })),
            }))
        })
        .await
    }

    #[tool(
        description = "Layer tree of the template, bottom layer = index 0: index, name, group, hidden (in the editor's view), opacity, blend, bbox, has_pixels, role (from the car profile)."
    )]
    async fn list_layers(
        &self,
        Parameters(args): Parameters<ListLayersArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run("list_layers", forward, |p| {
            let composite = match p.composite.read() {
                Ok(c) => c,
                Err(_) => return tool_error("internal", "composite lock poisoned"),
            };
            let needle = args.name_filter.as_deref().map(str::to_lowercase);
            let layers = p.layers();
            let prof = p.profile.as_ref().map(|lp| &lp.profile);
            let out: Vec<Value> = layers
                .iter()
                .filter(|l| !l.is_divider())
                .filter(|l| !args.only_visible.unwrap_or(false) || composite.visible[l.index])
                .filter(|l| {
                    needle
                        .as_ref()
                        .is_none_or(|n| l.name.to_lowercase().contains(n))
                })
                .map(|l| {
                    let shown = if l.has_pixels {
                        composite.visible[l.index]
                    } else {
                        !l.hidden
                    };
                    json!({
                        "index": l.index,
                        "name": l.name,
                        "group": l.group.map(|g| layers[g].name.clone()),
                        "hidden": !shown,
                        "hidden_in_psd": l.hidden,
                        "opacity": l.opacity,
                        "blend": l.blend,
                        "bbox": l.bbox,
                        "has_pixels": l.has_pixels,
                        "role": prof.map(|pr| pr.layer_roles(l.index)).filter(|r| !r.is_empty()),
                    })
                })
                .collect();
            ok_json(Value::Array(out))
        })
        .await
    }

    #[tool(
        description = "Piece selected by the user in the editor (null if none): number, bbox, area, mirror piece and how much of the reflection it covers, material shares, name and known traps from the car profile."
    )]
    async fn get_selection(&self) -> Result<CallToolResult, McpError> {
        self.run("get_selection", json!({}), |p| {
            let (Some(pieces), Some(id)) = (&p.pieces, p.selection) else {
                return ok_json(Value::Null);
            };
            let Some(piece) = pieces.piece(id) else {
                return ok_json(Value::Null);
            };
            let prof = p.profile.as_ref().map(|lp| &lp.profile);
            let (mirror, declared) =
                profile::mirror_of(pieces, prof, id).unwrap_or((Mirror::None, false));
            let (mirror_value, kind) = match mirror {
                Mirror::Centered => (json!("centered"), "centered"),
                Mirror::Pair(m) => (json!(m), if declared { "declared_pair" } else { "pair" }),
                Mirror::PartOf(m) => (json!(m), "part_of"),
                Mirror::None => (Value::Null, "none"),
            };
            let entry = prof.and_then(|pr| pr.piece(id));
            let m = p
                .livery_materials
                .as_ref()
                .and_then(|map| pieces.shares_in(id, map))
                .unwrap_or(piece.materials);
            ok_json(json!({
                "piece": id,
                "bbox": piece.bbox,
                "area": piece.area,
                "mirror": mirror_value,
                "mirror_kind": kind,
                "mirror_share": (piece.mirror_share * 1000.0).round() / 1000.0,
                "material_shares": {
                    "paint": m[0], "carbon": m[1], "other": m[2], "sticker": m[3],
                },
                "profile_name": entry.and_then(|e| e.name.clone()),
                "profile_notes": entry.map(|e| e.notes.clone()).filter(|n| !n.is_empty()),
            }))
        })
        .await
    }

    #[tool(
        description = "The user's logo library (sponsors, makes, flags, numbers... kept once for all their liveries; a category is a folder): each logo's name, category, file, whether it is vector (SVG, sharp at any size) and its size in pixels. Filter with query (words of the name or category) or category. Look at them with view_logos; put one on the livery with add_layer type image and logo: its name."
    )]
    async fn list_logos(
        &self,
        Parameters(args): Parameters<ListLogosArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run_logos("list_logos", forward, |dir| {
            use lmueditor_core::logos;
            let all = logos::list(dir);
            let found: Vec<&logos::Logo> = match &args.query {
                Some(q) => logos::search(&all, q),
                None => all.iter().collect(),
            };
            let found: Vec<Value> = found
                .into_iter()
                .filter(|l| {
                    args.category
                        .as_deref()
                        .is_none_or(|c| l.category.eq_ignore_ascii_case(c.trim()))
                })
                .take(300)
                .map(|l| {
                    let size = if l.vector() {
                        None
                    } else {
                        image::image_dimensions(&l.path).ok()
                    };
                    json!({
                        "name": l.name,
                        "category": l.category,
                        "file": l.path,
                        "vector": l.vector(),
                        "size": size.map(|(w, h)| [w, h]),
                    })
                })
                .collect();
            ok_json(json!({
                "library": dir,
                "categories": logos::categories(dir),
                "count": all.len(),
                "logos": found,
            }))
        })
        .await
    }

    #[tool(
        description = "Shows logos of the user's library as images (on a grey checkerboard, so white and black logos both show), to choose the right one (the white or the dark version, the long or the square one): by names, or by query. At most 12."
    )]
    async fn view_logos(
        &self,
        Parameters(args): Parameters<ViewLogosArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run_logos("view_logos", forward, |dir| {
            use lmueditor_core::logos;
            let all = logos::list(dir);
            let mut chosen: Vec<&logos::Logo> = Vec::new();
            for n in args.names.iter().flatten() {
                match logos::find(&all, n) {
                    Some(l) => chosen.push(l),
                    None => {
                        return tool_error("no_logo", &format!("no logo {n:?} (list_logos)"));
                    }
                }
            }
            if let Some(q) = &args.query {
                chosen.extend(logos::search(&all, q));
            }
            if args.names.is_none() && args.query.is_none() {
                chosen = all.iter().collect();
            }
            chosen.dedup_by(|a, b| a.path == b.path);
            let mut blocks = Vec::new();
            for l in chosen.into_iter().take(12) {
                blocks.push(ContentBlock::text(format!(
                    "{} ({}{})",
                    l.name,
                    if l.category.is_empty() {
                        "no category"
                    } else {
                        &l.category
                    },
                    if l.vector() { ", SVG" } else { "" }
                )));
                match lmueditor_core::edit::image_file(&l.path, 256) {
                    Ok(img) => {
                        let (w, h) = img.dimensions();
                        let mut out = image::RgbaImage::new(w, h);
                        for (x, y, p) in out.enumerate_pixels_mut() {
                            let check = ((x / 8 + y / 8) % 2 == 0) as u8;
                            let bg = [128 + 30 * check, 128 + 30 * check, 128 + 30 * check];
                            let src = img.get_pixel(x, y).0;
                            let a = src[3] as u32;
                            let mix = |k: usize| {
                                ((src[k] as u32 * a + bg[k] as u32 * (255 - a)) / 255) as u8
                            };
                            *p = image::Rgba([mix(0), mix(1), mix(2), 255]);
                        }
                        let mut png = Vec::new();
                        if image::DynamicImage::ImageRgba8(out)
                            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                            .is_ok()
                        {
                            blocks.push(ContentBlock::image(
                                base64::engine::general_purpose::STANDARD.encode(png),
                                "image/png",
                            ));
                        }
                    }
                    Err(e) => blocks.push(ContentBlock::text(format!("  unreadable: {e}"))),
                }
            }
            if blocks.is_empty() {
                return tool_error("no_logo", "no logo found (list_logos)");
            }
            CallToolResult::success(blocks)
        })
        .await
    }

    #[tool(
        description = "Adds an image file (an image the user attached, a logo of a livery's sources) to the user's logo library, under a name and a category, so it can be used on any livery. Returns the logo."
    )]
    async fn save_logo(
        &self,
        Parameters(args): Parameters<SaveLogoArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run_logos(
            "save_logo",
            forward,
            |dir| match lmueditor_core::logos::add(
                dir,
                std::path::Path::new(&args.file),
                args.category.as_deref().unwrap_or(""),
                args.name.as_deref(),
            ) {
                Ok(l) => ok_json(json!({
                    "name": l.name,
                    "category": l.category,
                    "file": l.path,
                    "vector": l.vector(),
                })),
                Err(e) => tool_error("not_saved", &e.to_string()),
            },
        )
        .await
    }

    #[tool(
        description = "The user's colour palettes, kept for all their liveries (a team's colours, a sponsor's): for each, its name and its colours (\"#RRGGBB\", with a name when it has one). When the user names a palette or says 'my colours', 'the team colours', use these exact colours."
    )]
    async fn list_palettes(&self) -> Result<CallToolResult, McpError> {
        self.run_logos("list_palettes", json!({}), |dir| {
            let list = lmueditor_core::palettes::load(dir);
            ok_json(json!({ "palettes": list.iter()
                    .map(|p| {
                        json!({
                            "name": p.name,
                            "colors": p.colors.iter().map(|s| {
                                let hex = lmueditor_core::palettes::hex(s.color);
                                if s.name.is_empty() {
                                    json!({ "color": hex })
                                } else {
                                    json!({ "color": hex, "name": s.name })
                                }
                            }).collect::<Vec<_>>(),
                        })
                    })
                    .collect::<Vec<_>>() }))
        })
        .await
    }

    #[tool(
        description = "Keeps a colour palette for all the user's liveries (they see it in the editor's Palettes at once): the colours of a livery they like, a team's or a sponsor's official colours. A palette of the same name is replaced; colors [] deletes it. Only when the user asks to keep or change a palette."
    )]
    async fn save_palette(
        &self,
        Parameters(args): Parameters<SavePaletteArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run_logos("save_palette", forward, |dir| {
            use lmueditor_core::palettes::{self, Palette, Swatch};
            let name = args.name.trim();
            if name.is_empty() {
                return tool_error("no_name", "a palette needs a name");
            }
            let mut colors = Vec::new();
            for c in &args.colors {
                let hex = c.color.trim().trim_start_matches('#');
                let rgb = (hex.len() == 6)
                    .then(|| u32::from_str_radix(hex, 16).ok())
                    .flatten();
                let Some(v) = rgb else {
                    return tool_error(
                        "bad_color",
                        &format!("{:?}: expected \"#rrggbb\"", c.color),
                    );
                };
                colors.push(Swatch {
                    color: [(v >> 16) as u8, (v >> 8) as u8, v as u8],
                    name: c.name.clone().unwrap_or_default().trim().to_owned(),
                });
            }
            if colors.len() > palettes::MAX_COLORS {
                return tool_error(
                    "too_many",
                    &format!("at most {} colours", palettes::MAX_COLORS),
                );
            }
            let mut list = palettes::load(dir);
            let deleted = colors.is_empty();
            if deleted {
                match palettes::find(&list, name) {
                    Some(i) => {
                        list.remove(i);
                    }
                    None => return tool_error("no_palette", &format!("no palette {name:?}")),
                }
            } else {
                palettes::put(
                    &mut list,
                    Palette {
                        name: name.to_owned(),
                        colors,
                    },
                );
            }
            match palettes::save(dir, &list) {
                Ok(()) => ok_json(json!({
                    "saved": !deleted,
                    "deleted": deleted,
                    "palettes": list.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                })),
                Err(e) => tool_error("not_saved", &e.to_string()),
            }
        })
        .await
    }

    #[tool(
        description = "Strokes the user drew over the texture to show you something (\"a stripe along my line\", \"the logo here\", \"this part\"): for each, its id, its points [x, y] in texture pixels in the order drawn (simplified, ready for a path layer's points), its box, its length and the pieces it crosses. See them in place with render_region and the overlay \"annotations\". They are not part of the livery and never exported."
    )]
    async fn list_annotations(&self) -> Result<CallToolResult, McpError> {
        self.run("list_annotations", json!({}), |p| {
            let prof = p.profile.as_ref().map(|lp| &lp.profile);
            let list = p.document.as_ref().map(|d| d.annotations.as_slice()).unwrap_or_default();
            let out: Vec<Value> = list
                .iter()
                .map(|a| {
                    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                    for q in &a.points {
                        (x0, y0, x1, y1) = (x0.min(q[0]), y0.min(q[1]), x1.max(q[0]), y1.max(q[1]));
                    }
                    let mut pieces: Vec<u16> = Vec::new();
                    if let Some(pc) = &p.pieces {
                        for q in &a.points {
                            if let Some(id) = pc.piece_at(q[0].max(0.0) as u32, q[1].max(0.0) as u32)
                                && !pieces.contains(&id)
                            {
                                pieces.push(id);
                            }
                        }
                    }
                    json!({
                        "id": a.id,
                        "points": a.points.iter().map(|q| [q[0].round(), q[1].round()]).collect::<Vec<_>>(),
                        "box": [x0.floor(), y0.floor(), x1.ceil() + 1.0, y1.ceil() + 1.0],
                        "length": lmueditor_core::annotations::length(&a.points).round(),
                        "pieces": pieces.iter().map(|id| json!({
                            "piece": id,
                            "name": prof.and_then(|pr| pr.piece(*id)?.name.clone()),
                        })).collect::<Vec<_>>(),
                    })
                })
                .collect();
            ok_json(Value::Array(out))
        })
        .await
    }

    #[tool(
        description = "Removes the user's annotation strokes once you have used them: the ids given, or all of them without ids. The user can undo it (Ctrl+Z)."
    )]
    async fn remove_annotations(
        &self,
        Parameters(args): Parameters<RemoveAnnotationsArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("remove_annotations", forward).await
    }

    #[tool(
        description = "The remarks of the livery's review, as the user sees them numbered on the plan: id, point, title, text, the layer and the piece they are about. The user ticks off those that are dealt with."
    )]
    async fn list_remarks(&self) -> Result<CallToolResult, McpError> {
        self.run("list_remarks", json!({}), |p| {
            let prof = p.profile.as_ref().map(|lp| &lp.profile);
            let list = p
                .document
                .as_ref()
                .map(|d| d.remarks.as_slice())
                .unwrap_or_default();
            let out: Vec<Value> = list
                .iter()
                .map(|r| {
                    let piece = p.pieces.as_ref().and_then(|pc| {
                        pc.piece_at(r.at[0].max(0.0) as u32, r.at[1].max(0.0) as u32)
                    });
                    json!({
                        "id": r.id,
                        "at": [r.at[0].round(), r.at[1].round()],
                        "title": r.title,
                        "text": r.text,
                        "layer": r.layer,
                        "piece": piece,
                        "piece_name": piece.and_then(|id| prof?.piece(id)?.name.clone()),
                    })
                })
                .collect();
            ok_json(json!({ "remarks": out }))
        })
        .await
    }

    #[tool(
        description = "Writes the remarks of a review of the livery on the plan: each is a numbered mark at a texture point, with a short title and a sentence or two the user reads in the editor's review list (a click goes to the place and selects the layer). Use it when the user asks you to check, review or criticise the livery: look at it first (render_region piece by piece, list_livery_layers, probe), then one remark per real problem, at the exact place: a logo or text hard to read (too small, low contrast, over a stripe or a body line), things that should line up and do not, a stripe that does not meet across the seam between two pieces, a logo cut by a piece's edge or over a vent, a side missing its mirror copy, a material that looks wrong. No remark for what is fine; say that in your answer. replace: true starts a new review. Returns the remarks."
    )]
    async fn add_remarks(
        &self,
        Parameters(args): Parameters<AddRemarksArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("add_remarks", forward).await
    }

    #[tool(
        description = "Removes remarks of the review once they are dealt with (you fixed what they said): the ids given, or all of them without ids."
    )]
    async fn remove_remarks(
        &self,
        Parameters(args): Parameters<RemoveRemarksArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("remove_remarks", forward).await
    }

    #[tool(
        description = "Pins placed by the user on the texture: id, x, y, piece under the pin, comment, creation time."
    )]
    async fn list_pins(&self) -> Result<CallToolResult, McpError> {
        self.run("list_pins", json!({}), |p| {
            let prof = p.profile.as_ref().map(|lp| &lp.profile);
            let pins: Vec<Value> = p
                .pins
                .iter()
                .map(|pin| {
                    json!({
                        "id": pin.id,
                        "x": pin.x,
                        "y": pin.y,
                        "piece": pin.piece,
                        "piece_name": pin.piece.and_then(|id| prof?.piece(id)?.name.clone()),
                        "comment": pin.comment,
                        "created": pin.created,
                    })
                })
                .collect();
            ok_json(Value::Array(pins))
        })
        .await
    }

    #[tool(
        description = "Points of a piece's edge, smoothed: from the edge point nearest `from` to the one nearest `to` (the shorter way round, or the longer with long), or all around it; `inset` texels inside the piece. Give them to add_layer type path (with the same piece) for a stripe that follows the edge cleanly, in one layer: no chain of small zones."
    )]
    async fn piece_edge(
        &self,
        Parameters(args): Parameters<PieceEdgeArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run("piece_edge", forward, |p| {
            let Some(pieces) = p.pieces.as_ref() else {
                return tool_error("no_pieces", "The pieces of this template are not known.");
            };
            if pieces.piece(args.piece).is_none() {
                return tool_error("no_piece", &format!("No piece {}.", args.piece));
            }
            let ends = match (args.from, args.to) {
                (Some(a), Some(b)) => Some((a, b)),
                (None, None) => None,
                _ => return tool_error("ends", "Give both from and to, or neither (all round)."),
            };
            match pieces.edge_line(
                args.piece,
                ends,
                args.long.unwrap_or(false),
                args.inset.unwrap_or(0.0),
                args.step.unwrap_or(16.0),
            ) {
                None => tool_error("no_edge", "This piece has no edge to follow."),
                Some((points, closed)) => ok_json(json!({
                    "piece": args.piece,
                    "closed": closed,
                    "points": points
                        .iter()
                        .map(|q| [(q[0] * 10.0).round() / 10.0, (q[1] * 10.0).round() / 10.0])
                        .collect::<Vec<_>>(),
                })),
            }
        })
        .await
    }

    #[tool(
        description = "What is at one texture point: piece, its mirror point (x, axis2 - y), material, composite colour, and the visible layers drawing there (top to bottom, with their alpha)."
    )]
    async fn probe(
        &self,
        Parameters(args): Parameters<ProbeArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run("probe", forward, |p| {
            let (x, y) = (args.x, args.y);
            if x >= p.size || y >= p.size {
                return tool_error("out_of_range", &format!("({x}, {y}) is outside the {} px texture", p.size));
            }
            let composite = match p.composite.read() {
                Ok(c) => c,
                Err(_) => return tool_error("internal", "composite lock poisoned"),
            };
            let layers = p.layers();
            let prof = p.profile.as_ref().map(|lp| &lp.profile);
            let piece = p.pieces.as_ref().and_then(|pc| pc.piece_at(x, y));
            let drawing: Vec<Value> = composite
                .layers_at(layers, x, y)
                .into_iter()
                .map(|(i, a)| json!({ "index": i, "name": layers[i].name, "alpha": a }))
                .collect();
            ok_json(json!({
                "piece": piece,
                "piece_name": piece.and_then(|id| prof?.piece(id)?.name.clone()),
                "mirror_point": p.pieces.as_ref().and_then(|pc| pc.mirror_point(x, y)).map(|(mx, my)| [mx, my]),
                "material": p.pieces.as_ref().filter(|_| piece.is_some()).and_then(|pc| match &p.livery_materials {
                    Some(map) => Some(Material::from_u8(map[(y * p.size + x) as usize])),
                    None => pc.material_at(x, y),
                }).map(material_name),
                "rgba": composite.image.pixel(x, y),
                "layers": drawing,
            }))
        })
        .await
    }

    #[tool(
        description = "PNG image of a region of the texture as the editor shows it, with optional overlays: wire (mesh lines), materials (red carbon, green other, blue sticker), pieces (outlines), pins, axis. Longest side <= max_size (default 1024); a small region (256 texels or less) is enlarged, each texel a sharp square, to check work to the texel."
    )]
    async fn render_region(
        &self,
        Parameters(args): Parameters<RenderRegionArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.run("render_region", forward, |p| {
            let overlays = match Overlays::parse(args.overlays.as_deref().unwrap_or(&[])) {
                Ok(o) => o,
                Err(e) => return tool_error("bad_overlay", &e),
            };
            let composite = match p.composite.read() {
                Ok(c) => c,
                Err(_) => return tool_error("internal", "composite lock poisoned"),
            };
            let input = RenderInput {
                composite: &composite,
                cache: &p.cache,
                pieces: p.pieces.as_deref(),
                materials: p.livery_materials.as_ref().map(|m| m.as_slice()),
                pins: &p.pins,
                annotations: p
                    .document
                    .as_ref()
                    .map_or(&[][..], |d| d.annotations.as_slice()),
                rect: [args.x0, args.y0, args.x1, args.y1],
                overlays,
                max_size: args.max_size.unwrap_or(1024).clamp(16, 4096),
            };
            match render_region(&input) {
                Ok((png, scale)) => CallToolResult::success(vec![
                    ContentBlock::image(
                        base64::engine::general_purpose::STANDARD.encode(png),
                        "image/png",
                    ),
                    ContentBlock::text(format!(
                        "Region ({}, {}, {}, {}) at {:.3} image px per texture px.",
                        args.x0, args.y0, args.x1, args.y1, scale
                    )),
                ]),
                Err(e) => tool_error("bad_region", &e),
            }
        })
        .await
    }

    #[tool(
        description = "Layers of the livery being made (bottom to top): id, name, type (fill, image, text), visible, opacity and their settings (colour, piece, file, text, font, size, width, place: x, y, rotation, clip, sticker). Empty when only a template is open."
    )]
    async fn list_livery_layers(&self) -> Result<CallToolResult, McpError> {
        self.run("list_livery_layers", json!({}), |p| {
            ok_json(json!({
                "livery": p.document.as_ref().map(|d| d.name.clone()),
                "layers": p.document.as_ref().map(|d| d.layers.clone()).unwrap_or_default(),
                // Folders of the list: their layer ids; a hidden one hides its layers.
                "folders": p.document.as_ref().map(|d| d.folders.clone()).unwrap_or_default(),
            }))
        })
        .await
    }

    #[tool(
        description = "Adds a layer to the livery: type fill (colour over a piece, every piece with piece 0, or a named part of it), zone (a rectangle or ellipse of colour, width x height, with optional pinstripes), band (a long zone on the car's axis), border (bands of colour along a piece's edges or round its openings, exact to the texel: the way to make a liseré), path (a line through points), image (a logo file, placed by its centre and width; its background can be removed, it can be recoloured, outlined, shadowed) or text (text, font, size, colour, outline, shadow). Zones, images and texts go by default on the roomiest point of `piece` and are cut at its edges. material sets what the region map says there. mirror adds its copy on the other side of the car. Returns the new layer and its id."
    )]
    async fn add_layer(
        &self,
        Parameters(args): Parameters<LayerArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("add_layer", forward).await
    }

    #[tool(
        description = "Changes a livery layer: only the fields given (move with x, y; resize with width or size; rotation; colour; text; piece; visible; opacity; name; mirror). Returns the layer."
    )]
    async fn update_layer(
        &self,
        Parameters(args): Parameters<UpdateLayerArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("update_layer", forward).await
    }

    #[tool(
        description = "Gives an image, a text or a zone the largest size that fits its piece around where it is: its drawing (and contour) stays `margin` px inside the piece and off the template's stickers and shapes, and it moves as little as needed (a door logo grows on the door, not onto the roof sharing its piece). It can also shrink a layer that overflows. Returns the layer with its new size and centre."
    )]
    async fn fit_layer(
        &self,
        Parameters(args): Parameters<FitLayerArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("fit_layer", forward).await
    }

    #[tool(
        description = "Shows or hides layers of the template (indexes from list_layers; a group counts for every layer in it), as the user does with the eyes of the Layers tab: a template sticker (an arrow, a logo, a number) that the livery should not have is hidden this way, since livery layers always go under the template's stickers. The choice is kept with the livery and goes into its export; the user can undo it (Ctrl+Z). Returns the layers changed."
    )]
    async fn set_template_layers(
        &self,
        Parameters(args): Parameters<SetTemplateLayersArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("set_template_layers", forward).await
    }

    #[tool(
        description = "Folders of the livery's layer list, to keep a long list tidy (\"Sponsors\", \"Number\", \"Stripes\"): create one (with layers in it), rename, show or hide (a hidden folder hides its layers on screen and in the export), delete (with or without its layers), put layers in a folder or take them out, move a folder with all its layers. A folder's layers stay together in the list. Also the concepts: to propose several design directions for the livery, build each in a folder created with concept: true (only one concept is shown at a time; the user compares them and keeps one from the bar above the view; \"show\" a concept to work on it or render it, \"keep\" when the user has chosen). Returns the folders. The user can undo it (Ctrl+Z)."
    )]
    async fn folder(
        &self,
        Parameters(args): Parameters<FolderArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("folder", forward).await
    }

    #[tool(
        description = "Draws to the texel on a drawing layer (an image placed 1:1 on the texture, no resampling): pixels one by one (each with its colour if wanted), rectangles, lines (1 texel thick without gap, or any width) filled polygons and a paint bucket (fills a face of the mesh up to its lines, with or without them), with or without antialias, or erases parts of the drawing. Without `layer` it makes a new drawing layer (cut to `piece` if given); with it, it draws on that one again. Use it for exact finishes a layer type cannot give; check with render_region. Returns the layer and its box."
    )]
    async fn draw(
        &self,
        Parameters(args): Parameters<DrawArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("draw", forward).await
    }

    #[tool(description = "Removes a livery layer (the user can undo it).")]
    async fn remove_layer(
        &self,
        Parameters(args): Parameters<LayerIdArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("remove_layer", forward).await
    }

    #[tool(
        description = "Paints a piece with a colour: a fill layer. piece 0 = every piece, the livery's base colour (it goes under the other layers)."
    )]
    async fn fill_piece(
        &self,
        Parameters(args): Parameters<FillPieceArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("fill_piece", forward).await
    }

    #[tool(
        description = "Cuts the livery's base image (an existing customskin.tga, e.g. imported from the game) into editable layers: the main colour of the car becomes a fill of every piece, each piece of another colour a fill of its own, each plain stripe, rectangle or disc a zone, and every logo, number or lettering an image layer cut out of the livery at its exact place and size (files in sources/elements); an element found on both sides of the car becomes one layer with its mirror copy. The livery's region map gives the layers their materials. The base image is then removed: the layers alone give the same texture. Returns the number of fills and elements, the share of the livery given back exactly (fidelity) and the new layers' ids and names. Takes a few seconds."
    )]
    async fn split_base(&self) -> Result<CallToolResult, McpError> {
        self.command("split_base", json!({})).await
    }

    #[tool(
        description = "Saves the livery and writes customskin.tga and customskin_region.tga (4096 px, 24-bit, uncompressed) into its folder, ready for the game. With to_game, also copies them into the game's UserData/Liveries (the Showroom reloads them). Takes a few seconds."
    )]
    async fn export(
        &self,
        Parameters(args): Parameters<ExportArgs>,
    ) -> Result<CallToolResult, McpError> {
        let forward = serde_json::to_value(&args).unwrap_or_default();
        self.command("export", forward).await
    }

    #[tool(
        description = "Area of the texture visible on the user's screen (x0, y0, x1, y1) and the zoom (screen pixels per texture pixel): what the user is looking at."
    )]
    async fn get_view(&self) -> Result<CallToolResult, McpError> {
        self.run("get_view", json!({}), |p| match p.view {
            None => ok_json(Value::Null),
            Some(v) => ok_json(json!({
                "x0": v.x0, "y0": v.y0, "x1": v.x1, "y1": v.y1,
                "zoom": (v.zoom * 1000.0).round() / 1000.0,
            })),
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for LmuTools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("lmueditor", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}
