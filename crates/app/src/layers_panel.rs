//! Layer tree: top layer first like Photoshop, groups fold, an eye per row shows or hides the
//! layer in the view (Alt+click = solo), search by name, details of the selected layer.

use std::collections::HashSet;

use eframe::egui::{self, Align2, Rect, Sense, Vec2};
use lmueditor_core::LayerInfo;
use lmueditor_core::profile::Profile;

use crate::{texts, theme};

const ROW_H: f32 = 26.0;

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
        let shown = visible.iter().filter(|v| **v).count();
        let with_pixels = layers.iter().filter(|l| l.has_pixels).count();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(texts::LAYERS).font(theme::semibold(13.5)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(texts::visible_count(shown, with_pixels))
                        .small()
                        .color(theme::TEXT_WEAK),
                );
            });
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text(texts::SEARCH_HINT)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);

        let details_h = if self.selected.is_some() { 196.0 } else { 0.0 };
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
                        .filter(|l| !l.is_divider() && l.name.to_lowercase().contains(&needle))
                        .map(|l| (l.index, 0))
                        .collect()
                };
                if rows.is_empty() {
                    ui.label(egui::RichText::new(texts::NO_MATCH).color(theme::TEXT_WEAK));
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
            ui.add_space(6.0);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                details(ui, layers, &layers[i], visible[i], profile);
            });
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
        if selected {
            painter.rect_filled(rect, 5.0, theme::ACCENT_BG);
        } else if resp.hovered() {
            painter.rect_filled(rect, 5.0, theme::SURFACE);
        }

        let members = descendants_with_pixels(layers, i);
        let is_on = if l.is_group() {
            members.iter().any(|&m| visible[m])
        } else {
            visible[i]
        };
        let can_toggle = l.has_pixels || !members.is_empty();

        // Eye
        let eye_rect = Rect::from_min_size(rect.min, Vec2::new(28.0, ROW_H));
        let eye = ui.interact(eye_rect, resp.id.with("eye"), Sense::click());
        if can_toggle {
            theme::paint_eye(&painter, eye_rect.center(), is_on, eye.hovered());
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

        // Chevron + folder for groups
        let mut x = rect.min.x + 28.0 + depth as f32 * 14.0;
        if l.is_group() {
            let chev = Rect::from_min_size(egui::pos2(x, rect.min.y), Vec2::new(16.0, ROW_H));
            let open = self.open_groups.contains(&i);
            theme::paint_chevron(&painter, chev.center(), open, theme::TEXT_WEAK);
            x += 16.0;
            theme::paint_folder(
                &painter,
                egui::pos2(x + 7.0, rect.center().y),
                if is_on {
                    theme::ACCENT
                } else {
                    theme::TEXT_FAINT
                },
            );
            x += 20.0;
        } else {
            x += 4.0;
        }

        // Name and index
        let color = if !l.has_pixels && !l.is_group() {
            theme::TEXT_FAINT
        } else if is_on {
            theme::TEXT
        } else {
            theme::TEXT_WEAK
        };
        let font = if l.is_group() {
            theme::semibold(13.0)
        } else {
            egui::FontId::proportional(13.0)
        };
        let mut name = l.name.clone();
        if with_path && let Some(g) = l.group {
            name = format!("{name}  ·  {}", layers[g].name);
        }
        let index_w = 36.0;
        let name_rect = Rect::from_min_max(
            egui::pos2(x, rect.min.y),
            egui::pos2(rect.max.x - index_w, rect.max.y),
        );
        let galley = painter.layout_no_wrap(name, font, color);
        let clipped = painter.with_clip_rect(name_rect);
        clipped.galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        painter.text(
            egui::pos2(rect.max.x - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            l.index.to_string(),
            theme::mono(11.0),
            theme::TEXT_FAINT,
        );
        // Role from the car profile, as a small tag left of the index.
        if let Some(role) =
            profile.and_then(|p| p.layer_roles(i).first().map(|r| texts::layer_role(r)))
        {
            let galley =
                painter.layout_no_wrap(role, egui::FontId::proportional(10.5), theme::ACCENT);
            let w = galley.size().x + 10.0;
            let tag = Rect::from_min_size(
                egui::pos2(rect.max.x - index_w - w, rect.center().y - 8.0),
                Vec2::new(w, 16.0),
            );
            painter.rect_filled(tag, 4.0, theme::ACCENT_BG);
            painter.galley(
                tag.min + Vec2::new(5.0, (16.0 - galley.size().y) / 2.0),
                galley,
                theme::ACCENT,
            );
        }

        if resp.clicked() && !eye.contains_pointer() {
            if l.is_group() && !self.open_groups.remove(&i) {
                self.open_groups.insert(i);
            }
            self.selected = if selected { None } else { Some(i) };
        }
        resp.on_hover_text(hover(l));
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

/// Pixel layers inside a group, at any depth (just the layer itself for a normal layer).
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

fn hover(l: &LayerInfo) -> String {
    let mut s = if l.has_pixels {
        format!("{} {}", texts::FIELD_BOX, texts::bbox(l.bbox))
    } else {
        texts::NO_PIXELS.to_owned()
    };
    if l.hidden {
        s = format!("{s}\n{}", texts::HIDDEN_IN_PSD);
    }
    s
}

fn details(
    ui: &mut egui::Ui,
    layers: &[LayerInfo],
    l: &LayerInfo,
    shown: bool,
    profile: Option<&Profile>,
) {
    ui.label(egui::RichText::new(&l.name).font(theme::semibold(13.5)));
    ui.add_space(2.0);
    egui::Grid::new("layer-details")
        .num_columns(2)
        .spacing([14.0, 3.0])
        .show(ui, |ui| {
            let mut field = |k: &str, v: String| {
                ui.label(egui::RichText::new(k).color(theme::TEXT_WEAK));
                ui.label(v);
                ui.end_row();
            };
            field(texts::FIELD_INDEX, l.index.to_string());
            if let Some(p) = profile {
                let roles: Vec<String> = p
                    .layer_roles(l.index)
                    .into_iter()
                    .map(texts::layer_role)
                    .collect();
                if !roles.is_empty() {
                    field(texts::FIELD_ROLE, roles.join(", "));
                }
            }
            field(
                texts::FIELD_GROUP,
                l.group
                    .map_or(texts::NONE.to_owned(), |g| layers[g].name.clone()),
            );
            let in_psd = match (l.hidden_flag, l.hidden) {
                (true, _) => texts::HIDDEN,
                (false, true) => texts::HIDDEN_BY_GROUP,
                _ => texts::VISIBLE,
            };
            field(texts::FIELD_IN_PSD, in_psd.to_owned());
            field(
                texts::FIELD_IN_VIEW,
                (if shown { texts::VISIBLE } else { texts::HIDDEN }).to_owned(),
            );
            if l.has_pixels {
                field(texts::FIELD_BOX, texts::bbox(l.bbox));
                field(texts::FIELD_SIZE, texts::size(l.width(), l.height()));
            }
            field(texts::FIELD_BLEND, texts::blend_name(&l.blend));
            field(
                texts::FIELD_OPACITY,
                format!("{} %", (l.opacity as u32 * 100 + 127) / 255),
            );
            let mask = match l.mask {
                Some(m) if m.right > m.left => {
                    let b = texts::bbox([m.left, m.top, m.right, m.bottom]);
                    if m.disabled() {
                        format!("{b} ({})", texts::MASK_DISABLED)
                    } else {
                        b
                    }
                }
                _ => texts::NONE.to_owned(),
            };
            field(texts::FIELD_MASK, mask);
        });
}
