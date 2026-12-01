//! The "Logos" tab: the user's logo library (sponsors, makes, flags, numbers...), kept once for
//! all their liveries. Thumbnails by category, a search, adding logos (button or drop), and a
//! logo put on the livery in a click. The built-in Claude uses the same library.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, Vec2};
use lmueditor_core::logos::{self, Logo};

use crate::texts;
use crate::theme;
use crate::widgets;

/// What the user asked for.
pub enum LogoAction {
    None,
    /// Put this logo on the livery (an image layer).
    Place(PathBuf),
    /// Add files to the library, in this category ("" at the top).
    Add(String),
    /// Make a category.
    NewCategory(String),
    /// Send a logo to the recycle bin.
    Delete(PathBuf),
    /// Open the library's folder.
    OpenFolder,
}

const TILE: f32 = 86.0;
const THUMB: u32 = 128;
/// Thumbnails made at the same time.
const WORKERS: usize = 6;

type Thumb = (PathBuf, Option<egui::ColorImage>);

#[derive(Default)]
pub struct LogosPanel {
    pub query: String,
    /// The category shown (`None`: all).
    pub category: Option<String>,
    pub selected: Option<PathBuf>,
    logos: Vec<Logo>,
    categories: Vec<String>,
    scanned: Option<(PathBuf, Instant)>,
    thumbs: HashMap<PathBuf, Option<egui::TextureHandle>>,
    pending: HashSet<PathBuf>,
    channel: Option<(Sender<Thumb>, Receiver<Thumb>)>,
    /// A category being named.
    naming: Option<String>,
}

impl LogosPanel {
    /// Reads the library again on the next frame (a logo added or removed).
    pub fn refresh(&mut self) {
        self.scanned = None;
    }

    fn scan(&mut self, dir: &Path) {
        let stale = match &self.scanned {
            Some((d, at)) => d != dir || at.elapsed() > Duration::from_secs(3),
            None => true,
        };
        if !stale {
            return;
        }
        self.logos = logos::list(dir);
        self.categories = logos::categories(dir);
        // A thumbnail is made again when its file changes: forget those of files gone.
        let paths: HashSet<&PathBuf> = self.logos.iter().map(|l| &l.path).collect();
        self.thumbs.retain(|p, _| paths.contains(p));
        if self
            .category
            .as_ref()
            .is_some_and(|c| !self.categories.contains(c) && !c.is_empty())
        {
            self.category = None;
        }
        self.scanned = Some((dir.to_path_buf(), Instant::now()));
    }

    /// Thumbnails made in the background, a few at a time.
    fn thumbnails(&mut self, ctx: &egui::Context, wanted: &[PathBuf]) {
        let (tx, rx) = self.channel.get_or_insert_with(channel);
        while let Ok((path, img)) = rx.try_recv() {
            self.pending.remove(&path);
            let tex = img.map(|i| {
                ctx.load_texture(
                    format!("logo-{}", path.display()),
                    i,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.thumbs.insert(path, tex);
        }
        for p in wanted {
            if self.pending.len() >= WORKERS {
                break;
            }
            if self.thumbs.contains_key(p) || self.pending.contains(p) {
                continue;
            }
            self.pending.insert(p.clone());
            let (tx, ctx, p) = (tx.clone(), ctx.clone(), p.clone());
            std::thread::spawn(move || {
                let img = lmueditor_core::edit::image_file(&p, THUMB).ok().map(|i| {
                    egui::ColorImage::from_rgba_unmultiplied(
                        [i.width() as usize, i.height() as usize],
                        i.as_raw(),
                    )
                });
                let _ = tx.send((p, img));
                ctx.request_repaint();
            });
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, dir: &Path, can_place: bool) -> LogoAction {
        self.scan(dir);
        let mut action = LogoAction::None;

        ui.horizontal(|ui| {
            ui.label(RichText::new(texts::LOGOS_TITLE).font(theme::semibold(13.5)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let into = self.category.clone().unwrap_or_default();
                if widgets::button(ui, Some(theme::icon::PLUS), texts::ADD, false)
                    .on_hover_text(texts::logos_add_hint(&into))
                    .clicked()
                {
                    action = LogoAction::Add(into);
                }
                if widgets::icon_button(ui, theme::icon::NEW_FOLDER, texts::LOGOS_NEW_CATEGORY)
                    .clicked()
                {
                    self.naming = Some(String::new());
                }
                if widgets::icon_button(ui, theme::icon::OPEN_FILE, texts::LOGOS_OPEN_FOLDER)
                    .clicked()
                {
                    action = LogoAction::OpenFolder;
                }
            });
        });
        if let Some(name) = &mut self.naming {
            let mut done = None;
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text(texts::LOGOS_CATEGORY_NAME)
                        .desired_width(ui.available_width() - 30.0),
                );
                r.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape))
                    || widgets::icon_button(ui, theme::icon::CLOSE, texts::CLOSE).clicked()
                {
                    done = Some(false);
                }
            });
            match done {
                Some(true) if !name.trim().is_empty() => {
                    let n = name.trim().to_owned();
                    self.category = Some(lmueditor_core::library::safe_name(&n));
                    action = LogoAction::NewCategory(n);
                    self.naming = None;
                }
                Some(_) => self.naming = None,
                None => {}
            }
        }
        ui.add_space(4.0);
        widgets::search_field(ui, &mut self.query, texts::LOGOS_SEARCH);
        ui.add_space(6.0);

        // Categories.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            let count = |c: &str| self.logos.iter().filter(|l| l.category == c).count();
            let mut chip = |ui: &mut egui::Ui, value: Option<String>, label: String| {
                let on = self.category == value;
                if ui
                    .selectable_label(on, RichText::new(label).size(12.0))
                    .clicked()
                {
                    self.category = value;
                }
            };
            chip(ui, None, texts::logos_all(self.logos.len()));
            if self.logos.iter().any(|l| l.category.is_empty()) {
                chip(
                    ui,
                    Some(String::new()),
                    format!("{} {}", texts::LOGOS_UNSORTED, count("")),
                );
            }
            for c in self.categories.clone() {
                let n = self
                    .logos
                    .iter()
                    .filter(|l| l.category == c || l.category.starts_with(&format!("{c}/")))
                    .count();
                chip(ui, Some(c.clone()), format!("{c} {n}"));
            }
        });
        ui.add_space(6.0);

        let shown: Vec<Logo> = logos::search(&self.logos, &self.query)
            .into_iter()
            .filter(|l| match &self.category {
                None => true,
                Some(c) if c.is_empty() => l.category.is_empty(),
                Some(c) => l.category == *c || l.category.starts_with(&format!("{c}/")),
            })
            .cloned()
            .collect();
        if self.logos.is_empty() {
            ui.add_space(10.0);
            ui.label(
                RichText::new(texts::LOGOS_EMPTY)
                    .size(12.5)
                    .color(theme::TEXT_WEAK),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(dir.display().to_string())
                    .size(11.5)
                    .color(theme::TEXT_FAINT),
            );
            return action;
        }
        if shown.is_empty() {
            ui.label(
                RichText::new(texts::LOGOS_NONE_FOUND)
                    .size(12.5)
                    .color(theme::TEXT_WEAK),
            );
        }

        // The selected logo: what to do with it.
        let bottom = 40.0;
        let grid_h = (ui.available_height() - bottom).max(80.0);
        let mut wanted = Vec::new();
        egui::ScrollArea::vertical()
            .max_height(grid_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for l in &shown {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(TILE, TILE + 18.0), Sense::click());
                        if ui.is_rect_visible(rect) {
                            wanted.push(l.path.clone());
                            self.tile(ui, rect, &resp, l);
                        }
                        let resp = resp.on_hover_text(texts::logo_hint(
                            &l.name,
                            &l.category,
                            l.vector(),
                            can_place,
                        ));
                        if resp.clicked() {
                            self.selected = Some(l.path.clone());
                        }
                        if resp.double_clicked() && can_place {
                            action = LogoAction::Place(l.path.clone());
                        }
                        resp.context_menu(|ui| {
                            if ui
                                .add_enabled(can_place, egui::Button::new(texts::LOGO_PLACE))
                                .clicked()
                            {
                                action = LogoAction::Place(l.path.clone());
                                ui.close();
                            }
                            if ui.button(texts::LOGO_DELETE).clicked() {
                                action = LogoAction::Delete(l.path.clone());
                                ui.close();
                            }
                        });
                    }
                });
            });
        self.thumbnails(ui.ctx(), &wanted);

        ui.add_space(6.0);
        let selected = self
            .selected
            .as_ref()
            .and_then(|p| self.logos.iter().find(|l| &l.path == p));
        ui.horizontal(|ui| match selected {
            Some(l) if can_place => {
                if widgets::button(ui, Some(theme::icon::PLUS), texts::LOGO_PLACE, false)
                    .on_hover_text(texts::LOGO_PLACE_HINT)
                    .clicked()
                {
                    action = LogoAction::Place(l.path.clone());
                }
                ui.add(
                    egui::Label::new(RichText::new(&l.name).size(12.0).color(theme::TEXT_WEAK))
                        .truncate(),
                );
            }
            Some(_) => {
                ui.label(
                    RichText::new(texts::LOGO_NEEDS_LIVERY)
                        .size(12.0)
                        .color(theme::TEXT_WEAK),
                );
            }
            None => {
                ui.label(
                    RichText::new(texts::LOGOS_HOW)
                        .size(12.0)
                        .color(theme::TEXT_FAINT),
                );
            }
        });
        action
    }

    /// A logo: its thumbnail on a checkerboard (white and black logos both show), its name.
    fn tile(&self, ui: &egui::Ui, rect: Rect, resp: &egui::Response, l: &Logo) {
        let p = ui.painter();
        let selected = self.selected.as_ref() == Some(&l.path);
        let pic = Rect::from_min_size(rect.min, Vec2::splat(TILE));
        // Checkerboard.
        let n = 8;
        let cell = TILE / n as f32;
        for y in 0..n {
            for x in 0..n {
                let c = if (x + y) % 2 == 0 {
                    Color32::from_gray(70)
                } else {
                    Color32::from_gray(90)
                };
                p.rect_filled(
                    Rect::from_min_size(
                        pic.min + Vec2::new(x as f32 * cell, y as f32 * cell),
                        Vec2::splat(cell),
                    ),
                    0.0,
                    c,
                );
            }
        }
        match self.thumbs.get(&l.path) {
            Some(Some(tex)) => {
                let s = tex.size_vec2();
                let k = (TILE - 8.0) / s.x.max(s.y).max(1.0);
                let r = Rect::from_center_size(pic.center(), s * k);
                p.image(
                    tex.id(),
                    r,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            Some(None) => {
                p.text(
                    pic.center(),
                    Align2::CENTER_CENTER,
                    theme::icon::WARNING,
                    theme::icons(16.0),
                    theme::DANGER,
                );
            }
            None => {}
        }
        if l.vector() {
            widgets::paint_tag(
                p,
                Rect::from_min_size(pic.min + Vec2::new(3.0, 3.0), Vec2::new(28.0, 14.0)),
                "SVG",
                theme::ACCENT,
            );
        }
        let stroke = if selected {
            Stroke::new(2.0, theme::ACCENT)
        } else if resp.hovered() {
            Stroke::new(1.0, theme::TEXT_WEAK)
        } else {
            Stroke::new(1.0, theme::BORDER)
        };
        p.rect_stroke(pic, 4.0, stroke, egui::StrokeKind::Inside);
        let name = widgets::elided(p, &l.name, theme::body(11.5), theme::TEXT, TILE);
        p.galley(
            egui::pos2(rect.center().x - name.size().x / 2.0, pic.bottom() + 2.0),
            name,
            theme::TEXT,
        );
    }
}
