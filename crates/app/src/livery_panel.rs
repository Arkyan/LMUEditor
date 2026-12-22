//! "Livrée" tab: the base image and the livery's layers (top first, dragged to reorder),
//! with the menu that adds a fill, a zone, a band, an image or a text.

use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Align2, Rect, RichText, Sense, Vec2};
use lmueditor_core::edit::{EditLayer, Kind};
use lmueditor_core::folders::{self, Folder};

use crate::{texts, theme, widgets};

const ROW_H: f32 = 26.0;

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
    /// From the right-click menu of a layer.
    Duplicate(u32),
    Delete(u32),
    AddFill,
    AddZone(ZoneKind),
    /// An invisible zone that turns the template's carbon under it into paint.
    AddEraser,
    /// A border along the edges of the selected piece.
    AddBorder,
    AddImage,
    AddText,
    /// Layer dragged to this place (index in the bottom-to-top list), into this folder (or out
    /// of any).
    Move(u32, usize, Option<u32>),
    /// A new folder (this layer goes in it).
    NewFolder(Option<u32>),
    /// Show or hide a folder's layers.
    ToggleFolder(u32),
    RenameFolder(u32, String),
    /// Delete a folder: its layers too (`true`), or they stay out of any folder.
    DeleteFolder(u32, bool),
    /// A folder's layers dragged, together, to this place (index in the bottom-to-top list).
    MoveFolder(u32, usize),
    /// A layer put in a folder (`None`: out of its folder).
    PutInFolder(u32, Option<u32>),
    ImportBase,
    RemoveBase,
    /// Cut the base image into fills and image layers.
    SplitBase,
    /// Open the livery generator.
    Generate,
}

/// Icon of a layer kind.
pub fn kind_icon(kind: &Kind) -> char {
    match kind {
        Kind::Fill { .. } => theme::icon::FILL,
        Kind::Zone { .. } => theme::icon::ZONE,
        Kind::Path { .. } => theme::icon::PATH,
        Kind::Border { .. } => theme::icon::BORDER,
        Kind::Image { .. } => theme::icon::IMAGE,
        Kind::Text { .. } => theme::icon::FONT,
    }
}

/// A layer being dragged in the list.
#[derive(Clone, Copy)]
struct Dragged(u32);

/// A folder being dragged in the list.
#[derive(Clone, Copy)]
struct DraggedFolder(u32);

/// Indent of the layers of a folder.
const INDENT: f32 = 18.0;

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
        theme::body(12.5),
        theme::TEXT,
    );
    resp.on_hover_text(hint).clicked()
}

#[allow(clippy::too_many_arguments)]
pub fn ui(
    ui: &mut egui::Ui,
    layers: &[EditLayer],
    folders: &[Folder],
    closed: &mut HashSet<u32>,
    renaming: &mut Option<(u32, String)>,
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

    // The layers: a title, and how to add one (or a folder).
    let add = ui
        .horizontal(|ui| {
            ui.label(
                RichText::new(texts::LIVERY_LAYERS.to_uppercase())
                    .font(theme::semibold(10.5))
                    .color(theme::TEXT_FAINT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let add = widgets::button(ui, Some(theme::icon::PLUS), texts::ADD, false)
                    .on_hover_text(texts::ADD_LAYER);
                if widgets::icon_button(ui, theme::icon::NEW_FOLDER, texts::NEW_FOLDER_HINT)
                    .clicked()
                {
                    action = LiveryAction::NewFolder(selected);
                }
                add
            })
            .inner
        })
        .inner;
    egui::Popup::menu(&add).show(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let items: [(char, &str, &str, LiveryAction); 8] = [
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
                theme::icon::BORDER,
                texts::ADD_BORDER,
                texts::ADD_BORDER_HINT,
                LiveryAction::AddBorder,
            ),
            (
                theme::icon::ERASER,
                texts::ADD_ERASER,
                texts::ADD_ERASER_HINT,
                LiveryAction::AddEraser,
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
        // The image the layers go on (an existing livery).
        ui.separator();
        let (label, hint) = match base {
            None => (texts::IMPORT_BASE, texts::IMPORT_LIVERY_HINT),
            Some(_) => (texts::REPLACE_BASE, texts::IMPORT_LIVERY_HINT),
        };
        if menu_item(ui, theme::icon::OPEN_FILE, label, hint) {
            action = LiveryAction::ImportBase;
            ui.close();
        }
    });
    ui.add_space(8.0);

    if layers.is_empty() && folders.is_empty() && base.is_none() {
        // An empty livery: where to begin, as buttons.
        ui.add_space(10.0);
        ui.label(RichText::new(texts::START_TITLE).font(theme::semibold(13.5)));
        ui.add_space(4.0);
        for (icon, label, hint, a) in [
            (
                theme::icon::WAND,
                texts::START_GENERATE,
                texts::START_GENERATE_HINT,
                LiveryAction::Generate,
            ),
            (
                theme::icon::FILL,
                texts::START_BASE,
                texts::START_BASE_HINT,
                LiveryAction::AddFill,
            ),
            (
                theme::icon::IMAGE,
                texts::START_LOGO,
                texts::START_LOGO_HINT,
                LiveryAction::AddImage,
            ),
            (
                theme::icon::OPEN_FILE,
                texts::START_IMPORT,
                texts::START_IMPORT_HINT,
                LiveryAction::ImportBase,
            ),
        ] {
            if menu_item(ui, icon, label, hint) {
                action = a;
            }
        }
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(texts::START_CLAUDE)
                    .size(12.0)
                    .color(theme::TEXT_FAINT),
            )
            .wrap(),
        );
        return action;
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let list = List {
                layers,
                folders,
                selected,
                errors,
            };
            // Empty folders first, then the list top first, a folder where its top layer is.
            for f in folders.iter().filter(|f| f.layers.is_empty()) {
                if let Some(a) = list.folder(ui, f, closed, renaming) {
                    action = a;
                }
            }
            let mut drawn = HashSet::new();
            for (i, l) in layers.iter().enumerate().rev() {
                let a = match folders::folder_of(folders, l.id) {
                    None => list.row(ui, l, i, None),
                    Some(f) if drawn.insert(f.id) => {
                        let mut a = list.folder(ui, f, closed, renaming);
                        if !closed.contains(&f.id) {
                            for (j, m) in layers.iter().enumerate().rev() {
                                if f.layers.contains(&m.id) {
                                    a = list.row(ui, m, j, Some(f.id)).or(a);
                                }
                            }
                        }
                        a
                    }
                    Some(_) => None,
                };
                if let Some(a) = a {
                    action = a;
                }
            }
            if let Some(name) = base
                && let Some(a) = base_row(ui, name, splitting)
            {
                action = a;
            }
        });
    action
}

/// The base image, at the bottom of the list (the layers are drawn on it): its name, and how
/// to cut it into layers, replace it, take it off.
fn base_row(ui: &mut egui::Ui, name: &str, splitting: bool) -> Option<LiveryAction> {
    let mut action = None;
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(theme::SURFACE)
        .corner_radius(theme::RADIUS)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(widgets::icon(theme::icon::IMAGE, 14.0, theme::TEXT_WEAK));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(texts::BASE_IMAGE).size(12.5));
                    ui.add(
                        egui::Label::new(RichText::new(name).size(11.5).color(theme::TEXT_FAINT))
                            .truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if widgets::icon_button(ui, theme::icon::CLOSE, texts::REMOVE_BASE).clicked() {
                        action = Some(LiveryAction::RemoveBase);
                    }
                    if widgets::icon_button(ui, theme::icon::OPEN_FILE, texts::REPLACE_BASE)
                        .clicked()
                    {
                        action = Some(LiveryAction::ImportBase);
                    }
                    ui.add_enabled_ui(!splitting, |ui| {
                        let label = if splitting {
                            texts::SPLITTING
                        } else {
                            texts::SPLIT_SHORT
                        };
                        if widgets::button(ui, Some(theme::icon::ZONE), label, false)
                            .on_hover_text(texts::SPLIT_BASE_HINT)
                            .clicked()
                        {
                            action = Some(LiveryAction::SplitBase);
                        }
                    });
                });
            });
        });
    action
}

/// What the rows of the list are drawn from.
struct List<'a> {
    layers: &'a [EditLayer],
    folders: &'a [Folder],
    selected: Option<u32>,
    errors: &'a HashMap<u32, String>,
}

impl List<'_> {
    /// Index (bottom to top) just above a folder's layers, and the one of its bottom layer.
    fn span(&self, f: &Folder) -> Option<(usize, usize)> {
        let at: Vec<usize> = (0..self.layers.len())
            .filter(|&i| f.layers.contains(&self.layers[i].id))
            .collect();
        Some((*at.last()? + 1, *at.first()?))
    }

    /// A layer's row: `folder` is the folder it is shown in.
    fn row(
        &self,
        ui: &mut egui::Ui,
        l: &EditLayer,
        index: usize,
        folder: Option<u32>,
    ) -> Option<LiveryAction> {
        row(
            ui,
            l,
            index,
            folder,
            self.selected == Some(l.id),
            self.errors.get(&l.id),
            self.folders,
        )
    }

    /// A folder's header: its eye, opened or closed, its name (typed in when renamed), how many
    /// layers it holds. A layer dropped on it goes in it; a folder, just above it.
    fn folder(
        &self,
        ui: &mut egui::Ui,
        f: &Folder,
        closed: &mut HashSet<u32>,
        renaming: &mut Option<(u32, String)>,
    ) -> Option<LiveryAction> {
        let mut action = None;
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), ROW_H),
            Sense::click_and_drag(),
        );
        if resp.drag_started() {
            resp.dnd_set_drag_payload(DraggedFolder(f.id));
        }
        let painter = ui.painter_at(rect);
        widgets::row_background(&painter, rect, false, resp.hovered());
        if let Some(d) = resp.dnd_hover_payload::<Dragged>()
            && !f.layers.contains(&d.0)
        {
            painter.rect_stroke(
                rect.shrink(1.0),
                theme::RADIUS,
                egui::Stroke::new(1.5, theme::ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(d) = resp.dnd_release_payload::<Dragged>() {
            action = Some(LiveryAction::PutInFolder(d.0, Some(f.id)));
        }
        if let Some(d) = resp.dnd_hover_payload::<DraggedFolder>()
            && d.0 != f.id
        {
            painter.hline(
                rect.x_range(),
                rect.top(),
                egui::Stroke::new(2.0, theme::ACCENT),
            );
        }
        if let Some(d) = resp.dnd_release_payload::<DraggedFolder>()
            && d.0 != f.id
            && let Some((above, _)) = self.span(f)
        {
            action = Some(LiveryAction::MoveFolder(d.0, above));
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &f.name));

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
                f.visible,
                texts::layer_eye(&f.name),
            )
        });
        painter.text(
            eye_rect.center(),
            Align2::CENTER_CENTER,
            if f.visible {
                theme::icon::EYE
            } else {
                theme::icon::EYE_OFF
            },
            theme::icons(14.0),
            if eye.hovered() {
                theme::TEXT
            } else if f.visible {
                theme::TEXT_WEAK
            } else {
                theme::TEXT_FAINT
            },
        );
        if eye.clicked() {
            action = Some(LiveryAction::ToggleFolder(f.id));
        }
        // Opened or closed.
        let open = !closed.contains(&f.id);
        let chevron = Rect::from_center_size(
            egui::pos2(rect.left() + 38.0, rect.center().y),
            Vec2::splat(20.0),
        );
        let toggle = ui.interact(chevron, resp.id.with("open"), Sense::click());
        toggle.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, open, texts::folder_open(&f.name))
        });
        painter.text(
            chevron.center(),
            Align2::CENTER_CENTER,
            if open {
                theme::icon::CHEVRON_DOWN
            } else {
                theme::icon::CHEVRON_RIGHT
            },
            theme::icons(10.0),
            theme::TEXT_WEAK,
        );
        if toggle.clicked() || (resp.clicked() && renaming.is_none()) {
            if open {
                closed.insert(f.id);
            } else {
                closed.remove(&f.id);
            }
        }
        painter.text(
            egui::pos2(rect.left() + 58.0, rect.center().y),
            Align2::CENTER_CENTER,
            // A concept: one of the directions proposed, told apart at a glance.
            if f.concept {
                theme::icon::IDEA
            } else if open {
                theme::icon::FOLDER_OPEN
            } else {
                theme::icon::FOLDER
            },
            theme::icons(14.0),
            if f.concept { theme::ACCENT } else { theme::PIN },
        );
        let fg = if f.visible {
            theme::TEXT
        } else {
            theme::TEXT_FAINT
        };
        let name_rect = Rect::from_min_max(
            egui::pos2(rect.left() + 72.0, rect.top() + 4.0),
            egui::pos2(rect.right() - 34.0, rect.bottom() - 4.0),
        );
        match renaming {
            Some((id, text)) if *id == f.id => {
                let edit = ui.put(
                    name_rect,
                    egui::TextEdit::singleline(text)
                        .font(theme::semibold(12.5))
                        .hint_text(texts::FOLDER_NAME)
                        .margin(egui::Margin::symmetric(4, 2)),
                );
                edit.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::TextInput, true, texts::FOLDER_NAME)
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    *renaming = None;
                } else if edit.lost_focus() {
                    action = Some(LiveryAction::RenameFolder(f.id, text.trim().to_owned()));
                    *renaming = None;
                } else if !edit.has_focus() {
                    edit.request_focus();
                }
            }
            _ => {
                let name = widgets::elided(
                    &painter,
                    &f.name,
                    theme::semibold(12.5),
                    fg,
                    name_rect.width(),
                );
                painter.galley(
                    egui::pos2(
                        name_rect.left(),
                        rect.center().y - name.size().y / 2.0 - 0.5,
                    ),
                    name,
                    fg,
                );
                if resp.double_clicked() {
                    *renaming = Some((f.id, f.name.clone()));
                }
            }
        }
        painter.text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            f.layers.len().to_string(),
            theme::body(11.5),
            theme::TEXT_FAINT,
        );
        resp.context_menu(|ui| {
            if ui.button(texts::RENAME).clicked() {
                *renaming = Some((f.id, f.name.clone()));
                ui.close();
            }
            if ui.button(texts::DELETE_FOLDER).clicked() {
                action = Some(LiveryAction::DeleteFolder(f.id, false));
                ui.close();
            }
            if !f.layers.is_empty() && ui.button(texts::DELETE_FOLDER_AND_LAYERS).clicked() {
                action = Some(LiveryAction::DeleteFolder(f.id, true));
                ui.close();
            }
        });
        action
    }
}

fn row(
    ui: &mut egui::Ui,
    l: &EditLayer,
    index: usize,
    folder: Option<u32>,
    selected: bool,
    error: Option<&String>,
    folders: &[Folder],
) -> Option<LiveryAction> {
    let (full, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_H),
        Sense::click_and_drag(),
    );
    // The layers of a folder are shown under it, set in.
    let rect = if folder.is_some() {
        Rect::from_min_max(egui::pos2(full.left() + INDENT, full.top()), full.max)
    } else {
        full
    };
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
        // Above this row = higher in the stack; in the folder this row is in.
        dropped = Some(LiveryAction::Move(
            d.0,
            if drop_above { index + 1 } else { index },
            folder,
        ));
    }
    // A folder dropped on a layer outside folders: there, as a block.
    if folder.is_none() && resp.dnd_hover_payload::<DraggedFolder>().is_some() {
        let y = if drop_above {
            rect.top()
        } else {
            rect.bottom()
        };
        ui.painter()
            .hline(rect.x_range(), y, egui::Stroke::new(2.0, theme::ACCENT));
    }
    if folder.is_none()
        && let Some(d) = resp.dnd_release_payload::<DraggedFolder>()
    {
        dropped = Some(LiveryAction::MoveFolder(
            d.0,
            if drop_above { index + 1 } else { index },
        ));
    }
    // Right click: which folder it is in.
    resp.context_menu(|ui| {
        if ui.button(texts::DUPLICATE).clicked() {
            dropped = Some(LiveryAction::Duplicate(l.id));
            ui.close();
        }
        if ui.button(texts::DELETE).clicked() {
            dropped = Some(LiveryAction::Delete(l.id));
            ui.close();
        }
        ui.separator();
        ui.label(
            RichText::new(texts::MOVE_TO_FOLDER)
                .size(12.0)
                .color(theme::TEXT_FAINT),
        );
        for f in folders {
            if ui.selectable_label(folder == Some(f.id), &f.name).clicked() {
                dropped = Some(LiveryAction::PutInFolder(l.id, Some(f.id)));
                ui.close();
            }
        }
        if folder.is_some() && ui.button(texts::OUT_OF_FOLDER).clicked() {
            dropped = Some(LiveryAction::PutInFolder(l.id, None));
            ui.close();
        }
        if ui.button(texts::NEW_FOLDER).clicked() {
            dropped = Some(LiveryAction::NewFolder(Some(l.id)));
            ui.close();
        }
    });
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
    // A layer of a hidden folder is not drawn either: shown faint like its folder.
    let folder_hidden = folder
        .and_then(|id| folders.iter().find(|f| f.id == id))
        .is_some_and(|f| !f.visible);
    let fg = if l.visible && !folder_hidden {
        theme::TEXT
    } else {
        theme::TEXT_FAINT
    };
    // Kind, with the fill's colour as a swatch.
    let icon_c = egui::pos2(rect.left() + 44.0, rect.center().y);
    // Cut to the layer below: a hook pointing down to it.
    if l.style.clip_below {
        let x = icon_c.x - 13.0;
        let stroke = egui::Stroke::new(1.4, theme::ACCENT);
        painter.line_segment(
            [
                egui::pos2(x + 4.0, rect.center().y - 4.0),
                egui::pos2(x, rect.center().y - 4.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(x, rect.center().y - 4.0),
                egui::pos2(x, rect.center().y + 7.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(x - 3.0, rect.center().y + 4.0),
                egui::pos2(x, rect.center().y + 7.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(x + 3.0, rect.center().y + 4.0),
                egui::pos2(x, rect.center().y + 7.0),
            ],
            stroke,
        );
    }
    match &l.kind {
        // Its material only: no colour of its own.
        _ if l.material_only => {
            painter.text(
                icon_c,
                Align2::CENTER_CENTER,
                theme::icon::ERASER,
                theme::icons(14.0),
                theme::TEXT_WEAK,
            );
        }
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
            // Each kind in its tint: found at a glance in a long list.
            let tint = match kind {
                Kind::Image { .. } => theme::TINT_IMAGE,
                Kind::Text { .. } => theme::TINT_TEXT,
                Kind::Path { .. } => theme::TINT_PATH,
                Kind::Border { .. } => theme::TINT_BORDER,
                _ => theme::TEXT_WEAK,
            };
            painter.text(
                icon_c,
                Align2::CENTER_CENTER,
                kind_icon(kind),
                theme::icons(15.0),
                if l.visible { tint } else { theme::TEXT_FAINT },
            );
        }
    }
    let name_w = rect.width() - 64.0 - if error.is_some() { 26.0 } else { 8.0 };
    let name = widgets::elided(&painter, &l.name, theme::body(12.5), fg, name_w);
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn layer(id: u32, name: &str) -> EditLayer {
        EditLayer {
            id,
            name: name.into(),
            visible: true,
            opacity: 1.0,
            kind: Kind::Fill {
                color: [200, 0, 0],
                piece: Some(1),
                area: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    struct Panel {
        layers: Vec<EditLayer>,
        folders: Vec<Folder>,
        closed: HashSet<u32>,
        renaming: Option<(u32, String)>,
        actions: Vec<String>,
    }

    fn harness() -> Harness<'static, Panel> {
        let mut builder = Harness::builder()
            .with_size(egui::vec2(300.0, 520.0))
            .allow_missing_glyphs()
            .with_context_setup(theme::apply);
        if std::env::var_os("LMUEDITOR_UI_SHOTS").is_some() {
            builder = builder.wgpu();
        }
        builder.build_ui_state(
            |ui, p: &mut Panel| {
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        let a = super::ui(
                            ui,
                            &p.layers,
                            &p.folders,
                            &mut p.closed,
                            &mut p.renaming,
                            None,
                            &HashMap::new(),
                            None,
                            None,
                            false,
                        );
                        let text = match a {
                            LiveryAction::None => return,
                            LiveryAction::ToggleFolder(id) => format!("toggle {id}"),
                            LiveryAction::RenameFolder(id, n) => format!("rename {id} {n}"),
                            LiveryAction::NewFolder(l) => format!("new {l:?}"),
                            LiveryAction::Select(id) => format!("select {id}"),
                            _ => "other".into(),
                        };
                        p.actions.push(text);
                    });
            },
            Panel {
                // Bottom to top: base, door, sponsor A, sponsor B.
                layers: vec![
                    layer(1, "Base"),
                    layer(2, "Portière"),
                    layer(3, "Sponsor A"),
                    layer(4, "Sponsor B"),
                ],
                folders: vec![
                    Folder {
                        id: 1,
                        name: "Sponsors".into(),
                        visible: true,
                        layers: vec![3, 4],
                        concept: false,
                    },
                    Folder {
                        id: 2,
                        name: "Vide".into(),
                        visible: true,
                        layers: Vec::new(),
                        concept: false,
                    },
                ],
                closed: HashSet::new(),
                renaming: None,
                actions: Vec::new(),
            },
        )
    }

    fn button<'a>(h: &'a Harness<'static, Panel>, label: &'a str) -> egui_kittest::Node<'a> {
        h.get_by_role_and_label(egui::Role::Button, label)
    }

    #[test]
    fn folders_show_open_close_hide_and_rename() {
        let mut h = harness();
        h.run();
        if let Some(dir) = std::env::var_os("LMUEDITOR_UI_SHOTS") {
            h.state_mut().folders[0].visible = false;
            h.state_mut().closed.insert(2);
            h.run();
            let image = h.render().expect("a rendered frame");
            image
                .save(std::path::Path::new(&dir).join("livery_folders.png"))
                .unwrap();
            h.state_mut().folders[0].visible = true;
            h.state_mut().closed.clear();
            h.run();
        }
        // Every row is there: the folders, their layers, the others.
        for name in [
            "Sponsors",
            "Vide",
            "Sponsor A",
            "Sponsor B",
            "Portière",
            "Base",
        ] {
            button(&h, name);
        }
        // Closed: its layers are not listed.
        button(&h, &texts::folder_open("Sponsors")).click();
        h.run();
        assert!(h.state().closed.contains(&1));
        assert!(
            h.query_by_role_and_label(egui::Role::Button, "Sponsor A")
                .is_none()
        );
        button(&h, &texts::folder_open("Sponsors")).click();
        h.run();
        button(&h, "Sponsor A");
        // Its eye hides it.
        button(&h, &texts::layer_eye("Sponsors")).click();
        h.run();
        assert_eq!(h.state().actions, ["toggle 1"]);
        // The new folder button takes the selected layer (none here).
        button(&h, texts::NEW_FOLDER_HINT).click();
        h.run();
        assert_eq!(h.state().actions.last().unwrap(), "new None");
        // Renamed in place: the name typed is given on Enter.
        h.state_mut().renaming = Some((2, String::new()));
        h.run();
        h.event(egui::Event::Text("Numéros".into()));
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().actions.last().unwrap(), "rename 2 Numéros");
        assert!(h.state().renaming.is_none());
    }
}
