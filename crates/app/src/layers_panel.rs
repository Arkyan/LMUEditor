//! Layer tree: groups as folders, top layer first, like Photoshop; search by name.

use eframe::egui;
use lmueditor_core::LayerInfo;

use crate::texts;

#[derive(Default)]
pub struct LayersPanel {
    pub filter: String,
    pub selected: Option<usize>,
}

impl LayersPanel {
    pub fn ui(&mut self, ui: &mut egui::Ui, layers: &[LayerInfo]) {
        ui.heading(texts::LAYERS);
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text(texts::SEARCH_HINT)
                .desired_width(f32::INFINITY),
        );
        ui.separator();

        let details_height = if self.selected.is_some() { 190.0 } else { 0.0 };
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - details_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let needle = self.filter.trim().to_lowercase();
                if needle.is_empty() {
                    self.children(ui, layers, None);
                } else {
                    let mut any = false;
                    for l in layers
                        .iter()
                        .rev()
                        .filter(|l| !l.is_divider() && l.name.to_lowercase().contains(&needle))
                    {
                        self.row(ui, layers, l, true);
                        any = true;
                    }
                    if !any {
                        ui.weak(texts::NO_MATCH);
                    }
                }
            });

        if let Some(i) = self.selected {
            ui.separator();
            details(ui, layers, &layers[i]);
        }
    }

    /// Layers directly inside `group`, top first.
    fn children(&mut self, ui: &mut egui::Ui, layers: &[LayerInfo], group: Option<usize>) {
        for l in layers
            .iter()
            .rev()
            .filter(|l| l.group == group && !l.is_divider())
        {
            if l.is_group() {
                let id = ui.make_persistent_id(("layer-group", l.index));
                egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    false,
                )
                .show_header(ui, |ui| self.row(ui, layers, l, false))
                .body(|ui| self.children(ui, layers, Some(l.index)));
            } else {
                self.row(ui, layers, l, false);
            }
        }
    }

    fn row(&mut self, ui: &mut egui::Ui, layers: &[LayerInfo], l: &LayerInfo, with_path: bool) {
        let icon = if l.is_group() {
            "📁"
        } else if l.has_pixels {
            "🖼"
        } else {
            "⚙"
        };
        let mut text = format!("{icon} {}  #{}", l.name, l.index);
        if with_path && let Some(g) = l.group {
            text = format!("{text}   ({})", layers[g].name);
        }
        let mut rich = egui::RichText::new(text);
        if l.hidden {
            rich = rich.weak().italics();
        }
        let resp = ui
            .selectable_label(self.selected == Some(l.index), rich)
            .on_hover_text(hover(l));
        if resp.clicked() {
            self.selected = if self.selected == Some(l.index) {
                None
            } else {
                Some(l.index)
            };
        }
    }
}

fn hover(l: &LayerInfo) -> String {
    let mut s = if l.has_pixels {
        texts::bbox(l.bbox)
    } else {
        texts::NO_PIXELS.to_owned()
    };
    if l.hidden {
        s = format!("{s} — {}", texts::HIDDEN);
    }
    s
}

fn details(ui: &mut egui::Ui, layers: &[LayerInfo], l: &LayerInfo) {
    ui.strong(format!("{} : {}", texts::SELECTED_LAYER, l.name));
    egui::Grid::new("layer-details")
        .num_columns(2)
        .spacing([12.0, 2.0])
        .show(ui, |ui| {
            let mut field = |k: &str, v: String| {
                ui.label(k);
                ui.label(v);
                ui.end_row();
            };
            field(texts::FIELD_INDEX, l.index.to_string());
            field(
                texts::FIELD_GROUP,
                l.group
                    .map_or(texts::NONE.to_owned(), |g| layers[g].name.clone()),
            );
            let visibility = match (l.hidden_flag, l.hidden) {
                (true, _) => texts::HIDDEN,
                (false, true) => texts::HIDDEN_BY_GROUP,
                _ => texts::VISIBLE,
            };
            field(texts::FIELD_VISIBILITY, visibility.to_owned());
            if l.has_pixels {
                field(texts::FIELD_BOX, texts::bbox(l.bbox));
                field(texts::FIELD_SIZE, texts::size(l.width(), l.height()));
            } else {
                field(texts::FIELD_BOX, texts::NO_PIXELS.to_owned());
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
