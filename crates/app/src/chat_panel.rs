//! "Claude" tab: the conversation with Claude about what is open, and the field to write to it.

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use crate::chat::{Chat, Item};
use crate::{texts, theme, widgets};

pub enum ChatAction {
    None,
    Send,
    Stop,
    Clear,
}

/// Height kept under the messages for the field and its buttons.
const INPUT_H: f32 = 118.0;

fn message(ui: &mut egui::Ui, item: &Item) {
    match item {
        Item::User { text } => {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                egui::Frame::new()
                    .fill(theme::ACCENT_BG)
                    .corner_radius(theme::RADIUS)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width() * 0.85);
                        ui.add(egui::Label::new(RichText::new(text).size(13.0)).wrap());
                    });
            });
        }
        Item::Assistant { text } => {
            ui.add(
                egui::Label::new(RichText::new(text).size(13.0).color(theme::TEXT))
                    .wrap()
                    .selectable(true),
            );
        }
        Item::Tool {
            name,
            detail,
            done,
            error,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if !done {
                    ui.add(egui::Spinner::new().size(11.0));
                } else if *error {
                    ui.label(widgets::icon(theme::icon::WARNING, 11.0, theme::DANGER));
                } else {
                    ui.label(widgets::icon(theme::icon::CHECK, 11.0, theme::OK));
                }
                ui.label(
                    RichText::new(name)
                        .font(theme::semibold(11.5))
                        .color(theme::TEXT_WEAK),
                );
                if !detail.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(detail).size(11.5).color(theme::TEXT_FAINT))
                            .truncate(),
                    );
                }
            });
        }
        Item::Notice { text, error } => {
            let color = if *error {
                theme::DANGER
            } else {
                theme::TEXT_FAINT
            };
            ui.add(egui::Label::new(RichText::new(text).size(12.0).italics().color(color)).wrap());
        }
    }
}

/// The tab. `unavailable` says why Claude cannot be reached (the editor's MCP server is down).
pub fn ui(ui: &mut egui::Ui, chat: &mut Chat, unavailable: Option<&str>) -> ChatAction {
    let mut action = ChatAction::None;
    ui.horizontal(|ui| {
        widgets::section(ui, texts::CHAT_TITLE);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !chat.items.is_empty()
                && !chat.busy
                && widgets::icon_button(ui, theme::icon::PLUS, texts::CHAT_CLEAR).clicked()
            {
                action = ChatAction::Clear;
            }
        });
    });
    let list_h = (ui.available_height() - INPUT_H).max(120.0);
    egui::ScrollArea::vertical()
        .id_salt("chat")
        .max_height(list_h)
        .min_scrolled_height(list_h)
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if chat.items.is_empty() {
                ui.label(
                    RichText::new(texts::CHAT_EMPTY)
                        .size(12.5)
                        .color(theme::TEXT_FAINT),
                );
            }
            for item in &chat.items {
                message(ui, item);
            }
            if chat.busy {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(
                        RichText::new(texts::CHAT_WORKING)
                            .size(12.0)
                            .color(theme::TEXT_WEAK),
                    );
                });
            }
            if std::mem::take(&mut chat.scroll) {
                ui.scroll_to_cursor(Some(Align::BOTTOM));
            }
        });
    ui.add_space(6.0);
    if let Some(why) = unavailable {
        ui.label(RichText::new(why).size(12.0).color(theme::DANGER));
        return action;
    }
    let id = ui.make_persistent_id("chat-input");
    // Enter sends, Shift+Enter goes to the next line.
    let focused = ui.memory(|m| m.has_focus(id));
    if focused
        && !chat.busy
        // (consume_key alone would also take Shift+Enter.)
        && ui.input_mut(|i| {
            !i.modifiers.shift && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
        })
    {
        action = ChatAction::Send;
    }
    ui.add(
        egui::TextEdit::multiline(&mut chat.input)
            .id(id)
            .hint_text(RichText::new(texts::CHAT_HINT).color(theme::TEXT_FAINT))
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6)),
    );
    ui.add_space(6.0);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 30.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            if chat.busy {
                if widgets::button(ui, Some(theme::icon::CLOSE), texts::CHAT_STOP, false).clicked()
                {
                    action = ChatAction::Stop;
                }
            } else {
                ui.add_enabled_ui(!chat.input.trim().is_empty(), |ui| {
                    if widgets::button(ui, Some(theme::icon::UP), texts::CHAT_SEND, true).clicked()
                    {
                        action = ChatAction::Send;
                    }
                });
            }
        },
    );
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Panel {
        chat: Chat,
        sent: usize,
    }

    #[test]
    fn enter_sends_and_shift_enter_goes_to_the_next_line() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(320.0, 600.0))
            .allow_missing_glyphs()
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, p: &mut Panel| {
                    if let ChatAction::Send = super::ui(ui, &mut p.chat, None) {
                        p.sent += 1;
                        p.chat.input.clear();
                    }
                },
                Panel {
                    chat: Chat::default(),
                    sent: 0,
                },
            );
        h.run();
        h.get_by_label(texts::CHAT_EMPTY);
        h.get_by_role(egui::Role::MultilineTextInput).click();
        h.run();
        h.event(egui::Event::Text("Toit en noir".into()));
        h.run();
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
        h.run();
        h.event(egui::Event::Text("mat".into()));
        h.run();
        assert_eq!(h.state().chat.input, "Toit en noir\nmat");
        assert_eq!(h.state().sent, 0);
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().sent, 1);
        assert!(h.state().chat.input.is_empty());
    }
}
