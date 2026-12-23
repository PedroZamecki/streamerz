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
            size(px(if workspace { 920. } else { 340. }), px(380.)),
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
            d.send(window, cx);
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
        assert!(short.size.height < px(160.), "{short:?}");
        model["timeline"][0]["fields"] = json!(vec![json!({"label":"Field","value":"Long value"}); 12]);
        drawer.update(cx, |d, cx| {
            d.read();
            d.expanded = true;
            d.apply("assistant:2", model, window, cx);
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
            let sent = take_sent();
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0]["id"], "assistant:2");
            d.apply("assistant:2", snapshot(), window, cx);
            assert!(take_sent().is_empty());
        });
    })
    .unwrap();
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
                d.reading = true;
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
