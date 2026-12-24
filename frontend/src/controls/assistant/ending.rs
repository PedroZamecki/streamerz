//! How a request ended: how long it took, what it changed with a way back for each, and what can be done
//! next.
use super::*;

/// Changes shown before "Show all".
const FEW: usize = 4;

fn what(change: &Value) -> &'static str {
    match (field(change, "state"), field(change, "what")) {
        ("undone", _) => tr("ai.end.undone"),
        ("stale", _) => tr("ai.end.stale"),
        (_, "created") => tr("ai.end.created"),
        (_, "deleted") => tr("ai.end.deleted"),
        (_, "done") => tr("ai.end.did"),
        _ => tr("ai.end.changed"),
    }
}

fn kind(change: &Value) -> &'static str {
    match field(change, "kind") {
        "action" => tr("ai.item.action"),
        "command" => tr("ai.item.command"),
        "timer" => tr("ai.item.timer"),
        "queue" => tr("ai.item.queue"),
        "overlay" => tr("ai.item.overlay"),
        "group" => tr("ai.item.group"),
        "user_group" => tr("ai.item.user_group"),
        "file_watcher" => tr("ai.item.file_watcher"),
        "file_tail" => tr("ai.item.file_tail"),
        _ => "",
    }
}

fn can_undo(change: &Value) -> bool {
    change["undo"] == true && !matches!(field(change, "state"), "undone" | "stale")
}

impl AiDrawer {
    fn undo(&mut self, entry: &str, change: &str, cx: &mut Context<Self>) {
        self.act(
            "undo",
            json!({"sessionId": self.model["sessionId"], "entryId": entry, "changeId": change}),
        );
        cx.notify();
    }

    fn change_row(&self, at: usize, entry: &str, change: &Value, cx: &mut Context<Self>) -> AnyElement {
        let open = change["open"].clone();
        let opens = open.is_object();
        let undo = can_undo(change);
        let gone = change["state"] == "undone";
        let name = field(change, "name").to_owned();
        let (entry, id) = (entry.to_owned(), field(change, "id").to_owned());
        let quiet = crate::theme::quiet(cx);
        let kind_text = kind(change);
        let tooltip = format!("{} {name}", what(change));
        let view = cx.entity().downgrade();
        let menu_open = open.clone();
        let (menu_entry, menu_id) = (entry.clone(), id.clone());
        div()
            .id(("ai-change", at))
            .test_support()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .min_h(px(26.))
            .px(px(SPACE_XS))
            .rounded(px(6.))
            .aria_label(tooltip.clone())
            .tooltip(tip::tip(tooltip, true))
            .when(opens, |row| {
                row.role(Role::Button)
                    .cursor_pointer()
                    .hover(|row| row.bg(crate::theme::row_surface_hover(cx)))
                    .on_click(move |_, window, cx| window.dispatch_action(Box::new(crate::OpenPage(open.clone())), cx))
            })
            .child(icon(mention::icon_of(field(change, "kind"))).text_color(crate::theme::icon_tone(cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap(px(SPACE_XS))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(gone, |name| name.line_through().text_color(quiet))
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(FONT_CAPTION))
                            .text_color(quiet)
                            .child(if kind_text.is_empty() {
                                what(change).to_owned()
                            } else {
                                format!("{kind_text}, {}", what(change).to_lowercase())
                            }),
                    ),
            )
            .when(undo, |row| {
                row.child(
                    div().keeps_presses().child(
                        Button::new(("ai-undo", at))
                            .ghost()
                            .xsmall()
                            .label(tr("ai.tool.undo"))
                            .on_click(cx.listener(move |drawer, _, _, cx| drawer.undo(&entry, &id, cx))),
                    ),
                )
            })
            .context_menu(move |mut menu, _, _| {
                if opens {
                    let open = menu_open.clone();
                    menu = menu.item(
                        PopupMenuItem::new(tr("ai.end.open"))
                            .icon(icon("external-link"))
                            .on_click(move |_, window, cx| {
                                window.dispatch_action(Box::new(crate::OpenPage(open.clone())), cx)
                            }),
                    );
                }
                if undo {
                    let (view, entry, id) = (view.clone(), menu_entry.clone(), menu_id.clone());
                    menu = menu.item(
                        PopupMenuItem::new(tr("ai.tool.undo"))
                            .icon(icon("rotate-ccw"))
                            .on_click(move |_, _, cx| {
                                let _ = view.update(cx, |drawer, cx| drawer.undo(&entry, &id, cx));
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    /// `last`: nothing came after it, so it says what can be done next.
    pub(super) fn ending(&self, index: usize, entry: &Value, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = field(entry, "id").to_owned();
        let state = field(entry, "state");
        let quiet = crate::theme::quiet(cx);
        let time = live::length(entry["seconds"].as_u64().unwrap_or(0).max(1));
        let (tone, title) = match state {
            "stopped" => ("standby", trf("ai.end.stopped", &[("time", &time)])),
            "error" => ("down", tr("ai.end.error").to_owned()),
            _ => ("up", trf("ai.end.done", &[("time", &time)])),
        };
        let (name, color) = health::appearance(tone, cx);
        let steps = match entry["steps"].as_u64().unwrap_or(0) {
            0 => String::new(),
            1 => tr("ai.live.steps_one").to_owned(),
            n => trf("ai.live.steps", &[("count", &n.to_string())]),
        };
        let changes = items(entry, "changes");
        let whole = self.all_changes.contains(&id);
        let shown = if whole || changes.len() <= FEW + 1 {
            changes.len()
        } else {
            FEW
        };
        let rows: Vec<_> = changes[..shown]
            .iter()
            .enumerate()
            .map(|(n, change)| self.change_row(index * 256 + n, &id, change, cx))
            .collect();
        let several = changes.iter().filter(|change| can_undo(change)).count() > 1;
        let text = field(entry, "text").to_owned();
        let next = last && !self.busy();
        let plan = entry["plan"] == true;
        let mut buttons: Vec<AnyElement> = Vec::new();
        if next && state == "error" {
            if entry["signIn"] == true {
                let agent = self.model["agentId"].clone();
                buttons.push(
                    Button::new("ai-sign-in")
                        .small()
                        .primary()
                        .icon(icon("log-in"))
                        .label(tr("ai.sign_in"))
                        .on_click(cx.listener(move |drawer, _, _, _| {
                            send(
                                json!({"request": "StreamerzCoreAction", "domain": "mcp", "action": "open_terminal",
                                "itemId": agent, "id": format!("{}-act:sign_in", drawer.prefix)}),
                            )
                        }))
                        .into_any_element(),
                );
                buttons.push(self.go_on(tr("ai.retry"), false, cx).into_any_element());
            } else {
                buttons.push(self.go_on(tr("ai.retry"), true, cx).into_any_element());
            }
        } else if next && state == "stopped" {
            buttons.push(self.go_on(tr("ai.continue"), true, cx).into_any_element());
        } else if next && plan && self.model["plan"] == true {
            buttons.push(
                Button::new("ai-do-plan")
                    .small()
                    .primary()
                    .icon(icon("play"))
                    .label(tr("ai.plan.do"))
                    .disabled(self.sending)
                    .on_click(cx.listener(|drawer, _, _, cx| drawer.do_plan(cx)))
                    .into_any_element(),
            );
            buttons.push(
                Button::new("ai-change-plan")
                    .small()
                    .outline()
                    .label(tr("ai.plan.change"))
                    .on_click(cx.listener(|drawer, _, window, cx| drawer.focus(window, cx)))
                    .into_any_element(),
            );
        }
        let boxed = !changes.is_empty() || !text.is_empty() || !buttons.is_empty() || plan;
        div()
            .id(("ai-end", index))
            .test_support()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .when(boxed, |card| {
                card.p(px(SPACE_SM))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(crate::theme::row_border(cx))
                    .bg(crate::theme::row_surface(cx))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_XS))
                    .text_size(px(FONT_CAPTION))
                    .line_height(px(LINE_CAPTION))
                    .text_color(quiet)
                    .child(icon(name).size(px(12.)).text_color(color))
                    .child(div().min_w_0().truncate().child(title))
                    .child(div().flex_1())
                    .child(div().flex_shrink_0().child(steps)),
            )
            .when(!text.is_empty(), |card| {
                card.child(
                    div()
                        .px(px(SPACE_XS))
                        .child(markdown::plain(&format!("ai-end-text-{index}"), &text)),
                )
            })
            .when(plan && changes.is_empty(), |card| {
                card.child(div().px(px(SPACE_XS)).child(notice::note(tr("ai.plan.about"), cx)))
            })
            .children(rows)
            .when(shown < changes.len() || several, |card| {
                let (open, all) = (id.clone(), id.clone());
                card.child(
                    div()
                        .flex()
                        .justify_between()
                        .when(shown < changes.len(), |row| {
                            row.child(
                                Button::new(("ai-all-changes", index))
                                    .ghost()
                                    .xsmall()
                                    .label(trf("ai.end.show_all", &[("count", &changes.len().to_string())]))
                                    .on_click(cx.listener(move |drawer, _, _, cx| {
                                        drawer.all_changes.insert(open.clone());
                                        drawer.stay = true;
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(div())
                        .when(several, |row| {
                            row.child(
                                Button::new(("ai-undo-all", index))
                                    .ghost()
                                    .xsmall()
                                    .label(tr("ai.end.undo_all"))
                                    .on_click(cx.listener(move |drawer, _, _, cx| drawer.undo(&all, "", cx))),
                            )
                        }),
                )
            })
            .when(!buttons.is_empty(), |card| {
                card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(SPACE_XS))
                        .pt(px(SPACE_XS))
                        .children(buttons),
                )
            })
            .into_any_element()
    }

    /// Carries out the plan the chat ends with.
    fn do_plan(&mut self, cx: &mut Context<Self>) {
        if self.sending || self.busy() {
            return;
        }
        self.sending = true;
        self.following = true;
        self.act(
            "do_plan",
            json!({"origin": self.origin, "sessionId": self.model["sessionId"], "agentId": self.model["agentId"]}),
        );
        cx.notify();
    }
}
