//! A private camera view pinned above the gallery. The window alone owns consent,
//! the shared buffer and its lifetime. Only the latest selection waits behind a request.
use super::*;
use crate::controls::{moving, slot::Slot};

#[derive(Default)]
pub(super) struct Mirror {
    on: bool,
    lost: bool,
    feed: Option<feed::Feed>,
    name: String,
    selected: String,
    hover: String,
    pending: Option<(u64, String)>,
    revision: Option<u64>,
    ticket: String,
    last_ticket: String,
    slot: Option<Entity<Slot<Sections>>>,
}

impl Mirror {
    fn look(&self) -> &str {
        if self.hover.is_empty() {
            &self.selected
        } else {
            &self.hover
        }
    }

    fn stop(&mut self, lost: bool, cx: &mut App) {
        if let Some(image) = self.feed.take().and_then(|f| f.image().cloned()) {
            moving::let_go(vec![image], cx);
        }
        *self = Self {
            lost,
            slot: self.slot.take(),
            ..Self::default()
        };
    }
}

impl Sections {
    #[cfg(feature = "test-support")]
    pub(crate) fn camera_on(&self) -> bool {
        self.studio.mirror.as_ref().is_some_and(|m| m.on)
    }

    pub(crate) fn camera_slot(&mut self, cx: &mut Context<Self>) -> Option<Entity<Slot<Self>>> {
        (self.model["sections"][0]["mirror"].is_object() && !self.making()).then(|| {
            self.studio
                .mirror
                .get_or_insert_with(Default::default)
                .slot
                .get_or_insert_with(|| Slot::new(Self::camera_bar, cx))
                .clone()
        })
    }

    pub(in crate::controls) fn sync_camera(&mut self, model: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let next = &model["sections"][0]["mirror"];
        if self.studio.activation.is_none() {
            self.studio.activation = Some(cx.observe_window_activation(window, |s, w, cx| {
                if !w.is_window_active() {
                    if let Some(m) = s.studio.mirror.as_mut().filter(|m| m.on || m.feed.is_some()) {
                        m.stop(false, cx);
                        cx.notify();
                    }
                }
            }));
            cx.on_release(|s, cx| {
                if let Some(m) = s.studio.mirror.as_mut() {
                    m.stop(false, cx);
                }
                if let Some(maker) = s.studio.maker.take() {
                    maker.release(cx);
                }
            })
            .detach();
        }
        let Some(m) = self.studio.mirror.as_mut().filter(|m| m.on) else {
            return;
        };
        let old = &self.model["sections"][0]["mirror"];
        if next["camera"] != old["camera"] || next["connectionId"] != old["connectionId"] {
            m.stop(false, cx);
            return;
        }
        let ticket = text(&next["pick"]["ticket"]);
        if !ticket.is_empty() && m.last_ticket != ticket {
            m.last_ticket = ticket.into();
            m.ticket = ticket.into();
            m.selected = text(&next["pick"]["look"]).into();
            m.hover.clear();
        } else if next["layers"] == old["layers"] && next["faces"] == old["faces"] {
            return;
        }
        self.ask_camera(cx);
    }

    pub(in crate::controls) fn camera_press(
        &mut self,
        button: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let id = text(&button["id"]);
        let m = self.studio.mirror.get_or_insert_with(Default::default);
        if id == "mirror.stop" {
            m.stop(false, cx);
            cx.notify();
            return true;
        }
        let Some(look) = id.strip_prefix("try:") else {
            return false;
        };
        m.on = true;
        m.lost = false;
        m.selected = look.into();
        m.ticket.clear();
        m.hover.clear();
        window.focus(self.studio.focus.get_or_insert_with(|| cx.focus_handle()), cx);
        self.ask_camera(cx);
        true
    }

    pub(super) fn stop_camera(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = self.studio.mirror.as_mut() {
            m.stop(false, cx);
            cx.notify();
        }
    }

    pub(crate) fn hover_look(&mut self, look: &str, over: bool, cx: &mut Context<Self>) {
        let Some(m) = self.studio.mirror.as_mut().filter(|m| m.on) else {
            return;
        };
        if !over && m.hover != look {
            return;
        }
        let old = m.look().to_owned();
        m.hover = if over { look.into() } else { String::new() };
        if old != m.look() {
            m.ticket.clear();
            self.ask_camera(cx);
        }
    }

    pub(super) fn ask_camera(&mut self, cx: &mut Context<Self>) {
        let Some(m) = &mut self.studio.mirror else { return };
        cx.notify();
        m.revision = None;
        if m.pending.is_some() {
            return;
        }
        let mirror = &self.model["sections"][0]["mirror"];
        self.studio.serial += 1;
        let id = self.studio.serial;
        m.pending = Some((id, m.look().to_owned()));
        send(
            json!({"request":"StreamerzFaceView","id":format!("{}:camera:{id}",self.route),
            "camera":mirror["camera"],"connectionId":mirror["connectionId"],"look":m.look(),"name":m.name}),
        );
    }

    pub(in crate::controls) fn camera_answer(&mut self, ticket: &str, value: Value, cx: &mut Context<Self>) {
        let Some(m) = &mut self.studio.mirror else { return };
        let Some((id, look)) = &m.pending else { return };
        if ticket.parse().ok() != Some(*id) {
            return;
        }
        let again = look != m.look();
        m.pending = None;
        let name = text(&value["shared"]["name"]);
        if m.feed.is_none() {
            m.feed = feed::Feed::camera(&value);
            m.name = name.into();
        }
        m.revision = value["revision"].as_u64();
        if m.feed.is_none() || m.name != name || m.revision.is_none() {
            m.stop(true, cx);
            cx.notify();
            return;
        }
        self.start_reading(cx);
        if again {
            self.ask_camera(cx)
        }
    }

    pub(super) fn camera_frame(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let m = self.studio.mirror.as_mut()?;
        let feed = m.feed.as_mut()?;
        let last = feed.image().cloned();
        match feed.next(last.as_deref()) {
            Err(_) => {
                m.stop(true, cx);
                cx.notify();
                return None;
            }
            Ok(Some(next)) if last.is_none() || next.takes == moving::Takes::Draw => cx.notify(),
            Ok(Some(next)) if next.takes == moving::Takes::Present => moving::present_again(cx),
            _ => {}
        }
        if m.revision.is_some() && feed.revision() == m.revision {
            m.revision = None;
            if !m.ticket.is_empty() {
                send(
                    json!({"request":"StreamerzFaceView","id":format!("{}:shown",self.route),
                    "shown":std::mem::take(&mut m.ticket)}),
                );
            }
            cx.notify();
        }
        Some(feed.pace())
    }

    fn camera_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(m) = &self.studio.mirror else {
            return div().into_any_element();
        };
        let spec = &self.model["sections"][0]["mirror"];
        let pick = format!("try:{}", m.look());
        let tile = list(&self.model["sections"])
            .iter()
            .flat_map(|s| list(&s["tiles"]))
            .find(|t| t["id"] == pick);
        let mut buttons = vec![];
        if m.on {
            buttons.push(json!({"id":"mirror.stop","label":tr("face.try.stop"),"icon":"x","keepLabel":true}));
            if tile.is_some_and(|t| t["on"] != true) && m.selected == m.look() {
                buttons.push(json!({"id":format!("publish:{}",m.look()), "label":tr("face.try.use"),
                    "icon":"check","keepLabel":true,"primary":true,"enabled":m.pending.is_none() && m.revision.is_none() && m.feed.is_some()}));
            }
        }
        let mut bar = div().w_full().flex().flex_col().gap(px(SPACE_SM));
        let title = match tile {
            Some(t) if t["on"] == true => format!("{} ({})", text(&t["label"]), tr("face.try.live")),
            Some(t) => text(&t["label"]).to_owned(),
            None => tr("face.try").to_owned(),
        };
        let about = if m.on && m.selected.is_empty() {
            tr("face.try.pick")
        } else {
            text(&spec["camera"])
        };
        let heading = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(SPACE_SM))
            .min_h(px(CONTROL_HEIGHT))
            .child(div().font_weight(FontWeight::BOLD).child(title))
            .child(notice::note(about, cx).w_auto().truncate())
            .when(m.on, |line| {
                line.child(div().ml_auto().max_w_full().child(self.control(
                    &json!({"control":{"type":"buttons","buttons":buttons}}),
                    "mirror",
                    cx,
                )))
            });
        bar = bar.child(heading);
        if m.on {
            let focus = self.studio.focus.get_or_insert_with(|| cx.focus_handle()).clone();
            bar = bar
                .track_focus(&focus)
                .on_key_down(cx.listener(|s, ev: &KeyDownEvent, w, cx| {
                    if w.has_active_dialog(cx) || ev.keystroke.modifiers != Default::default() {
                        return;
                    }
                    let step = match ev.keystroke.key.as_str() {
                        "left" | "up" => -1,
                        "right" | "down" => 1,
                        _ => return,
                    };
                    let Some(m) = &s.studio.mirror else { return };
                    let ids: Vec<_> = list(&s.model["sections"])
                        .iter()
                        .flat_map(|s| list(&s["tiles"]))
                        .map(|t| text(&t["id"]))
                        .collect();
                    if ids.is_empty() {
                        return;
                    }
                    let current = format!("try:{}", m.selected);
                    let at = ids
                        .iter()
                        .position(|id| *id == current)
                        .map_or(0, |i| (i as i32 + step).rem_euclid(ids.len() as i32) as usize);
                    s.camera_press(&json!({"id":ids[at]}), w, cx);
                    cx.stop_propagation();
                }));
        }
        // The same room with the preview on or off: the looks below never move from under the pointer.
        let height = (self.fit * 9. / 16.).min(f32::from(window.viewport_size().height) * 0.36);
        bar.child(self.camera_room(self.fit, height, cx)).into_any_element()
    }

    /// The camera's picture in a room of this size, or what to do to see it.
    pub(super) fn camera_room(&self, width: f32, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(m) = &self.studio.mirror else {
            return div().into_any_element();
        };
        let mut room = div()
            .w_full()
            .h(px(height))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(SPACE_SM))
            .overflow_hidden()
            .rounded(px(8.))
            .bg(cx.theme().sidebar);
        if let Some(image) = m.feed.as_ref().and_then(feed::Feed::image).cloned() {
            let size = image.size(0);
            let ratio = size.width.0 as f32 / size.height.0 as f32;
            let h = (width / ratio).min(height);
            room = room.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        if !crate::controls::overlay::WINDOW_SHOT.load(std::sync::atomic::Ordering::Relaxed) {
                            moving::paint(&image, bounds, Corners::default(), window);
                        }
                    },
                )
                .w(px(h * ratio))
                .h(px(h)),
            );
        } else if m.on {
            room = room.child(notice::note(tr("face.try.wait"), cx).w_auto());
        } else {
            let said = tr(if m.lost { "face.try.lost" } else { "face.privacy" });
            room = room
                .px(px(SPACE_LG))
                .child(self.control(
                    &json!({"control":{"type":"buttons","buttons":[
                        {"id":format!("try:{}", if self.making() { "draft" } else { "" }),"label":tr("face.try.start"),"icon":"camera","keepLabel":true}]}}),
                    "mirror",
                    cx,
                ))
                .child(notice::note(said, cx).text_center());
        }
        room.into_any_element()
    }
}
