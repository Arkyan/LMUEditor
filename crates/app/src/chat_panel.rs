//! "Claude" tab: the conversation with Claude about what is open, and the field to write to it.

use eframe::egui::{self, Align, Align2, Layout, RichText, Sense, Stroke, Vec2};

use crate::chat::{Chat, Item};
use crate::{texts, theme, widgets};

pub enum ChatAction {
    None,
    Send,
    Stop,
    Clear,
    /// Pick images to attach.
    Attach,
    /// Use this model (Claude Code's alias; `None`: its default).
    Model(Option<String>),
}

/// Tallest the field grows before it scrolls.
const INPUT_MAX_H: f32 = 132.0;

/// File name of a path, for a chip.
fn file_name(path: &str) -> String {
    // Both separators: a conversation saved on Windows reads the same everywhere.
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_owned()
}

/// A file attached to a message: icon and name.
fn file_chip(ui: &mut egui::Ui, name: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(widgets::icon(theme::icon::IMAGE, 12.0, theme::TEXT_WEAK));
        ui.add(egui::Label::new(RichText::new(name).size(12.0).color(theme::TEXT_WEAK)).truncate());
    });
}

fn message(
    ui: &mut egui::Ui,
    item: &Item,
    textures: &mut std::collections::HashMap<u64, egui::TextureHandle>,
) {
    match item {
        Item::User { text, files } => {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                egui::Frame::new()
                    .fill(theme::ACCENT_BG)
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width() * 0.86);
                        for f in files {
                            file_chip(ui, &file_name(f));
                        }
                        if !text.is_empty() {
                            ui.add(egui::Label::new(RichText::new(text).size(13.0)).wrap());
                        }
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
            shots,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if !done {
                    ui.add(egui::Spinner::new().size(11.0));
                } else if *error {
                    ui.label(widgets::icon(theme::icon::WARNING, 11.0, theme::PIN));
                } else {
                    ui.label(widgets::icon(theme::icon::CHECK, 11.0, theme::OK));
                }
                ui.label(RichText::new(name).size(11.5).color(theme::TEXT_WEAK));
                if !detail.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(detail).size(11.5).color(theme::TEXT_FAINT))
                            .truncate(),
                    );
                }
            });
            // What Claude looked at (a render of the texture), as small as fits.
            for shot in shots {
                let texture = textures.entry(shot.id).or_insert_with(|| {
                    ui.ctx().load_texture(
                        format!("chat-shot-{}", shot.id),
                        (*shot.image).clone(),
                        egui::TextureOptions::LINEAR,
                    )
                });
                let size = texture.size_vec2();
                let scale = (ui.available_width() / size.x).min(1.0);
                ui.add(egui::Image::new((texture.id(), size * scale)).corner_radius(theme::RADIUS));
            }
        }
        Item::Notice { text, error } => {
            // A quiet line: the icon says it went wrong, the text stays readable.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if *error {
                    ui.label(widgets::icon(theme::icon::WARNING, 12.0, theme::DANGER));
                }
                let color = if *error {
                    theme::TEXT_WEAK
                } else {
                    theme::TEXT_FAINT
                };
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap());
            });
        }
    }
}

/// Nothing said yet: what Claude is for here, and requests to start from.
fn empty_state(ui: &mut egui::Ui, chat: &mut Chat, input: egui::Id) {
    ui.add_space(28.0);
    ui.vertical_centered(|ui| {
        ui.label(widgets::icon(theme::icon::CHAT, 26.0, theme::TEXT_FAINT));
        ui.add_space(8.0);
        ui.label(RichText::new(texts::CHAT_EMPTY_TITLE).font(theme::semibold(14.0)));
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(texts::CHAT_EMPTY_HELP)
                    .size(12.0)
                    .color(theme::TEXT_FAINT),
            )
            .wrap(),
        );
    });
    ui.add_space(16.0);
    for example in texts::CHAT_EXAMPLES {
        let width = ui.available_width();
        let galley = ui.painter().layout(
            (*example).to_owned(),
            theme::body(12.5),
            theme::TEXT_WEAK,
            width - 24.0,
        );
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(width, galley.size().y + 16.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *example));
        let fill = if resp.hovered() {
            theme::SURFACE
        } else {
            theme::PANEL
        };
        ui.painter().rect(
            rect,
            theme::RADIUS,
            fill,
            Stroke::new(1.0, theme::BORDER),
            egui::StrokeKind::Inside,
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0),
            galley,
            theme::TEXT_WEAK,
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            chat.input = (*example).to_owned();
            ui.memory_mut(|m| m.request_focus(input));
        }
    }
}

/// Round button of the field: send (accent) or stop.
fn round_button(ui: &mut egui::Ui, icon: char, label: &str, accent: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let (fill, fg) = match (enabled, accent) {
        (false, _) => (theme::SURFACE, theme::TEXT_FAINT),
        (true, true) => (theme::ACCENT, theme::BG),
        (true, false) => (theme::SURFACE_HI, theme::TEXT),
    };
    let fill = if enabled && resp.hovered() {
        fill.gamma_multiply(1.15)
    } else {
        fill
    };
    ui.painter().circle_filled(rect.center(), 14.0, fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(13.0),
        fg,
    );
    resp.on_hover_text(label)
}

/// The field to write in, with its buttons inside one frame.
fn composer(ui: &mut egui::Ui, chat: &mut Chat, input: egui::Id, action: &mut ChatAction) {
    // Enter sends, Shift+Enter goes to the next line.
    let focused = ui.memory(|m| m.has_focus(input));
    if focused
        && !chat.busy
        // (consume_key alone would also take Shift+Enter.)
        && ui.input_mut(|i| {
            !i.modifiers.shift && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
        })
    {
        *action = ChatAction::Send;
    }
    let border = if focused {
        theme::ACCENT
    } else {
        theme::BORDER
    };
    egui::Frame::new()
        .fill(theme::BG)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(6, 6))
        .show(ui, |ui| {
            // Images to send with the message, each with a button to take it off.
            let mut remove = None;
            for (i, path) in chat.attachments.iter().enumerate() {
                let name = file_name(&path.display().to_string());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    file_chip(ui, &name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(
                            ui,
                            theme::icon::CLOSE,
                            &texts::chat_remove_attachment(&name),
                        )
                        .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                chat.attachments.remove(i);
            }
            egui::ScrollArea::vertical()
                .id_salt("chat-input-scroll")
                .max_height(INPUT_MAX_H)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut chat.input)
                            .id(input)
                            .hint_text(RichText::new(texts::CHAT_HINT).color(theme::TEXT_FAINT))
                            .frame(egui::Frame::NONE)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(6, 4)),
                    );
                });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if !chat.items.is_empty() {
                    ui.add_enabled_ui(!chat.busy, |ui| {
                        if widgets::icon_button(ui, theme::icon::PLUS, texts::CHAT_CLEAR).clicked()
                        {
                            *action = ChatAction::Clear;
                        }
                    });
                }
                if widgets::icon_button(ui, theme::icon::ATTACH, texts::CHAT_ATTACH).clicked() {
                    *action = ChatAction::Attach;
                }
                model_menu(ui, chat.model(), action);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if chat.busy {
                        if round_button(ui, theme::icon::CLOSE, texts::CHAT_STOP, false).clicked() {
                            *action = ChatAction::Stop;
                        }
                        ui.add(egui::Spinner::new().size(13.0))
                            .on_hover_text(texts::CHAT_WORKING);
                    } else {
                        let ready = !chat.input.trim().is_empty() || !chat.attachments.is_empty();
                        ui.add_enabled_ui(ready, |ui| {
                            if round_button(ui, theme::icon::UP, texts::CHAT_SEND, true).clicked() {
                                *action = ChatAction::Send;
                            }
                        });
                    }
                });
            });
        });
}

/// Name of a model in the menu.
fn model_label(model: Option<&str>) -> String {
    match model {
        None => texts::CHAT_MODEL_DEFAULT.to_owned(),
        Some(m) => {
            let mut c = m.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        }
    }
}

/// The model Claude runs, chosen in a small menu.
fn model_menu(ui: &mut egui::Ui, current: Option<&str>, action: &mut ChatAction) {
    let resp = egui::ComboBox::from_id_salt("chat-model")
        .selected_text(RichText::new(model_label(current)).size(12.0))
        .width(84.0)
        .show_ui(ui, |ui| {
            for m in crate::chat::MODELS {
                if ui
                    .selectable_label(current == *m, model_label(*m))
                    .clicked()
                    && current != *m
                {
                    *action = ChatAction::Model(m.map(str::to_owned));
                }
            }
        });
    resp.response.on_hover_text(format!(
        "{} : {}",
        texts::CHAT_MODEL,
        texts::CHAT_MODEL_HINT
    ));
}

/// The tab. `unavailable` says why Claude cannot be reached (the editor's MCP server is down).
pub fn ui(ui: &mut egui::Ui, chat: &mut Chat, unavailable: Option<&str>) -> ChatAction {
    let mut action = ChatAction::None;
    let input = ui.make_persistent_id("chat-input");
    // The field keeps its place at the bottom; the conversation takes what is left above.
    egui::Panel::bottom("chat-composer")
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            top: 8,
            ..Default::default()
        }))
        .resizable(false)
        .show_separator_line(false)
        .show(ui, |ui| match unavailable {
            Some(why) => {
                message(
                    ui,
                    &Item::Notice {
                        text: why.to_owned(),
                        error: true,
                    },
                    &mut Default::default(),
                );
            }
            None => composer(ui, chat, input, &mut action),
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::new())
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("chat")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    if chat.items.is_empty() {
                        empty_state(ui, chat, input);
                    }
                    let mut after_tool = false;
                    for item in &chat.items {
                        // Tools used in a row read as one block.
                        let tool = matches!(item, Item::Tool { .. });
                        if tool && after_tool {
                            ui.add_space(-6.0);
                        }
                        after_tool = tool;
                        message(ui, item, &mut chat.textures);
                    }
                    if std::mem::take(&mut chat.scroll) {
                        ui.scroll_to_cursor(Some(Align::BOTTOM));
                    }
                });
        });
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

    /// The side panel as the app draws it: the tab bar, then the tab in its margin.
    fn side_panel(ui: &mut egui::Ui, chat: &mut Chat) -> ChatAction {
        egui::Frame::new()
            .fill(theme::PANEL)
            .show(ui, |ui| {
                let tabs = [
                    widgets::Tab {
                        icon: theme::icon::BRUSH,
                        label: texts::TAB_LIVERY,
                        count: None,
                    },
                    widgets::Tab {
                        icon: theme::icon::LAYERS,
                        label: texts::TAB_LAYERS,
                        count: None,
                    },
                    widgets::Tab {
                        icon: theme::icon::PIN,
                        label: texts::TAB_PINS,
                        count: Some(1),
                    },
                    widgets::Tab {
                        icon: theme::icon::CHAT,
                        label: texts::TAB_CLAUDE,
                        count: None,
                    },
                ];
                widgets::tab_bar(ui, &tabs, 3);
                widgets::separator(ui);
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| super::ui(ui, chat, None))
                    .inner
            })
            .inner
    }

    /// Pictures of the tab, empty and in a conversation, with `LMUEDITOR_UI_SHOTS=<folder>`.
    #[test]
    fn the_tab_empty_and_in_a_conversation() {
        let conversation = vec![
            Item::User {
                text: "Tu peux retirer la petite flèche, au niveau de l'épingle P1 ?".into(),
                files: vec![r"C:\Users\didry\Pictures\fleche.png".into()],
            },
            Item::Tool {
                id: "1".into(),
                name: "list_pins".into(),
                detail: String::new(),
                done: true,
                error: false,
                shots: Vec::new(),
            },
            Item::Tool {
                id: "2".into(),
                name: "set_template_layers".into(),
                detail: "layers [87] · visible false".into(),
                done: true,
                error: false,
                shots: vec![crate::chat::Shot {
                    id: 1,
                    image: std::sync::Arc::new(egui::ColorImage::filled(
                        [280, 140],
                        egui::Color32::from_rgb(40, 70, 150),
                    )),
                }],
            },
            Item::Assistant {
                text: "C'est fait : la flèche était le calque « arrow » du template, je l'ai masqué. Tu peux le réafficher dans l'onglet Calques.".into(),
            },
            Item::User {
                text: "Mets le toit en noir mat".into(),
                files: Vec::new(),
            },
            Item::Notice {
                text: texts::CHAT_NOT_LOGGED_IN.into(),
                error: true,
            },
        ];
        for (name, items, busy) in [
            ("chat_empty", Vec::new(), false),
            ("chat_conversation", conversation.clone(), false),
            ("chat_busy", conversation, true),
        ] {
            let mut builder = Harness::builder()
                .with_size(egui::vec2(300.0, 640.0))
                .allow_missing_glyphs()
                .with_context_setup(theme::apply);
            let shots = std::env::var_os("LMUEDITOR_UI_SHOTS");
            if shots.is_some() {
                builder = builder.wgpu();
            }
            let mut h = builder.build_ui_state(
                |ui, chat: &mut Chat| {
                    side_panel(ui, chat);
                },
                Chat::default(),
            );
            h.state_mut().items = items;
            h.state_mut().busy = busy;
            if busy {
                h.state_mut().attachments = vec!["logo-sponsor.png".into()];
            }
            // (A spinner keeps repainting: no settling to wait for.)
            h.run_steps(3);
            // Every tab can be reached by its name, shown or not.
            for tab in [texts::TAB_LIVERY, texts::TAB_LAYERS, texts::TAB_PINS] {
                h.get_by_role_and_label(egui::Role::Button, tab);
            }
            if busy {
                h.get_by_role_and_label(egui::Role::Button, texts::CHAT_STOP);
            } else {
                h.get_by_role_and_label(egui::Role::Button, texts::CHAT_SEND);
            }
            if let Some(dir) = &shots {
                let image = h.render().expect("a rendered frame");
                image
                    .save(std::path::Path::new(dir).join(format!("{name}.png")))
                    .unwrap();
            }
        }
    }

    #[test]
    fn file_names_of_any_path() {
        assert_eq!(file_name(r"C:\Users\didry\logo.png"), "logo.png");
        assert_eq!(file_name("/tmp/logo.png"), "logo.png");
        assert_eq!(file_name("logo.png"), "logo.png");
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
        h.get_by_label(texts::CHAT_EMPTY_TITLE);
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
