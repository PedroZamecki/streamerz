use super::{json, AiDrawer, Menu, Value};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    px, size, AnyWindowHandle, AppContext, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowOptions,
};

fn open(cx: &mut TestAppContext, workspace: bool) -> (AnyWindowHandle, Entity<AiDrawer>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::apply(true, cx);
        let bounds = Bounds::new(
            Point::default(),
            size(
                px(if workspace { 920. } else { 340. }),
                px(if workspace { 720. } else { 380. }),
            ),
        );
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            cx,
            |window, cx| {
                cx.new(|cx| {
                    if workspace {
                        AiDrawer::workspace(Value::Null, window, cx)
                    } else {
                        AiDrawer::new(Value::Null, window, cx)
                    }
                })
            },
        )
        .unwrap()
    })
}

fn snapshot() -> Value {
    json!({
        "sessionId":"current","agentId":"first","model":"one","mode":"full","state":"ready",
        "agents":[
            {"id":"first","name":"First","eligible":true,"modelsState":"known",
                "models":[{"id":"one","name":"First model","efforts":["medium","high"]}]},
            {"id":"other","name":"Other","eligible":true,"modelsState":"unknown"},
            {"id":"hidden","name":"Hidden","eligible":false,"modelsState":"unknown"}
        ],
        "sessions":[{"id":"current","title":"Current chat"}],
        "recipes":[{"id":"overlay","label":"An overlay","prompt":"Design an overlay",
            "categoryLabel":"Graphics","custom":true}],
        "context":{"state":"live","summary":"Chat: 1 channel","trimmed":true},
        "timeline":[]
    })
}

fn take_sent() -> Vec<Value> {
    crate::SENT.with_borrow_mut(std::mem::take)
}

#[gpui_kit::test]
fn a_chat_switches_agents_without_sending_the_draft(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        drawer.update(cx, |d, cx| {
            d.apply("assistant:1", snapshot(), window, cx);
            d.draft("Keep this", window, cx);
        });
        take_sent();
        window.click("ai-model", cx);
        window.render_frame(cx);
        assert!(window.try_find("ai-picker").is_some());
        let requests = take_sent();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["action"], "load_models");
        assert_eq!(requests[0]["value"]["agentId"], "other");
        // One provider at a time, and only those that are installed.
        assert!(window.try_find("ai-rail-hidden").is_none());
        window.click("ai-rail-other", cx);
        window.render_frame(cx);
        // The levels are the other agent's model's: they don't show here.
        assert!(window.try_find("ai-reasoning").is_none());
        window.click(("ai-choice", 0usize), cx);
        let requests = take_sent();
        assert_eq!(requests[0]["action"], "pick");
        assert_eq!(
            requests[0]["value"],
            json!({"sessionId":"current","agentId":"other","model":"","effort":""})
        );
        assert_eq!(drawer.read(cx).message(cx).0, "Keep this");
    })
    .unwrap();
}

#[gpui_kit::test]
fn only_the_bubble_takes_a_draft_and_retry_unlocks_send(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["draft"] = json!({"id":"d","text":"Draft"});
        let ws = cx.new(|cx| AiDrawer::workspace(Value::Null, window, cx));
        take_sent();
        ws.update(cx, |d, cx| d.apply("assistant-ws:1", model.clone(), window, cx));
        assert_eq!(ws.read(cx).message(cx).0, "");
        drawer.update(cx, |d, cx| {
            d.apply("assistant:1", model, window, cx);
            assert_eq!(d.message(cx).0, "Draft");
            assert_eq!(take_sent().iter().filter(|r| r["action"] == "take_draft").count(), 1);
            d.again(cx);
            assert!(d.sending);
            d.apply("assistant-act:retry", json!({"state":"done"}), window, cx);
            assert!(!d.sending);
        });
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_recipe_fills_the_draft_and_only_sends_on_request(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, true);
    cx.update_window(handle, |_, window, cx| {
        drawer.update(cx, |d, cx| {
            d.apply("assistant-ws:1", snapshot(), window, cx);
            d.open(Menu::Recipes, window, cx);
        });
        take_sent();
        window.click(("ai-choice", 0usize), cx);
        assert_eq!(
            drawer.read(cx).message(cx),
            ("Design an overlay".into(), Some("overlay".into()))
        );
        assert!(take_sent().is_empty());
        drawer.update(cx, |d, cx| {
            d.composer.update(cx, |input, cx| input.set_value("", window, cx));
            d.send(false, window, cx);
        });
        let sent = take_sent();
        assert_eq!(sent[0]["action"], "send");
        assert_eq!(sent[0]["value"]["text"], "Design an overlay");
        assert_eq!(sent[0]["value"]["recipe"], "overlay");
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_question_fits_its_details_and_keeps_the_actions_in_view(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["state"] = "review".into();
        model["timeline"] = json!([{"kind":"confirmation","state":"pending","operation":"Change title?",
            "promptId":4,"fields":[{"label":"Title","value":"Short"}],"effects":["Changes the title."]}]);
        drawer.update(cx, |d, cx| d.apply("assistant:1", model.clone(), window, cx));
        window.render_frame(cx);
        let short = window.find("ai-approval").bounds();
        assert!(short.size.height < px(200.), "{short:?}");
        model["timeline"][0]["fields"] = json!(vec![json!({"label":"Field","value":"Long value"}); 12]);
        drawer.update(cx, |d, cx| {
            d.expanded = true;
            d.apply("assistant:1", model, window, cx);
        });
        window.render_frame(cx);
        let long = window.find("ai-approval").bounds();
        let grant = window.find("ai-grant").bounds();
        assert!(
            long.size.height > short.size.height && long.size.height <= px(236.),
            "{long:?}"
        );
        assert!(grant.top() >= long.top() && grant.bottom() <= long.bottom());
    })
    .unwrap();
}

#[gpui_kit::test]
fn models_with_and_without_descriptions_share_one_list(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        crate::theme::apply(false, cx);
        let mut model = snapshot();
        model["agents"][0]["models"] = json!([
            {"id":"one","name":"First model"},
            {"id":"two","name":"Second model","about":"For longer tasks"}
        ]);
        drawer.update(cx, |d, cx| {
            d.apply("assistant:1", model, window, cx);
            d.open(Menu::Models, window, cx);
        });
        window.render_frame(cx);
        let short = window.find(("ai-choice", 1usize)).bounds();
        let long = window.find(("ai-choice", 2usize)).bounds();
        assert_eq!(short.left(), long.left());
        assert_eq!(short.right(), long.right());
        assert!(short.size.height >= px(crate::theme::CONTROL_HEIGHT));
        // What a model is for is in its tooltip: the rows stay the same height.
        assert_eq!(long.size.height, short.size.height);
        assert!(long.top() >= short.bottom());
    })
    .unwrap();
}

#[gpui_kit::test]
fn message_actions_do_not_leave_blank_rows_in_the_conversation(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["timeline"] = json!([
            {"kind":"user","text":"First"},
            {"kind":"user","text":"Second"},
            {"kind":"tool","state":"done","name":"Test","id":"tool"},
            {"kind":"assistant","markdown":"Reply","id":"answer"}
        ]);
        drawer.update(cx, |d, cx| d.apply("assistant:1", model, window, cx));
        window.render_frame(cx);
        let row = |i: usize| window.find(("ai-msg", i)).bounds();
        assert!(row(0).size.height <= px(36.));
        assert!(row(1).top() - row(0).bottom() <= px(8.));
        assert!(row(3).top() - row(1).bottom() <= px(40.));
        assert!(row(3).size.height <= px(22.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn permission_is_bound_to_the_prompt_and_cannot_be_answered_twice(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["state"] = "review".into();
        model["timeline"] = json!([{"kind":"confirmation","state":"pending","operation":"Change title?","promptId":4,
            "fields":[{"label":"Title","value":"New title"}],"effects":["Changes the title."],"reversible":false}]);
        drawer.update(cx, |d, cx| d.apply("assistant:1", model, window, cx));
        take_sent();
        window.render_frame(cx);
        assert!(window.try_find("ai-model").is_none());
        window.click("ai-grant", cx);
        window.click("ai-grant", cx);
        let sent = take_sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["action"], "allow");
        assert_eq!(sent[0]["value"], json!({"promptId":4,"always":true}));
    })
    .unwrap();
}

#[gpui_kit::test]
fn editing_a_recipe_keeps_its_id_when_the_reply_uses_id_for_routing(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        drawer.update(cx, |d, cx| {
            d.apply("assistant:1", snapshot(), window, cx);
            d.open(Menu::Recipes, window, cx);
            d.editing_recipe = Some("overlay".into());
            let reply = json!({"id":"assistant-act:recipe_read","label":"Overlay","about":"For a break",
                "prompt":"Make a scene","steps":"Use the current colors"});
            d.apply("assistant-act:recipe_read", reply, window, cx);
        });
        window.render_frame(cx);
        take_sent();
        drawer.update(cx, |d, cx| d.save_editor(cx));
        let requests = take_sent();
        assert_eq!(requests[0]["action"], "recipe_save");
        assert_eq!(requests[0]["value"]["id"], "overlay");
        assert_eq!(requests[0]["value"]["steps"], "Use the current colors");
    })
    .unwrap();
}

#[gpui_kit::test]
fn many_changes_while_reading_request_one_follow_up_snapshot(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        take_sent();
        drawer.update(cx, |d, cx| {
            for _ in 0..25 {
                d.read();
            }
            assert!(take_sent().is_empty());
            d.apply("assistant:1", snapshot(), window, cx);
            assert!(take_sent().is_empty(), "the words of an answer are drawn in groups");
        });
    })
    .unwrap();
    let rest = |cx: &mut TestAppContext| {
        cx.executor().advance_clock(crate::controls::reads::WORDS);
        cx.run_until_parked();
        take_sent()
    };
    let sent = rest(cx);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["id"], "assistant:2");
    cx.update_window(handle, |_, window, cx| {
        drawer.update(cx, |d, cx| d.apply("assistant:2", snapshot(), window, cx));
    })
    .unwrap();
    assert!(rest(cx).is_empty());
}

#[gpui_kit::test]
fn slash_opens_recipes_only_on_its_own(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    let set = |text: &'static str, cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            let composer = drawer.read(cx).composer.clone();
            composer.update(cx, |input, cx| input.replace_all(text, window, cx));
        })
        .unwrap();
        cx.run_until_parked();
    };
    set("a/", cx);
    assert_eq!(drawer.read_with(cx, |d, _| d.menu()), None);
    set("/", cx);
    assert_eq!(drawer.read_with(cx, |d, _| d.menu()), Some(Menu::Recipes));
    assert_eq!(drawer.read_with(cx, |d, cx| d.message(cx).0), "");
}

#[test]
fn only_the_assistant_report_is_replaced_by_an_inline_question() {
    let mut prompt = json!({"kind": "report", "groups": [{"title": "Details", "inChat": true}]});
    assert!(AiDrawer::inline_review(&prompt));
    prompt["groups"] = json!([{"title": "Details"}]);
    assert!(!AiDrawer::inline_review(&prompt));
}

/// How many of the next frames an open, untouched chat still asks for. A window at rest draws nothing.
fn frames_wanted(handle: AnyWindowHandle, cx: &mut TestAppContext) -> usize {
    (0..40)
        .filter(|_| {
            cx.executor().advance_clock(std::time::Duration::from_millis(16));
            cx.run_until_parked();
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.simulate_next_frame(cx) > 0
            })
            .unwrap()
        })
        .count()
}

#[gpui_kit::test]
fn an_open_chat_at_rest_draws_nothing(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        drawer.update(cx, |d, cx| d.apply("assistant:1", snapshot(), window, cx));
    })
    .unwrap();
    assert_eq!(frames_wanted(handle, cx), 0, "open");
    cx.update_window(handle, |_, window, cx| {
        drawer.update(cx, |d, cx| d.composer.update(cx, |c, cx| c.focus(window, cx)));
    })
    .unwrap();
    assert_eq!(frames_wanted(handle, cx), 0, "focused");
    cx.update_window(handle, |_, window, cx| window.click("ai-model", cx))
        .unwrap();
    assert_eq!(frames_wanted(handle, cx), 0, "picker");
}

/// New words are drawn once, when their document has them, and anything else is drawn at the news.
#[gpui_kit::test]
fn a_growing_answer_is_drawn_once_an_update(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    let mut model = snapshot();
    model["rev"] = 8.into();
    model["timeline"] = json!([{"kind":"assistant","id":"a","state":"streaming","markdown":"One"}]);
    model["activity"] = json!({"live":{"phase":"writing","text":"Writing","heard":1}});
    let told = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = told.clone();
    let _watch = cx.update(|cx| cx.observe(&drawer, move |_, _| count.set(count.get() + 1)));
    let mut news = |model: &Value| {
        told.set(0);
        cx.update_window(handle, |_, window, cx| {
            drawer.update(cx, |d, cx| {
                d.reads = crate::controls::reads::Reads::Asked(false);
                let id = format!("assistant:{}", d.generation);
                d.apply(&id, model.clone(), window, cx)
            });
        })
        .unwrap();
        cx.run_until_parked();
        told.get()
    };
    assert!(news(&model) > 0, "the first words");
    model["rev"] = 9.into();
    model["timeline"][0]["markdown"] = "One two".into();
    model["activity"]["live"]["heard"] = 2.into();
    assert_eq!(news(&model), 0, "more words");
    model["activity"]["live"]["text"] = "Reading".into();
    model["timeline"][0]["markdown"] = "One two three".into();
    assert!(news(&model) > 0, "the live line says something else");
    model["timeline"][0]["state"] = "done".into();
    assert!(news(&model) > 0, "the end");
    model["timeline"][0]["markdown"] = "Other".into();
    assert!(news(&model) > 0, "another text");
}

#[gpui_kit::test]
fn a_chat_that_was_cut_off_says_when_it_goes_on_and_lets_the_streamer_decide(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["state"] = "waiting".into();
        model["timeline"] = json!([{"kind":"user","id":"m1","turnId":"t1","text":"Build it"},
            {"kind":"note","id":"m2","turnId":"t2","text":"The connection was lost, it went on"}]);
        model["waiting"] = json!({"why":"limit","text":"The usage limit was reached",
            "when":"It goes on by itself at 16:40.","detail":"You've hit your limit","at":1_800_000_000_000_u64});
        drawer.update(cx, |d, cx| d.apply("assistant:1", model.clone(), window, cx));
        window.render_frame(cx);
        assert!(window.try_find("ai-waiting").is_some());
        // The chat can be used meanwhile: a new message ends the wait.
        assert!(!drawer.read(cx).busy());
        take_sent();
        window.click("ai-stop-waiting", cx);
        assert_eq!(take_sent()[0]["value"], json!({"sessionId":"current"}));
        window.click("ai-retry", cx);
        assert_eq!(take_sent()[0]["action"], "retry");
        // Held for the streamer: only going on is offered.
        model["waiting"]["at"] = Value::Null;
        model["rev"] = 2.into();
        drawer.update(cx, |d, cx| {
            d.sending = false;
            d.read();
            let id = format!("assistant:{}", d.generation);
            d.apply(&id, model, window, cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("ai-stop-waiting").is_none());
        assert!(window.try_find("ai-retry").is_some());
    })
    .unwrap();
}

/// Gives the drawer its next model.
fn news(drawer: &Entity<AiDrawer>, model: &Value, window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) {
    drawer.update(cx, |d, cx| {
        d.reads = crate::controls::reads::Reads::Asked(false);
        let id = format!("{}:{}", d.prefix, d.generation);
        d.apply(&id, model.clone(), window, cx);
    });
    window.render_frame(cx);
}

/// Puts an entry after the streamer's message, in place of the one before.
fn add(model: &mut Value, entry: Value) {
    let timeline = model["timeline"].as_array_mut().unwrap();
    timeline.truncate(1);
    timeline.push(entry);
}

fn actions(name: &str) -> Vec<Value> {
    take_sent()
        .into_iter()
        .filter(|sent| sent["action"] == name)
        .map(|sent| sent["value"].clone())
        .collect()
}

/// A chat with the assistant at work in it.
fn at_work() -> Value {
    let mut model = snapshot();
    model["state"] = "streaming".into();
    model["workingId"] = "current".into();
    model["timeline"] = json!([{"kind":"user","id":"m1","turnId":"t1","text":"Build it"}]);
    model
}

#[gpui_kit::test]
fn a_message_written_while_it_works_waits_or_goes_in_and_stop_stays_at_hand(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = at_work();
        news(&drawer, &model, window, cx);
        assert!(window.try_find("ai-stop").is_some() && window.try_find("ai-send").is_none());
        drawer.update(cx, |d, cx| d.draft("And in blue", window, cx));
        window.render_frame(cx);
        assert!(window.try_find("ai-stop").is_some() && window.try_find("ai-send").is_some());
        take_sent();
        drawer.update(cx, |d, cx| d.send(false, window, cx));
        assert_eq!(actions("send")[0]["text"], "And in blue");
        assert_eq!(drawer.read(cx).message(cx).0, "", "the box is free at once");
        let queued = json!({"state": "queued", "sessionId": "current", "queuedId": "q1"});
        drawer.update(cx, |d, cx| d.apply("assistant-act:send", queued.clone(), window, cx));
        assert!(actions("send_now").is_empty());
        // Ctrl+Enter: the same, and then into the work.
        drawer.update(cx, |d, cx| {
            d.draft("Now", window, cx);
            d.send(true, window, cx);
            d.apply("assistant-act:send", queued, window, cx);
        });
        assert_eq!(actions("send_now"), [json!({"sessionId": "current", "queuedId": "q1"})]);
        model["rev"] = 2.into();
        model["queue"] =
            json!({"items": [{"id": "q1", "text": "And in blue", "files": []}], "held": false, "after": null});
        news(&drawer, &model, window, cx);
        assert!(window.try_find("ai-queue").is_some());
        window.click(("take_queued", 1usize), cx);
        assert_eq!(actions("take_queued")[0]["queuedId"], "q1");
        let back = json!({"state": "done", "text": "And in blue", "files": [], "mentions": [], "recipe": null});
        drawer.update(cx, |d, cx| d.apply("assistant-act:take_queued", back, window, cx));
        assert_eq!(drawer.read(cx).message(cx).0, "And in blue");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_refused_message_is_back_in_the_box(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        news(&drawer, &snapshot(), window, cx);
        let refused = json!({"status": "error", "error": "No agent"});
        drawer.update(cx, |d, cx| {
            d.draft("Long words", window, cx);
            d.send(false, window, cx);
            d.apply("assistant-act:send", refused.clone(), window, cx);
        });
        assert_eq!(drawer.read(cx).message(cx).0, "Long words");
        // Not over what was typed since.
        drawer.update(cx, |d, cx| {
            d.send(false, window, cx);
            d.draft("Newer", window, cx);
            d.apply("assistant-act:send", refused, window, cx);
        });
        assert_eq!(drawer.read(cx).message(cx).0, "Newer");
    })
    .unwrap();
}

#[gpui_kit::test]
fn what_is_typed_is_kept_with_its_chat(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["sessions"] = json!([{"id":"current","title":"One"},{"id":"other","title":"Two"}]);
        model["typed"] = json!({"text": "From before", "files": [], "mentions": [], "recipe": "overlay"});
        model["timeline"] = at_work()["timeline"].clone();
        news(&drawer, &model, window, cx);
        assert_eq!(
            drawer.read(cx).message(cx),
            ("From before".into(), Some("overlay".into()))
        );
        take_sent();
        drawer.update(cx, |d, cx| {
            d.flush(cx);
            assert!(actions("draft").is_empty(), "nothing new to keep");
            d.draft("and more", window, cx);
            d.go_to(Some("other"), window, cx);
        });
        let sent = take_sent();
        assert_eq!(
            (&sent[0]["action"], &sent[1]["action"]),
            (&json!("draft"), &json!("select_chat"))
        );
        assert_eq!(sent[0]["value"]["text"], "From before\nand more");
        assert_eq!(sent[0]["value"]["sessionId"], "current");
        model["rev"] = 2.into();
        model["sessionId"] = "other".into();
        model["typed"] = json!({"text": "", "files": null, "mentions": null, "recipe": ""});
        news(&drawer, &model, window, cx);
        assert_eq!(drawer.read(cx).message(cx).0, "", "the other chat has its own");
        // A new chat takes along what was typed for it.
        drawer.update(cx, |d, cx| {
            d.draft("A new idea", window, cx);
            d.go_to(None, window, cx);
        });
        assert_eq!(actions("draft")[0]["text"], "", "and it leaves the old one");
        model["rev"] = 3.into();
        model["sessionId"] = "new".into();
        news(&drawer, &model, window, cx);
        assert_eq!(drawer.read(cx).message(cx).0, "A new idea");
    })
    .unwrap();
    take_sent();
    // Closing the chat keeps it, without waiting for a pause in the typing.
    let weak = drawer.downgrade();
    drop(drawer);
    cx.update_window(handle, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    assert_eq!(actions("draft")[0]["text"], "A new idea");
}

#[gpui_kit::test]
fn an_earlier_message_goes_back_in_the_box_and_the_chat_goes_on_from_it(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = at_work();
        model["state"] = "ready".into();
        model["workingId"] = Value::Null;
        news(&drawer, &model, window, cx);
        drawer.update(cx, |d, cx| {
            d.draft("Half a thought", window, cx);
            d.edit(0, window, cx);
        });
        assert_eq!(drawer.read(cx).message(cx).0, "Build it");
        window.render_frame(cx);
        window.click("ai-edit-cancel", cx);
        assert_eq!(drawer.read(cx).message(cx).0, "Half a thought");
        take_sent();
        drawer.update(cx, |d, cx| {
            d.edit(0, window, cx);
            d.send(false, window, cx);
        });
        let sent = actions("send");
        assert_eq!((&sent[0]["from"], &sent[0]["text"]), (&json!("m1"), &json!("Build it")));
        // Up in an empty box brings it back too, as a new message.
        drawer.update(cx, |d, cx| {
            assert!(d.recall(true, window, cx));
            assert_eq!(d.message(cx).0, "Build it");
            assert!(d.recall(false, window, cx));
            assert_eq!(d.message(cx).0, "");
            d.draft("Typed", window, cx);
            assert!(!d.recall(true, window, cx), "the arrows move the cursor in a text");
        });
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_question_takes_one_click_or_own_words_and_several_wait_for_all(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, true);
    cx.update_window(handle, |_, window, cx| {
        drawer.read(cx).host_size.set(size(px(920.), px(720.)));
        let mut model = at_work();
        model["state"] = "review".into();
        let colour = json!({"question": "Which colour?", "options": [{"label": "Red", "about": ""}, {"label": "Blue", "about": "Calm"}]});
        add(&mut model, json!({"kind": "question", "id": "m2", "state": "pending", "questions": [colour]}));
        news(&drawer, &model, window, cx);
        assert!(window.try_find("ai-question").is_some() && window.try_find("ai-model").is_none());
        take_sent();
        window.click(("ai-option", 1usize), cx);
        assert_eq!(actions("answer"), [json!({"entryId": "m2", "answers": ["Blue"]})]);
        // Two at once: both first, then the button.
        model["rev"] = 2.into();
        let sizes = json!({"question": "Sizes?", "multiple": true, "options": [{"label": "Small"}, {"label": "Large"}]});
        add(&mut model, json!({"kind": "question", "id": "m3", "state": "pending", "questions": [colour, sizes]}));
        news(&drawer, &model, window, cx);
        window.click(("ai-option", 0usize), cx);
        window.render_frame(cx);
        window.click("ai-answer", cx);
        assert!(actions("answer").is_empty(), "one is still open");
        window.click(("ai-option", 17usize), cx);
        window.click(("ai-option", 16usize), cx);
        window.render_frame(cx);
        window.click("ai-answer", cx);
        assert_eq!(actions("answer")[0]["answers"], json!(["Red", ["Small", "Large"]]));
    })
    .unwrap();
}

#[gpui_kit::test]
fn declining_says_what_to_do_instead(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    cx.update_window(handle, |_, window, cx| {
        let mut model = at_work();
        model["state"] = "review".into();
        add(
            &mut model,
            json!({"kind":"confirmation","state":"pending","operation":"Delete it?","promptId":9,
            "fields":[],"effects":[]}),
        );
        news(&drawer, &model, window, cx);
        drawer.update(cx, |d, cx| {
            d.instead
                .update(cx, |input, cx| input.set_value("Rename it", window, cx));
        });
        take_sent();
        window.render_frame(cx);
        window.click("ai-decline", cx);
        window.click("ai-decline", cx);
        assert_eq!(actions("decline"), [json!({"promptId": 9, "reason": "Rename it"})]);
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_end_lists_what_changed_with_a_way_back_for_each(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, true);
    cx.update_window(handle, |_, window, cx| {
        let mut model = at_work();
        model["state"] = "ready".into();
        model["workingId"] = Value::Null;
        let change = |n: usize, state: Option<&str>| {
            json!({"id": format!("c{n}"), "kind": "action", "itemId": format!("a{n}"), "name": format!("Action {n}"),
            "what": "created", "undo": true, "state": state, "open": {"page": "Actions"}})
        };
        let mut changes: Vec<Value> = (0..7).map(|n| change(n, None)).collect();
        changes[0]["state"] = "undone".into();
        add(
            &mut model,
            json!({"kind": "end", "id": "m9", "state": "done", "seconds": 65, "steps": 9, "changes": changes}),
        );
        news(&drawer, &model, window, cx);
        assert!(window.try_find(("ai-undo", 256usize)).is_none(), "already undone");
        assert!(window.try_find(("ai-change", 256 + 4usize)).is_none(), "the rest folds");
        window.click(("ai-all-changes", 1usize), cx);
        window.render_frame(cx);
        assert!(window.try_find(("ai-change", 256 + 6usize)).is_some());
        take_sent();
        window.click(("ai-undo", 256 + 1usize), cx);
        window.click(("ai-undo-all", 1usize), cx);
        let sent = actions("undo");
        assert_eq!(
            sent[0],
            json!({"sessionId": "current", "entryId": "m9", "changeId": "c1"})
        );
        assert_eq!(sent[1]["changeId"], "");
        // Stopped: one click goes on.
        model["rev"] = 2.into();
        add(
            &mut model,
            json!({"kind": "end", "id": "m9", "state": "stopped", "seconds": 4, "steps": 1, "changes": []}),
        );
        news(&drawer, &model, window, cx);
        window.click("ai-retry", cx);
        assert_eq!(actions("retry").len(), 1);
        // A plan: done with a click, and only the last one offers it.
        model["rev"] = 3.into();
        model["plan"] = true.into();
        add(
            &mut model,
            json!({"kind": "end", "id": "m9", "state": "done", "plan": true, "seconds": 4, "steps": 1, "changes": []}),
        );
        drawer.update(cx, |d, _| d.sending = false);
        news(&drawer, &model, window, cx);
        window.click("ai-do-plan", cx);
        assert_eq!(actions("do_plan")[0]["sessionId"], "current");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_step_opens_in_place_with_what_it_was_called_with(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, true);
    cx.update_window(handle, |_, window, cx| {
        let mut model = at_work();
        add(&mut model, json!({"kind": "tool", "id": "s1", "state": "done", "name": "get", "title": "Reading an action"}));
        news(&drawer, &model, window, cx);
        window.click(("ai-tools", 1usize), cx);
        window.render_frame(cx);
        take_sent();
        window.click(("ai-step", 1usize), cx);
        assert_eq!(actions("step"), [json!({"sessionId": "current", "entryId": "s1"})]);
        let answer = json!({"state": "done", "entryId": "s1", "args": {"id": "x"}, "result": "{\"ok\":true}", "truncated": false});
        drawer.update(cx, |d, cx| d.apply("assistant-ws-act:step", answer, window, cx));
        assert_eq!(drawer.read(cx).steps["s1"]["args"]["id"], "x");
        window.render_frame(cx);
        window.click(("ai-step", 1usize), cx);
        assert!(drawer.read(cx).steps.is_empty(), "a second click closes it");
        assert!(actions("step").is_empty());
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_at_names_something_of_the_streamer(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    let set = |text: &'static str, cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            drawer.update(cx, |d, cx| {
                d.write(text, window, cx);
                d.follow_name(cx);
            });
        })
        .unwrap();
    };
    cx.update_window(handle, |_, window, cx| news(&drawer, &snapshot(), window, cx))
        .unwrap();
    take_sent();
    set("Change @fol", cx);
    assert_eq!(actions("find_items"), [json!({"query": "fol"})]);
    cx.update_window(handle, |_, window, cx| {
        let found = |query: &str| json!({"state": "done", "query": query, "items": [
            {"kind": "action", "id": "a1", "name": "Follow alert", "label": "Action"}, {"kind": "scene", "id": "s", "name": "Follow goal"}]});
        drawer.update(cx, |d, cx| {
            d.apply("assistant-act:find_items", found("other"), window, cx);
            assert!(!d.picks_name(), "an answer to an older question");
            d.apply("assistant-act:find_items", found("fol"), window, cx);
            assert!(d.picks_name());
        });
        window.render_frame(cx);
        assert!(window.try_find("ai-names").is_some());
        drawer.update(cx, |d, cx| {
            d.take_name(None, window, cx);
            assert_eq!(d.message(cx).0, "Change @Follow alert ");
            d.follow_name(cx);
            assert!(d.naming.is_none(), "a name that was picked is done");
            assert_eq!(d.typed(cx)["mentions"], json!([{"kind": "action", "id": "a1", "name": "Follow alert"}]));
            d.write("Change it", window, cx);
            assert_eq!(d.typed(cx)["mentions"], json!([]), "taken out of the text, it isn't meant");
        });
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_file_goes_with_the_message_once_it_was_read(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    let path = std::env::temp_dir().join(format!("streamerz-attach-{}.png", std::process::id()));
    image::RgbaImage::new(8, 8).save(&path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        news(&drawer, &snapshot(), window, cx);
        take_sent();
        drawer.update(cx, |d, cx| {
            d.attach(std::slice::from_ref(&path), cx);
            d.send(false, window, cx);
        });
        let sent = take_sent();
        assert_eq!(
            (sent.len(), &sent[0]["action"]),
            (1, &json!("attach")),
            "nothing goes before it is in"
        );
        let file = json!({"id": "f1", "name": "logo.png", "kind": "image", "size": 80, "path": path});
        drawer.update(cx, |d, cx| {
            d.apply(
                "assistant-act:attach",
                json!({"state": "done", "file": file}),
                window,
                cx,
            )
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(drawer.read(cx).pictures.values().all(Option::is_some));
        drawer.update(cx, |d, cx| d.send(false, window, cx));
        assert_eq!(
            actions("send")[0]["files"][0]["id"],
            "f1",
            "a picture says enough without words"
        );
        assert!(drawer.read(cx).pictures.is_empty() && drawer.read(cx).files.is_empty());
        // One that can't be taken doesn't hold the message.
        drawer.update(cx, |d, cx| {
            d.attach(std::slice::from_ref(&path), cx);
            d.apply(
                "assistant-act:attach",
                json!({"status": "error", "error": "Too large"}),
                window,
                cx,
            );
            assert_eq!(d.attaching, 0);
        });
    })
    .unwrap();
    let _ = std::fs::remove_file(&path);
}

#[gpui_kit::test]
fn reading_back_stays_put_while_words_arrive_and_a_button_goes_down(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, false);
    let long = |lines: usize| {
        let mut model = at_work();
        model["rev"] = lines.into();
        model["timeline"] = (0..lines)
            .map(|n| json!({"kind": "user", "id": format!("m{n}"), "turnId": "t", "text": format!("Line {n}")}))
            .collect::<Vec<_>>()
            .into();
        model
    };
    cx.update_window(handle, |_, window, cx| {
        news(&drawer, &long(20), window, cx);
        window.render_frame(cx);
        assert!(drawer.read(cx).at_end(px(1.)), "a chat opens at its end");
        news(&drawer, &long(24), window, cx);
        window.render_frame(cx);
        assert!(drawer.read(cx).at_end(px(1.)), "and follows it");
        assert!(window.try_find("ai-jump").is_none());
        drawer.update(cx, |d, cx| d.scroll_by(-1., cx));
        window.render_frame(cx);
        let kept = drawer.read(cx).scroll.offset();
        news(&drawer, &long(30), window, cx);
        window.render_frame(cx);
        assert_eq!(drawer.read(cx).scroll.offset(), kept);
        window.click("ai-jump", cx);
        window.render_frame(cx);
        assert!(drawer.read(cx).at_end(px(1.)));
        // Its own message brings it down too.
        drawer.update(cx, |d, cx| {
            d.scroll_by(-1., cx);
            d.draft("Next", window, cx);
            d.send(false, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(drawer.read(cx).at_end(px(1.)));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_wide_page_lists_the_chats_and_says_which_one_works(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, true);
    cx.update_window(handle, |_, window, cx| {
        let mut model = snapshot();
        model["state"] = "streaming".into();
        model["workingId"] = "other".into();
        model["sessions"] = json!([{"id":"current","title":"One","agentId":"first","state":""},
            {"id":"other","title":"Two","agentId":"other","state":"asking","stateText":"Needs your answer"}]);
        drawer.read(cx).host_size.set(size(px(920.), px(380.)));
        news(&drawer, &model, window, cx);
        assert!(!drawer.read(cx).busy(), "this chat isn't the one at work");
        assert!(window.try_find("ai-side").is_some() && window.try_find("ai-history").is_none());
        take_sent();
        window.click("ai-elsewhere", cx);
        assert_eq!(actions("select_chat")[0]["sessionId"], "other");
        // Words said in a chat find it too.
        drawer.update(cx, |d, cx| {
            let search = d.search.clone().unwrap();
            search.update(cx, |input, cx| input.set_value("teal", window, cx));
            d.find_chats("teal");
            d.apply(
                "assistant-ws-act:find_chats",
                json!({"state": "done", "query": "teal", "chats": [{"id": "other", "snippet": "...make it teal..."}]}),
                window,
                cx,
            );
        });
        assert_eq!(actions("find_chats")[0]["query"], "teal");
        window.render_frame(cx);
        assert!(window.try_find(("ai-chat", 0usize)).is_some() && window.try_find(("ai-chat", 1usize)).is_none());
        // Narrow, they are behind the button.
        drawer.read(cx).host_size.set(size(px(500.), px(380.)));
        drawer.update(cx, |_, cx| cx.notify());
        window.render_frame(cx);
        assert!(window.try_find("ai-side").is_none() && window.try_find("ai-history").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn live_beats_and_typing_leave_timeline_and_sidebar_cached(cx: &mut TestAppContext) {
    let (handle, drawer) = open(cx, true);
    let notified = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let count = notified.clone();
    let _watch = cx.update(|cx| cx.observe(&drawer, move |_, _| count.set(count.get() + 1)));
    let mut model = at_work();
    model["activity"] = json!({"live":{"phase":"thinking","text":"Thinking","heard":1,"since":1,"phaseSince":1,"quietAfter":20,"stuckAfter":90}});
    cx.update_window(handle, |_, window, cx| {
        window.activate_window();
        drawer.read(cx).host_size.set(size(px(920.), px(720.)));
        news(&drawer, &model, window, cx);
        assert!(window.try_find("ai-live").is_some());
        assert!(drawer.read(cx).live_line.read(cx).is_beating());
        window.draw(cx).clear(cx);
    })
    .unwrap();
    // What the setup itself changed is told once the update ends: count from after it.
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        drawer.read(cx).timeline_renders.set(0);
        drawer.read(cx).side_renders.set(0);
    })
    .unwrap();
    notified.set(0);
    // Five live beats redraw only the live line, never the timeline or sidebar.
    for _ in 0..5 {
        cx.executor().advance_clock(std::time::Duration::from_millis(450));
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }
    assert_eq!(notified.get(), 0, "live beats must not notify AiDrawer");
    assert_eq!(
        drawer.read_with(cx, |d, _| (d.timeline_renders.get(), d.side_renders.get())),
        (0, 0),
        "live beats must not redraw timeline or sidebar"
    );
    // Asking a question hides the live line and stops its timer.
    model["rev"] = 2.into();
    model["activity"]["live"]["phase"] = "asking".into();
    cx.update_window(handle, |_, window, cx| {
        news(&drawer, &model, window, cx);
        assert!(window.try_find("ai-live").is_none());
        assert!(!drawer.read(cx).live_line.read(cx).is_beating());
    })
    .unwrap();
    // Typing in the composer notifies only when empty flips, never per keystroke.
    model["rev"] = 3.into();
    model["state"] = "ready".into();
    model["workingId"] = Value::Null;
    cx.update_window(handle, |_, window, cx| {
        news(&drawer, &model, window, cx);
        window.draw(cx).clear(cx);
        let composer = drawer.read(cx).composer.clone();
        composer.update(cx, |input, cx| input.replace_all("h", window, cx));
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        drawer.read(cx).timeline_renders.set(0);
        drawer.read(cx).side_renders.set(0);
        notified.set(0);
        let composer = drawer.read(cx).composer.clone();
        for text in [
            "he",
            "hel",
            "hell",
            "hello",
            "hello ",
            "hello w",
            "hello wo",
            "hello wor",
            "hello worl",
            "hello world",
        ] {
            composer.update(cx, |input, cx| input.replace_all(text, window, cx));
            window.draw(cx).clear(cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notified.get(), 0, "non-empty typing must not notify AiDrawer");
    assert_eq!(
        drawer.read_with(cx, |d, _| (d.timeline_renders.get(), d.side_renders.get())),
        (0, 0),
        "typing must not redraw timeline or sidebar"
    );
}
