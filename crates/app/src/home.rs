//! Home screen: the user's liveries as cards, and the dialogs to create, rename, duplicate
//! and delete them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Vec2,
};
use lmueditor_core::game::{self, FoundLivery};
use lmueditor_core::library::{self, Entry};

use crate::templates_panel::{BrowserAction, TemplatesPanel};
use crate::{texts, theme, widgets};

const GAP: f32 = 16.0;
/// Width of a card's menu.
const MENU_W: f32 = 224.0;
/// Height of the text block under a card's thumbnail.
const CARD_TEXT_H: f32 = 80.0;

/// What the home screen asks the app to do.
pub enum HomeAction {
    None,
    /// Open the livery kept in this folder.
    Open(PathBuf),
    /// Open a livery just made from an image of the game, and cut that image into layers
    /// if `split`.
    Import {
        dir: PathBuf,
        split: bool,
    },
    /// Show the template browser (a template alone, without a livery).
    BrowseTemplates,
    /// Open the folders dialog.
    Settings,
    /// Write this livery in one file for a friend.
    Share(PathBuf),
    /// Add a livery a friend sent (its file chosen by the app).
    OpenShared,
}

enum Dialog {
    New {
        name: String,
        template: Option<PathBuf>,
        focus: bool,
    },
    Rename {
        dir: PathBuf,
        name: String,
        focus: bool,
    },
    Duplicate {
        dir: PathBuf,
        name: String,
        focus: bool,
    },
    Delete {
        dir: PathBuf,
        name: String,
    },
    Import(ImportForm),
}

/// The "import from the game" dialog.
struct ImportForm {
    /// The game's Liveries folder (`None`: not set).
    dir: Option<PathBuf>,
    found: Vec<FoundLivery>,
    chosen: Option<usize>,
    name: String,
    /// The name given with the chosen file: replaced when another file is chosen.
    auto_name: String,
    template: Option<PathBuf>,
    split: bool,
    focus: bool,
    /// The car recognised from the chosen file, under way or done.
    guess: Guess,
    /// The car chosen by recognition (not by the user): another file's recognition replaces it.
    guessed: Option<PathBuf>,
}

/// Recognising the car of the chosen file (`guess`): it says nothing of it itself.
#[derive(Default)]
enum Guess {
    #[default]
    None,
    /// For this file, in the background.
    Running(usize, std::sync::mpsc::Receiver<Option<PathBuf>>),
    /// For this file: the template found, if one stood out.
    Done(usize, Option<PathBuf>),
}

impl ImportForm {
    /// Starts recognising the car of the chosen file, once per file.
    fn guess(&mut self, ctx: &egui::Context, templates: Vec<PathBuf>) {
        let Some(i) = self.chosen else { return };
        if matches!(self.guess, Guess::Running(j, _) | Guess::Done(j, _) if j == i) {
            return;
        }
        let path = self.found[i].path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let found = lmueditor_core::livery::Livery::load(&path, 512)
                .ok()
                .and_then(|l| lmueditor_core::guess::guess(&l.image, &templates));
            if let Some((t, score)) = &found {
                tracing::info!(livery = %path.display(), template = %t.display(), score, "car recognised");
            }
            let _ = tx.send(found.map(|f| f.0));
            ctx.request_repaint();
        });
        self.guess = Guess::Running(i, rx);
    }

    /// Takes the car found: chosen for the user unless they chose another one.
    fn poll_guess(&mut self) {
        let Guess::Running(i, rx) = &self.guess else {
            return;
        };
        let Ok(found) = rx.try_recv() else { return };
        let i = *i;
        if self.template.is_none() || self.template == self.guessed {
            self.template = found.clone();
            self.guessed = found.clone();
        }
        self.guess = Guess::Done(i, found);
    }
}

/// Name offered for a livery found in the game's folder.
fn suggested_name(f: &FoundLivery) -> String {
    let stem = f
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if f.active {
        return texts::GAME_LIVERY_NAME.to_owned();
    }
    let is_skin = stem.eq_ignore_ascii_case(library::SKIN_STEM);
    match f.folder() {
        Some(folder) if is_skin && f.relative.starts_with(lmueditor_core::export::BACKUP_DIR) => {
            texts::old_livery_name(folder)
        }
        Some(folder) if is_skin => folder.to_owned(),
        _ => stem,
    }
}

/// What a dialog decided this frame.
enum Outcome {
    Open,
    Close,
    Create(String, PathBuf),
    Rename(PathBuf, String),
    Duplicate(PathBuf, String),
    Delete(PathBuf),
    Import(String, PathBuf, PathBuf, bool),
    Settings,
}

enum MenuChoice {
    Open,
    Rename,
    Duplicate,
    Share,
    Reveal,
    Delete,
}

struct Card {
    entry: Entry,
    /// "BMW M4 LMGT3 2025"
    car: String,
    /// "Modifiée le 30 nov. 2026"
    date: String,
    /// Lower-case text the search runs on.
    search: String,
    /// The thumbnail file and its date: a new date reloads the texture.
    thumbnail: Option<(PathBuf, SystemTime)>,
}

#[derive(Default)]
pub struct Home {
    root: PathBuf,
    cards: Vec<Card>,
    filter: String,
    /// Thumbnails, scaled to the size they are drawn at: (file date, pixels, texture).
    textures: HashMap<PathBuf, (SystemTime, u32, egui::TextureHandle)>,
    dialog: Option<Dialog>,
    /// The game's `UserData\Liveries` folder, set by the app.
    pub game_dir: Option<PathBuf>,
    /// A failed operation, for the app to show.
    pub error: Option<String>,
}

/// Opens a folder in the Explorer.
pub fn reveal(dir: &Path) {
    if let Err(e) = std::process::Command::new("explorer").arg(dir).spawn() {
        tracing::warn!(dir = %dir.display(), error = %e, "explorer not started");
    }
}

impl Home {
    /// Re-reads the library (at start, after a save, after the library folder changed).
    pub fn reload(&mut self, root: &Path) {
        self.root = root.to_path_buf();
        self.cards = library::list(root)
            .into_iter()
            .map(|entry| {
                let t = entry.project.template_entry();
                let car = std::iter::once(entry.project.car.clone())
                    .chain(t.tags)
                    .collect::<Vec<_>>()
                    .join(" ");
                let date = library::day_of(&entry.project.modified)
                    .map(|(y, m, d)| texts::modified_on(y, m, d))
                    .unwrap_or_default();
                let thumbnail = entry.thumbnail().and_then(|p| {
                    let stamp = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                    Some((p, stamp))
                });
                Card {
                    search: format!("{} {car}", entry.project.name).to_lowercase(),
                    car,
                    date,
                    thumbnail,
                    entry,
                }
            })
            .collect();
        let dirs: Vec<&PathBuf> = self.cards.iter().map(|c| &c.entry.dir).collect();
        self.textures.retain(|dir, _| dirs.contains(&dir));
    }

    pub fn new_livery(&mut self) {
        self.dialog = Some(Dialog::New {
            name: String::new(),
            template: None,
            focus: true,
        });
    }

    /// Opens the dialog that makes a livery from one found in the game's Liveries folder.
    pub fn import_from_game(&mut self) {
        let found = self
            .game_dir
            .as_deref()
            .map(game::found_liveries)
            .unwrap_or_default();
        let auto_name = found.first().map(suggested_name).unwrap_or_default();
        self.dialog = Some(Dialog::Import(ImportForm {
            dir: self.game_dir.clone(),
            chosen: (!found.is_empty()).then_some(0),
            found,
            name: auto_name.clone(),
            auto_name,
            template: None,
            split: true,
            focus: false,
            guess: Guess::None,
            guessed: None,
        }));
    }

    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> HomeAction {
        let mut action = HomeAction::None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let full = ui.available_width();
                let width = (full - 64.0).clamp(280.0, 1180.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(((full - width) / 2.0).max(0.0));
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.add_space(22.0);
                        self.header(ui, &mut action);
                        ui.add_space(20.0);
                        if self.cards.is_empty() {
                            self.empty_state(ui);
                        } else {
                            self.toolbar(ui);
                            ui.add_space(14.0);
                            self.grid(ui, width, &mut action);
                        }
                        ui.add_space(32.0);
                    });
                });
            });
        action
    }

    fn header(&mut self, ui: &mut egui::Ui, action: &mut HomeAction) {
        // A banner: the app's name on racing stripes of the accent.
        let (band, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
        let p = ui.painter_at(band);
        p.rect_filled(band, 8.0, theme::PANEL);
        for (k, alpha) in [(0.0, 235u8), (1.0, 150), (2.0, 80)] {
            let x = band.right() - 250.0 + k * 62.0;
            let stripe = vec![
                egui::pos2(x + 60.0, band.top()),
                egui::pos2(x + 100.0, band.top()),
                egui::pos2(x + 40.0, band.bottom()),
                egui::pos2(x, band.bottom()),
            ];
            p.add(egui::Shape::convex_polygon(
                stripe,
                theme::ACCENT.gamma_multiply(alpha as f32 / 255.0),
                Stroke::NONE,
            ));
        }
        theme::paint_logo(
            ui,
            Rect::from_center_size(band.left_center() + Vec2::new(48.0, 0.0), Vec2::splat(52.0)),
        );
        p.text(
            band.left_center() + Vec2::new(90.0, -11.0),
            egui::Align2::LEFT_CENTER,
            texts::APP_NAME,
            theme::semibold(24.0),
            theme::TEXT,
        );
        p.text(
            band.left_center() + Vec2::new(91.0, 16.0),
            egui::Align2::LEFT_CENTER,
            texts::HOME_TAGLINE,
            theme::body(12.5),
            theme::TEXT_WEAK,
        );
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(texts::MY_LIVERIES).font(theme::semibold(17.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, Some(theme::icon::PLUS), texts::NEW_LIVERY, true).clicked() {
                    self.new_livery();
                }
                if widgets::button(ui, Some(theme::icon::GAME), texts::IMPORT_FROM_GAME, false)
                    .on_hover_text(texts::IMPORT_FROM_GAME_HINT)
                    .clicked()
                {
                    self.import_from_game();
                }
                if widgets::button(ui, Some(theme::icon::OPEN_FILE), texts::OPEN_SHARED, false)
                    .on_hover_text(texts::OPEN_SHARED_HINT)
                    .clicked()
                {
                    *action = HomeAction::OpenShared;
                }
                if widgets::button(ui, Some(theme::icon::CAR), texts::BROWSE_TEMPLATES, false)
                    .on_hover_text(texts::BROWSE_TEMPLATES_HINT)
                    .clicked()
                {
                    *action = HomeAction::BrowseTemplates;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(widgets::icon(theme::icon::FOLDER, 12.0, theme::TEXT_FAINT));
            let path = ui.add(
                egui::Label::new(
                    RichText::new(self.root.display().to_string())
                        .size(12.0)
                        .color(theme::TEXT_FAINT),
                )
                .truncate()
                .sense(Sense::click()),
            );
            if path
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(texts::OPEN_LIBRARY_FOLDER)
                .clicked()
            {
                let _ = std::fs::create_dir_all(&self.root);
                reveal(&self.root);
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.allocate_ui(Vec2::new(320.0, 32.0), |ui| {
                widgets::search_field(ui, &mut self.filter, texts::SEARCH_LIVERY_HINT);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(texts::livery_count(self.cards.len()))
                        .size(12.5)
                        .color(theme::TEXT_FAINT),
                );
            });
        });
    }

    fn empty_state(&mut self, ui: &mut egui::Ui) {
        ui.add_space(70.0);
        ui.vertical_centered(|ui| {
            ui.label(widgets::icon(theme::icon::BRUSH, 34.0, theme::TEXT_FAINT));
            ui.add_space(10.0);
            ui.label(RichText::new(texts::NO_LIVERY).font(theme::semibold(15.0)));
            ui.add_space(2.0);
            ui.label(RichText::new(texts::NO_LIVERY_HELP).color(theme::TEXT_WEAK));
            ui.add_space(16.0);
            if widgets::button(ui, Some(theme::icon::PLUS), texts::NEW_LIVERY, true).clicked() {
                self.new_livery();
            }
        });
    }

    fn grid(&mut self, ui: &mut egui::Ui, width: f32, action: &mut HomeAction) {
        let needle = self.filter.trim().to_lowercase();
        let shown: Vec<usize> = (0..self.cards.len())
            .filter(|&i| needle.is_empty() || self.cards[i].search.contains(&needle))
            .collect();
        if shown.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(texts::NO_LIVERY_MATCH).color(theme::TEXT_FAINT));
            });
            return;
        }
        // The first cell creates a livery (not while searching).
        let extra = usize::from(needle.is_empty());
        let cols = (((width + GAP) / (208.0 + GAP)).floor() as usize).max(1);
        let card_w = ((width - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
        let card_h = card_w + CARD_TEXT_H;
        let rows = (shown.len() + extra).div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(
            Vec2::new(width, rows as f32 * (card_h + GAP) - GAP),
            Sense::hover(),
        );
        let cell = |i: usize| {
            let (col, row) = ((i % cols) as f32, (i / cols) as f32);
            Rect::from_min_size(
                area.min + Vec2::new(col * (card_w + GAP), row * (card_h + GAP)),
                Vec2::new(card_w, card_h),
            )
        };
        if extra == 1 && new_card(ui, cell(0)) {
            self.new_livery();
        }
        // Decode at most two thumbnails per frame: the screen appears at once, they follow.
        let mut budget = 2;
        // Pixels a thumbnail covers on screen (by steps, so a resize does not reload each frame).
        let px = ((card_w * ui.ctx().pixels_per_point() / 16.0).ceil() as u32 * 16).clamp(64, 512);
        let mut choice = None;
        for (n, &i) in shown.iter().enumerate() {
            let rect = cell(n + extra);
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let texture = self.texture(ui.ctx(), i, px, &mut budget);
            if let Some(c) = card(ui, rect, &self.cards[i], texture.as_ref()) {
                choice = Some((i, c));
            }
        }
        if let Some((i, c)) = choice {
            let (dir, name) = (
                self.cards[i].entry.dir.clone(),
                self.cards[i].entry.project.name.clone(),
            );
            match c {
                MenuChoice::Open => *action = HomeAction::Open(dir),
                MenuChoice::Reveal => reveal(&dir),
                MenuChoice::Share => *action = HomeAction::Share(dir),
                MenuChoice::Rename => {
                    self.dialog = Some(Dialog::Rename {
                        dir,
                        name,
                        focus: true,
                    });
                }
                MenuChoice::Duplicate => {
                    self.dialog = Some(Dialog::Duplicate {
                        dir,
                        name: texts::copy_name(&name),
                        focus: true,
                    });
                }
                MenuChoice::Delete => self.dialog = Some(Dialog::Delete { dir, name }),
            }
        }
    }

    /// Texture of a card's thumbnail, loaded on first use and again when the file changes.
    fn texture(
        &mut self,
        ctx: &egui::Context,
        card: usize,
        px: u32,
        budget: &mut u32,
    ) -> Option<egui::TextureHandle> {
        let card = &self.cards[card];
        let (path, stamp) = card.thumbnail.as_ref()?;
        let cached = self.textures.get(&card.entry.dir);
        if let Some((s, size, t)) = cached
            && s == stamp
            && *size == px
        {
            return Some(t.clone());
        }
        if *budget == 0 {
            ctx.request_repaint();
            // Meanwhile, the texture of another size is better than nothing.
            return cached.filter(|c| c.0 == *stamp).map(|c| c.2.clone());
        }
        *budget -= 1;
        let img = match image::open(path) {
            Ok(i) => i.into_rgba8(),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "thumbnail not read");
                return None;
            }
        };
        // Scaled here, with a proper filter: the GPU alone would alias it.
        let img = image::imageops::resize(&img, px, px, image::imageops::FilterType::Triangle);
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        );
        let texture = ctx.load_texture(
            format!("thumb:{}", card.entry.dir.display()),
            color,
            egui::TextureOptions::LINEAR,
        );
        self.textures
            .insert(card.entry.dir.clone(), (*stamp, px, texture.clone()));
        Some(texture)
    }

    /// The open dialog, if any. Needs the template list for "Nouvelle livrée".
    pub fn dialogs(&mut self, ctx: &egui::Context, templates: &mut TemplatesPanel) -> HomeAction {
        let Some(mut dialog) = self.dialog.take() else {
            return HomeAction::None;
        };
        let list_h = (ctx.content_rect().height() - 330.0).clamp(180.0, 420.0);
        let modal = egui::Modal::new(egui::Id::unique("home-dialog"))
            .frame(theme::popup_frame().inner_margin(egui::Margin::same(20)))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| match &mut dialog {
                Dialog::New {
                    name,
                    template,
                    focus,
                } => new_dialog(ui, name, template, focus, templates, list_h),
                Dialog::Rename { dir, name, focus } => {
                    match name_dialog(ui, texts::RENAME_TITLE, texts::RENAME, name, focus) {
                        Some(true) => Outcome::Rename(dir.clone(), name.clone()),
                        Some(false) => Outcome::Close,
                        None => Outcome::Open,
                    }
                }
                Dialog::Duplicate { dir, name, focus } => {
                    match name_dialog(ui, texts::DUPLICATE_TITLE, texts::DUPLICATE, name, focus) {
                        Some(true) => Outcome::Duplicate(dir.clone(), name.clone()),
                        Some(false) => Outcome::Close,
                        None => Outcome::Open,
                    }
                }
                Dialog::Delete { dir, name } => match delete_dialog(ui, name) {
                    Some(true) => Outcome::Delete(dir.clone()),
                    Some(false) => Outcome::Close,
                    None => Outcome::Open,
                },
                Dialog::Import(form) => import_dialog(ui, form, templates, list_h),
            });
        let outcome = if modal.should_close() {
            Outcome::Close
        } else {
            modal.inner
        };
        let root = self.root.clone();
        let mut action = HomeAction::None;
        let result = match outcome {
            Outcome::Open => {
                self.dialog = Some(dialog);
                return action;
            }
            Outcome::Close => Ok(()),
            Outcome::Settings => {
                action = HomeAction::Settings;
                Ok(())
            }
            Outcome::Create(name, template) => {
                library::create(&root, &name, &template).map(|entry| {
                    tracing::info!(dir = %entry.dir.display(), "livery created");
                    action = HomeAction::Open(entry.dir);
                })
            }
            Outcome::Rename(dir, name) => library::rename(&dir, &name).map(|_| ()),
            Outcome::Duplicate(dir, name) => library::duplicate(&dir, &name).map(|_| ()),
            Outcome::Delete(dir) => delete(&root, &dir),
            Outcome::Import(name, template, image, split) => {
                library::create_from_image(&root, &name, &template, &image).map(|entry| {
                    tracing::info!(dir = %entry.dir.display(), image = %image.display(), "livery imported from the game");
                    action = HomeAction::Import {
                        dir: entry.dir,
                        split,
                    };
                })
            }
        };
        if let Err(e) = result {
            tracing::warn!(error = %e, "library operation failed");
            self.error = Some(texts::library_error(&e.to_string()));
        }
        self.reload(&root);
        action
    }
}

/// Moves a livery folder to the recycle bin. Refuses anything that is not a livery of the
/// library.
fn delete(root: &Path, dir: &Path) -> Result<(), library::LibraryError> {
    if !dir.starts_with(root) || dir == root || !dir.join(library::PROJECT_FILE).is_file() {
        return Err(library::LibraryError::NotAProject(dir.to_path_buf()));
    }
    #[cfg(not(test))]
    trash::delete(dir).map_err(|e| library::LibraryError::Io(std::io::Error::other(e)))?;
    // Tests work in a temporary folder: nothing to keep in the recycle bin.
    #[cfg(test)]
    std::fs::remove_dir_all(dir)?;
    tracing::info!(dir = %dir.display(), "livery moved to the recycle bin");
    Ok(())
}

fn card_frame(painter: &egui::Painter, rect: Rect, hovered: bool) {
    painter.rect(
        rect,
        CornerRadius::same(8),
        theme::PANEL,
        Stroke::new(
            1.0,
            if hovered {
                theme::ACCENT.gamma_multiply(0.7)
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
}

/// The "Nouvelle livrée" cell. Returns true when clicked.
fn new_card(ui: &mut egui::Ui, rect: Rect) -> bool {
    let resp = ui
        .interact(rect, egui::Id::unique("new-livery-card"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, texts::NEW_LIVERY));
    let p = ui.painter_at(rect);
    let hovered = resp.hovered();
    p.rect(
        rect,
        CornerRadius::same(8),
        if hovered {
            theme::PANEL
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(
            1.0,
            if hovered {
                theme::ACCENT.gamma_multiply(0.7)
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
    let fg = if hovered {
        theme::ACCENT
    } else {
        theme::TEXT_WEAK
    };
    let c = rect.center();
    p.circle_filled(c - Vec2::new(0.0, 14.0), 22.0, theme::SURFACE);
    p.text(
        c - Vec2::new(0.0, 14.0),
        Align2::CENTER_CENTER,
        theme::icon::PLUS,
        theme::icons(18.0),
        fg,
    );
    p.text(
        c + Vec2::new(0.0, 26.0),
        Align2::CENTER_CENTER,
        texts::NEW_LIVERY,
        theme::semibold(13.0),
        if hovered {
            theme::TEXT
        } else {
            theme::TEXT_WEAK
        },
    );
    resp.clicked()
}

/// A livery card: thumbnail, name, car and date, with its menu ("…" or right click).
fn card(
    ui: &mut egui::Ui,
    rect: Rect,
    card: &Card,
    texture: Option<&egui::TextureHandle>,
) -> Option<MenuChoice> {
    let key = card.entry.dir.display().to_string();
    let resp = ui
        .interact(
            rect,
            egui::Id::unique(("livery-card", &key)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let more_rect = Rect::from_min_size(
        egui::pos2(rect.right() - 38.0, rect.top() + 8.0),
        Vec2::splat(30.0),
    );
    let more = ui.interact(
        more_rect,
        egui::Id::unique(("livery-card-more", &key)),
        Sense::click(),
    );
    let name = &card.entry.project.name;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    more.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, texts::card_actions(name))
    });
    let menu_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more))
        || resp.context_menu_opened();
    let hovered = resp.hovered() || more.hovered() || menu_open;

    let p = ui.painter_at(rect);
    card_frame(&p, rect, hovered);
    let thumb = Rect::from_min_size(rect.min, Vec2::splat(rect.width())).shrink(1.0);
    let top = CornerRadius {
        nw: 7,
        ne: 7,
        sw: 0,
        se: 0,
    };
    p.rect_filled(thumb, top, theme::WELL);
    match texture {
        Some(t) => egui::Image::from_texture(t)
            .corner_radius(top)
            .paint_at(ui, thumb),
        None => {
            p.text(
                thumb.center(),
                Align2::CENTER_CENTER,
                theme::icon::CAR,
                theme::icons(36.0),
                theme::BORDER,
            );
        }
    }
    p.hline(
        rect.x_range().shrink(1.0),
        thumb.bottom(),
        Stroke::new(1.0, theme::BORDER),
    );
    let text_w = rect.width() - 24.0;
    let name = widgets::elided(
        &p,
        &card.entry.project.name,
        theme::semibold(13.5),
        theme::TEXT,
        text_w,
    );
    p.galley(
        egui::pos2(rect.left() + 12.0, thumb.bottom() + 11.0),
        name,
        theme::TEXT,
    );
    let car = widgets::elided(&p, &card.car, theme::body(12.0), theme::TEXT_WEAK, text_w);
    p.galley(
        egui::pos2(rect.left() + 12.0, thumb.bottom() + 32.0),
        car,
        theme::TEXT_WEAK,
    );
    let date = widgets::elided(&p, &card.date, theme::body(11.5), theme::TEXT_FAINT, text_w);
    p.galley(
        egui::pos2(rect.left() + 12.0, thumb.bottom() + 52.0),
        date,
        theme::TEXT_FAINT,
    );

    if hovered {
        p.rect_filled(
            more_rect,
            CornerRadius::same(theme::RADIUS),
            if more.hovered() || menu_open {
                theme::SURFACE_HI
            } else {
                theme::PANEL.gamma_multiply(0.92)
            },
        );
        p.text(
            more_rect.center(),
            Align2::CENTER_CENTER,
            theme::icon::MORE,
            theme::icons(15.0),
            theme::TEXT,
        );
    }

    let mut choice = None;
    egui::Popup::menu(&more).show(|ui| choice = menu(ui));
    if choice.is_none() {
        egui::Popup::context_menu(&resp).show(|ui| choice = menu(ui));
    }
    if choice.is_none() && resp.clicked() {
        choice = Some(MenuChoice::Open);
    }
    choice
}

fn menu(ui: &mut egui::Ui) -> Option<MenuChoice> {
    // As wide as its items: the separator would otherwise stretch the popup.
    ui.set_width(MENU_W);
    ui.spacing_mut().item_spacing.y = 1.0;
    let mut choice = None;
    let mut item = |ui: &mut egui::Ui, icon: char, label: &str, danger: bool, c: MenuChoice| {
        if menu_item(ui, icon, label, danger) {
            choice = Some(c);
            ui.close();
        }
    };
    item(
        ui,
        theme::icon::OPEN_FILE,
        texts::OPEN,
        false,
        MenuChoice::Open,
    );
    item(
        ui,
        theme::icon::RENAME,
        texts::RENAME,
        false,
        MenuChoice::Rename,
    );
    item(
        ui,
        theme::icon::COPY,
        texts::DUPLICATE,
        false,
        MenuChoice::Duplicate,
    );
    item(
        ui,
        theme::icon::SEND,
        texts::SHARE,
        false,
        MenuChoice::Share,
    );
    item(
        ui,
        theme::icon::FOLDER_OPEN,
        texts::SHOW_IN_EXPLORER,
        false,
        MenuChoice::Reveal,
    );
    ui.add_space(3.0);
    widgets::separator(ui);
    ui.add_space(3.0);
    item(
        ui,
        theme::icon::DELETE,
        texts::DELETE,
        true,
        MenuChoice::Delete,
    );
    choice
}

fn menu_item(ui: &mut egui::Ui, icon: char, label: &str, danger: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(MENU_W, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    let fg = if danger { theme::DANGER } else { theme::TEXT };
    ui.painter().text(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(14.0),
        if danger {
            theme::DANGER
        } else {
            theme::TEXT_WEAK
        },
    );
    ui.painter().text(
        egui::pos2(rect.left() + 38.0, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        label,
        theme::body(13.0),
        fg,
    );
    resp.clicked()
}

fn dialog_title(ui: &mut egui::Ui, title: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::semibold(16.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::icon_button(ui, theme::icon::CLOSE, texts::CLOSE).clicked() {
                close = true;
            }
        });
    });
    ui.add_space(10.0);
    close
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::semibold(13.0)));
    ui.add_space(2.0);
}

/// Name field, focused when the dialog opens.
fn name_field(ui: &mut egui::Ui, name: &mut String, focus: &mut bool) -> egui::Response {
    let resp = ui.add(
        egui::TextEdit::singleline(name)
            .hint_text(RichText::new(texts::LIVERY_NAME_HINT).color(theme::TEXT_FAINT))
            .margin(egui::Margin::symmetric(8, 6))
            .desired_width(f32::INFINITY),
    );
    if std::mem::take(focus) {
        resp.request_focus();
    }
    resp
}

/// Footer "Annuler / <confirm>". Some(true): confirmed, Some(false): cancelled.
fn footer(ui: &mut egui::Ui, confirm: &str, enabled: bool, danger: bool) -> Option<bool> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                let clicked = if danger {
                    widgets::danger_button(ui, Some(theme::icon::DELETE), confirm).clicked()
                } else {
                    widgets::button(ui, None, confirm, true).clicked()
                };
                if clicked {
                    out = Some(true);
                }
            });
            if widgets::button(ui, None, texts::CANCEL, false).clicked() {
                out = Some(false);
            }
        });
    });
    out
}

fn new_dialog(
    ui: &mut egui::Ui,
    name: &mut String,
    template: &mut Option<PathBuf>,
    focus: &mut bool,
    templates: &mut TemplatesPanel,
    list_h: f32,
) -> Outcome {
    ui.set_width(600.0);
    if dialog_title(ui, texts::NEW_LIVERY) {
        return Outcome::Close;
    }
    field_label(ui, texts::LIVERY_NAME);
    let field = name_field(ui, name, focus);
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(14.0);
    field_label(ui, texts::LIVERY_CAR);
    let mut outcome = Outcome::Open;
    ui.allocate_ui(Vec2::new(600.0, list_h), |ui| {
        ui.set_height(list_h);
        match templates.list(ui, template.as_deref(), false) {
            BrowserAction::Open(path) => *template = Some(path),
            BrowserAction::Settings => outcome = Outcome::Settings,
            BrowserAction::None | BrowserAction::BrowseFile => {}
        }
    });
    ui.add_space(8.0);
    widgets::separator(ui);
    ui.add_space(12.0);
    let valid = !name.trim().is_empty() && template.is_some();
    match footer(ui, texts::CREATE, valid, false) {
        Some(true) => {}
        Some(false) => return Outcome::Close,
        None if enter && valid => {}
        None => return outcome,
    }
    match template {
        Some(t) => Outcome::Create(name.trim().to_owned(), t.clone()),
        None => outcome,
    }
}

fn import_dialog(
    ui: &mut egui::Ui,
    form: &mut ImportForm,
    templates: &mut TemplatesPanel,
    list_h: f32,
) -> Outcome {
    ui.set_width(600.0);
    if dialog_title(ui, texts::IMPORT_TITLE) {
        return Outcome::Close;
    }
    let mut outcome = Outcome::Open;
    let Some(dir) = &form.dir else {
        ui.label(RichText::new(texts::IMPORT_NO_FOLDER).color(theme::TEXT_WEAK));
        ui.add_space(12.0);
        if widgets::button(ui, Some(theme::icon::FOLDER), texts::SETTINGS_TITLE, true).clicked() {
            outcome = Outcome::Settings;
        }
        ui.add_space(12.0);
        return match footer(ui, texts::IMPORT, false, false) {
            Some(false) => Outcome::Close,
            _ => outcome,
        };
    };
    field_label(ui, texts::IMPORT_FILE);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(widgets::icon(theme::icon::FOLDER, 12.0, theme::TEXT_FAINT));
        ui.add(
            egui::Label::new(
                RichText::new(dir.display().to_string())
                    .size(12.0)
                    .color(theme::TEXT_FAINT),
            )
            .truncate(),
        );
    });
    ui.add_space(4.0);
    if form.found.is_empty() {
        ui.label(RichText::new(texts::IMPORT_NONE).color(theme::TEXT_WEAK));
    } else {
        egui::ScrollArea::vertical()
            .id_salt("found-liveries")
            .max_height(132.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, f) in form.found.iter().enumerate() {
                    let mut details = Vec::new();
                    if let Some((y, m, d)) = f.day() {
                        details.push(texts::short_date(y, m, d));
                    }
                    if f.active {
                        details.push(texts::ACTIVE_IN_GAME.to_owned());
                    }
                    if f.region.is_some() {
                        details.push(texts::WITH_REGION.to_owned());
                    }
                    let (rect, resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            form.chosen == Some(i),
                            &f.relative,
                        )
                    });
                    widgets::row_background(
                        ui.painter(),
                        rect,
                        form.chosen == Some(i),
                        resp.hovered(),
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 10.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &f.relative,
                        theme::body(13.0),
                        theme::TEXT,
                    );
                    ui.painter().text(
                        egui::pos2(rect.right() - 10.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        details.join(" · "),
                        theme::body(11.5),
                        theme::TEXT_FAINT,
                    );
                    if resp.clicked() {
                        form.chosen = Some(i);
                        let suggested = suggested_name(f);
                        if form.name.trim().is_empty() || form.name == form.auto_name {
                            form.name = suggested.clone();
                        }
                        form.auto_name = suggested;
                    }
                }
            });
    }
    ui.add_space(12.0);
    field_label(ui, texts::LIVERY_NAME);
    let field = name_field(ui, &mut form.name, &mut form.focus);
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(12.0);
    field_label(ui, texts::LIVERY_CAR);
    form.guess(ui.ctx(), templates.paths());
    form.poll_guess();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let faint = |t: &str| RichText::new(t).size(12.0).color(theme::TEXT_FAINT);
        match &form.guess {
            Guess::Running(..) => {
                // (No spinner: the dialog repaints when the answer comes, not every frame.)
                ui.label(widgets::icon(theme::icon::SEARCH, 12.0, theme::TEXT_FAINT));
                ui.label(faint(texts::IMPORT_CAR_GUESSING));
            }
            Guess::Done(_, Some(t)) if form.template.as_ref() == Some(t) => {
                let (name, tags) = TemplatesPanel::describe(t);
                let car = std::iter::once(name)
                    .chain(tags)
                    .collect::<Vec<_>>()
                    .join(" ");
                ui.label(widgets::icon(theme::icon::CHECK, 12.0, theme::OK));
                ui.label(faint(&texts::import_car_guessed(&car)));
            }
            _ => {
                ui.label(faint(texts::IMPORT_CAR_HELP));
            }
        }
    });
    ui.add_space(4.0);
    let cars_h = (list_h - 170.0).max(150.0);
    ui.allocate_ui(Vec2::new(600.0, cars_h), |ui| {
        ui.set_height(cars_h);
        match templates.list(ui, form.template.as_deref(), false) {
            BrowserAction::Open(path) => form.template = Some(path),
            BrowserAction::Settings => outcome = Outcome::Settings,
            BrowserAction::None | BrowserAction::BrowseFile => {}
        }
    });
    ui.add_space(8.0);
    ui.checkbox(&mut form.split, texts::IMPORT_SPLIT);
    ui.add_space(8.0);
    widgets::separator(ui);
    ui.add_space(12.0);
    let chosen = form.chosen.and_then(|i| form.found.get(i));
    let valid = chosen.is_some() && !form.name.trim().is_empty() && form.template.is_some();
    match footer(ui, texts::IMPORT, valid, false) {
        Some(true) => {}
        Some(false) => return Outcome::Close,
        None if enter && valid => {}
        None => return outcome,
    }
    match (chosen, &form.template) {
        (Some(f), Some(t)) => Outcome::Import(
            form.name.trim().to_owned(),
            t.clone(),
            f.path.clone(),
            form.split,
        ),
        _ => outcome,
    }
}

fn name_dialog(
    ui: &mut egui::Ui,
    title: &str,
    confirm: &str,
    name: &mut String,
    focus: &mut bool,
) -> Option<bool> {
    ui.set_width(420.0);
    if dialog_title(ui, title) {
        return Some(false);
    }
    field_label(ui, texts::LIVERY_NAME);
    let field = name_field(ui, name, focus);
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(16.0);
    let valid = !name.trim().is_empty();
    footer(ui, confirm, valid, false).or((enter && valid).then_some(true))
}

fn delete_dialog(ui: &mut egui::Ui, name: &str) -> Option<bool> {
    ui.set_width(420.0);
    if dialog_title(ui, texts::DELETE_TITLE) {
        return Some(false);
    }
    ui.label(RichText::new(texts::delete_question(name)).color(theme::TEXT_WEAK));
    ui.add_space(16.0);
    footer(ui, texts::DELETE, true, true)
}

/// The home screen driven without a window: clicks and keys go through the accessibility
/// tree, as a user would reach the widgets. Set `LMUEDITOR_UI_SHOTS=<folder>` to also save
/// a picture of each step (needs a GPU).
#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const BMW: &str = "Template_GT3_BMWM4LMGT3_2025.psd";

    struct Screen {
        home: Home,
        templates: TemplatesPanel,
        lib: PathBuf,
        /// Liveries the screen asked to open.
        opened: Vec<PathBuf>,
        /// Liveries imported from the game, and whether to split them.
        imported: Vec<(PathBuf, bool)>,
        /// Liveries to send to a friend.
        shared: Vec<PathBuf>,
        /// Times "open a livery received" was asked.
        open_shared: usize,
    }

    /// A library with these liveries (all on the BMW) and a templates folder of two cars.
    fn screen(tag: &str, liveries: &[&str]) -> Screen {
        let root =
            std::env::temp_dir().join(format!("lmueditor-home-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let templates_dir = root.join("templates");
        std::fs::create_dir_all(&templates_dir).unwrap();
        for file in [BMW, "Template_GT3_CorvetteZ06LMGT3.psd"] {
            std::fs::write(templates_dir.join(file), b"psd").unwrap();
        }
        let lib = root.join("lib");
        for name in liveries {
            library::create(&lib, name, &templates_dir.join(BMW)).unwrap();
        }
        let mut home = Home::default();
        home.reload(&lib);
        let mut templates = TemplatesPanel::default();
        templates.reload(Some(&templates_dir));
        Screen {
            home,
            templates,
            lib,
            opened: Vec::new(),
            imported: Vec::new(),
            shared: Vec::new(),
            open_shared: 0,
        }
    }

    fn harness(screen: Screen) -> Harness<'static, Screen> {
        let mut builder = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .allow_missing_glyphs()
            .with_context_setup(theme::apply);
        if std::env::var_os("LMUEDITOR_UI_SHOTS").is_some() {
            builder = builder.wgpu();
        }
        builder.build_ui_state(
            |ui, s: &mut Screen| {
                egui::Frame::new().fill(theme::BG).show(ui, |ui| {
                    let on_screen = s.home.ui(ui);
                    let in_dialog = s.home.dialogs(ui.ctx(), &mut s.templates);
                    for action in [on_screen, in_dialog] {
                        match action {
                            HomeAction::Open(dir) => s.opened.push(dir),
                            HomeAction::Import { dir, split } => s.imported.push((dir, split)),
                            HomeAction::Share(dir) => s.shared.push(dir),
                            HomeAction::OpenShared => s.open_shared += 1,
                            _ => {}
                        }
                    }
                });
            },
            screen,
        )
    }

    fn shot(harness: &mut Harness<'static, Screen>, name: &str) {
        if let Some(dir) = std::env::var_os("LMUEDITOR_UI_SHOTS") {
            let image = harness.render().expect("a rendered frame");
            image
                .save(Path::new(&dir).join(format!("{name}.png")))
                .unwrap();
        }
    }

    fn button<'a>(harness: &'a Harness<'static, Screen>, label: &'a str) -> egui_kittest::Node<'a> {
        harness.get_by_role_and_label(egui::Role::Button, label)
    }

    /// Opens the "…" menu of a card and picks an item.
    fn card_menu(harness: &mut Harness<'static, Screen>, card: &str, item: &str) {
        let actions = texts::card_actions(card);
        button(harness, &actions).click();
        harness.run();
        button(harness, item).click();
        harness.run();
    }

    /// Replaces the text of the focused field.
    fn retype(harness: &mut Harness<'static, Screen>, text: &str) {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        harness.event(egui::Event::Text(text.to_owned()));
        harness.run();
    }

    #[test]
    fn card_menu_renames_duplicates_and_deletes() {
        let mut h = harness(screen("menu", &["Raccoon", "Essai"]));
        h.run();
        shot(&mut h, "home");
        let car = h.state().lib.join("BMW M4 LMGT3");
        assert!(car.join("Essai").is_dir());

        // Rename: the dialog opens on the current name, Enter confirms.
        let actions = texts::card_actions("Essai");
        button(&h, &actions).click();
        h.run();
        shot(&mut h, "home_menu");
        button(&h, texts::RENAME).click();
        h.run();
        shot(&mut h, "home_rename");
        retype(&mut h, "Deuxième");
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(car.join("Deuxième").is_dir() && !car.join("Essai").exists());
        button(&h, "Deuxième");
        assert!(
            h.query_by_role_and_label(egui::Role::Button, "Essai")
                .is_none()
        );

        // Duplicate: a copy next to the original, under the proposed name.
        card_menu(&mut h, "Raccoon", texts::DUPLICATE);
        shot(&mut h, "home_duplicate");
        button(&h, texts::DUPLICATE).click();
        h.run();
        let copy = texts::copy_name("Raccoon");
        assert!(car.join(&copy).join(library::PROJECT_FILE).is_file());
        assert!(car.join("Raccoon").is_dir());
        button(&h, &copy);

        // Delete: asks first; "Annuler" keeps the livery, "Supprimer" removes its folder.
        card_menu(&mut h, &copy, texts::DELETE);
        shot(&mut h, "home_delete");
        button(&h, texts::CANCEL).click();
        h.run();
        assert!(car.join(&copy).is_dir());
        card_menu(&mut h, &copy, texts::DELETE);
        button(&h, texts::DELETE).click();
        h.run();
        assert!(!car.join(&copy).exists());
        assert_eq!(library::list(&h.state().lib).len(), 2);
        assert!(h.state().home.error.is_none());

        // A click on a card opens it.
        button(&h, "Raccoon").click();
        h.run();
        assert_eq!(h.state().opened, [car.join("Raccoon")]);
        std::fs::remove_dir_all(h.state().lib.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_livery_is_sent_to_a_friend_and_opened_by_them() {
        let mut h = harness(screen("share", &["Raccoon"]));
        h.run();
        card_menu(&mut h, "Raccoon", texts::SHARE);
        let dir = h.state().lib.join("BMW M4 LMGT3").join("Raccoon");
        assert_eq!(h.state().shared, std::slice::from_ref(&dir));
        button(&h, texts::OPEN_SHARED).click();
        h.run();
        assert_eq!(h.state().open_shared, 1);

        // What the app then does with the file the user chose: the friend's library gets it.
        let out = h.state().lib.parent().unwrap().join("Raccoon.zip");
        lmueditor_core::share::export(&dir, &out).unwrap();
        let friend = h.state().lib.parent().unwrap().join("ami");
        let got = lmueditor_core::share::import(&friend, &out, None).unwrap();
        assert_eq!(got.project.name, "Raccoon");
        h.state_mut().home.reload(&friend);
        h.run();
        button(&h, "Raccoon");
        std::fs::remove_dir_all(h.state().lib.parent().unwrap()).unwrap();
    }

    #[test]
    fn new_livery_needs_a_name_and_a_car() {
        let mut h = harness(screen("new", &[]));
        h.run();
        shot(&mut h, "home_empty");
        h.get_all_by_role_and_label(egui::Role::Button, texts::NEW_LIVERY)
            .next()
            .unwrap()
            .click();
        h.run();
        // The name field has the focus; nothing is created without a car.
        h.event(egui::Event::Text("Ma livrée".to_owned()));
        h.run();
        button(&h, texts::CREATE).click();
        h.run();
        assert!(h.state().opened.is_empty());
        button(&h, "BMW M4 LMGT3 2025").click();
        h.run();
        shot(&mut h, "home_new");
        button(&h, texts::CREATE).click();
        h.run();
        let dir = h.state().lib.join("BMW M4 LMGT3").join("Ma livrée");
        assert_eq!(h.state().opened, std::slice::from_ref(&dir));
        let entry = library::load(&dir).unwrap();
        assert_eq!(entry.project.name, "Ma livrée");
        assert_eq!(entry.project.template.file, BMW);
        std::fs::remove_dir_all(h.state().lib.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_livery_of_the_game_is_imported() {
        let mut screen = screen("import", &[]);
        let game = screen.lib.parent().unwrap().join("Liveries");
        let old = game.join("ancienne_livree").join("2026-11-01 10-00-00");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(game.join("customskin.tga"), b"skin").unwrap();
        std::fs::write(game.join("customskin_region.tga"), b"region").unwrap();
        std::fs::write(old.join("customskin.tga"), b"old skin").unwrap();
        screen.home.game_dir = Some(game.clone());
        let mut h = harness(screen);
        h.run();
        button(&h, texts::IMPORT_FROM_GAME).click();
        h.run();
        shot(&mut h, "home_import");
        // The active livery is chosen and named; a car is still needed.
        button(&h, "customskin.tga");
        button(&h, texts::IMPORT).click();
        h.run();
        assert!(h.state().imported.is_empty());
        // Another file: the name follows it.
        button(&h, "ancienne_livree/2026-11-01 10-00-00/customskin.tga").click();
        h.run();
        button(&h, "BMW M4 LMGT3 2025").click();
        h.run();
        button(&h, texts::IMPORT).click();
        h.run();
        let name = texts::old_livery_name("2026-11-01 10-00-00");
        let dir = h.state().lib.join("BMW M4 LMGT3").join(&name);
        assert_eq!(h.state().imported, [(dir.clone(), true)]);
        let entry = library::load(&dir).unwrap();
        assert_eq!(entry.project.name, name);
        assert_eq!(entry.project.livery.as_deref(), Some("sources/base.tga"));
        assert_eq!(
            std::fs::read(dir.join("sources/base.tga")).unwrap(),
            b"old skin"
        );

        // The active one, with its region map, without splitting it.
        button(&h, texts::IMPORT_FROM_GAME).click();
        h.run();
        button(&h, "BMW M4 LMGT3 2025").click();
        h.run();
        h.get_by_label(texts::IMPORT_SPLIT).click();
        h.run();
        button(&h, texts::IMPORT).click();
        h.run();
        let dir = h
            .state()
            .lib
            .join("BMW M4 LMGT3")
            .join(texts::GAME_LIVERY_NAME);
        assert_eq!(h.state().imported[1], (dir.clone(), false));
        assert_eq!(
            std::fs::read(dir.join("sources/base_region.tga")).unwrap(),
            b"region"
        );
        // The game's files are untouched.
        assert_eq!(std::fs::read(game.join("customskin.tga")).unwrap(), b"skin");
        std::fs::remove_dir_all(h.state().lib.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_recognised_car_is_chosen_unless_the_user_chose_one() {
        let found = |n: &str| FoundLivery {
            path: PathBuf::from(n),
            region: None,
            relative: n.to_owned(),
            modified: None,
            active: false,
        };
        let mut form = ImportForm {
            dir: None,
            found: vec![found("a.tga"), found("b.tga")],
            chosen: Some(0),
            name: String::new(),
            auto_name: String::new(),
            template: None,
            split: true,
            focus: false,
            guess: Guess::None,
            guessed: None,
        };
        let answer = |form: &mut ImportForm, i: usize, t: Option<&str>| {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(t.map(PathBuf::from)).unwrap();
            form.guess = Guess::Running(i, rx);
            form.poll_guess();
        };
        answer(&mut form, 0, Some("bmw.psd"));
        assert_eq!(form.template, Some(PathBuf::from("bmw.psd")));
        // Another file, another car: the recognised one follows.
        answer(&mut form, 1, Some("corvette.psd"));
        assert_eq!(form.template, Some(PathBuf::from("corvette.psd")));
        // Not recognised: no car left chosen for the user.
        answer(&mut form, 0, None);
        assert_eq!(form.template, None);
        // Chosen by the user: kept.
        form.template = Some(PathBuf::from("mustang.psd"));
        answer(&mut form, 1, Some("corvette.psd"));
        assert_eq!(form.template, Some(PathBuf::from("mustang.psd")));
        assert!(matches!(form.guess, Guess::Done(1, Some(_))));
    }

    #[test]
    fn import_without_the_game_folder_points_to_the_settings() {
        let mut h = harness(screen("import-none", &[]));
        h.run();
        button(&h, texts::IMPORT_FROM_GAME).click();
        h.run();
        h.get_by_label(texts::IMPORT_NO_FOLDER);
        button(&h, texts::SETTINGS_TITLE);
        std::fs::remove_dir_all(h.state().lib.parent().unwrap()).unwrap();
    }

    #[test]
    fn search_filters_the_cards() {
        let mut h = harness(screen("search", &["Raccoon", "Essai"]));
        h.run();
        h.get_by_role(egui::Role::TextInput).click();
        h.run();
        h.event(egui::Event::Text("rac".to_owned()));
        h.run();
        button(&h, "Raccoon");
        assert!(
            h.query_by_role_and_label(egui::Role::Button, "Essai")
                .is_none()
        );
        // No "Nouvelle livrée" cell while searching: only the header button is left.
        assert_eq!(
            h.query_all_by_role_and_label(egui::Role::Button, texts::NEW_LIVERY)
                .count(),
            1
        );
        std::fs::remove_dir_all(h.state().lib.parent().unwrap()).unwrap();
    }

    #[test]
    fn delete_refuses_what_is_not_a_livery_of_the_library() {
        let s = screen("guard", &["Raccoon"]);
        let car = s.lib.join("BMW M4 LMGT3");
        assert!(delete(&s.lib, &s.lib).is_err());
        assert!(delete(&s.lib, &car).is_err());
        assert!(delete(&s.lib, s.lib.parent().unwrap()).is_err());
        assert!(car.join("Raccoon").is_dir());
        delete(&s.lib, &car.join("Raccoon")).unwrap();
        assert!(!car.join("Raccoon").exists());
        std::fs::remove_dir_all(s.lib.parent().unwrap()).unwrap();
    }
}
