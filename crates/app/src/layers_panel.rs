//! Layer tree: top layer first like Photoshop, groups fold, an eye per row shows or hides the
//! layer in the view (Alt+click = solo), search by name, details of the selected layer.

use std::collections::HashSet;

use eframe::egui::{self, Align2, Rect, RichText, Sense, Vec2};
use lmueditor_core::LayerInfo;
use lmueditor_core::profile::Profile;

use crate::{layer_names, texts, theme, widgets};

const ROW_H: f32 = 28.0;

/// What the user asked for this frame.
pub enum LayerAction {
    None,
    /// New visibility of every layer.
    SetVisible(Vec<bool>),
}

#[derive(Default)]
pub struct LayersPanel {
    pub filter: String,
    pub selected: Option<usize>,
    open_groups: HashSet<usize>,
    /// Visibility before Alt+click solo, and the solo layer.
    solo: Option<(usize, Vec<bool>)>,
}

impl LayersPanel {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        layers: &[LayerInfo],
        visible: &[bool],
        profile: Option<&Profile>,
    ) -> LayerAction {
        let mut action = LayerAction::None;
        widgets::search_field(ui, &mut self.filter, texts::SEARCH_HINT);
        ui.add_space(6.0);

        let details_h = if self.selected.is_some() { 246.0 } else { 0.0 };
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - details_h).max(80.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let needle = self.filter.trim().to_lowercase();
                let rows: Vec<(usize, usize)> = if needle.is_empty() {
                    let mut v = Vec::new();
                    self.collect(layers, None, 0, &mut v);
                    v
                } else {
                    layers
                        .iter()
                        .rev()
                        .filter(|l| {
                            !l.is_divider()
                                && (l.name.to_lowercase().contains(&needle)
                                    || layer_names::label(&l.name).to_lowercase().contains(&needle))
                        })
                        .map(|l| (l.index, 0))
                        .collect()
                };
                if rows.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new(texts::NO_MATCH).color(theme::TEXT_FAINT));
                }
                for (i, depth) in rows {
                    if let Some(v) =
                        self.row(ui, layers, visible, profile, i, depth, !needle.is_empty())
                    {
                        action = LayerAction::SetVisible(v);
                    }
                }
            });

        if let Some(i) = self.selected {
            ui.add_space(8.0);
            widgets::separator(ui);
            ui.add_space(8.0);
            details(ui, layers, &layers[i], visible[i], profile);
        }
        action
    }

    /// Rows of the tree under `group`, top first, descending into open groups.
    fn collect(
        &self,
        layers: &[LayerInfo],
        group: Option<usize>,
        depth: usize,
        out: &mut Vec<(usize, usize)>,
    ) {
        for l in layers
            .iter()
            .rev()
            .filter(|l| l.group == group && !l.is_divider())
        {
            out.push((l.index, depth));
            if l.is_group() && self.open_groups.contains(&l.index) {
                self.collect(layers, Some(l.index), depth + 1, out);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        layers: &[LayerInfo],
        visible: &[bool],
        profile: Option<&Profile>,
        i: usize,
        depth: usize,
        with_path: bool,
    ) -> Option<Vec<bool>> {
        let l = &layers[i];
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
        let painter = ui.painter_at(rect);
        let selected = self.selected == Some(i);
        widgets::row_background(&painter, rect, selected, resp.hovered());

        let members = descendants_with_pixels(layers, i);
        let is_on = if l.is_group() {
            members.iter().any(|&m| visible[m])
        } else {
            visible[i]
        };
        let can_toggle = l.has_pixels || !members.is_empty();

        // Eye
        let eye_rect = Rect::from_min_size(rect.min, Vec2::new(30.0, ROW_H));
        let eye = ui.interact(eye_rect, resp.id.with("eye"), Sense::click());
        if can_toggle {
            let (glyph, color) = match (is_on, eye.hovered()) {
                (true, true) => (theme::icon::EYE, theme::TEXT),
                (true, false) => (theme::icon::EYE, theme::TEXT_WEAK),
                (false, true) => (theme::icon::EYE_OFF, theme::TEXT_WEAK),
                (false, false) => (theme::icon::EYE_OFF, theme::TEXT_FAINT),
            };
            painter.text(
                eye_rect.center(),
                Align2::CENTER_CENTER,
                glyph,
                theme::icons(14.0),
                color,
            );
        }
        let mut new_visibility = None;
        if can_toggle && eye.clicked() {
            // Alt as it was when the button went down or up, not at the end of the frame.
            let alt = ui.input(|inp| {
                inp.modifiers.alt
                    || inp.events.iter().any(|e| {
                        matches!(e, egui::Event::PointerButton { modifiers, .. } if modifiers.alt)
                    })
            });
            new_visibility = Some(self.toggle(layers, visible, i, &members, is_on, alt));
        }
        let eye = eye.on_hover_text(texts::EYE_HINT);

        // Chevron for groups, then the layer's kind.
        let mut x = rect.min.x + 30.0 + depth as f32 * 16.0;
        let dim = if is_on {
            theme::TEXT_WEAK
        } else {
            theme::TEXT_FAINT
        };
        if l.is_group() {
            let open = self.open_groups.contains(&i);
            painter.text(
                egui::pos2(x + 6.0, rect.center().y),
                Align2::CENTER_CENTER,
                if open {
                    theme::icon::CHEVRON_DOWN
                } else {
                    theme::icon::CHEVRON_RIGHT
                },
                theme::icons(9.0),
                theme::TEXT_FAINT,
            );
        }
        x += 16.0;
        let kind = if l.is_group() {
            if self.open_groups.contains(&i) {
                theme::icon::FOLDER_OPEN
            } else {
                theme::icon::FOLDER
            }
        } else if l.has_pixels {
            theme::icon::IMAGE
        } else {
            theme::icon::ADJUST
        };
        painter.text(
            egui::pos2(x + 8.0, rect.center().y),
            Align2::CENTER_CENTER,
            kind,
            theme::icons(14.0),
            dim,
        );
        x += 24.0;

        // Right side: layer index, and its role from the car profile.
        painter.text(
            egui::pos2(rect.max.x - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            l.index.to_string(),
            theme::mono(10.5),
            theme::TEXT_FAINT,
        );
        let mut right = rect.max.x - 34.0;
        if let Some(role) =
            profile.and_then(|p| p.layer_roles(i).first().map(|r| texts::layer_role(r)))
        {
            let w = widgets::tag_width(&painter, &role);
            let tag = Rect::from_min_size(
                egui::pos2(right - w, rect.center().y - 9.0),
                Vec2::new(w, 18.0),
            );
            widgets::paint_tag(&painter, tag, &role, theme::ACCENT);
            right = tag.min.x - 6.0;
        }

        // Name
        let color = if is_on && (l.has_pixels || l.is_group()) {
            theme::TEXT
        } else {
            theme::TEXT_FAINT
        };
        let font = if l.is_group() {
            theme::semibold(13.0)
        } else {
            theme::body(13.0)
        };
        let mut name = layer_names::label(&l.name);
        if with_path && let Some(g) = l.group {
            name = format!("{name}  ·  {}", layer_names::label(&layers[g].name));
        }
        let name_rect =
            Rect::from_min_max(egui::pos2(x, rect.min.y), egui::pos2(right, rect.max.y));
        let galley = painter.layout_no_wrap(name, font, color);
        painter.with_clip_rect(name_rect).galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0 - 0.5),
            galley,
            color,
        );

        if resp.clicked() && !eye.contains_pointer() {
            if l.is_group() && !self.open_groups.remove(&i) {
                self.open_groups.insert(i);
            }
            self.selected = if selected { None } else { Some(i) };
        }
        new_visibility
    }

    fn toggle(
        &mut self,
        layers: &[LayerInfo],
        visible: &[bool],
        i: usize,
        members: &[usize],
        is_on: bool,
        alt: bool,
    ) -> Vec<bool> {
        let targets: Vec<usize> = if layers[i].is_group() {
            members.to_vec()
        } else {
            vec![i]
        };
        if alt {
            // Solo: only this layer (or group); Alt+click again restores.
            if let Some((who, saved)) = self.solo.take()
                && who == i
            {
                return saved;
            }
            self.solo = Some((i, visible.to_vec()));
            let mut v = vec![false; visible.len()];
            for t in targets {
                v[t] = true;
            }
            return v;
        }
        self.solo = None;
        let mut v = visible.to_vec();
        for t in targets {
            v[t] = !is_on;
        }
        v
    }
}

/// Shows or hides template layers (a group: every pixel layer in it), as their eyes do.
/// Returns the layers that changed.
pub fn set_shown(
    layers: &[LayerInfo],
    visible: &mut [bool],
    which: &[usize],
    shown: bool,
) -> Result<Vec<usize>, String> {
    let mut targets = Vec::new();
    for &i in which {
        let l = layers.get(i).ok_or(format!("no template layer {i}"))?;
        if l.is_group() {
            targets.extend(descendants_with_pixels(layers, i));
        } else if l.has_pixels {
            targets.push(i);
        } else {
            return Err(format!("template layer {i} ({}) has no pixels", l.name));
        }
    }
    let mut changed = Vec::new();
    for t in targets {
        if visible[t] != shown {
            visible[t] = shown;
            changed.push(t);
        }
    }
    Ok(changed)
}

/// Pixel layers inside a group, at any depth (empty for a normal layer).
fn descendants_with_pixels(layers: &[LayerInfo], i: usize) -> Vec<usize> {
    if !layers[i].is_group() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for l in layers {
        let mut g = l.group;
        while let Some(p) = g {
            if p == i {
                if l.has_pixels {
                    out.push(l.index);
                }
                break;
            }
            g = layers[p].group;
        }
    }
    out
}

fn details(
    ui: &mut egui::Ui,
    layers: &[LayerInfo],
    l: &LayerInfo,
    shown: bool,
    profile: Option<&Profile>,
) {
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.add(
        egui::Label::new(RichText::new(layer_names::label(&l.name)).font(theme::semibold(13.5)))
            .truncate(),
    );
    ui.add_space(4.0);
    widgets::prop(
        ui,
        texts::FIELD_PSD_NAME,
        RichText::new(&l.name).color(theme::TEXT_WEAK),
    );
    let prop = |ui: &mut egui::Ui, k: &str, v: String| widgets::prop(ui, k, RichText::new(v));
    if let Some(p) = profile {
        let roles: Vec<String> = p
            .layer_roles(l.index)
            .into_iter()
            .map(texts::layer_role)
            .collect();
        if !roles.is_empty() {
            widgets::prop(
                ui,
                texts::FIELD_ROLE,
                RichText::new(roles.join(", ")).color(theme::ACCENT),
            );
        }
    }
    prop(
        ui,
        texts::FIELD_GROUP,
        l.group.map_or(texts::NONE.to_owned(), |g| {
            layer_names::label(&layers[g].name)
        }),
    );
    let in_psd = match (l.hidden_flag, l.hidden) {
        (true, _) => texts::HIDDEN,
        (false, true) => texts::HIDDEN_BY_GROUP,
        _ => texts::VISIBLE,
    };
    prop(ui, texts::FIELD_IN_PSD, in_psd.to_owned());
    prop(
        ui,
        texts::FIELD_IN_VIEW,
        (if shown { texts::VISIBLE } else { texts::HIDDEN }).to_owned(),
    );
    if l.has_pixels {
        widgets::prop(
            ui,
            texts::FIELD_BOX,
            RichText::new(texts::bbox(l.bbox)).font(theme::mono(12.0)),
        );
        prop(ui, texts::FIELD_SIZE, texts::size(l.width(), l.height()));
    }
    prop(ui, texts::FIELD_BLEND, texts::blend_name(&l.blend));
    prop(
        ui,
        texts::FIELD_OPACITY,
        format!("{} %", (l.opacity as u32 * 100 + 127) / 255),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(
        index: usize,
        name: &str,
        section: u32,
        group: Option<usize>,
        pixels: bool,
    ) -> LayerInfo {
        LayerInfo {
            index,
            name: name.into(),
            bbox: [0, 0, 1, 1],
            blend: "norm".into(),
            opacity: 255,
            hidden_flag: false,
            hidden: false,
            section,
            group,
            mask: None,
            has_pixels: pixels,
        }
    }

    #[test]
    fn layers_and_groups_are_shown_or_hidden() {
        // 0: group "Car Stickers" holding 1 "arrow" and 2 "logo"; 3: "Base".
        let layers = [
            layer(0, "Car Stickers", 1, None, false),
            layer(1, "arrow", 0, Some(0), true),
            layer(2, "logo", 0, Some(0), true),
            layer(3, "Base", 0, None, true),
        ];
        let mut v = vec![false, true, true, true];
        assert_eq!(set_shown(&layers, &mut v, &[1], false), Ok(vec![1]));
        assert_eq!(v, [false, false, true, true]);
        // Hidden already: nothing changes.
        assert_eq!(set_shown(&layers, &mut v, &[1], false), Ok(vec![]));
        assert_eq!(set_shown(&layers, &mut v, &[0], false), Ok(vec![2]));
        assert_eq!(set_shown(&layers, &mut v, &[0], true), Ok(vec![1, 2]));
        assert!(set_shown(&layers, &mut v, &[9], false).is_err());
        let mut empty = layers.clone();
        empty[3].has_pixels = false;
        assert!(set_shown(&empty, &mut v, &[3], false).is_err());
    }
}
