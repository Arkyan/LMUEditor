//! "Livrée" tab: the base image and the livery's layers (top first, dragged to reorder),
//! with the menu that adds a fill, a zone, a band, an image or a text.

use std::collections::HashMap;

use eframe::egui::{self, Align2, Rect, RichText, Sense, Vec2};
use lmueditor_core::edit::{EditLayer, Kind};

use crate::{texts, theme, widgets};

const ROW_H: f32 = 34.0;

/// Kinds of zone the menu adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneKind {
    Rectangle,
    Ellipse,
    /// A long rectangle with pinstripes, along the car.
    Band,
}

pub enum LiveryAction {
    None,
    Select(u32),
    ToggleVisible(u32),
    AddFill,
    AddZone(ZoneKind),
    AddImage,
    AddText,
    /// Layer dragged to this place (index in the bottom-to-top list).
    Move(u32, usize),
    ImportBase,
    RemoveBase,
    /// Cut the base image into fills and image layers.
    SplitBase,
}

/// Icon of a layer kind.
pub fn kind_icon(kind: &Kind) -> char {
    match kind {
        Kind::Fill { .. } => theme::icon::FILL,
        Kind::Zone { .. } => theme::icon::ZONE,
        Kind::Image { .. } => theme::icon::IMAGE,
        Kind::Text { .. } => theme::icon::FONT,
    }
}

/// A layer being dragged in the list.
#[derive(Clone, Copy)]
struct Dragged(u32);

fn menu_item(ui: &mut egui::Ui, icon: char, label: &str, hint: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(236.0, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(14.0),
        theme::TEXT_WEAK,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 38.0, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        label,
        theme::body(13.0),
        theme::TEXT,
    );
    resp.on_hover_text(hint).clicked()
}

pub fn ui(
    ui: &mut egui::Ui,
    layers: &[EditLayer],
    selected: Option<u32>,
    errors: &HashMap<u32, String>,
    base: Option<&str>,
    in_game: Option<&str>,
    splitting: bool,
) -> LiveryAction {
    let mut action = LiveryAction::None;
    if let Some(text) = in_game {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(widgets::icon(theme::icon::GAME, 13.0, theme::OK));
            ui.label(RichText::new(text).size(12.0).color(theme::TEXT_WEAK));
        });
        ui.add_space(8.0);
    }

    widgets::section(ui, texts::BASE_IMAGE);
    match base {
        Some(name) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(widgets::icon(theme::icon::IMAGE, 14.0, theme::TEXT_WEAK));
                ui.add(
                    egui::Label::new(RichText::new(name).size(12.5))
                        .truncate()
                        .selectable(false),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::icon_button(ui, theme::icon::CLOSE, texts::REMOVE_BASE).clicked() {
                        action = LiveryAction::RemoveBase;
                    }
                    if widgets::icon_button(ui, theme::icon::OPEN_FILE, texts::REPLACE_BASE)
                        .clicked()
                    {
                        action = LiveryAction::ImportBase;
                    }
                });
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(!splitting, |ui| {
                let label = if splitting {
                    texts::SPLITTING
                } else {
                    texts::SPLIT_BASE
                };
                if widgets::button(ui, Some(theme::icon::ZONE), label, false)
                    .on_hover_text(texts::SPLIT_BASE_HINT)
                    .clicked()
                {
                    action = LiveryAction::SplitBase;
                }
            });
        }
        None => {
            ui.label(
                RichText::new(texts::NO_BASE)
                    .size(12.0)
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(4.0);
            if widgets::button(ui, Some(theme::icon::OPEN_FILE), texts::IMPORT_BASE, false)
                .on_hover_text(texts::IMPORT_LIVERY_HINT)
                .clicked()
            {
                action = LiveryAction::ImportBase;
            }
        }
    }

    ui.add_space(14.0);
    widgets::separator(ui);
    ui.add_space(10.0);
    widgets::section(ui, texts::LIVERY_LAYERS);
    let add = widgets::button(ui, Some(theme::icon::PLUS), texts::ADD_LAYER, true);
    egui::Popup::menu(&add).show(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let items: [(char, &str, &str, LiveryAction); 6] = [
            (
                theme::icon::FILL,
                texts::ADD_FILL,
                texts::ADD_FILL_HINT,
                LiveryAction::AddFill,
            ),
            (
                theme::icon::ZONE,
                texts::ADD_ZONE,
                texts::ADD_ZONE_HINT,
                LiveryAction::AddZone(ZoneKind::Rectangle),
            ),
            (
                theme::icon::ELLIPSE,
                texts::ADD_ELLIPSE,
                texts::ADD_ELLIPSE_HINT,
                LiveryAction::AddZone(ZoneKind::Ellipse),
            ),
            (
                theme::icon::BAND,
                texts::ADD_BAND,
                texts::ADD_BAND_HINT,
                LiveryAction::AddZone(ZoneKind::Band),
            ),
            (
                theme::icon::IMAGE,
                texts::ADD_IMAGE,
                texts::ADD_IMAGE_HINT,
                LiveryAction::AddImage,
            ),
            (
                theme::icon::FONT,
                texts::ADD_TEXT,
                texts::ADD_TEXT_HINT,
                LiveryAction::AddText,
            ),
        ];
        for (icon, label, hint, a) in items {
            if menu_item(ui, icon, label, hint) {
                action = a;
                ui.close();
            }
        }
    });
    ui.add_space(8.0);

    if layers.is_empty() {
        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(texts::NO_LAYER)
                    .size(12.5)
                    .color(theme::TEXT_FAINT),
            );
        });
        return action;
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, l) in layers.iter().enumerate().rev() {
                if let Some(a) = row(ui, l, i, selected == Some(l.id), errors.get(&l.id)) {
                    action = a;
                }
            }
        });
    action
}

fn row(
    ui: &mut egui::Ui,
    l: &EditLayer,
    index: usize,
    selected: bool,
    error: Option<&String>,
) -> Option<LiveryAction> {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_H),
        Sense::click_and_drag(),
    );
    // Drag to reorder: the row is dropped above or below this one (the list is top first).
    if resp.drag_started() {
        resp.dnd_set_drag_payload(Dragged(l.id));
    }
    let drop_above = resp.hover_pos().is_some_and(|p| p.y < rect.center().y);
    let mut dropped = None;
    if let Some(d) = resp.dnd_hover_payload::<Dragged>()
        && d.0 != l.id
    {
        let y = if drop_above {
            rect.top()
        } else {
            rect.bottom()
        };
        ui.painter()
            .hline(rect.x_range(), y, egui::Stroke::new(2.0, theme::ACCENT));
    }
    if let Some(d) = resp.dnd_release_payload::<Dragged>()
        && d.0 != l.id
    {
        // Above this row = higher in the stack.
        dropped = Some(LiveryAction::Move(
            d.0,
            if drop_above { index + 1 } else { index },
        ));
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &l.name));
    let painter = ui.painter_at(rect);
    widgets::row_background(&painter, rect, selected, resp.hovered());

    // Eye.
    let eye_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        Vec2::splat(26.0),
    );
    let eye = ui.interact(eye_rect, resp.id.with("eye"), Sense::click());
    eye.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            l.visible,
            texts::layer_eye(&l.name),
        )
    });
    painter.text(
        eye_rect.center(),
        Align2::CENTER_CENTER,
        if l.visible {
            theme::icon::EYE
        } else {
            theme::icon::EYE_OFF
        },
        theme::icons(14.0),
        if eye.hovered() {
            theme::TEXT
        } else if l.visible {
            theme::TEXT_WEAK
        } else {
            theme::TEXT_FAINT
        },
    );
    let fg = if l.visible {
        theme::TEXT
    } else {
        theme::TEXT_FAINT
    };
    // Kind, with the fill's colour as a swatch.
    let icon_c = egui::pos2(rect.left() + 44.0, rect.center().y);
    match &l.kind {
        Kind::Fill { color, .. } | Kind::Zone { color, .. } => {
            let sw = Rect::from_center_size(icon_c, Vec2::splat(14.0));
            // A zone's swatch takes its shape; a fill's is a rounded square.
            let radius = match &l.kind {
                Kind::Zone {
                    shape: lmueditor_core::edit::ZoneShape::Ellipse,
                    ..
                } => 7.0,
                Kind::Zone { .. } => 1.0,
                _ => 3.0,
            };
            painter.rect_filled(
                sw,
                radius,
                egui::Color32::from_rgb(color[0], color[1], color[2]),
            );
            painter.rect_stroke(
                sw,
                radius,
                egui::Stroke::new(1.0, theme::BORDER),
                egui::StrokeKind::Outside,
            );
        }
        kind => {
            painter.text(
                icon_c,
                Align2::CENTER_CENTER,
                kind_icon(kind),
                theme::icons(14.0),
                theme::TEXT_WEAK,
            );
        }
    }
    let name_w = rect.width() - 64.0 - if error.is_some() { 26.0 } else { 8.0 };
    let name = widgets::elided(&painter, &l.name, theme::body(13.0), fg, name_w);
    painter.galley(
        egui::pos2(
            rect.left() + 60.0,
            rect.center().y - name.size().y / 2.0 - 0.5,
        ),
        name,
        fg,
    );
    if let Some(e) = error {
        let r = Rect::from_center_size(
            egui::pos2(rect.right() - 14.0, rect.center().y),
            Vec2::splat(20.0),
        );
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            theme::icon::WARNING,
            theme::icons(13.0),
            theme::DANGER,
        );
        ui.interact(r, resp.id.with("error"), Sense::hover())
            .on_hover_text(texts::layer_error(e));
    }
    if dropped.is_some() {
        dropped
    } else if eye.clicked() {
        Some(LiveryAction::ToggleVisible(l.id))
    } else if resp.clicked() {
        Some(LiveryAction::Select(l.id))
    } else {
        None
    }
}
