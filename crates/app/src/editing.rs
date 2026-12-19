//! Editing a livery of the library: its layers turned into rasters for the composite, the
//! selected layer, undo / redo, and the piece being picked on the texture.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use eframe::egui::Vec2;
use lmueditor_core::cache::LayerCache;
use lmueditor_core::compose::{Composite, Rect};
use lmueditor_core::edit::{self, Assets, Clip, EditLayer, Kind, Placement, Raster};
use lmueditor_core::pieces::Pieces;
use lmueditor_core::profile::Profile;

use crate::texts;
use crate::viewer::{Gizmo, GizmoEvent};

/// Changes kept for undo.
const HISTORY: usize = 200;

/// A piece to choose by clicking the texture, for a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The piece a fill covers.
    Fill(u32),
    /// The piece an image or a text is limited to.
    Clip(u32),
}

/// What an undo brings back: the livery's layers, its base image (a file of its folder) and
/// which template layers are shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub layers: Vec<EditLayer>,
    pub folders: Vec<lmueditor_core::folders::Folder>,
    pub base: Option<String>,
    pub template: Vec<bool>,
    /// The user's strokes for Claude.
    pub annotations: Vec<lmueditor_core::annotations::Annotation>,
}

/// What changed from `a` to `b`, in a few words, for the history.
pub fn describe(a: &Snapshot, b: &Snapshot) -> String {
    let added: Vec<&EditLayer> = b
        .layers
        .iter()
        .filter(|l| !a.layers.iter().any(|o| o.id == l.id))
        .collect();
    let removed: Vec<&EditLayer> = a
        .layers
        .iter()
        .filter(|l| !b.layers.iter().any(|o| o.id == l.id))
        .collect();
    let changed: Vec<(&EditLayer, &EditLayer)> = b
        .layers
        .iter()
        .filter_map(|l| {
            let o = a.layers.iter().find(|o| o.id == l.id)?;
            (o != l).then_some((o, l))
        })
        .collect();
    match (added.as_slice(), removed.as_slice(), changed.as_slice()) {
        ([l], [], _) => return texts::history_added(&l.name),
        (many, [], _) if !many.is_empty() => return texts::history_added_many(many.len()),
        ([], [l], _) => return texts::history_removed(&l.name),
        ([], many, _) if !many.is_empty() => return texts::history_removed_many(many.len()),
        ([], [], [(o, l)]) => {
            let only_moved = match (o.placement(), l.placement()) {
                (Some(p), Some(q)) if (p.x, p.y) != (q.x, q.y) => {
                    let mut back = (*l).clone();
                    if let Some(r) = back.placement_mut() {
                        r.x = p.x;
                        r.y = p.y;
                    }
                    back == **o
                }
                _ => false,
            };
            return if only_moved {
                texts::history_moved(&l.name)
            } else if o.name != l.name {
                texts::history_renamed(&l.name)
            } else if o.visible != l.visible {
                texts::history_shown(&l.name, l.visible)
            } else {
                texts::history_changed(&l.name)
            };
        }
        ([], [], many) if !many.is_empty() => return texts::history_changed_many(many.len()),
        _ => {}
    }
    if a.layers != b.layers {
        texts::HISTORY_ORDER.to_owned()
    } else if a.folders != b.folders {
        texts::HISTORY_FOLDERS.to_owned()
    } else if a.base != b.base {
        texts::HISTORY_BASE.to_owned()
    } else if a.template != b.template {
        texts::HISTORY_TEMPLATE.to_owned()
    } else if a.annotations != b.annotations {
        texts::HISTORY_ANNOTATIONS.to_owned()
    } else {
        texts::HISTORY_OTHER.to_owned()
    }
}

/// Lines a layer being moved snaps to (texels): its centre or edges land on them when within
/// `tolerance`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snaps {
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub tolerance: f32,
}

/// A line a layer snapped to, shown while it is moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    /// x = `at` (else y = `at`).
    pub vertical: bool,
    pub at: f32,
}

/// The nearest of `targets` to one of `points` within `tol`: (target, the point's offset).
fn nearest(points: &[f32], targets: &[f32], tol: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32, f32)> = None;
    for &p in points {
        for &t in targets {
            let d = (p - t).abs();
            if d <= tol && best.is_none_or(|b| d < b.2) {
                best = Some((t, p, d));
            }
        }
    }
    best.map(|(t, p, _)| (t, p))
}

/// A stroke being painted, shown before it goes into its layer.
#[derive(Debug, Clone)]
pub enum Preview {
    /// Drawn over the layer `after` (`None`: over all of them).
    Over {
        after: Option<u32>,
        raster: Arc<Raster>,
    },
    /// Drawn instead of the layer `id` (the drawing being erased).
    Replace { id: u32, raster: Arc<Raster> },
}

struct Cached {
    layer: EditLayer,
    raster: Option<Arc<Raster>>,
    /// Its copy on the other side of the car.
    copy: Option<Arc<Raster>>,
    /// Size before rotation (images and text), for the handles, and where its middle is
    /// from the layer's centre (a text along a curve).
    size: Option<(f32, f32)>,
    offset: [f32; 2],
    /// Cut to the layer below (`style.clip_below`): for the rasters below (their addresses),
    /// its raster and its copy's.
    clipped: Option<Clipped>,
}

type Clipped = ((usize, usize), Option<Arc<Raster>>, Option<Arc<Raster>>);

fn addr(r: &Option<Arc<Raster>>) -> usize {
    r.as_ref().map_or(0, |a| Arc::as_ptr(a) as usize)
}

#[derive(Default)]
pub struct Editing {
    pub assets: Assets,
    cache: HashMap<u32, Cached>,
    pub selected: Option<u32>,
    pub picking: Option<Pick>,
    /// Layers that could not be drawn, and why.
    pub errors: HashMap<u32, String>,
    /// The livery before each change, and what the change was.
    undo: Vec<(Snapshot, String)>,
    redo: Vec<(Snapshot, String)>,
    committed: Option<Snapshot>,
    /// The layer as it was when a drag of its handles began.
    drag_origin: Option<EditLayer>,
    /// Folders shown closed in the list (not saved: how the list is looked at).
    pub closed: std::collections::HashSet<u32>,
    /// A folder being renamed, and the name typed so far.
    pub renaming: Option<(u32, String)>,
    /// What the composite holds: the layers, and whether the livery was shown.
    applied: Option<(Vec<EditLayer>, bool)>,
    /// A stroke being painted.
    preview: Option<Preview>,
    /// Where a layer being moved snaps (`None`: nowhere, Alt held).
    pub snaps: Option<Snaps>,
    /// The lines it snapped to.
    pub guides: Vec<Guide>,
    /// The layer whose four corners are shown in the view, to drag them (a warp).
    pub warping: Option<u32>,
}

impl Editing {
    pub fn new(dir: &std::path::Path) -> Self {
        Editing {
            assets: Assets::new(dir),
            ..Default::default()
        }
    }

    /// Shows a stroke being painted (`None`: no more).
    pub fn set_preview(&mut self, preview: Option<Preview>) {
        if preview.is_none() && self.preview.is_none() {
            return;
        }
        self.preview = preview;
        self.applied = None;
    }

    /// Sends the layers to the composite if they changed; returns the area to re-upload.
    pub fn sync(
        &mut self,
        layers: &[EditLayer],
        shown: bool,
        pieces: &Arc<Pieces>,
        profile: Option<&Profile>,
        cache: &LayerCache,
        composite: &RwLock<Composite>,
    ) -> Result<Option<Rect>, String> {
        if self
            .applied
            .as_ref()
            .is_some_and(|(l, s)| l == layers && *s == shown)
        {
            return Ok(None);
        }
        let mut rasters = Vec::new();
        // The rasters of the layer just below (a clipping mask is cut to them).
        let mut below: (Option<Arc<Raster>>, Option<Arc<Raster>>) = (None, None);
        for layer in layers {
            let cached = self.cache.get(&layer.id).filter(|c| c.layer == *layer);
            let (raster, copy) = match cached {
                Some(c) => (c.raster.clone(), c.copy.clone()),
                None => {
                    let drawn =
                        edit::rasterize_with_copy(layer, pieces, profile, &mut self.assets);
                    let (raster, copy, error) = match drawn {
                        Ok((r, c)) => (r.map(Arc::new), c.map(Arc::new), None),
                        Err(e) => (None, None, Some(e.to_string())),
                    };
                    match error {
                        Some(e) => self.errors.insert(layer.id, e),
                        None => self.errors.remove(&layer.id),
                    };
                    let frame = edit::frame(layer, &mut self.assets);
                    let size = frame.map(|(w, h, _)| (w, h));
                    let offset = frame.map_or([0.0; 2], |f| f.2);
                    self.cache.insert(
                        layer.id,
                        Cached {
                            layer: layer.clone(),
                            raster: raster.clone(),
                            copy: copy.clone(),
                            size,
                            offset,
                            clipped: None,
                        },
                    );
                    (raster, copy)
                }
            };
            let (raster, copy) = if layer.style.clip_below && !layer.material_only {
                let key = (addr(&below.0), addr(&below.1));
                let c = self.cache.get_mut(&layer.id).expect("cached above");
                match &c.clipped {
                    Some((k, r, cp)) if *k == key => (r.clone(), cp.clone()),
                    _ => {
                        let cut = |r: &Option<Arc<Raster>>, b: &Option<Arc<Raster>>| {
                            let (r, b) = (r.as_ref()?, b.as_ref()?);
                            edit::clip_to(r, b, pieces).map(Arc::new)
                        };
                        let r = cut(&raster, &below.0);
                        let cp = cut(&copy, &below.1);
                        c.clipped = Some((key, r.clone(), cp.clone()));
                        (r, cp)
                    }
                }
            } else {
                (raster, copy)
            };
            below = (raster.clone(), copy.clone());
            match &self.preview {
                Some(Preview::Replace { id, raster }) if *id == layer.id => {
                    rasters.push(raster.clone());
                }
                _ => {
                    rasters.extend(raster);
                    rasters.extend(copy);
                }
            }
            if let Some(Preview::Over {
                after: Some(id),
                raster,
            }) = &self.preview
                && *id == layer.id
            {
                rasters.push(raster.clone());
            }
        }
        if let Some(Preview::Over {
            after: None,
            raster,
        }) = &self.preview
        {
            rasters.push(raster.clone());
        }
        self.cache
            .retain(|id, _| layers.iter().any(|l| l.id == *id));
        self.errors
            .retain(|id, _| layers.iter().any(|l| l.id == *id));
        let shown_rasters = if shown { rasters } else { Vec::new() };
        let dirty = composite
            .write()
            .map_err(|_| "composite locked".to_owned())?
            .set_edits(cache, shown_rasters, Some(pieces.clone()))
            .map_err(|e| e.to_string())?;
        self.applied = Some((layers.to_vec(), shown));
        Ok(dirty)
    }

    /// Rasters of the visible layers, bottom to top, and what each writes in the region map.
    pub fn rasters(
        &self,
        layers: &[EditLayer],
    ) -> (
        Vec<Arc<Raster>>,
        Vec<Option<lmueditor_core::export::RegionUse>>,
    ) {
        layers
            .iter()
            .flat_map(|l| {
                let c = self.cache.get(&l.id);
                let (r, cp) = match c {
                    Some(c) if l.style.clip_below && !l.material_only => match &c.clipped {
                        Some((_, r, cp)) => (r.clone(), cp.clone()),
                        None => (None, None),
                    },
                    Some(c) => (c.raster.clone(), c.copy.clone()),
                    None => (None, None),
                };
                [r, cp].into_iter().flatten().map(|r| (r, l.region_use()))
            })
            .unzip()
    }

    /// Topmost image or text drawing at (x, y), itself or its copy on the other side.
    pub fn hit(&self, layers: &[EditLayer], x: u32, y: u32, pieces: &Pieces) -> Option<u32> {
        layers.iter().rev().find_map(|l| {
            l.placement()?;
            let c = self.cache.get(&l.id)?;
            [&c.raster, &c.copy]
                .into_iter()
                .flatten()
                .any(|r| r.alpha_at(x, y, &pieces.labels, pieces.size) > 0)
                .then_some(l.id)
        })
    }

    /// The lines the layer `moving` snaps to: the edges and middle of its piece (the one it is
    /// limited to, else the one under it), the car's axis, and the centres and edges of the
    /// other placed layers.
    pub fn snap_targets(
        &self,
        layers: &[EditLayer],
        pieces: &Pieces,
        moving: u32,
    ) -> (Vec<f32>, Vec<f32>) {
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        let Some(l) = layers.iter().find(|l| l.id == moving) else {
            return (xs, ys);
        };
        let Some(p) = l.placement() else {
            return (xs, ys);
        };
        let piece = match p.clip {
            Clip::Piece(id) => Some(id),
            Clip::Pieces => pieces.piece_at(p.x.max(0.0) as u32, p.y.max(0.0) as u32),
        };
        if let Some(b) = piece.and_then(|id| pieces.piece(id)).map(|pc| pc.bbox) {
            let [x0, y0, x1, y1] = b.map(|v| v as f32);
            xs.extend([x0, (x0 + x1) / 2.0, x1]);
            ys.extend([y0, (y0 + y1) / 2.0, y1]);
        }
        ys.push(pieces.axis2 as f32 / 2.0);
        for o in layers.iter().filter(|o| o.id != moving && o.visible) {
            let Some(q) = o.placement() else { continue };
            xs.push(q.x);
            ys.push(q.y);
            if let Some((w, h)) = self.cache.get(&o.id).and_then(|c| c.size)
                && q.rotation.abs() < 0.01
            {
                xs.extend([q.x - w / 2.0, q.x + w / 2.0]);
                ys.extend([q.y - h / 2.0, q.y + h / 2.0]);
            }
        }
        (xs, ys)
    }

    /// Handles of the selected image or text.
    pub fn gizmo(&self, layers: &[EditLayer]) -> Option<Gizmo> {
        let l = layers.iter().find(|l| Some(l.id) == self.selected)?;
        let p = l.placement()?;
        let c = self.cache.get(&l.id)?;
        let (w, h) = c.size?;
        let (sin, cos) = p.rotation.to_radians().sin_cos();
        let [ox, oy] = c.offset;
        Some(Gizmo {
            center: Vec2::new(p.x + ox * cos - oy * sin, p.y + ox * sin + oy * cos),
            size: Vec2::new(w, h),
            rotation: p.rotation,
            stretch: matches!(l.kind, Kind::Zone { .. }),
        })
    }

    /// Applies a drag of the selected layer's handles.
    pub fn drag(&mut self, layers: &mut [EditLayer], event: GizmoEvent) {
        let Some(layer) = layers.iter_mut().find(|l| Some(l.id) == self.selected) else {
            return;
        };
        match event {
            GizmoEvent::Begin => self.drag_origin = Some(layer.clone()),
            GizmoEvent::End => {
                self.drag_origin = None;
                self.guides.clear();
            }
            GizmoEvent::Move(d) => {
                let size = self.cache.get(&layer.id).and_then(|c| c.size);
                if let (Some(o), Some(p)) = (
                    self.drag_origin.as_ref().and_then(|o| o.placement()),
                    layer.placement_mut(),
                ) {
                    p.x = (o.x + d.x).round();
                    p.y = (o.y + d.y).round();
                    self.guides.clear();
                    if let Some(s) = &self.snaps {
                        // Its centre, and its edges when it is not turned.
                        let (hw, hh) = match size {
                            Some((w, h)) if p.rotation.abs() < 0.01 => (w / 2.0, h / 2.0),
                            _ => (0.0, 0.0),
                        };
                        let xs = [p.x, p.x - hw, p.x + hw];
                        if let Some((t, at)) = nearest(&xs, &s.xs, s.tolerance) {
                            p.x += t - at;
                            self.guides.push(Guide {
                                vertical: true,
                                at: t,
                            });
                        }
                        let ys = [p.y, p.y - hh, p.y + hh];
                        if let Some((t, at)) = nearest(&ys, &s.ys, s.tolerance) {
                            p.y += t - at;
                            self.guides.push(Guide {
                                vertical: false,
                                at: t,
                            });
                        }
                    }
                }
            }
            GizmoEvent::Rotate(a) => {
                if let (Some(o), Some(p)) = (
                    self.drag_origin.as_ref().and_then(|o| o.placement()),
                    layer.placement_mut(),
                ) {
                    p.rotation = normalize_angle(o.rotation + a);
                }
            }
            GizmoEvent::Stretch(fx, fy) => {
                if let (
                    Some(Kind::Zone {
                        width: w0,
                        height: h0,
                        ..
                    }),
                    Kind::Zone { width, height, .. },
                ) = (self.drag_origin.as_ref().map(|o| &o.kind), &mut layer.kind)
                {
                    *width = (w0 * fx).round().clamp(1.0, 8192.0);
                    *height = (h0 * fy).round().clamp(1.0, 8192.0);
                }
            }
            GizmoEvent::Scale(f) => {
                let Some(origin) = &self.drag_origin else {
                    return;
                };
                match (&origin.kind, &mut layer.kind) {
                    (Kind::Image { width: w0, .. }, Kind::Image { width, .. }) => {
                        *width = (w0 * f).round().clamp(4.0, 8192.0);
                    }
                    (
                        Kind::Zone {
                            width: w0,
                            height: h0,
                            ..
                        },
                        Kind::Zone { width, height, .. },
                    ) => {
                        *width = (w0 * f).round().clamp(1.0, 8192.0);
                        *height = (h0 * f).round().clamp(1.0, 8192.0);
                    }
                    (
                        Kind::Text {
                            size: s0,
                            curve: c0,
                            ..
                        },
                        Kind::Text { size, curve, .. },
                    ) => {
                        *size = (s0 * f).round().clamp(4.0, 2048.0);
                        // Its line grows with it.
                        if let (Some(c0), Some(c)) = (c0, curve) {
                            c.bend = c0.bend * f;
                            c.offset = c0.offset * f;
                            for (p, o) in c.points.iter_mut().zip(&c0.points) {
                                *p = [o[0] * f, o[1] * f];
                            }
                        }
                    }
                    (
                        Kind::Path {
                            points: p0,
                            width: w0,
                            ..
                        },
                        Kind::Path { points, width, .. },
                    ) => {
                        for (p, o) in points.iter_mut().zip(p0) {
                            *p = [o[0] * f, o[1] * f];
                        }
                        *width = (w0 * f).clamp(0.5, 2048.0);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Records the livery for undo once a change is over (no button down, no typing). A change
    /// made for the user (by Claude, by a background job) is recorded at once with `idle`.
    pub fn record(&mut self, now: &Snapshot, idle: bool) {
        match &self.committed {
            None => self.committed = Some(now.clone()),
            Some(c) if c != now && idle => {
                let before = self.committed.replace(now.clone()).unwrap_or_default();
                let label = describe(&before, now);
                self.undo.push((before, label));
                if self.undo.len() > HISTORY {
                    self.undo.remove(0);
                }
                self.redo.clear();
            }
            _ => {}
        }
    }

    /// Takes the livery as it is now as the starting point, without an undo step to it.
    pub fn start_from(&mut self, now: Snapshot) {
        self.committed = Some(now);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What the changes were: those done (the last first), those undone (the next first).
    pub fn history(&self) -> (Vec<&str>, Vec<&str>) {
        (
            self.undo.iter().rev().map(|(_, l)| l.as_str()).collect(),
            self.redo.iter().rev().map(|(_, l)| l.as_str()).collect(),
        )
    }

    /// The livery as it was before the last change (`now` is how it is), to restore.
    pub fn undo(&mut self, now: Snapshot) -> Option<Snapshot> {
        self.record(&now, true);
        let (prev, label) = self.undo.pop()?;
        let now = self.committed.take().unwrap_or(now);
        self.redo.push((now, label));
        self.committed = Some(prev.clone());
        self.keep_selection(&prev.layers);
        Some(prev)
    }

    /// The livery as it was before the last undo, to restore.
    pub fn redo(&mut self, now: Snapshot) -> Option<Snapshot> {
        let (next, label) = self.redo.pop()?;
        self.undo.push((now, label));
        self.committed = Some(next.clone());
        self.keep_selection(&next.layers);
        Some(next)
    }

    fn keep_selection(&mut self, layers: &[EditLayer]) {
        if self
            .selected
            .is_some_and(|id| !layers.iter().any(|l| l.id == id))
        {
            self.selected = None;
        }
    }
}

/// An angle in (-180, 180].
pub fn normalize_angle(a: f32) -> f32 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// Where a new image or text goes: the selected piece, else the middle of the view.
pub fn spot(pieces: &Pieces, piece: Option<u16>, view: Option<[u32; 4]>) -> (Placement, f32) {
    let (rect, clip) = match piece.and_then(|id| pieces.piece(id)) {
        Some(p) => (p.bbox, Clip::Piece(p.id)),
        None => (
            view.unwrap_or([0, 0, pieces.size, pieces.size]),
            Clip::Pieces,
        ),
    };
    let [x0, y0, x1, y1] = rect;
    let (x, y, room) = match clip {
        Clip::Piece(id) => roomiest(pieces, id, rect),
        Clip::Pieces => (
            ((x0 + x1) / 2) as f32,
            ((y0 + y1) / 2) as f32,
            ((x1 - x0).min(y1 - y0) as f32 * 0.5),
        ),
    };
    let place = Placement {
        x,
        y,
        rotation: 0.0,
        clip,
        sticker: true,
        warp: Default::default(),
    };
    (place, room.max(32.0))
}

/// The point of a piece farthest from its edges (sampled), and the room around it: a piece
/// is rarely a rectangle, its box's centre may be outside it.
fn roomiest(pieces: &Pieces, id: u16, [x0, y0, x1, y1]: [u32; 4]) -> (f32, f32, f32) {
    let n = pieces.size as i32;
    let inside = |x: i32, y: i32| {
        x >= 0 && y >= 0 && x < n && y < n && pieces.labels[(y * n + x) as usize] == id
    };
    // Distance to the edge along 8 directions, capped.
    let clearance = |x: i32, y: i32| {
        const DIRS: [(i32, i32); 8] = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        DIRS.iter()
            .map(|&(dx, dy)| {
                let step = if dx != 0 && dy != 0 { 1.414 } else { 1.0 };
                let mut k = 1;
                while k < 2048 && inside(x + dx * k, y + dy * k) {
                    k += 4;
                }
                k as f32 * step
            })
            .fold(f32::MAX, f32::min)
    };
    let step = (((x1 - x0).max(y1 - y0)) / 48).max(1) as usize;
    let mut best = (((x0 + x1) / 2) as f32, ((y0 + y1) / 2) as f32, 0.0f32);
    for y in (y0..y1).step_by(step) {
        for x in (x0..x1).step_by(step) {
            if inside(x as i32, y as i32) {
                let c = clearance(x as i32, y as i32);
                if c > best.2 {
                    best = (x as f32, y as f32, c);
                }
            }
        }
    }
    // Room for a layer: a little less than the clear diameter.
    (best.0, best.1, best.2 * 1.6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_names_each_change() {
        let mut e = Editing::default();
        let s0 = snap(&[layer(1, 0.0)]);
        e.record(&s0, true);
        let s1 = snap(&[layer(1, 0.0), layer(2, 0.0)]);
        e.record(&s1, true);
        let s2 = snap(&[layer(1, 0.0), layer(2, 30.0)]);
        e.record(&s2, true);
        let mut hidden = layer(2, 30.0);
        hidden.visible = false;
        let s3 = snap(&[layer(1, 0.0), hidden]);
        e.record(&s3, true);
        let s4 = snap(&[layer(1, 0.0)]);
        e.record(&s4, true);
        let (done, undone) = e.history();
        assert_eq!(
            done,
            [
                "Suppression : l2",
                "Masqué : l2",
                "Déplacement : l2",
                "Ajout : l2"
            ]
        );
        assert!(undone.is_empty());
        e.undo(s4.clone());
        let (done, undone) = e.history();
        assert_eq!(done.len(), 3);
        assert_eq!(undone, ["Suppression : l2"]);
    }

    fn layer(id: u32, x: f32) -> EditLayer {
        EditLayer {
            id,
            name: format!("l{id}"),
            visible: true,
            opacity: 1.0,
            kind: Kind::Text {
                text: "A".into(),
                font: "ariblk.ttf".into(),
                size: 50.0,
                color: [0; 3],
                place: Placement {
                    x,
                    y: 0.0,
                    rotation: 0.0,
                    clip: Clip::Pieces,
                    sticker: true,
                    warp: Default::default(),
                },
                outline: None,
                shadow: None,
                curve: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    fn snap(layers: &[EditLayer]) -> Snapshot {
        Snapshot {
            layers: layers.to_vec(),
            ..Default::default()
        }
    }

    /// Undo or redo as the app does: from the state now, to the one given back.
    fn step(e: &mut Editing, layers: &mut Vec<EditLayer>, redo: bool) -> bool {
        let now = snap(layers);
        match if redo { e.redo(now) } else { e.undo(now) } {
            Some(s) => {
                *layers = s.layers;
                true
            }
            None => false,
        }
    }

    #[test]
    fn undo_keeps_finished_changes_only() {
        let mut e = Editing::default();
        let mut layers = vec![layer(1, 0.0)];
        e.record(&snap(&layers), true);
        // A drag: several frames with the button down, one change recorded at the end.
        for x in [1.0, 2.0, 3.0] {
            layers[0] = layer(1, x);
            e.record(&snap(&layers), false);
        }
        e.record(&snap(&layers), true);
        layers.push(layer(2, 0.0));
        e.record(&snap(&layers), true);
        assert!(step(&mut e, &mut layers, false));
        assert_eq!(layers, vec![layer(1, 3.0)]);
        assert!(step(&mut e, &mut layers, false));
        assert_eq!(layers, vec![layer(1, 0.0)]);
        assert!(!step(&mut e, &mut layers, false));
        assert!(step(&mut e, &mut layers, true) && step(&mut e, &mut layers, true));
        assert_eq!(layers.len(), 2);
        assert!(!e.can_redo());
        // A new change after an undo drops what could be redone.
        step(&mut e, &mut layers, false);
        layers[0] = layer(1, 9.0);
        e.record(&snap(&layers), true);
        assert!(!e.can_redo());
        // Undo of a change not recorded yet (typing): it is recorded, then undone.
        layers[0] = layer(1, 10.0);
        e.selected = Some(1);
        assert!(step(&mut e, &mut layers, false));
        assert_eq!(layers[0], layer(1, 9.0));
    }

    #[test]
    fn undo_brings_back_the_base_image_and_the_template_layers() {
        let mut e = Editing::default();
        let before = Snapshot {
            layers: Vec::new(),
            folders: Vec::new(),
            base: Some("sources/base.tga".into()),
            template: vec![true, true],
            annotations: Vec::new(),
        };
        e.record(&before, true);
        // The base image split into layers: layers added, image removed, in one step.
        let split = Snapshot {
            layers: vec![layer(1, 0.0)],
            folders: Vec::new(),
            base: None,
            template: vec![true, true],
            annotations: Vec::new(),
        };
        e.record(&split, true);
        // A template sticker hidden by Claude while the user types: its own step.
        let hidden = Snapshot {
            template: vec![true, false],
            ..split.clone()
        };
        e.record(&hidden, true);
        assert_eq!(e.undo(hidden.clone()).as_ref(), Some(&split));
        assert_eq!(e.undo(split.clone()).as_ref(), Some(&before));
        assert_eq!(e.redo(before).as_ref(), Some(&split));
        assert_eq!(e.redo(split).as_ref(), Some(&hidden));
    }

    #[test]
    fn handles_move_scale_and_rotate_from_where_the_drag_began() {
        let mut e = Editing {
            selected: Some(1),
            ..Default::default()
        };
        let mut layers = vec![layer(1, 100.0)];
        e.drag(&mut layers, GizmoEvent::Begin);
        e.drag(&mut layers, GizmoEvent::Move(Vec2::new(10.4, -5.0)));
        e.drag(&mut layers, GizmoEvent::Move(Vec2::new(20.0, 0.0)));
        e.drag(&mut layers, GizmoEvent::Scale(2.0));
        e.drag(&mut layers, GizmoEvent::Rotate(190.0));
        e.drag(&mut layers, GizmoEvent::End);
        let Kind::Text { size, place, .. } = &layers[0].kind else {
            unreachable!()
        };
        assert_eq!((place.x, place.y, *size), (120.0, 0.0, 100.0));
        assert_eq!(place.rotation, -170.0);
    }
}
