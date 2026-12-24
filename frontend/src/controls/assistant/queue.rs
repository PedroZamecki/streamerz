//! Messages that wait for the work before them, right above the message box.
use super::*;

impl AiDrawer {
    fn queued(&mut self, action: &str, id: &str, cx: &mut Context<Self>) {
        self.act(action, json!({"sessionId": self.model["sessionId"], "queuedId": id}));
        cx.notify();
    }

    /// The chat at work when it is another one: what it does, and the way there.
    pub(super) fn elsewhere(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let working = self.model["workingId"]
            .as_str()
            .filter(|id| self.model["sessionId"] != *id)?;
        let chat = items(&self.model, "sessions")
            .iter()
            .find(|chat| chat["id"] == working)?;
        let asks = chat["state"] == "asking";
        let (name, color) = health::appearance(if asks { "attention" } else { "busy" }, cx);
        let key = if asks { "ai.other.asking" } else { "ai.other.working" };
        let id = working.to_owned();
        Some(
            div()
                .id("ai-elsewhere")
                .test_support()
                .role(Role::Button)
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .h(px(24.))
                .px(px(SPACE_XS))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|line| line.bg(crate::theme::row_surface(cx)))
                .text_size(px(FONT_CAPTION))
                .on_click(cx.listener(move |drawer, _, window, cx| drawer.go_to(Some(&id), window, cx)))
                .child(icon(name).size(px(12.)).text_color(color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(trf(key, &[("chat", field(chat, "title"))])),
                )
                .child(icon("chevron-right"))
                .into_any_element(),
        )
    }

    pub(super) fn queue(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let queue = &self.model["queue"];
        let waiting = items(queue, "items");
        if waiting.is_empty() {
            return None;
        }
        let held = queue["held"] == true;
        let after = field(queue, "after");
        let when = if held {
            tr("ai.queue.held").to_owned()
        } else if after.is_empty() {
            tr("ai.queue.then").to_owned()
        } else {
            trf("ai.queue.after", &[("chat", after)])
        };
        let quiet = crate::theme::quiet(cx);
        // Another chat's work isn't interrupted from here.
        let now = after.is_empty();
        let rows: Vec<_> = waiting
            .iter()
            .enumerate()
            .map(|(index, one)| {
                let id = field(one, "id").to_owned();
                let files = items(one, "files").len();
                let actions = [
                    ("send_now", "arrow-up", tr("ai.queue.now")),
                    ("take_queued", "pencil", tr("ai.queue.edit")),
                    ("drop_queued", "x", tr("ai.queue.remove")),
                ];
                let shown = actions
                    .into_iter()
                    .filter(move |(action, _, _)| now || *action != "send_now");
                let buttons: Vec<_> = shown
                    .clone()
                    .enumerate()
                    .map(|(n, (action, name, label))| {
                        let id = id.clone();
                        let about = if action == "send_now" && self.busy() {
                            format!("{label}\n{}", tr("ai.queue.now_about"))
                        } else {
                            label.to_owned()
                        };
                        Button::new((action, index * 4 + n))
                            .ghost()
                            .xsmall()
                            .icon(icon(name))
                            .tooltip(about)
                            .accessibility_label(label)
                            .on_click(cx.listener(move |drawer, _, _, cx| drawer.queued(action, &id, cx)))
                    })
                    .collect();
                let view = cx.entity().downgrade();
                div()
                    .id(("ai-queued", index))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .min_h(px(CONTROL_HEIGHT))
                    .pl(px(SPACE_SM))
                    .pr(px(2.))
                    .rounded(px(8.))
                    .bg(crate::theme::row_surface(cx))
                    .tooltip(tip::tip(field(one, "text").to_owned(), true))
                    .child(div().flex_1().min_w_0().truncate().child(field(one, "text").to_owned()))
                    .when(files > 0, |row| {
                        row.child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(2.))
                                .text_size(px(FONT_CAPTION))
                                .text_color(quiet)
                                .child(icon("paperclip").size(px(12.)))
                                .child(files.to_string()),
                        )
                    })
                    .child(div().flex().flex_shrink_0().children(buttons))
                    .context_menu(move |mut menu, _, _| {
                        for (action, name, label) in shown.clone() {
                            let (view, id) = (view.clone(), id.clone());
                            menu = menu.item(PopupMenuItem::new(label).icon(icon(name)).on_click(move |_, _, cx| {
                                let _ = view.update(cx, |drawer, cx| drawer.queued(action, &id, cx));
                            }));
                        }
                        menu
                    })
            })
            .collect();
        Some(
            div()
                .id("ai-queue")
                .test_support()
                .flex()
                .flex_col()
                .gap(px(SPACE_XS))
                .child(
                    div()
                        .flex()
                        .gap(px(SPACE_XS))
                        .text_size(px(FONT_CAPTION))
                        .line_height(px(LINE_CAPTION))
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_weight(FontWeight::BOLD)
                                .child(tr("ai.queue.title")),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(if held {
                                    crate::theme::health("attention", cx)
                                } else {
                                    quiet
                                })
                                .child(when),
                        ),
                )
                .children(rows)
                .into_any_element(),
        )
    }
}
