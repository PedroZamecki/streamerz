//! Making a look of one's own, in place of the gallery: the look on a drawn head or on the person's own camera at the
//! left, its settings at the right. The core keeps the draft. One request is on its way at a time, and only the
//! newest change waits behind it.
use super::*;
use crate::controls::{form::Edited, form::Pressed, moving, notice, page};
use crate::error::StreamerzError;

/// The width of the drawn head's picture, in centimetres on that head.
const HEAD: f32 = 42.35;

#[derive(Default)]
pub(super) struct Maker {
    model: Value,
    form: Option<Entity<Form>>,
    pose: Option<Entity<Form>>,
    edits: Vec<Subscription>,
    image: Option<std::sync::Arc<RenderImage>>,
    /// Where the pointer took hold, and where the look was then.
    held: Option<(Point<Pixels>, f64, f64)>,
    pending: Option<u64>,
    /// The next thing to ask, and whether the picture is behind what the form says.
    next: Option<Value>,
    stale: bool,
    touched: bool,
    camera: bool,
    /// Something bigger than a slider's change is on its way: the buttons wait for it.
    working: bool,
    problem: Option<StreamerzError>,
}

impl Maker {
    pub(super) fn release(self, cx: &mut App) {
        moving::let_go(self.image.into_iter().collect(), cx);
    }
}

fn pose_form() -> Value {
    let slider = |key: &str, label: &str, most: i32| json!({"key": key, "label": label, "value": 0, "widget": {"kind": "slider", "min": -most, "max": most, "step": 1, "suffix": "°"}});
    json!({"inline": true, "json": false, "fields": [slider("turn", tr("face.make.look_side"), 45), slider("tilt", tr("face.make.look_up"), 30)]})
}

impl Sections {
    pub(crate) fn making(&self) -> bool {
        self.studio.maker.is_some()
    }

    /// Back to the gallery. With something unsaved it asks first.
    pub(crate) fn leave_maker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(maker) = &self.studio.maker else { return };
        if !maker.touched || maker.model["blank"] == true {
            self.close_maker(cx);
            return;
        }
        let owner = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, window, cx| {
            let (discard, save) = (owner.clone(), owner.clone());
            let buttons =
                div()
                    .flex()
                    .justify_end()
                    .gap(px(SPACE_SM))
                    .child(
                        Button::new("maker-cancel")
                            .label(tr("dialogs.cancel"))
                            .on_click(|_, window, cx| dialog::dismiss(window, cx)),
                    )
                    .child(Button::new("maker-discard").label(tr("face.make.leave.yes")).on_click(
                        move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = discard.update(cx, |page, cx| page.close_maker(cx));
                        },
                    ))
                    .child(
                        Button::new("maker-save")
                            .primary()
                            .label(tr("btn.save"))
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                let _ = save.update(cx, |page, cx| page.ask_maker(json!({"op": "save"}), cx));
                            }),
                    );
            dialog::shell(dialog, tr("face.make").to_owned(), 448., window, cx)
                .child(dialog::body(tr("face.make.leave")))
                .footer(dialog::footer(None, buttons, cx))
        });
    }

    /// A look from someone else: what the file holds, before it is opened.
    fn ask_shared(&mut self, text: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        // One dropped on the gallery goes back there after a no.
        let fresh = value["op"] == "open";
        let again = json!({"op": value["op"], "path": value["path"], "agreed": true});
        let owner = cx.entity().downgrade();
        let text = text.to_owned();
        window.open_dialog(cx, move |dialog, window, cx| {
            let (no, yes, again) = (owner.clone(), owner.clone(), again.clone());
            let cancel = Button::new("maker-shared-no")
                .label(tr("dialogs.cancel"))
                .on_click(|_, window, cx| dialog::dismiss(window, cx));
            let open = Button::new("maker-shared-yes")
                .primary()
                .label(tr("face.make.shared.open"))
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let _ = yes.update(cx, |page, cx| page.ask_maker(again.clone(), cx));
                });
            let buttons = div().flex().justify_end().gap(px(SPACE_SM)).child(cancel).child(open);
            dialog::shell(dialog, tr("face.make").to_owned(), 448., window, cx)
                .on_cancel(move |_, _, cx| {
                    if fresh {
                        let _ = no.update(cx, |page, cx| page.drop_maker(cx));
                    }
                    true
                })
                .child(dialog::body(text.clone()))
                .footer(dialog::footer(None, buttons, cx))
        });
    }

    fn close_maker(&mut self, cx: &mut Context<Self>) {
        self.drop_maker(cx);
        send(json!({"request": "StreamerzFaceEditor", "op": "close", "id": format!("{}:make:0", self.route)}));
    }

    fn drop_maker(&mut self, cx: &mut Context<Self>) {
        if let Some(maker) = self.studio.maker.take() {
            let camera = maker.camera;
            maker.release(cx);
            if camera {
                self.stop_camera(cx);
            }
        }
        cx.notify();
    }

    /// A file dropped on the page: the gallery opens it as a look of one's own.
    pub(crate) fn take_file(&mut self, path: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) {
        let path = path.display().to_string();
        if self.studio.maker.is_some() {
            self.ask_maker(json!({"op": "file", "path": path}), cx);
        } else {
            self.open_maker(json!({"op": "open", "path": path}), window, cx);
        }
    }

    fn open_maker(&mut self, ask: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_camera(cx);
        self.drop_maker(cx);
        let pose = cx.new(|cx| Form::new(pose_form(), format!("{}:pose", self.route), window, cx));
        let turned = cx.subscribe(&pose, |page, _, _: &Edited, cx| page.redraw(cx));
        self.studio.maker = Some(Box::new(Maker {
            pose: Some(pose),
            edits: vec![turned],
            ..Maker::default()
        }));
        // Escape and Back work before anything in it was pressed.
        window.focus(self.studio.focus.get_or_insert_with(|| cx.focus_handle()), cx);
        self.ask_maker(ask, cx);
    }

    pub(in crate::controls) fn maker_press(
        &mut self,
        button: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = text(&button["id"]).strip_prefix("make:") else {
            return false;
        };
        let (op, of) = id.split_once(':').unwrap_or((id, ""));
        match op {
            "new" => self.open_maker(json!({"op": "open"}), window, cx),
            "edit" => self.open_maker(json!({"op": "open", "look": of}), window, cx),
            "copy" => self.open_maker(json!({"op": "open", "look": of, "copy": true}), window, cx),
            "resume" => self.open_maker(json!({"op": "resume"}), window, cx),
            "leave" => self.leave_maker(window, cx),
            "obs" => {
                self.close_maker(cx);
                self.press(json!({"id": "picture", "form": "obs_face_picture"}), window, cx);
            }
            "file" => {
                let paths = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                cx.spawn(async move |page, cx| {
                    let picked = paths.await;
                    let _ = page.update(cx, |page, cx| match picked {
                        Ok(Ok(Some(paths))) => {
                            if let Some(path) = paths.first() {
                                page.ask_maker(json!({"op": "file", "path": path.display().to_string()}), cx);
                            }
                        }
                        Ok(Err(why)) => {
                            if let Some(maker) = &mut page.studio.maker {
                                maker.problem = Some(StreamerzError::from_message(&why.to_string()));
                            }
                            cx.notify();
                        }
                        _ => {}
                    });
                })
                .detach();
            }
            "ask" => {
                // The drawer opens beside the gallery, where what the assistant makes shows up.
                self.close_maker(cx);
                send(
                    json!({"request": "StreamerzCoreAction", "domain": "faces", "action": format!("ask:{of}"), "itemId": "",
                    "id": format!("{}:act", self.route)}),
                );
            }
            "add" => self.ask_maker(json!({"op": "add", "what": of}), cx),
            "raw" => self.ask_maker(json!({"op": "raw", "on": true}), cx),
            "form" => self.ask_maker(json!({"op": "raw", "on": false}), cx),
            "save" => self.ask_maker(json!({"op": "save"}), cx),
            "use" => self.ask_maker(json!({"op": "save", "use": true}), cx),
            "head" => {
                if let Some(maker) = self.studio.maker.as_mut() {
                    maker.camera = false;
                }
                self.stop_camera(cx);
                self.redraw(cx);
            }
            "camera" => {
                if let Some(maker) = self.studio.maker.as_mut() {
                    maker.camera = true;
                }
                self.camera_press(&json!({"id": "try:draft"}), window, cx);
            }
            _ => {}
        }
        true
    }

    /// OBS came back: what it couldn't do is said no more, and the picture is drawn again.
    pub(in crate::controls) fn sync_maker(&mut self, model: &Value, cx: &mut Context<Self>) {
        let ready = |model: &Value| model["sections"][0]["mirror"].is_object();
        let open = self.studio.maker.as_ref().is_some_and(|maker| !maker.model.is_null());
        if open && ready(model) && !ready(&self.model) {
            self.redraw(cx);
        }
    }

    fn redraw(&mut self, cx: &mut Context<Self>) {
        self.ask_maker(json!({"op": "change"}), cx);
    }

    fn ask_maker(&mut self, mut ask: Value, cx: &mut Context<Self>) {
        let Some(maker) = &mut self.studio.maker else { return };
        cx.notify();
        if maker.pending.is_some() {
            if ask["op"] == "change" {
                maker.stale = true;
            } else {
                maker.next = Some(ask);
            }
            return;
        }
        self.studio.serial += 1;
        maker.pending = Some(self.studio.serial);
        maker.stale = false;
        maker.working = ask["op"] != "change";
        ask["request"] = "StreamerzFaceEditor".into();
        ask["id"] = format!("{}:make:{}", self.route, self.studio.serial).into();
        ask["camera"] = maker.camera.into();
        ask["fields"] = maker
            .form
            .as_ref()
            .map_or(Value::Null, |form| Value::Object(form.read(cx).by_key(cx)));
        ask["pose"] = maker
            .pose
            .as_ref()
            .map_or(Value::Null, |form| Value::Object(form.read(cx).by_key(cx)));
        send(ask);
    }

    /// Whether the page should read the core again.
    pub(in crate::controls) fn maker_answer(
        &mut self,
        ticket: &str,
        mut value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let route = format!("{}:maker", self.route);
        let Some(maker) = &mut self.studio.maker else {
            return false;
        };
        if maker.pending.is_none() || ticket.parse().ok() != maker.pending {
            return false;
        }
        maker.pending = None;
        if let Some(text) = value["ask"].as_str() {
            self.ask_shared(text, &value, window, cx);
            return false;
        }
        maker.working = false;
        if let Some(look) = value["saved"].as_str() {
            // On the camera it stays there, now as one of the gallery.
            let (look, camera) = (format!("try:{look}"), maker.camera);
            maker.camera = false;
            self.drop_maker(cx);
            if camera {
                self.camera_press(&json!({"id": look}), window, cx);
            }
            return true;
        }
        maker.problem = StreamerzError::from_response(&value)
            .or_else(|| value["problem"].as_str().map(StreamerzError::from_message));
        if value["form"].is_object() {
            let form = value["form"].take();
            // Another form: what was edited in the one before is in the draft already.
            maker.touched |= !maker.model.is_null() || value["file"].is_string() && value["editing"] != true;
            maker.model = value.clone();
            let form = cx.new(|cx| Form::new(form, route, window, cx));
            maker.edits.truncate(1);
            maker.edits.push(cx.subscribe(&form, |page, _, _: &Edited, cx| {
                if let Some(maker) = &mut page.studio.maker {
                    maker.touched = true;
                }
                page.redraw(cx);
            }));
            maker.edits.push(cx.subscribe(&form, |page, _, pressed: &Pressed, cx| {
                page.ask_maker(json!({"op": "remove", "at": pressed.0}), cx);
            }));
            maker.form = Some(form);
        }
        if let (Some(values), Some(form)) = (value["values"].as_object(), &maker.form) {
            form.update(cx, |form, cx| {
                for (key, value) in values {
                    form.set_number(key, value.as_f64().unwrap_or_default(), window, cx);
                }
            });
        }
        if let Some(data) = value["image"].as_str() {
            let png = crate::controls::overlay::base64(data);
            if let Ok(image) = Image::from_bytes(ImageFormat::Png, png).to_image_data(cx.svg_renderer()) {
                moving::let_go(maker.image.replace(image).into_iter().collect(), cx);
            }
        }
        let (camera, next, stale) = (maker.camera, maker.next.take(), std::mem::take(&mut maker.stale));
        cx.notify();
        if camera && value["problem"].is_null() {
            self.ask_camera(cx);
        }
        if let Some(next) = next {
            self.ask_maker(next, cx);
        } else if stale {
            self.redraw(cx);
        }
        false
    }

    fn drag_look(&mut self, to: Point<Pixels>, side: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(maker) = &mut self.studio.maker else { return };
        let (Some((from, x, y)), Some(form)) = (maker.held, maker.form.clone()) else {
            return;
        };
        let cm = f64::from(HEAD / side);
        let moved = |a: Pixels, b: Pixels| f64::from(f32::from(a) - f32::from(b)) * cm;
        maker.touched = true;
        form.update(cx, |form, cx| {
            form.set_number("x", x + moved(to.x, from.x), window, cx);
            form.set_number("y", y - moved(to.y, from.y), window, cx);
        });
        self.redraw(cx);
    }

    fn head(&self, side: f32, cx: &mut Context<Self>) -> AnyElement {
        let maker = self.studio.maker.as_ref().unwrap();
        let moves = maker.model["moves"] == true;
        div()
            .id("maker-head")
            .test_support()
            .role(Role::Image)
            .aria_label(tr("face.make.head"))
            .size(px(side))
            .flex_none()
            .overflow_hidden()
            .rounded(px(8.))
            .bg(cx.theme().sidebar)
            .when_some(maker.image.clone(), |head, image| head.child(img(image).size_full()))
            .when(moves, |head| {
                head.cursor(if maker.held.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|page, event: &MouseDownEvent, _, cx| {
                        let Some(maker) = &mut page.studio.maker else { return };
                        let Some(form) = &maker.form else { return };
                        let form = form.read(cx);
                        maker.held = form
                            .number("x", cx)
                            .zip(form.number("y", cx))
                            .map(|(x, y)| (event.position, x, y));
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(move |page, event: &MouseMoveEvent, window, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        page.drag_look(event.position, side, window, cx);
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|page, _, _, cx| page.let_go_of_look(cx)))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|page, _, _, cx| page.let_go_of_look(cx)))
            })
            .into_any_element()
    }

    fn let_go_of_look(&mut self, cx: &mut Context<Self>) {
        if let Some(maker) = &mut self.studio.maker {
            if maker.held.take().is_some() {
                cx.notify();
            }
        }
    }

    /// What a new look starts from: a file, a shape, or any look of the gallery.
    fn beginnings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let ready = self.studio.maker.as_ref().is_some_and(|maker| !maker.working);
        let button = |id: &str, label: &'static str, icon: &str, primary: bool| {
            json!({"control": {"type": "buttons", "buttons":
                [{"id": id, "label": tr(label), "icon": icon, "keepLabel": true, "primary": primary, "enabled": ready}]}})
        };
        let open = self.control(
            &button("make:file", "face.make.start", "folder-open", true),
            "maker-file",
            cx,
        );
        let mut others = button("make:add:parts", "face.make.shape", "plus", false);
        others["control"]["buttons"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "make:ask", "label": tr("face.make.ask"), "icon": "sparkles", "keepLabel": true}));
        others["control"]["buttons"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "make:obs", "label": tr("face.make.obs"), "icon": "image", "keepLabel": true}));
        others["control"]["start"] = json!(true);
        let others = self.control(&others, "maker-others", cx);
        let copies: Vec<Value> = list(&self.model["sections"])
            .iter()
            .flat_map(|section| list(&section["tiles"]))
            .map(|tile| json!({"id": format!("make:copy:{}", text(&tile["look"])), "label": tile["label"], "picture": tile["picture"]}))
            .collect();
        let tiles = self.tiles(&copies, usize::MAX >> 17, cx);
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(SPACE_SM))
            .child(open)
            .child(notice::note(tr("face.make.start.about"), cx))
            .child(others)
            .child(
                div()
                    .pt(px(SPACE_SM))
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(FONT_SECTION_TITLE))
                    .line_height(px(LINE_SECTION_TITLE))
                    .text_color(theme::strong(cx))
                    .child(tr("face.make.from")),
            )
            .child(tiles)
            .into_any_element()
    }

    pub(in crate::controls) fn render_maker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let room = window.viewport_size();
        let wide = self.fit >= 720.;
        let focus = self.studio.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        let gap = SPACE_LG;
        let maker = self.studio.maker.as_ref().unwrap();
        let (model, camera) = (maker.model.clone(), maker.camera);
        let (blank, raw) = (model["blank"] == true, model["raw"] == true);
        let problem = maker.problem.clone();
        let (form, pose) = (maker.form.clone(), maker.pose.clone());
        let title = form
            .as_ref()
            .filter(|_| !blank)
            .and_then(|form| form.read(cx).value(0, cx))
            .and_then(|name| name.as_str().map(str::to_owned))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| tr("face.make.new").into());

        let mut tools = vec![];
        if model["file"].is_string() && !raw {
            tools.push(json!({"id": "make:file", "label": tr("face.make.replace"), "icon": "folder-open"}));
        }
        if !blank && !model.is_null() {
            tools.push(if raw {
                json!({"id": "make:form", "label": tr("face.make.settings"), "icon": "sliders-horizontal"})
            } else {
                json!({"id": "make:raw", "label": tr("btn.edit_json"), "icon": "braces"})
            });
        }
        let add: Vec<Value> = list(&model["add"])
            .iter()
            .map(|kind| json!({"id": format!("make:add:{}", text(&kind["id"])), "label": kind["label"]}))
            .collect();
        let tools = (!tools.is_empty()).then(|| {
            div()
                .flex()
                .gap(px(SPACE_SM))
                .when(!raw, |line| {
                    line.child(menu_with_label("maker-add", "face.make.add", "plus", add, true, cx))
                })
                .child(self.control(
                    &json!({"control": {"type": "buttons", "buttons": tools}}),
                    "maker-tools",
                    cx,
                ))
                .into_any_element()
        });
        let back = Button::new("maker-back")
            .small()
            .ghost()
            .icon(Icon::empty().path("icons/arrow-left.svg").size(px(13.)))
            .label(tr("face.title"))
            .on_click(cx.listener(|page, _, window, cx| page.leave_maker(window, cx)));

        // The head keeps to a square that leaves room for what is under it.
        let side = if wide {
            ((self.fit - gap) * 0.46).min(f32::from(room.height) - 330.)
        } else {
            self.fit.min(f32::from(room.height) * 0.34)
        }
        .max(160.);
        let across = if wide { (self.fit - gap) * 0.46 } else { self.fit };
        let picture = if camera {
            self.camera_room(across, (across * 9. / 16.).min(side), cx)
        } else {
            self.head(side, cx)
        };
        let hint = match () {
            _ if camera => tr("face.privacy"),
            _ if model["moves"] == true => tr("face.make.drag"),
            _ => "",
        };
        let can_try = self.model["sections"][0]["mirror"].is_object();
        let views = can_try.then(|| {
            let views: Vec<Value> = [
                ("make:head", "face.make.head", "scan-face", !camera),
                ("make:camera", "face.make.camera", "camera", camera),
            ]
            .into_iter()
            .map(|(id, label, icon, on)| {
                json!({"id": id, "label": tr(label), "icon": icon, "keepLabel": true, "enabled": !on})
            })
            .collect();
            self.control(
                &json!({"control": {"type": "buttons", "buttons": views}}),
                "maker-view",
                cx,
            )
        });
        let left = div()
            .flex_none()
            .w(px(across))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(SPACE_SM))
            .children(views)
            .child(picture)
            .when(!hint.is_empty(), |left| {
                left.child(notice::note(hint, cx).text_center())
            })
            .when_some(pose.filter(|_| !camera && wide), |left, pose| {
                left.child(div().w(px(side)).child(pose))
            });

        let busy = self
            .studio
            .maker
            .as_ref()
            .is_some_and(|maker| maker.working || maker.next.is_some());
        let footer = (!blank && !model.is_null()).then(|| {
            let buttons = json!({"control": {"type": "buttons", "buttons": [
                {"id": "make:use", "label": tr("face.make.save_use"), "icon": "radio", "keepLabel": true, "enabled": can_try && !busy},
                {"id": "make:save", "label": tr("btn.save"), "icon": "check", "keepLabel": true, "primary": true, "enabled": !busy}]}});
            div()
                .flex_none()
                .w_full()
                .pt(px(SPACE_SM))
                .flex()
                .justify_end()
                .child(self.control(&buttons, "maker-save", cx))
        });
        let settings = if blank {
            self.beginnings(cx)
        } else {
            form.map_or_else(
                || notice::note(tr("face.try.wait"), cx).into_any_element(),
                |form| form.into_any_element(),
            )
        };
        let right = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            // The core says what to do in plain words: no more advice than that.
            .when_some(problem, |right, problem| {
                right.child(notice::warn("maker-problem", &problem.description, cx))
            })
            .child(
                div()
                    .id("maker-settings")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    // The bar lies over what scrolls.
                    .child(div().w_full().pr(px(SPACE_MD)).child(settings)),
            )
            .children(footer);
        div()
            .id("maker")
            .track_focus(&focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !window.has_active_dialog(cx) {
                    page.leave_maker(window, cx);
                }
            }))
            .on_drop(cx.listener(|page, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    page.take_file(path, window, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_MD))
            .child(div().flex().child(back))
            .child(page::header(Some("scan-face"), title, tools, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(gap))
                    .when(!wide, |body| body.flex_col().gap(px(SPACE_SM)))
                    .child(left)
                    .child(right),
            )
            .into_any_element()
    }
}
