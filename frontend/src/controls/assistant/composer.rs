//! The draft, attachments and controls shared by both chat surfaces.
use super::*;
impl AiDrawer {
    /// The exact text that would go with the next message, and how much was held back.
    pub(super) fn show_packet(&self, packet: &Value, window: &mut Window, cx: &mut App) {
        let summary = packet["summary"].as_str().unwrap_or_default().to_owned();
        let text = format!(
            "{}\n\n```json\n{}\n```",
            trf(
                "ai.inspect.about",
                &[
                    ("count", &packet["withheld"].as_u64().unwrap_or(0).to_string()),
                    ("size", &packet["bytes"].as_u64().unwrap_or(0).to_string()),
                ]
            ),
            packet["json"].as_str().unwrap_or_default()
        );
        window.open_dialog(cx, move |dialog, window, cx| {
            let height = dialog::fit_height(160., 200., 640., window);
            dialog::shell(dialog, summary.clone(), 640., window, cx)
                .child(dialog::body(
                    div()
                        .id("ai-inspect")
                        .max_h(px(height))
                        .overflow_y_scroll()
                        .child(markdown::view("ai-inspect-text", text.clone(), cx)),
                ))
                .footer(dialog::close_footer(cx))
        });
    }

    fn mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            ("confirm", "shield", tr("ai.mode.ask"), tr("ai.mode.confirm_about")),
            ("direct", "zap", tr("ai.mode.direct"), tr("ai.mode.direct_about")),
            ("full", "circle-alert", tr("ai.mode.full"), tr("ai.mode.full_about")),
            ("plan", "list-checks", tr("ai.mode.plan"), tr("ai.mode.plan_about")),
        ];
        let (mode, name, label, about) = modes
            .iter()
            .copied()
            .find(|m| m.0 == self.model["mode"])
            .unwrap_or(modes[0]);
        let view = cx.entity().downgrade();
        let compact = self.host_size.get().width < px(470.);
        Button::new("ai-mode")
            .when(compact, |button| button.w(px(42.)).px_0())
            .when(!compact, |button| button.label(label))
            .small()
            .ghost()
            .icon(icon(name).when(mode == "full", |i| i.text_color(crate::theme::health("attention", cx))))
            .accessibility_label(label)
            .tooltip(format!("{label}\n{about}"))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |mut menu, _, _| {
                for (id, name, label, about) in modes {
                    let view = view.clone();
                    menu = menu.item(
                        PopupMenuItem::element(move |_, cx| {
                            div()
                                .id(id)
                                .test_support()
                                .role(Role::MenuItemRadio)
                                .aria_label(label)
                                .flex()
                                .flex_col()
                                .py(px(SPACE_SM))
                                .gap(px(SPACE_XS))
                                .w(px(272.))
                                .aria_selected(id == mode)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(SPACE_SM))
                                        .child(icon(name).when(id == "full", |i| {
                                            i.text_color(crate::theme::health("attention", cx))
                                        }))
                                        .child(div().flex_1().font_weight(FontWeight::BOLD).child(label))
                                        .when(id == mode, |row| row.child(icon("check"))),
                                )
                                .child(div().pl(px(14. + SPACE_SM)).child(notice::note(about, cx)))
                        })
                        .on_click(move |_, _, cx| {
                            let _ = view.update(cx, |d, _| d.act("set_mode", json!({"mode":id})));
                        }),
                    );
                }
                menu
            })
    }

    fn context_chip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let context = &self.model["context"];
        let on = self.model["includeContext"] != false && context["state"] != "off";
        let summary = field(context, "summary");
        let page = summary.split_once(':').map_or(summary, |(page, _)| page);
        let label = if on { page } else { tr("ai.context.off") };
        let tooltip = if context["trimmed"] == true {
            format!("{summary}\n{}", tr("ai.ui.trimmed"))
        } else {
            summary.to_owned()
        };
        let view = cx.entity().downgrade();
        let menu = move |menu: gpui_kit::component::menu::PopupMenu,
                         _: &mut Window,
                         _: &mut Context<gpui_kit::component::menu::PopupMenu>| {
            let view = view.clone();
            menu.item(
                PopupMenuItem::new(tr("ai.inspect"))
                    .icon(icon("search"))
                    .disabled(!on)
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |d, _| d.act("inspect", json!({"origin":d.origin})));
                    }),
            )
        };
        div()
            .id("ai-context")
            .flex()
            .items_center()
            .min_w_0()
            .max_w(px(190.))
            .rounded(px(6.))
            .bg(crate::theme::badge_bg(cx))
            .text_size(px(FONT_CAPTION))
            .text_color(crate::theme::quiet(cx))
            .child(
                div()
                    .id("ai-page")
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .px(px(SPACE_XS))
                    .h(px(24.))
                    .min_w_0()
                    .cursor_pointer()
                    .tooltip(tip::tip(tooltip, true))
                    .child(icon(if on { "link" } else { "unlink" }))
                    .child(div().min_w_0().truncate().child(label.to_owned()))
                    .on_click(cx.listener(move |d, _, _, _| d.act("context", json!({"include":!on})))),
            )
            .when(on, |r| {
                r.child(
                    tool("ai-inspect", "chevron-down", tr("ai.inspect"))
                        .xsmall()
                        .dropdown_menu_with_anchor(Anchor::BottomLeft, menu.clone()),
                )
            })
            .context_menu(menu)
    }

    pub(super) fn composer(&self, cx: &mut Context<Self>) -> Div {
        let agent = self.active_agent();
        let model = models::current(&self.model, agent);
        let name = field(agent, "name");
        let label = [field(&self.model, "modelName"), field(model, "name"), name]
            .into_iter()
            .find(|text| !text.is_empty())
            .unwrap_or_default();
        let level = match field(&self.model, "effort") {
            "" => field(model, "defaultEffort"),
            picked => picked,
        };
        let level = (!level.is_empty()).then(|| models::effort_name(level).to_owned());
        let mut model_tip = if label == name {
            label.to_owned()
        } else {
            format!("{name}\n{label}")
        };
        if let Some(level) = &level {
            model_tip = format!("{model_tip}\n{}: {level}", tr("ai.ui.reasoning"));
        }
        let mut chips = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(SPACE_XS))
            .child(
                tool("ai-recipes", "book-open", tr("ai.recipes"))
                    .on_click(cx.listener(|d, _, w, cx| d.open(Menu::Recipes, w, cx))),
            )
            .child(
                tool("ai-attach", "paperclip", tr("ai.files.attach"))
                    .on_click(cx.listener(|d, _, w, cx| d.pick_files(w, cx))),
            )
            .child(self.context_chip(cx));
        if let Some(recipe) = self.selected_recipe() {
            let label = field(recipe, "label").to_owned();
            chips = chips.child(
                div()
                    .id("ai-recipe-chip")
                    .flex()
                    .items_center()
                    .min_w_0()
                    .max_w(px(200.))
                    .pl(px(SPACE_SM))
                    .bg(crate::theme::badge_bg(cx))
                    .rounded(px(6.))
                    .text_size(px(FONT_CAPTION))
                    .tooltip(tip::tip(label.clone(), true))
                    .child(div().min_w_0().truncate().child(label))
                    .child(
                        tool("ai-recipe-remove", "x", tr("ai.ui.remove"))
                            .xsmall()
                            .on_click(cx.listener(|d, _, _, cx| {
                                d.recipe = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        let empty = self.composer.read(cx).value().trim().is_empty() && self.files.is_empty();
        let round = |button: Button| button.w(px(CONTROL_HEIGHT)).h(px(CONTROL_HEIGHT)).px_0().rounded_full();
        // While it works an empty box can only stop it, and words can also wait or go in.
        let stop = self.busy().then(|| {
            round(tool("ai-stop", "square", tr("ai.stop")).outline())
                .disabled(self.model["state"] == "stopping")
                .on_click(cx.listener(|d, _, _, _| d.stop()))
        });
        let send = (!self.busy() || !empty).then(|| {
            round(tool("ai-send", "arrow-up", tr("ai.send")).primary())
                .disabled(self.sending || self.attaching > 0 || !self.model.is_object())
                .tooltip(tr(if self.busy() {
                    "ai.composer.queue_hint"
                } else {
                    "ai.composer.hint"
                }))
                .on_click(cx.listener(|d, _, w, cx| d.send(false, w, cx)))
        });
        let view = cx.entity().downgrade();
        let above: Vec<AnyElement> = [self.elsewhere(cx), self.queue(cx), self.room(cx)]
            .into_iter()
            .flatten()
            .collect();
        div()
            .child(
                div()
                    .px(px(SPACE_MD))
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_XS))
                    .when(!above.is_empty(), |list| list.pb(px(SPACE_SM)))
                    .children(above),
            )
            .child(self.message_box(chips, stop, send, view, agent, label, level, model_tip, cx))
    }

    /// How full the chat is, once that slows it down.
    fn room(&self, cx: &App) -> Option<AnyElement> {
        let used = self.model["room"]["used"].as_f64()?;
        let of = self.model["room"]["of"].as_f64().filter(|of| *of > 0.)?;
        let percent = (used / of * 100.).round().min(100.);
        (percent >= 70.).then(|| {
            div()
                .id("ai-room")
                .test_support()
                .child(notice::note(&trf("ai.room", &[("percent", &percent.to_string())]), cx))
                .into_any_element()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn message_box(
        &self,
        chips: Div,
        stop: Option<Button>,
        send: Option<Button>,
        view: WeakEntity<Self>,
        agent: &Value,
        label: &str,
        level: Option<String>,
        model_tip: String,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .mx(px(SPACE_SM))
            .mb(px(SPACE_SM))
            .p(px(SPACE_SM))
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(crate::theme::row_surface(cx))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .children(self.editing_bar(cx))
            .child(chips)
            .children(self.attached_row(cx))
            .child(
                div()
                    .capture_action(cx.listener(|d, _: &MoveUp, w, cx| d.arrow(true, w, cx)))
                    .capture_action(cx.listener(|d, _: &MoveDown, w, cx| d.arrow(false, w, cx)))
                    .capture_action(cx.listener(|d, _: &IndentInline, w, cx| {
                        if d.picks_name() {
                            cx.stop_propagation();
                            d.take_name(None, w, cx);
                        }
                    }))
                    .capture_action(cx.listener(|d, _: &MovePageUp, _, cx| {
                        cx.stop_propagation();
                        d.scroll_by(-1., cx);
                    }))
                    .capture_action(cx.listener(|d, _: &MovePageDown, _, cx| {
                        cx.stop_propagation();
                        d.scroll_by(1., cx);
                    }))
                    .child(
                        Textarea::new(&self.composer)
                            .aria_label(tr("ai.composer.placeholder"))
                            .appearance(false)
                            .on_paste(move |item, _, cx| {
                                view.update(cx, |drawer, cx| drawer.paste(item, cx)).unwrap_or(false)
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .min_w_0()
                    .child(
                        div().flex_1().min_w_0().flex().child(
                            div()
                                .id("ai-model")
                                .test_support()
                                .role(Role::Button)
                                .aria_label(tr("ai.ui.models"))
                                .flex()
                                .items_center()
                                .min_w_0()
                                .gap(px(SPACE_XS))
                                .h(px(CONTROL_HEIGHT))
                                .px(px(SPACE_XS))
                                .rounded(cx.theme().radius)
                                .tooltip(tip::tip(model_tip, true))
                                .when(!self.busy() && !self.sending, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| s.bg(crate::theme::row_surface_hover(cx)))
                                        .on_click(cx.listener(|d, _, w, cx| d.open(Menu::Models, w, cx)))
                                })
                                .child(picker::logo(agent, cx))
                                .child(div().truncate().min_w_0().child(label.to_owned()))
                                .children(level.map(|level| {
                                    div().flex_shrink_0().text_color(crate::theme::quiet(cx)).child(level)
                                }))
                                .child(icon("chevron-down")),
                        ),
                    )
                    .child(self.mode(cx))
                    .children(stop)
                    .children(send),
            )
    }

    /// Up and Down in the message box: through the names while they are listed, else through what was sent.
    fn arrow(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.picks_name() {
            cx.stop_propagation();
            self.move_name(!up, cx);
        } else if self.recall(up, window, cx) {
            cx.stop_propagation();
        }
    }
}
