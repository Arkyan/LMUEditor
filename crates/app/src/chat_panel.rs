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
    /// Send this request now (a ready-made one).
    Ask(String),
    /// Keep this text with the user's own ready-made requests.
    KeepRequest(String),
    /// Forget the user's ready-made request of this index.
    ForgetRequest(usize),
}

/// A ready-made request: what a livery often needs, asked in one click.
pub struct Quick {
    pub icon: char,
    pub label: &'static str,
    pub hint: &'static str,
    /// What is sent to Claude.
    pub text: &'static str,
    /// Sent at once; else written in the field, for the user to finish (a brief).
    pub send: bool,
}

pub const QUICK: &[Quick] = &[
    Quick {
        icon: theme::icon::IDEA,
        label: texts::QUICK_CONCEPTS,
        hint: texts::QUICK_CONCEPTS_HINT,
        text: texts::QUICK_CONCEPTS_TEXT,
        send: false,
    },
    Quick {
        icon: theme::icon::SPONSOR,
        label: texts::QUICK_SPONSORS,
        hint: texts::QUICK_SPONSORS_HINT,
        text: texts::QUICK_SPONSORS_TEXT,
        send: true,
    },
    Quick {
        icon: theme::icon::BORDER,
        label: texts::QUICK_EDGE,
        hint: texts::QUICK_EDGE_HINT,
        text: texts::QUICK_EDGE_TEXT,
        send: true,
    },
    Quick {
        icon: theme::icon::MOON,
        label: texts::QUICK_NIGHT,
        hint: texts::QUICK_NIGHT_HINT,
        text: texts::QUICK_NIGHT_TEXT,
        send: true,
    },
    Quick {
        icon: theme::icon::REVIEW,
        label: texts::QUICK_REVIEW,
        hint: texts::QUICK_REVIEW_HINT,
        text: texts::QUICK_REVIEW_TEXT,
        send: true,
    },
];

/// A ready-made request was chosen: sent, or written in the field to be finished.
fn ask(q: &Quick, chat: &mut Chat, input: egui::Id, ui: &egui::Ui, action: &mut ChatAction) {
    if q.send {
        *action = ChatAction::Ask(q.text.to_owned());
    } else {
        write(q.text, chat, input, ui);
    }
}

/// Writes a request in the field, the cursor after it.
fn write(text: &str, chat: &mut Chat, input: egui::Id, ui: &egui::Ui) {
    chat.input = text.to_owned();
    ui.memory_mut(|m| m.request_focus(input));
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), input) {
        let end = egui::text::CCursor::new(text.chars().count());
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(ui.ctx(), input);
    }
}

/// First line of one of the user's own requests, for its row.
fn own_label(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > 46 {
        let cut: String = line.chars().take(45).collect();
        format!("{}…", cut.trim_end())
    } else {
        line.to_owned()
    }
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
                    .corner_radius(4)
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

/// A ready-made request in the empty conversation: its icon, its name and what it does.
fn quick_row(ui: &mut egui::Ui, icon: char, label: &str, hint: &str) -> egui::Response {
    let width = ui.available_width();
    let text_w = width - 46.0;
    let title = ui
        .painter()
        .layout(label.to_owned(), theme::semibold(12.5), theme::TEXT, text_w);
    let about = (!hint.is_empty()).then(|| {
        ui.painter().layout(
            hint.to_owned(),
            theme::body(11.5),
            theme::TEXT_FAINT,
            text_w,
        )
    });
    let text_h = title.size().y + about.as_ref().map_or(0.0, |a| a.size().y + 1.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, text_h + 16.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hovered = resp.hovered();
    ui.painter().rect(
        rect,
        theme::RADIUS,
        if hovered {
            theme::SURFACE
        } else {
            theme::PANEL
        },
        Stroke::new(
            1.0,
            if hovered {
                theme::ACCENT
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 19.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(16.0),
        theme::ACCENT,
    );
    let x = rect.left() + 36.0;
    let mut y = rect.top() + 8.0;
    let h = title.size().y;
    ui.painter().galley(egui::pos2(x, y), title, theme::TEXT);
    y += h + 1.0;
    if let Some(a) = about {
        ui.painter().galley(egui::pos2(x, y), a, theme::TEXT_FAINT);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Nothing said yet: what Claude is for here, and requests to start from.
fn empty_state(
    ui: &mut egui::Ui,
    chat: &mut Chat,
    input: egui::Id,
    own: &[String],
    action: &mut ChatAction,
) {
    ui.add_space(18.0);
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
    ui.add_space(12.0);
    ui.spacing_mut().item_spacing.y = 6.0;
    for q in QUICK {
        if quick_row(ui, q.icon, q.label, q.hint).clicked() {
            ask(q, chat, input, ui, action);
        }
    }
    for text in own {
        if quick_row(ui, theme::icon::STAR, &own_label(text), "").clicked() {
            write(text, chat, input, ui);
        }
    }
}

/// Width of the requests' menu.
const MENU_W: f32 = 250.0;

/// A row of the requests' menu.
fn menu_item(
    ui: &mut egui::Ui,
    icon: char,
    tint: egui::Color32,
    label: &str,
    hint: &str,
    width: f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if resp.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::SURFACE);
    }
    let (tint, fg) = if enabled {
        (tint, theme::TEXT)
    } else {
        (theme::TEXT_FAINT, theme::TEXT_FAINT)
    };
    ui.painter().text(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        theme::icons(14.0),
        tint,
    );
    ui.painter()
        .with_clip_rect(rect.shrink2(Vec2::new(6.0, 0.0)))
        .text(
            egui::pos2(rect.left() + 38.0, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            label,
            theme::body(12.5),
            fg,
        );
    let resp = if hint.is_empty() {
        resp
    } else {
        resp.on_hover_text(hint).on_disabled_hover_text(hint)
    };
    resp.clicked()
}

/// The ready-made requests, in a menu of the field: Claude's and the user's own, which are
/// kept from what is written in the field.
fn quick_menu(
    ui: &mut egui::Ui,
    chat: &mut Chat,
    input: egui::Id,
    own: &[String],
    action: &mut ChatAction,
) {
    let resp = widgets::icon_button(ui, theme::icon::QUICK, texts::QUICK_MENU);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_width(MENU_W);
        ui.spacing_mut().item_spacing.y = 2.0;
        for q in QUICK {
            let clicked = ui
                .add_enabled_ui(!chat.busy || !q.send, |ui| {
                    menu_item(ui, q.icon, theme::ACCENT, q.label, q.hint, MENU_W)
                })
                .inner;
            if clicked {
                ask(q, chat, input, ui, action);
                ui.close();
            }
        }
        if !own.is_empty() {
            widgets::separator(ui);
        }
        for (i, text) in own.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let label = own_label(text);
                let hint = if label == *text { "" } else { text.as_str() };
                if menu_item(
                    ui,
                    theme::icon::STAR,
                    theme::PIN,
                    &label,
                    hint,
                    MENU_W - 28.0,
                ) {
                    write(text, chat, input, ui);
                    ui.close();
                }
                if widgets::icon_button(ui, theme::icon::CLOSE, &texts::quick_forget(&label))
                    .clicked()
                {
                    *action = ChatAction::ForgetRequest(i);
                }
            });
        }
        widgets::separator(ui);
        let text = chat.input.trim().to_owned();
        let known = own.iter().any(|o| o.trim() == text);
        let can_keep = !text.is_empty() && !known && own.len() < texts::QUICK_MAX_OWN;
        let keep = ui
            .add_enabled_ui(can_keep, |ui| {
                menu_item(
                    ui,
                    theme::icon::PLUS,
                    theme::TEXT_WEAK,
                    texts::QUICK_KEEP,
                    texts::QUICK_KEEP_HINT,
                    MENU_W,
                )
            })
            .inner;
        if keep {
            *action = ChatAction::KeepRequest(text);
            ui.close();
        }
    });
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
fn composer(
    ui: &mut egui::Ui,
    chat: &mut Chat,
    input: egui::Id,
    own: &[String],
    action: &mut ChatAction,
) {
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
        .corner_radius(4)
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
                quick_menu(ui, chat, input, own, action);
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

/// The tab. `unavailable` says why Claude cannot be reached (the editor's MCP server is down);
/// `own`: the user's own ready-made requests.
pub fn ui(
    ui: &mut egui::Ui,
    chat: &mut Chat,
    unavailable: Option<&str>,
    own: &[String],
) -> ChatAction {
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
            None => composer(ui, chat, input, own, &mut action),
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
                        ui.scope(|ui| empty_state(ui, chat, input, own, &mut action));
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

    #[derive(Default)]
    struct Panel {
        chat: Chat,
        sent: usize,
        /// Ready-made requests sent.
        asked: Vec<String>,
        own: Vec<String>,
    }

    /// The side panel as the app draws it: the tab bar, then the tab in its margin.
    fn side_panel(ui: &mut egui::Ui, chat: &mut Chat) -> ChatAction {
        egui::Frame::new()
            .fill(theme::PANEL)
            .show(ui, |ui| {
                let tabs = [
                    widgets::Tab {
                        label: texts::TAB_LIVERY,
                        count: None,
                    },
                    widgets::Tab {
                        label: texts::TAB_LAYERS,
                        count: None,
                    },
                    widgets::Tab {
                        label: texts::TAB_PINS,
                        count: Some(1),
                    },
                    widgets::Tab {
                        label: texts::TAB_CLAUDE,
                        count: None,
                    },
                ];
                widgets::tab_bar(ui, &tabs, 3);
                widgets::separator(ui);
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        super::ui(
                            ui,
                            chat,
                            None,
                            &["Numéro 23 en blanc sur les portières".to_owned()],
                        )
                    })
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
                |ui, p: &mut Panel| match super::ui(ui, &mut p.chat, None, &p.own) {
                    ChatAction::Send => {
                        p.sent += 1;
                        p.chat.input.clear();
                    }
                    ChatAction::Ask(text) => p.asked.push(text),
                    ChatAction::KeepRequest(text) => p.own.push(text),
                    ChatAction::ForgetRequest(i) => {
                        p.own.remove(i);
                    }
                    _ => {}
                },
                Panel::default(),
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

    fn panel() -> Harness<'static, Panel> {
        Harness::builder()
            .with_size(egui::vec2(320.0, 640.0))
            .allow_missing_glyphs()
            // (The model's combo box has no accessible name of its own.)
            .with_accessibility_check(false)
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, p: &mut Panel| match super::ui(ui, &mut p.chat, None, &p.own) {
                    ChatAction::Ask(text) => p.asked.push(text),
                    ChatAction::KeepRequest(text) => p.own.push(text),
                    ChatAction::ForgetRequest(i) => {
                        p.own.remove(i);
                    }
                    _ => {}
                },
                Panel::default(),
            )
    }

    #[test]
    fn ready_made_requests_are_sent_written_kept_and_forgotten() {
        let mut h = panel();
        h.run();
        // In an empty conversation they are offered at once: one click asks.
        h.get_by_label(texts::QUICK_REVIEW).click();
        h.run();
        assert_eq!(h.state().asked, [texts::QUICK_REVIEW_TEXT]);
        assert!(h.state().chat.input.is_empty());
        // The concepts wait for a brief: written in the field, not sent.
        h.get_by_label(texts::QUICK_CONCEPTS).click();
        h.run();
        assert_eq!(h.state().asked.len(), 1);
        assert_eq!(h.state().chat.input, texts::QUICK_CONCEPTS_TEXT);
        // What is written can be kept as a request of one's own...
        h.state_mut().chat.input = "Numéro 23 en blanc sur les portières".into();
        h.run();
        h.get_by_label(texts::QUICK_MENU).click();
        h.run();
        h.get_by_label(texts::QUICK_KEEP).click();
        h.run();
        assert_eq!(h.state().own, ["Numéro 23 en blanc sur les portières"]);
        // ... offered with the others, in the conversation too, and written back by a click.
        h.state_mut().chat.input.clear();
        h.state_mut().chat.items = vec![Item::Assistant {
            text: "Oui ?".into(),
        }];
        h.run();
        assert!(h.query_by_label(texts::QUICK_REVIEW).is_none());
        h.get_by_label(texts::QUICK_MENU).click();
        h.run();
        h.get_by_label(texts::QUICK_SPONSORS).click();
        h.run();
        assert_eq!(h.state().asked.len(), 2);
        h.get_by_label(texts::QUICK_MENU).click();
        h.run();
        h.get_by_label("Numéro 23 en blanc sur les portières")
            .click();
        h.run();
        assert_eq!(h.state().chat.input, "Numéro 23 en blanc sur les portières");
        // Already kept: not twice. Forgotten with its cross.
        h.get_by_label(texts::QUICK_MENU).click();
        h.run();
        h.get_by_label(&texts::quick_forget("Numéro 23 en blanc sur les portières"))
            .click();
        h.run();
        assert!(h.state().own.is_empty());
    }

    #[test]
    fn a_long_request_of_ones_own_is_named_by_its_start() {
        assert_eq!(own_label("Toit noir\nmat"), "Toit noir");
        let long = "a".repeat(60);
        assert_eq!(own_label(&long).chars().count(), 46);
        assert!(own_label(&long).ends_with('…'));
    }
}
