//! "Générer une livrée": a few colours and a look, and the generator (no AI, nothing online)
//! lays out a whole livery in ordinary layers, in four variants. They come as concepts: one
//! shown at a time in the view, compared with the bar at its top, one kept.

use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};
use lmueditor_core::generate::{self, Brief, Look};

use crate::{palettes_panel, texts, theme, widgets};

/// Variants made at each click.
pub const VARIANTS: usize = 4;

pub struct Generator {
    pub open: bool,
    /// Base, second, accent: `None` is chosen by the generator to go with the others.
    pub colors: [Option<[u8; 3]>; 3],
    pub look: Look,
    /// The next brief's seed: each click gives other variants.
    pub seed: u64,
    /// The concept folders the last click made: the next click replaces those not kept.
    pub made: Vec<u32>,
}

impl Default for Generator {
    fn default() -> Self {
        Self {
            open: false,
            colors: [Some([200, 24, 40]), None, None],
            look: Look::Mixed,
            seed: 1,
            made: Vec::new(),
        }
    }
}

/// What the window asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum GeneratorAction {
    None,
    /// Make the variants of this brief (in place of the last ones not kept).
    Generate(Brief),
}

fn look_hint(look: Look) -> &'static str {
    match look {
        Look::Mixed => texts::GEN_LOOK_MIXED,
        Look::Classic => texts::GEN_LOOK_CLASSIC,
        Look::Stripes => texts::GEN_LOOK_STRIPES,
        Look::Gradient => texts::GEN_LOOK_GRADIENT,
        Look::Slashes => texts::GEN_LOOK_SLASHES,
        Look::TwoTone => texts::GEN_LOOK_TWO_TONE,
        Look::Pattern => texts::GEN_LOOK_PATTERN,
    }
}

/// A choice among several: framed and lit when chosen.
fn choice(ui: &mut egui::Ui, label: &str, on: bool) -> egui::Response {
    let text =
        RichText::new(label)
            .size(12.5)
            .color(if on { theme::ON_ACCENT } else { theme::TEXT });
    let b = egui::Button::new(text)
        .fill(if on {
            theme::ACCENT_FILL
        } else {
            theme::SURFACE
        })
        .stroke(Stroke::new(
            1.0,
            if on { theme::ACCENT } else { theme::BORDER },
        ))
        .corner_radius(theme::RADIUS)
        .min_size(Vec2::new(0.0, 26.0));
    ui.add(b)
}

/// A swatch that says "chosen for you": a dashed-looking empty frame.
fn auto_swatch(ui: &mut egui::Ui) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::click());
    ui.painter().rect_stroke(
        r,
        3.0,
        Stroke::new(
            1.0,
            if resp.hovered() {
                theme::TEXT
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        texts::GEN_AUTO,
        egui::FontId::proportional(11.0),
        theme::TEXT_FAINT,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, texts::GEN_AUTO));
    resp
}

impl Generator {
    /// The brief of the next click.
    pub fn brief(&self) -> Brief {
        Brief {
            colors: self.colors.iter().flatten().copied().collect(),
            look: self.look,
            seed: self.seed,
        }
    }

    /// `livery`: the colours the livery already uses, offered as swatches.
    pub fn ui(&mut self, ctx: &egui::Context, livery: &[[u8; 3]]) -> GeneratorAction {
        let mut action = GeneratorAction::None;
        if !self.open {
            return action;
        }
        let mut close = false;
        egui::Window::new("generator")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::RIGHT_TOP, [-14.0, 74.0])
            .frame(theme::popup_frame().inner_margin(egui::Margin::same(16)))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.horizontal(|ui| {
                    ui.label(widgets::icon(theme::icon::WAND, 16.0, theme::ACCENT));
                    ui.label(RichText::new(texts::GEN_TITLE).font(theme::semibold(15.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(ui, theme::icon::CLOSE, texts::CLOSE).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(texts::GEN_INTRO)
                            .size(12.0)
                            .color(theme::TEXT_WEAK),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);

                // ---- Colours
                widgets::section(ui, texts::GEN_COLORS);
                for (i, label) in [texts::GEN_BASE, texts::GEN_SECOND, texts::GEN_ACCENT]
                    .into_iter()
                    .enumerate()
                {
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(110.0, 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(110.0);
                                ui.label(RichText::new(label).size(12.5));
                            },
                        );
                        match &mut self.colors[i] {
                            Some(c) => {
                                ui.color_edit_button_srgb(c)
                                    .on_hover_text(texts::PICK_COLOR);
                                palettes_panel::picker(ui, c);
                                let current = *c;
                                for p in livery.iter().filter(|p| **p != current).take(4) {
                                    if mini_swatch(ui, *p)
                                        .on_hover_text(texts::REUSE_COLOR)
                                        .clicked()
                                    {
                                        *c = *p;
                                    }
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if widgets::icon_button(
                                            ui,
                                            theme::icon::CLOSE,
                                            texts::GEN_COLOR_AUTO_HINT,
                                        )
                                        .clicked()
                                        {
                                            self.colors[i] = None;
                                        }
                                    },
                                );
                            }
                            None => {
                                if auto_swatch(ui)
                                    .on_hover_text(texts::GEN_AUTO_HINT)
                                    .clicked()
                                {
                                    // A colour to start from: the one chosen for this place.
                                    let given: Vec<[u8; 3]> =
                                        self.colors.iter().flatten().copied().collect();
                                    let mut rng = generate::Rng::new(self.seed);
                                    let full = generate::complete(&given, &mut rng);
                                    self.colors[i] = Some(full[i.min(given.len())]);
                                }
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if widgets::button(ui, None, texts::GEN_RANDOM_COLORS, false)
                        .on_hover_text(texts::GEN_RANDOM_COLORS_HINT)
                        .clicked()
                    {
                        let mut rng = generate::Rng::new(self.seed.wrapping_mul(7919) ^ 0x5eed);
                        let c = generate::random_colors(&mut rng);
                        self.colors = [Some(c[0]), Some(c[1]), Some(c[2])];
                        self.seed = self.seed.wrapping_add(1);
                    }
                    // A saved palette's first three colours.
                    if let Some(list) = palettes_panel::shared(ui)
                        && list.iter().any(|p| !p.colors.is_empty())
                    {
                        let b = widgets::button(
                            ui,
                            Some(theme::icon::SWATCHES),
                            texts::GEN_FROM_PALETTE,
                            false,
                        );
                        egui::Popup::menu(&b).show(|ui| {
                            ui.set_width(220.0);
                            for p in list.iter().filter(|p| !p.colors.is_empty()) {
                                let r = ui
                                    .horizontal(|ui| {
                                        for s in p.colors.iter().take(3) {
                                            mini_swatch(ui, s.color);
                                        }
                                        ui.add(
                                            egui::Button::new(RichText::new(&p.name).size(12.5))
                                                .frame(false),
                                        )
                                    })
                                    .inner;
                                if r.clicked() {
                                    let mut c = p.colors.iter().map(|s| Some(s.color));
                                    self.colors = [
                                        c.next().flatten(),
                                        c.next().flatten(),
                                        c.next().flatten(),
                                    ];
                                    ui.close();
                                }
                            }
                        });
                    }
                });
                ui.add_space(10.0);

                // ---- Look
                widgets::section(ui, texts::GEN_LOOK);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                    for look in std::iter::once(Look::Mixed).chain(Look::ALL) {
                        if choice(ui, look.name(), self.look == look)
                            .on_hover_text(look_hint(look))
                            .clicked()
                        {
                            self.look = look;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(look_hint(self.look))
                            .size(11.5)
                            .color(theme::TEXT_FAINT),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);

                // ---- Go
                ui.horizontal(|ui| {
                    let label = if self.made.is_empty() {
                        texts::GEN_GO
                    } else {
                        texts::GEN_AGAIN
                    };
                    if widgets::button(ui, Some(theme::icon::WAND), label, true)
                        .on_hover_text(texts::GEN_GO_HINT)
                        .clicked()
                    {
                        action = GeneratorAction::Generate(self.brief());
                        self.seed = self.seed.wrapping_add(1);
                    }
                });
                if !self.made.is_empty() {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(texts::GEN_DONE_HINT)
                                .size(11.5)
                                .color(theme::TEXT_WEAK),
                        )
                        .wrap(),
                    );
                }
            });
        if close {
            self.open = false;
        }
        action
    }
}

fn mini_swatch(ui: &mut egui::Ui, c: [u8; 3]) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    ui.painter()
        .rect_filled(rect, 3.0, Color32::from_rgb(c[0], c[1], c[2]));
    ui.painter().rect_stroke(
        rect,
        3.0,
        Stroke::new(
            1.0,
            if resp.hovered() {
                theme::TEXT
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Outside,
    );
    let label = lmueditor_core::palettes::hex(c);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    resp
}
