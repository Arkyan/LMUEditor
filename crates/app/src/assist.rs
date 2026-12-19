//! What Claude proposes, over the view: the concepts to choose between (a bar at the top) and
//! the remarks of a review (a card on the right, each remark numbered as on the plan).

use eframe::egui::{self, Align, Align2, Layout, Rect, RichText, Sense, Stroke, Vec2};
use lmueditor_core::folders::Folder;
use lmueditor_core::remarks::Remark;

use crate::{texts, theme, widgets};

/// What the user asked of the concepts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConceptAction {
    None,
    /// Look at this one.
    Show(u32),
    /// This one is the livery: the others go.
    Keep(u32),
}

/// A choice of the bar: filled when it is the one shown.
fn choice(ui: &mut egui::Ui, label: &str, on: bool) -> egui::Response {
    let font = if on {
        theme::semibold(12.5)
    } else {
        theme::body(12.5)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::TEXT);
    let size = Vec2::new(galley.size().x.min(180.0) + 20.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    let (fill, fg) = match (on, resp.hovered()) {
        (true, _) => (theme::ACCENT_BG, theme::ACCENT),
        (false, true) => (theme::SURFACE_HI, theme::TEXT),
        (false, false) => (theme::SURFACE, theme::TEXT_WEAK),
    };
    ui.painter().rect(
        rect,
        theme::RADIUS,
        fill,
        Stroke::new(1.0, if on { theme::ACCENT } else { theme::BORDER }),
        egui::StrokeKind::Inside,
    );
    let clip = ui
        .painter()
        .with_clip_rect(rect.shrink2(Vec2::new(8.0, 0.0)));
    clip.galley_with_override_text_color(
        egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The card both overlays sit in.
fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(theme::RADIUS + 2)
        .shadow(egui::epaint::Shadow {
            offset: [0, 3],
            blur: 12,
            spread: 0,
            color: egui::Color32::from_black_alpha(90),
        })
}

/// The concepts of the livery, at the top of the view: one shown at a time, and the button
/// that keeps it. Nothing without a concept.
pub fn concepts_bar(ctx: &egui::Context, view: Rect, folders: &[Folder]) -> ConceptAction {
    let concepts: Vec<&Folder> = folders.iter().filter(|f| f.concept).collect();
    let mut action = ConceptAction::None;
    if concepts.is_empty() {
        return action;
    }
    let shown = concepts.iter().find(|f| f.visible).map(|f| f.id);
    egui::Area::new(egui::Id::unique("concepts-bar"))
        .order(egui::Order::Middle)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(view.center_top() + Vec2::new(0.0, 10.0))
        .constrain_to(view)
        .show(ctx, |ui| {
            card()
                .inner_margin(egui::Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(widgets::icon(theme::icon::IDEA, 15.0, theme::ACCENT));
                        ui.label(
                            RichText::new(texts::CONCEPTS)
                                .font(theme::semibold(12.5))
                                .color(theme::TEXT),
                        )
                        .on_hover_text(texts::CONCEPTS_HINT);
                        ui.add_space(4.0);
                        for f in &concepts {
                            if choice(ui, &f.name, shown == Some(f.id))
                                .on_hover_text(texts::CONCEPT_SHOW_HINT)
                                .clicked()
                            {
                                action = ConceptAction::Show(f.id);
                            }
                        }
                        ui.add_space(6.0);
                        ui.add_enabled_ui(shown.is_some(), |ui| {
                            if widgets::button(
                                ui,
                                Some(theme::icon::DONE),
                                texts::CONCEPT_KEEP,
                                true,
                            )
                            .on_hover_text(texts::CONCEPT_KEEP_HINT)
                            .clicked()
                                && let Some(id) = shown
                            {
                                action = ConceptAction::Keep(id);
                            }
                        });
                    });
                });
        });
    action
}

/// What the user asked of the review.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReviewAction {
    None,
    /// Go to this remark's place (and select what it is about).
    Show(u32),
    /// Dealt with: it goes.
    Done(u32),
    /// All of them go.
    Clear,
}

/// The review's card: which remark is looked at, and whether the list is folded.
#[derive(Default)]
pub struct Review {
    pub selected: Option<u32>,
    pub folded: bool,
}

impl Review {
    /// Remarks came in: the list opens on the first of them.
    pub fn opened(&mut self, first: Option<u32>) {
        self.folded = false;
        if first.is_some() {
            self.selected = first;
        }
    }

    /// The remarks, in a card at the right of the view. Nothing without a remark.
    pub fn card(&mut self, ctx: &egui::Context, view: Rect, remarks: &[Remark]) -> ReviewAction {
        let mut action = ReviewAction::None;
        if remarks.is_empty() {
            self.selected = None;
            return action;
        }
        if self
            .selected
            .is_some_and(|s| !remarks.iter().any(|r| r.id == s))
        {
            self.selected = None;
        }
        let width = 264.0f32.min(view.width() - 24.0).max(120.0);
        egui::Area::new(egui::Id::unique("review-card"))
            .order(egui::Order::Middle)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(view.right_top() + Vec2::new(-12.0, 12.0))
            .constrain_to(view)
            .show(ctx, |ui| {
                card().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(widgets::icon(theme::icon::REVIEW, 15.0, theme::REMARK));
                        ui.label(RichText::new(texts::REVIEW).font(theme::semibold(12.5)));
                        ui.label(
                            RichText::new(texts::remarks_count(remarks.len()))
                                .size(12.0)
                                .color(theme::TEXT_FAINT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (icon, hint) = if self.folded {
                                (theme::icon::CHEVRON_RIGHT, texts::REVIEW_UNFOLD)
                            } else {
                                (theme::icon::CHEVRON_DOWN, texts::REVIEW_FOLD)
                            };
                            if widgets::icon_button(ui, icon, hint).clicked() {
                                self.folded = !self.folded;
                            }
                            if widgets::icon_button(ui, theme::icon::DELETE, texts::REVIEW_CLEAR)
                                .clicked()
                            {
                                action = ReviewAction::Clear;
                            }
                        });
                    });
                    if self.folded {
                        return;
                    }
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("review-list")
                        .max_height((view.height() - 90.0).clamp(80.0, 420.0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for r in remarks {
                                match self.row(ui, r) {
                                    ReviewAction::None => {}
                                    a => action = a,
                                }
                            }
                        });
                });
            });
        action
    }

    /// One remark: its number as on the plan, what it says, and the tick that removes it.
    fn row(&mut self, ui: &mut egui::Ui, r: &Remark) -> ReviewAction {
        let mut action = ReviewAction::None;
        let selected = self.selected == Some(r.id);
        let width = ui.available_width();
        let text_w = width - 30.0 - 30.0 - 8.0;
        let title = (!r.title.is_empty()).then(|| {
            ui.painter()
                .layout(r.title.clone(), theme::semibold(12.5), theme::TEXT, text_w)
        });
        let body = ui
            .painter()
            .layout(r.text.clone(), theme::body(12.0), theme::TEXT_WEAK, text_w);
        let text_h = title.as_ref().map_or(0.0, |t| t.size().y + 2.0) + body.size().y;
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(width, text_h.max(22.0) + 14.0), Sense::click());
        let label = if r.title.is_empty() {
            texts::remark_label(r.id, &r.text)
        } else {
            texts::remark_label(r.id, &r.title)
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        widgets::row_background(ui.painter(), rect, selected, resp.hovered());
        let p = ui.painter();
        let badge = egui::pos2(rect.left() + 17.0, rect.top() + 18.0);
        p.circle_filled(badge, 10.0, theme::REMARK);
        p.text(
            badge,
            Align2::CENTER_CENTER,
            r.id,
            theme::semibold(11.0),
            theme::BG,
        );
        let mut y = rect.top() + 7.0;
        let x = rect.left() + 34.0;
        if let Some(t) = title {
            let h = t.size().y;
            p.galley(egui::pos2(x, y), t, theme::TEXT);
            y += h + 2.0;
        }
        p.galley(egui::pos2(x, y), body, theme::TEXT_WEAK);
        // The tick, over the row's right end.
        let tick = Rect::from_min_size(
            egui::pos2(rect.right() - 30.0, rect.top() + 4.0),
            Vec2::splat(28.0),
        );
        // (A child of its own: the list goes on under the row, not under the tick.)
        let mut over = ui.new_child(egui::UiBuilder::new().max_rect(tick));
        let done = widgets::icon_button(&mut over, theme::icon::DONE, &texts::remark_done(r.id));
        if done.clicked() {
            action = ReviewAction::Done(r.id);
        } else if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(texts::REMARK_SHOW_HINT)
            .clicked()
        {
            self.selected = Some(r.id);
            action = ReviewAction::Show(r.id);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn folder(id: u32, name: &str, concept: bool, visible: bool) -> Folder {
        Folder {
            id,
            name: name.into(),
            visible,
            layers: Vec::new(),
            concept,
        }
    }

    struct State {
        folders: Vec<Folder>,
        remarks: Vec<Remark>,
        review: Review,
        concept: ConceptAction,
        asked: ReviewAction,
    }

    fn harness(state: State) -> Harness<'static, State> {
        Harness::builder()
            .with_size(Vec2::new(760.0, 420.0))
            .allow_missing_glyphs()
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, s: &mut State| {
                    let view = ui.max_rect();
                    match concepts_bar(ui.ctx(), view, &s.folders) {
                        ConceptAction::None => {}
                        a => s.concept = a,
                    }
                    match s.review.card(ui.ctx(), view, &s.remarks) {
                        ReviewAction::None => {}
                        a => s.asked = a,
                    }
                },
                state,
            )
    }

    #[test]
    fn a_concept_is_shown_then_kept() {
        let mut h = harness(State {
            folders: vec![
                folder(1, "Sponsors", false, true),
                folder(2, "A · Héritage", true, false),
                folder(3, "B · Néon", true, true),
            ],
            remarks: Vec::new(),
            review: Review::default(),
            concept: ConceptAction::None,
            asked: ReviewAction::None,
        });
        h.run();
        // Only the concepts are offered, not the ordinary folders.
        assert!(h.query_by_label("Sponsors").is_none());
        assert!(h.query_by_label(texts::REVIEW).is_none());
        h.get_by_label("A · Héritage").click();
        h.run();
        assert_eq!(h.state().concept, ConceptAction::Show(2));
        // The button keeps the one shown.
        h.get_by_label(texts::CONCEPT_KEEP).click();
        h.run();
        assert_eq!(h.state().concept, ConceptAction::Keep(3));
        // No concept left: no bar.
        h.state_mut().folders.truncate(1);
        h.run();
        assert!(h.query_by_label(texts::CONCEPTS).is_none());
    }

    #[test]
    fn remarks_are_listed_shown_and_ticked_off() {
        let remark = |id, title: &str, text: &str| Remark {
            id,
            at: [100.0 * id as f32, 50.0],
            title: title.into(),
            text: text.into(),
            layer: None,
        };
        let mut h = harness(State {
            folders: Vec::new(),
            remarks: vec![
                remark(1, "Lisibilité", "Le logo est trop petit sur la portière."),
                remark(
                    4,
                    "",
                    "Le liseré ne se raccorde pas entre l'aile et le capot.",
                ),
            ],
            review: Review::default(),
            concept: ConceptAction::None,
            asked: ReviewAction::None,
        });
        h.run();
        h.get_by_label(texts::REVIEW);
        h.get_by_label(&texts::remarks_count(2));
        // One under the other, whatever their length.
        let first = h.get_by_label(&texts::remark_label(1, "Lisibilité")).rect();
        let second = h
            .get_by_label(&texts::remark_label(
                4,
                "Le liseré ne se raccorde pas entre l'aile et le capot.",
            ))
            .rect();
        assert!(second.top() >= first.bottom(), "{first:?} then {second:?}");
        // A click on a remark goes to it.
        h.get_by_label(&texts::remark_label(
            4,
            "Le liseré ne se raccorde pas entre l'aile et le capot.",
        ))
        .click();
        h.run();
        assert_eq!(h.state().asked, ReviewAction::Show(4));
        assert_eq!(h.state().review.selected, Some(4));
        // Its tick removes it, without going to it.
        h.get_by_label(&texts::remark_done(1)).click();
        h.run();
        assert_eq!(h.state().asked, ReviewAction::Done(1));
        // Folded: the header only.
        h.get_by_label(texts::REVIEW_FOLD).click();
        h.run();
        assert!(h.query_by_label(&texts::remark_done(1)).is_none());
        // New remarks open it again.
        h.state_mut().review.opened(Some(1));
        h.run();
        assert_eq!(h.state().review.selected, Some(1));
        h.get_by_label(texts::REVIEW_CLEAR).click();
        h.run();
        assert_eq!(h.state().asked, ReviewAction::Clear);
        // Gone: no card, nothing selected.
        h.state_mut().remarks.clear();
        h.run();
        assert!(h.query_by_label(texts::REVIEW).is_none());
        assert_eq!(h.state().review.selected, None);
    }
}
