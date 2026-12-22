//! "Actions toutes prêtes": what a livery maker does again and again, in one click, by plain
//! rules (no Claude): a colour changed everywhere, a liseré round a piece, the race number,
//! the sponsors. The rules are in `lmueditor_core::actions`; this is their window.

use std::path::PathBuf;

use eframe::egui::{self, RichText, Vec2};
use lmueditor_core::actions::{BorderStyle, NumberBack};
use lmueditor_core::border::Edges;
use lmueditor_core::logos::Logo;

use crate::{layer_editor, texts, theme, widgets};

/// The four actions, in the order of the window's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Recolor,
    Border,
    Number,
    Sponsors,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Recolor, Tab::Border, Tab::Number, Tab::Sponsors];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Recolor => texts::ACTION_RECOLOR,
            Tab::Border => texts::ACTION_BORDER,
            Tab::Number => texts::ACTION_NUMBER,
            Tab::Sponsors => texts::ACTION_SPONSORS,
        }
    }
}

/// What the window asks the app to do after this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum ActionRequest {
    None,
    Recolor {
        from: [u8; 3],
        to: [u8; 3],
        tolerance: f32,
    },
    Border {
        piece: u16,
        style: BorderStyle,
        width: f32,
        /// `None`: the colour that stands out on the piece.
        color: Option<[u8; 3]>,
        edges: Edges,
        both_sides: bool,
    },
    Number {
        text: String,
        font: String,
        back: NumberBack,
        color: Option<[u8; 3]>,
        sides: bool,
        top: bool,
    },
    Sponsors(Vec<PathBuf>),
}

/// What the window shows of the livery.
pub struct ActionsContext<'a> {
    /// The livery's colours, the most used first.
    pub palette: &'a [[u8; 3]],
    /// The piece a liseré would go round, and its name.
    pub piece: Option<(u16, String)>,
    /// The piece has one on the other side of the car.
    pub piece_mirrored: bool,
    pub fonts: &'a [(&'static str, &'static str)],
}

pub struct ActionsWindow {
    pub open: bool,
    pub tab: Tab,
    // Recolor
    from: Option<[u8; 3]>,
    to: [u8; 3],
    tolerance: f32,
    // Border
    border_style: BorderStyle,
    border_width: f32,
    border_auto: bool,
    border_color: [u8; 3],
    border_edges: Edges,
    border_both: bool,
    // Number
    number: String,
    font: Option<String>,
    back: NumberBack,
    number_auto: bool,
    number_color: [u8; 3],
    sides: bool,
    top: bool,
    // Sponsors: the library's logos, and those ticked (in the order ticked: the main first).
    logos: Vec<Logo>,
    ticked: Vec<PathBuf>,
    logos_dir: Option<PathBuf>,
    /// What the last action did, shown under its button.
    pub result: Option<String>,
}

impl Default for ActionsWindow {
    fn default() -> Self {
        ActionsWindow {
            open: false,
            tab: Tab::default(),
            from: None,
            to: [20, 60, 200],
            tolerance: 0.0,
            border_style: BorderStyle::Simple,
            border_width: 10.0,
            border_auto: true,
            border_color: [245, 245, 245],
            border_edges: Edges::Outer,
            border_both: true,
            number: "23".to_owned(),
            font: None,
            back: NumberBack::Plate,
            number_auto: true,
            number_color: [16, 16, 16],
            sides: true,
            top: true,
            logos: Vec::new(),
            ticked: Vec::new(),
            logos_dir: None,
            result: None,
        }
    }
}

impl ActionsWindow {
    /// Opens the window on an action; the logos are read again from `logos_dir`.
    pub fn show(&mut self, tab: Tab, logos_dir: PathBuf) {
        self.open = true;
        self.tab = tab;
        self.result = None;
        self.logos = lmueditor_core::logos::list(&logos_dir);
        self.ticked.retain(|p| p.is_file());
        self.logos_dir = Some(logos_dir);
    }

    pub fn ui(&mut self, ctx: &egui::Context, c: &ActionsContext) -> ActionRequest {
        let mut request = ActionRequest::None;
        if !self.open {
            return request;
        }
        let mut open = true;
        egui::Window::new(texts::ACTIONS_TITLE)
            .id(egui::Id::unique("actions-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .frame(theme::popup_frame().inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                let tabs: Vec<widgets::Tab> = Tab::ALL
                    .iter()
                    .map(|t| widgets::Tab {
                        label: t.label(),
                        count: None,
                    })
                    .collect();
                let at = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
                if let Some(i) = widgets::tab_bar(ui, &tabs, at) {
                    self.tab = Tab::ALL[i];
                    self.result = None;
                }
                ui.add_space(10.0);
                request = match self.tab {
                    Tab::Recolor => self.recolor_ui(ui, c),
                    Tab::Border => self.border_ui(ui, c),
                    Tab::Number => self.number_ui(ui, c),
                    Tab::Sponsors => self.sponsors_ui(ui),
                };
                if let Some(r) = &self.result {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(RichText::new(r).size(11.5).color(theme::TEXT_WEAK))
                            .wrap(),
                    );
                }
            });
        self.open = open;
        request
    }

    fn recolor_ui(&mut self, ui: &mut egui::Ui, c: &ActionsContext) -> ActionRequest {
        hint(ui, texts::ACTION_RECOLOR_HINT);
        if c.palette.is_empty() {
            hint(ui, texts::ACTION_RECOLOR_EMPTY);
            return ActionRequest::None;
        }
        if self.from.is_none_or(|f| !c.palette.contains(&f)) {
            self.from = c.palette.first().copied();
        }
        label(ui, texts::ACTION_RECOLOR_FROM);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for &p in c.palette.iter().take(32) {
                if swatch(ui, p, self.from == Some(p)).clicked() {
                    self.from = Some(p);
                }
            }
        });
        ui.add_space(8.0);
        label(ui, texts::ACTION_RECOLOR_TO);
        ui.horizontal(|ui| layer_editor::color(ui, &mut self.to, c.palette));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(texts::ACTION_RECOLOR_TOLERANCE).size(12.0));
            ui.add(egui::Slider::new(&mut self.tolerance, 0.0..=80.0).integer())
                .on_hover_text(texts::ACTION_RECOLOR_TOLERANCE_HINT);
        });
        ui.add_space(10.0);
        let from = self.from.unwrap_or_default();
        if widgets::button(ui, None, texts::ACTION_APPLY, true).clicked() && from != self.to {
            return ActionRequest::Recolor {
                from,
                to: self.to,
                tolerance: self.tolerance,
            };
        }
        ActionRequest::None
    }

    fn border_ui(&mut self, ui: &mut egui::Ui, c: &ActionsContext) -> ActionRequest {
        hint(ui, texts::ACTION_BORDER_HINT);
        let Some((piece, name)) = &c.piece else {
            hint(ui, texts::BORDER_NEEDS_PIECE);
            return ActionRequest::None;
        };
        ui.label(
            RichText::new(texts::action_piece(name))
                .font(theme::semibold(12.5))
                .color(theme::TEXT),
        );
        ui.add_space(8.0);
        label(ui, texts::ACTION_STYLE);
        ui.horizontal(|ui| {
            for (s, l) in [
                (BorderStyle::Simple, texts::ACTION_BORDER_SIMPLE),
                (BorderStyle::Double, texts::ACTION_BORDER_DOUBLE),
                (BorderStyle::Wide, texts::ACTION_BORDER_WIDE),
            ] {
                ui.selectable_value(&mut self.border_style, s, l);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(texts::ACTION_WIDTH).size(12.0));
            ui.add(
                egui::Slider::new(&mut self.border_width, 2.0..=60.0)
                    .integer()
                    .suffix(" px"),
            );
        });
        ui.add_space(6.0);
        label(ui, texts::ACTION_EDGES);
        ui.horizontal(|ui| {
            for (e, l) in [
                (Edges::Outer, texts::ACTION_EDGES_OUTER),
                (Edges::All, texts::ACTION_EDGES_ALL),
                (Edges::Holes, texts::ACTION_EDGES_HOLES),
            ] {
                ui.selectable_value(&mut self.border_edges, e, l);
            }
        });
        ui.add_space(6.0);
        ui.checkbox(&mut self.border_auto, texts::ACTION_COLOR_AUTO)
            .on_hover_text(texts::ACTION_COLOR_AUTO_HINT);
        if !self.border_auto {
            ui.horizontal(|ui| layer_editor::color(ui, &mut self.border_color, c.palette));
        }
        if c.piece_mirrored {
            ui.checkbox(&mut self.border_both, texts::ACTION_BOTH_SIDES);
        }
        ui.add_space(10.0);
        if widgets::button(ui, None, texts::ACTION_APPLY, true).clicked() {
            return ActionRequest::Border {
                piece: *piece,
                style: self.border_style,
                width: self.border_width,
                color: (!self.border_auto).then_some(self.border_color),
                edges: self.border_edges,
                both_sides: self.border_both && c.piece_mirrored,
            };
        }
        ActionRequest::None
    }

    fn number_ui(&mut self, ui: &mut egui::Ui, c: &ActionsContext) -> ActionRequest {
        hint(ui, texts::ACTION_NUMBER_HINT);
        ui.horizontal(|ui| {
            ui.label(RichText::new(texts::ACTION_NUMBER_FIELD).size(12.0));
            ui.add(egui::TextEdit::singleline(&mut self.number).desired_width(70.0));
        });
        // The heaviest font this machine has, unless one was chosen.
        if self.font.is_none() {
            self.font = c.fonts.first().map(|f| f.1.to_owned());
        }
        if !c.fonts.is_empty() {
            let shown = c
                .fonts
                .iter()
                .find(|f| Some(f.1) == self.font.as_deref())
                .map_or("", |f| f.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(texts::ACTION_FONT).size(12.0));
                egui::ComboBox::from_id_salt("actions-font")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (name, file) in c.fonts {
                            ui.selectable_value(&mut self.font, Some((*file).to_owned()), *name);
                        }
                    });
            });
        }
        ui.add_space(6.0);
        label(ui, texts::ACTION_NUMBER_BACK);
        ui.horizontal(|ui| {
            for (b, l) in [
                (NumberBack::Plate, texts::ACTION_BACK_PLATE),
                (NumberBack::Disc, texts::ACTION_BACK_DISC),
                (NumberBack::None, texts::ACTION_BACK_NONE),
            ] {
                ui.selectable_value(&mut self.back, b, l);
            }
        });
        ui.add_space(6.0);
        ui.checkbox(&mut self.number_auto, texts::ACTION_COLOR_AUTO)
            .on_hover_text(texts::ACTION_COLOR_AUTO_HINT);
        if !self.number_auto {
            ui.horizontal(|ui| layer_editor::color(ui, &mut self.number_color, c.palette));
        }
        ui.checkbox(&mut self.sides, texts::ACTION_NUMBER_SIDES);
        ui.checkbox(&mut self.top, texts::ACTION_NUMBER_TOP);
        ui.add_space(10.0);
        let ready = !self.number.trim().is_empty() && (self.sides || self.top);
        let font = self
            .font
            .clone()
            .unwrap_or_else(|| "arialbd.ttf".to_owned());
        if ui
            .add_enabled_ui(ready, |ui| {
                widgets::button(ui, None, texts::ACTION_APPLY, true)
            })
            .inner
            .clicked()
        {
            return ActionRequest::Number {
                text: self.number.trim().to_owned(),
                font,
                back: self.back,
                color: (!self.number_auto).then_some(self.number_color),
                sides: self.sides,
                top: self.top,
            };
        }
        ActionRequest::None
    }

    fn sponsors_ui(&mut self, ui: &mut egui::Ui) -> ActionRequest {
        hint(ui, texts::ACTION_SPONSORS_HINT);
        if self.logos.is_empty() {
            hint(ui, texts::ACTION_SPONSORS_EMPTY);
        }
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut category = None;
                for logo in &self.logos {
                    if category != Some(&logo.category) && !logo.category.is_empty() {
                        ui.label(
                            RichText::new(&logo.category)
                                .font(theme::semibold(11.5))
                                .color(theme::TEXT_WEAK),
                        );
                    }
                    category = Some(&logo.category);
                    let rank = self.ticked.iter().position(|p| *p == logo.path);
                    let mut on = rank.is_some();
                    let text = match rank {
                        Some(0) => texts::sponsor_main(&logo.name),
                        Some(i) => format!("{}. {}", i + 1, logo.name),
                        None => logo.name.clone(),
                    };
                    if ui.checkbox(&mut on, text).changed() {
                        if on {
                            self.ticked.push(logo.path.clone());
                        } else {
                            self.ticked.retain(|p| *p != logo.path);
                        }
                    }
                }
            });
        ui.add_space(6.0);
        if ui.button(texts::ACTION_SPONSORS_FILES).clicked()
            && let Some(files) = rfd::FileDialog::new()
                .add_filter(
                    texts::DIALOG_FILTER_IMAGE,
                    lmueditor_core::logos::EXTENSIONS,
                )
                .pick_files()
        {
            for f in files {
                if !self.ticked.contains(&f) {
                    self.ticked.push(f.clone());
                }
                if !self.logos.iter().any(|l| l.path == f) {
                    self.logos.push(Logo {
                        name: f
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        category: String::new(),
                        path: f,
                    });
                }
            }
        }
        ui.add_space(10.0);
        let label = texts::sponsors_apply(self.ticked.len());
        if ui
            .add_enabled_ui(!self.ticked.is_empty(), |ui| {
                widgets::button(ui, None, &label, true)
            })
            .inner
            .clicked()
        {
            return ActionRequest::Sponsors(self.ticked.clone());
        }
        ActionRequest::None
    }
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(theme::TEXT_WEAK)).wrap());
    ui.add_space(6.0);
}

fn label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::semibold(11.5))
            .color(theme::TEXT_WEAK),
    );
}

/// A colour to choose, ringed when chosen.
fn swatch(ui: &mut egui::Ui, c: [u8; 3], on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
    ui.painter().rect_filled(
        rect.shrink(2.0),
        3.0,
        egui::Color32::from_rgb(c[0], c[1], c[2]),
    );
    let ring = if on {
        theme::ACCENT
    } else if resp.hovered() {
        theme::TEXT
    } else {
        theme::BORDER
    };
    ui.painter().rect_stroke(
        rect.shrink(if on { 0.5 } else { 2.0 }),
        3.0,
        egui::Stroke::new(if on { 2.0 } else { 1.0 }, ring),
        egui::StrokeKind::Inside,
    );
    let hex = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &hex));
    resp.on_hover_text(hex)
}

// ------------------------------------------------------------------ running them

use lmueditor_core::actions::{self, NumberStyle, Scene};
use lmueditor_core::edit::{self, EditLayer};
use lmueditor_core::folders::{self, Folder};
use lmueditor_core::library;

impl crate::EditorApp {
    /// The window, and what it asked for.
    pub(crate) fn actions_ui(&mut self, ctx: &egui::Context) {
        if !self.actions_window.open {
            return;
        }
        let Some(doc) = &self.doc else {
            self.actions_window.open = false;
            return;
        };
        let palette = layer_editor::palette(&doc.project.layers);
        let piece = self.target_piece();
        let profile = self.profile.as_ref().map(|p| &p.profile);
        let piece_mirrored = match (piece, &self.pieces) {
            (Some(id), Some(p)) => edit::mirror_piece(p, profile, id).is_some_and(|m| m != id),
            _ => false,
        };
        let context = ActionsContext {
            palette: &palette,
            piece: piece.map(|id| (id, self.piece_name(id))),
            piece_mirrored,
            fonts: &self.fonts,
        };
        let request = self.actions_window.ui(ctx, &context);
        if request != ActionRequest::None {
            let result = self.run_action(request, &palette);
            self.actions_window.result = Some(result);
        }
    }

    /// Does what the window asked; returns what it did, to show under its button.
    fn run_action(&mut self, request: ActionRequest, palette: &[[u8; 3]]) -> String {
        let (Some(pieces), Some(composite)) = (self.pieces.clone(), self.composite.clone()) else {
            return String::new();
        };
        let covered = match (composite.read(), &self.project) {
            (Ok(c), Some(project)) => Some(c.covered(project.layers())),
            _ => None,
        };
        // The livery's colour at a texel, as it shows now.
        let under = |x: f32, y: f32| -> [u8; 3] {
            composite
                .read()
                .ok()
                .and_then(|c| c.image.pixel(x.max(0.0) as u32, y.max(0.0) as u32))
                .map_or([128, 128, 128], |p| [p[0], p[1], p[2]])
        };
        let profile = self.profile.as_ref().map(|p| p.profile.clone());
        let Some(doc) = &mut self.doc else {
            return String::new();
        };
        let scene = Scene {
            pieces: &pieces,
            profile: profile.as_ref(),
            covered: covered.as_deref(),
        };
        match request {
            ActionRequest::None => String::new(),
            ActionRequest::Recolor {
                from,
                to,
                tolerance,
            } => {
                let n = actions::recolor(&mut doc.project.layers, from, to, tolerance);
                if n > 0 {
                    doc.dirty = true;
                    doc.shown = true;
                }
                texts::recolored(n)
            }
            ActionRequest::Border {
                piece,
                style,
                width,
                color,
                edges,
                both_sides,
            } => {
                // The piece's colour where it has the most room.
                let (spot, _) = crate::editing::spot(&pieces, Some(piece), None);
                let mut l = actions::border_layer(
                    piece,
                    under(spot.x, spot.y),
                    palette,
                    style,
                    width,
                    color,
                    edges,
                    both_sides,
                );
                l.name = texts::BORDER_NAME.to_owned();
                self.add_layer(l, false);
                String::new()
            }
            ActionRequest::Number {
                text,
                font,
                back,
                color,
                sides,
                top,
            } => {
                let style = NumberStyle {
                    text,
                    font,
                    color,
                    back,
                    back_color: None,
                    sides,
                    top,
                };
                let made = actions::number_layers(
                    &scene,
                    &doc.project.layers,
                    &style,
                    palette,
                    &under,
                    &mut doc.edit.assets,
                );
                match made {
                    Ok(layers) => {
                        self.add_group(layers, texts::NUMBER_FOLDER);
                        String::new()
                    }
                    Err(actions::ActionError::NoRoom) => texts::ACTION_NO_ROOM.to_owned(),
                    Err(e) => texts::action_error(&e.to_string()),
                }
            }
            ActionRequest::Sponsors(paths) => {
                // Copied into the livery's folder first, like any logo.
                let mut files = Vec::new();
                for p in &paths {
                    match library::import_source(&doc.dir, p) {
                        Ok(f) => files.push((
                            p.file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| f.clone()),
                            f,
                        )),
                        Err(e) => return texts::library_error(&e.to_string()),
                    }
                }
                match actions::sponsor_layers(
                    &scene,
                    &doc.project.layers,
                    &files,
                    &mut doc.edit.assets,
                ) {
                    Ok((layers, skipped)) => {
                        let placed = layers.len();
                        self.add_group(layers, texts::SPONSORS_FOLDER);
                        texts::sponsors_placed(placed, skipped)
                    }
                    Err(e) => texts::action_error(&e.to_string()),
                }
            }
        }
    }

    /// Layers made together, on top of the livery, in the folder of that name (made if there is
    /// none): one change, one `Ctrl+Z`. The first is selected.
    fn add_group(&mut self, made: Vec<EditLayer>, folder: &str) {
        let Some(doc) = &mut self.doc else { return };
        if made.is_empty() {
            return;
        }
        let project = &mut doc.project;
        let fid = match folders::find(&project.folders, folder) {
            Some(id) => id,
            None => {
                let id = folders::next_id(&project.folders);
                project.folders.push(Folder {
                    id,
                    name: folder.to_owned(),
                    visible: true,
                    layers: Vec::new(),
                    concept: false,
                });
                id
            }
        };
        let mut first = None;
        for mut l in made {
            l.id = edit::next_id(&project.layers);
            first.get_or_insert(l.id);
            let id = l.id;
            project.layers.push(l);
            folders::put_and_place(&mut project.layers, &mut project.folders, id, Some(fid));
        }
        doc.edit.selected = first;
        doc.dirty = true;
        doc.shown = true;
        self.tab = crate::SideTab::Livery;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct State {
        win: ActionsWindow,
        asked: Vec<ActionRequest>,
    }

    fn harness(tab: Tab) -> Harness<'static, State> {
        let win = ActionsWindow {
            open: true,
            tab,
            ..Default::default()
        };
        Harness::builder()
            .with_size(Vec2::new(520.0, 640.0))
            .with_accessibility_check(false)
            .build_ui_state(
                |ui, s: &mut State| {
                    crate::theme::apply(ui.ctx());
                    let c = ActionsContext {
                        palette: &[[200, 30, 40], [250, 250, 250]],
                        piece: Some((12, "Portière gauche".to_owned())),
                        piece_mirrored: true,
                        fonts: &[("Arial Black", "ariblk.ttf")],
                    };
                    let r = s.win.ui(ui.ctx(), &c);
                    if r != ActionRequest::None {
                        s.asked.push(r);
                    }
                },
                State {
                    win,
                    asked: Vec::new(),
                },
            )
    }

    #[test]
    fn each_action_asks_for_what_was_chosen() {
        // A colour everywhere: the most used is the one to replace by default.
        let mut h = harness(Tab::Recolor);
        h.run();
        h.get_by_label(texts::ACTION_APPLY).click();
        h.run();
        assert_eq!(
            h.state().asked,
            [ActionRequest::Recolor {
                from: [200, 30, 40],
                to: [20, 60, 200],
                tolerance: 0.0,
            }]
        );
        // Another colour picked first (the first of its swatches: the one to replace).
        h.get_all_by_label("#FAFAFA").next().unwrap().click();
        h.run();
        h.get_by_label(texts::ACTION_APPLY).click();
        h.run();
        assert!(matches!(
            h.state().asked[1],
            ActionRequest::Recolor {
                from: [250, 250, 250],
                ..
            }
        ));

        // A double liseré round the selected piece, on both sides.
        let mut h = harness(Tab::Border);
        h.run();
        assert!(
            h.query_by_label(&texts::action_piece("Portière gauche"))
                .is_some()
        );
        h.get_by_label(texts::ACTION_BORDER_DOUBLE).click();
        h.run();
        h.get_by_label(texts::ACTION_APPLY).click();
        h.run();
        assert_eq!(
            h.state().asked,
            [ActionRequest::Border {
                piece: 12,
                style: BorderStyle::Double,
                width: 10.0,
                color: None,
                edges: Edges::Outer,
                both_sides: true,
            }]
        );

        // The number, on a disc, with the machine's font.
        let mut h = harness(Tab::Number);
        h.run();
        h.get_by_label(texts::ACTION_BACK_DISC).click();
        h.run();
        h.get_by_label(texts::ACTION_APPLY).click();
        h.run();
        assert_eq!(
            h.state().asked,
            [ActionRequest::Number {
                text: "23".into(),
                font: "ariblk.ttf".into(),
                back: NumberBack::Disc,
                color: None,
                sides: true,
                top: true,
            }]
        );

        // Sponsors: nothing ticked, nothing to place.
        let mut h = harness(Tab::Sponsors);
        h.run();
        assert!(h.query_by_label(texts::ACTION_SPONSORS_EMPTY).is_some());
        h.get_by_label(&texts::sponsors_apply(0)).click();
        h.run();
        assert!(h.state().asked.is_empty());
    }
}
