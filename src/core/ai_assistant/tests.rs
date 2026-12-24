use super::*;
use notify::{Sound, PLAYED};
use std::cell::Cell;

mod talk;

#[test]
fn a_question_names_the_change_not_only_the_tool() {
    assert_eq!(
        gate::what_it_does(
            "stream_action",
            &json!({"action": "scene.create", "value": {"name": "BRB", "canvasId": "main"}})
        ),
        "Create scene: BRB"
    );
    assert_eq!(
        gate::what_it_does("overlay_add_to_obs", &json!({"overlay": "Matrix", "scene": "BRB"})),
        "Overlay add to OBS: Matrix, BRB"
    );
    assert_eq!(
        gate::what_it_does("connection", &json!({"action": "connect", "kind": "obs_connection"})),
        "Connect: obs_connection"
    );
    assert_eq!(gate::what_it_does("doctor", &json!({})), "Doctor");
}

/// A pretend agent: says what it was given, calls the tools it was told to, then ends (or waits for
/// Stop when `hold`).
struct Fake {
    tools: Vec<(&'static str, Value)>,
    hold: bool,
    prompts: Rc<RefCell<Vec<String>>>,
    engine: Rc<Engine>,
}

impl Backend for Fake {
    fn run(
        &self,
        turn: ai_runtime::Turn,
        sink: ai_runtime::Sink,
        stop: Rc<tokio::sync::Notify>,
    ) -> futures_util::future::LocalBoxFuture<'static, Result<(), String>> {
        let tools = self.tools.clone();
        let hold = self.hold;
        let prompts = self.prompts.clone();
        let engine = self.engine.clone();
        Box::pin(async move {
            prompts.borrow_mut().push(turn.prompt.clone());
            let token = turn
                .mcp
                .as_ref()
                .unwrap()
                .env
                .iter()
                .find(|(k, _)| k == "STREAMERZ_ASSISTANT")
                .unwrap()
                .1
                .clone();
            sink(Event::Text("Hello".into()));
            for (index, (name, args)) in tools.into_iter().enumerate() {
                let call = format!("c{index}");
                sink(Event::Tool {
                    call: call.clone(),
                    name: name.into(),
                    args: args.clone(),
                });
                let answer = gate(&engine, &token, name, &args).await?;
                if answer["allow"] == true {
                    done(&engine, &token, answer["callId"].as_str().unwrap(), true, name)?;
                }
                sink(Event::ToolDone {
                    call,
                    ok: answer["allow"] == true,
                    result: answer.to_string(),
                });
            }
            if hold {
                stop.notified().await;
            }
            sink(Event::Text(" there".into()));
            Ok(())
        })
    }
}

fn engine(on: bool) -> Rc<Engine> {
    super::super::ai_context::tests::engine_with(json!({"aiAssistant": {"enabled": on}}))
}

fn fake(engine: &Rc<Engine>, tools: Vec<(&'static str, Value)>, hold: bool) -> Rc<RefCell<Vec<String>>> {
    let prompts = Rc::new(RefCell::new(Vec::new()));
    let made = prompts.clone();
    let engine = engine.clone();
    use_backend(Some(Rc::new(move |id: &str| {
        (id == "fake").then(|| {
            (
                "Fake".to_owned(),
                Rc::new(Fake {
                    tools: tools.clone(),
                    hold,
                    prompts: made.clone(),
                    engine: engine.clone(),
                }) as Rc<dyn Backend>,
            )
        })
    })));
    prompts
}

async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

fn timeline(engine: &Rc<Engine>) -> Vec<Value> {
    read(engine, &json!({}))["timeline"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn off_it_holds_nothing_and_refuses_everything() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(false);
        assert_eq!(
            read(&engine, &json!({})),
            json!({"domain": "ai_assistant", "version": 1, "rev": 0, "enabled": false})
        );
        assert!(act(&engine, "new_chat", &json!({}), true).is_err());
        assert!(send(&engine, &json!({"text": "hi"})).is_err());
        assert!(gate(&engine, "x", "list_actions", &json!({})).await.is_err());
        assert!(!allocated(), "nothing of the assistant exists while it is off");
    });
}

#[test]
fn a_turn_streams_into_one_ordered_timeline_with_the_page_attached() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let prompts = fake(&engine, vec![("list_actions", json!({}))], false);
        let sent = send(
            &engine,
            &json!({"agentId": "fake", "text": "What can I do here?",
            "origin": {"domain": "commands", "view": {}}}),
        )
        .unwrap();
        assert_eq!(sent["state"], "accepted");
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "ready", "{model}");
        let kinds: Vec<&str> = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["user", "assistant", "tool", "assistant", "end"]);
        assert_eq!(model["timeline"][1]["markdown"], "Hello");
        assert_eq!(model["timeline"][3]["markdown"], "there");
        assert_eq!(model["timeline"][1]["state"], "done");
        assert_eq!(model["timeline"][2]["state"], "done");
        assert!(model["timeline"][0]["contextSummary"]
            .as_str()
            .unwrap()
            .contains("Commands"));
        assert_eq!(model["sessions"][0]["title"], "What can I do here?");
        let prompt = &prompts.borrow()[0];
        assert!(prompt.contains("<page-context page=\"commands\""));
        assert!(prompt.ends_with("What can I do here?"));
        // The chat keeps the frozen summary, not the packet.
        assert!(!model.to_string().contains("page-context"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_long_build_keeps_its_question_and_answer_in_view() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let calls = (0..PAGE + 8).map(|_| ("list_actions", json!({}))).collect();
        fake(&engine, calls, false);
        send(&engine, &json!({"agentId": "fake", "text": "Build it all"})).unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["older"], true);
        let kinds: Vec<&str> = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds[..2], ["user", "assistant"], "{kinds:?}");
        assert_eq!(model["timeline"][1]["markdown"], "Hello");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn page_context_off_sends_no_attachment() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let prompts = fake(&engine, vec![], false);
        act(&engine, "context", &json!({"include": false}), true).unwrap();
        send(
            &engine,
            &json!({"agentId": "fake", "text": "hi", "origin": {"domain": "commands", "view": {}}}),
        )
        .unwrap();
        settle().await;
        assert!(!prompts.borrow()[0].contains("<page-context page="));
        assert_eq!(timeline(&engine)[0]["contextSummary"], tr("ai.context.off"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn inspected_bytes_are_the_bytes_sent() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let prompts = fake(&engine, vec![], false);
        let origin = json!({"domain": "commands", "view": {}});
        let inspected = act(&engine, "inspect", &json!({"origin": origin}), true).unwrap();
        let json = inspected["json"].as_str().unwrap().to_owned();
        assert_eq!(inspected["bytes"], json.len());
        send(
            &engine,
            &json!({"agentId": "fake", "text": "hi", "origin": origin, "packetId": inspected["packetId"]}),
        )
        .unwrap();
        settle().await;
        assert!(prompts.borrow()[0].contains(&json));
        // A pin of another page is refused, never swapped for new bytes.
        let pin = act(&engine, "inspect", &json!({"origin": origin}), true).unwrap();
        let other = json!({"domain": "timers", "view": {}});
        assert!(send(
            &engine,
            &json!({"agentId": "fake", "text": "hi", "origin": other, "packetId": pin["packetId"]})
        )
        .is_err());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn edits_are_reviewed_external_calls_always_asked_and_refusals_never_run() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::prompts::clear_for_tests();
        let engine = engine(true);
        fake(
            &engine,
            vec![
                ("create_chat_command", json!({"name": "x"})),
                ("request", json!({"json": {}})),
            ],
            false,
        );
        send(
            &engine,
            &json!({"agentId": "fake", "text": "make a command", "origin": {}}),
        )
        .unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "review", "{model}");
        let card = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "confirmation")
            .unwrap()
            .clone();
        assert_eq!(card["state"], "pending");
        let prompt = card["promptId"].as_u64().unwrap();
        // The question can't be answered from outside the window.
        assert!(super::super::prompts::answer_from(prompt, json!(true), false).is_err());
        assert!(super::super::prompts::public_list().iter().all(|p| p.id != prompt));
        // Changing the mode approves nothing.
        act(&engine, "set_mode", &json!({"mode": "direct"}), true).unwrap();
        assert_eq!(read(&engine, &json!({}))["state"], "review");
        act(&engine, "decline", &json!({"promptId": prompt}), true).unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "ready", "{model}");
        let tools: Vec<&Value> = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "tool")
            .collect();
        assert_eq!(tools[0]["state"], "error", "declined: {}", tools[0]);
        assert_eq!(tools[1]["state"], "error", "refused: {}", tools[1]);
        assert_eq!(tools[1]["health"]["text"], tr("ai.tool.refused"));
        let card = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "confirmation")
            .unwrap();
        assert_eq!(card["state"], "declined");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn apply_directly_lets_reversible_edits_through_but_still_asks_for_external_ones() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::prompts::clear_for_tests();
        let engine = engine(true);
        fake(
            &engine,
            vec![
                ("create_chat_command", json!({})),
                ("run_action", json!({"action": "x"})),
            ],
            false,
        );
        act(&engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
        act(&engine, "set_mode", &json!({"mode": "direct"}), true).unwrap();
        let session = read(&engine, &json!({}))["sessionId"].as_str().unwrap().to_owned();
        send(
            &engine,
            &json!({"agentId": "fake", "sessionId": session, "text": "go", "origin": {}}),
        )
        .unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "review", "the action run still asks: {model}");
        let cards: Vec<&Value> = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "confirmation")
            .collect();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0]["target"], "run_action");
        let prompt = cards[0]["promptId"].as_u64().unwrap();
        super::super::prompts::answer_from(prompt, json!(true), true).unwrap();
        settle().await;
        assert_eq!(read(&engine, &json!({}))["state"], "ready");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn stop_and_disable_cancel_the_turn_close_questions_and_let_everything_go() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::prompts::clear_for_tests();
        let engine = engine(true);
        fake(&engine, vec![("delete", json!({"what": "command", "id": "x"}))], true);
        send(&engine, &json!({"agentId": "fake", "text": "delete it", "origin": {}})).unwrap();
        settle().await;
        assert_eq!(read(&engine, &json!({}))["state"], "review");
        assert_eq!(super::super::prompts::list().len(), 1);
        act(&engine, "stop", &json!({}), true).unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "ready", "{model}");
        assert_eq!(
            model["timeline"].as_array().unwrap().last().unwrap()["state"],
            "stopped"
        );
        assert!(
            super::super::prompts::list().is_empty(),
            "the question went with the turn"
        );
        // Disabled mid-turn: the turn goes, and so does everything else.
        fake(&engine, vec![], true);
        send(&engine, &json!({"agentId": "fake", "text": "again", "origin": {}})).unwrap();
        settle().await;
        assert_eq!(read(&engine, &json!({}))["state"], "streaming");
        set_enabled(&engine, false).unwrap();
        settle().await;
        assert!(!allocated());
        assert_eq!(read(&engine, &json!({}))["enabled"], false);
        use_backend(None);
    });
}

#[test]
fn a_stale_token_is_refused() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        assert!(gate(&engine, "", "list_actions", &json!({})).await.is_err());
        assert!(gate(&engine, "guess", "list_actions", &json!({})).await.is_err());
        assert!(done(&engine, "guess", "b1", true, "x").is_err());
        shut_down();
    });
}

#[test]
fn chats_are_bounded_and_titled() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        fake(&engine, vec![], false);
        for _ in 0..CHATS + 3 {
            act(&engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
        }
        assert_eq!(read(&engine, &json!({}))["sessions"].as_array().unwrap().len(), CHATS);
        let id = read(&engine, &json!({}))["sessionId"].as_str().unwrap().to_owned();
        act(
            &engine,
            "rename_chat",
            &json!({"sessionId": id, "title": "Alerts"}),
            true,
        )
        .unwrap();
        assert!(act(&engine, "rename_chat", &json!({"sessionId": id, "title": "  "}), true).is_err());
        assert_eq!(read(&engine, &json!({}))["sessions"][0]["title"], "Alerts");
        act(&engine, "delete_chat", &json!({"sessionId": id}), true).unwrap();
        assert_eq!(
            read(&engine, &json!({}))["sessions"].as_array().unwrap().len(),
            CHATS - 1
        );
        assert_eq!(turn::title_of(&"x".repeat(100)).chars().count(), 51);
        use_backend(None);
        shut_down();
    });
}

#[test]
fn starters_cover_every_domain_set() {
    for (set, items) in starters::STARTERS {
        assert_eq!(items.len(), 3, "{set}");
    }
    assert_eq!(starters("stream")[0]["id"], "stream.check");
    assert_eq!(starters("unknown")[0]["id"], "default.explain");
    let count = Cell::new(0);
    for (_, _, pages) in super::super::navigation::NAV {
        for (page, _, _) in pages.iter() {
            assert_eq!(starters(&super::super::navigation::domain(page)).len(), 3);
            count.set(count.get() + 1);
        }
    }
    assert!(count.get() >= 28);
}

#[test]
fn a_prepared_request_waits_in_the_composer() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let made = open_with_context(
            &engine,
            "Refine this alert",
            json!({"draftRef": "d1", "url": "https://x.test/a"}),
        )
        .unwrap();
        assert_eq!(made["intent"]["op"], "ask");
        let model = read(&engine, &json!({}));
        assert_eq!(model["draft"]["text"], "Refine this alert");
        assert_eq!(model["draft"]["brief"], true);
        let prompts = fake(&engine, vec![], false);
        send(
            &engine,
            &json!({"agentId": "fake", "text": "Refine this alert", "origin": {}}),
        )
        .unwrap();
        settle().await;
        let prompt = &prompts.borrow()[0];
        assert!(prompt.contains("draft-context") && prompt.contains("d1") && !prompt.contains("x.test"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn asking_while_it_is_off_offers_to_turn_it_on_right_there() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        use super::super::prompts;
        shut_down();
        prompts::clear_for_tests();
        let engine = engine(false);
        let ask = |text: &str| open_with_context(&engine, text, json!({"draftRef": "d1"})).unwrap();
        let offered = || prompts::list().into_iter().map(|p| p.id).collect::<Vec<_>>();
        // No leaves it off, and asks again the next time.
        assert_eq!(ask("First")["state"], "asking");
        let first = offered();
        assert_eq!(first.len(), 1);
        // Nobody but the window turns it on.
        assert!(prompts::answer_from(first[0], true.into(), false).is_err());
        prompts::answer_from(first[0], false.into(), true).unwrap();
        settle().await;
        assert!(!enabled(&engine) && !allocated());
        // Asked twice before the answer: one question, and the newest request opens.
        ask("Second");
        ask("Third");
        assert_eq!(offered().len(), 1);
        prompts::answer_from(offered()[0], true.into(), true).unwrap();
        settle().await;
        assert!(enabled(&engine));
        assert_eq!(read(&engine, &json!({}))["draft"]["text"], "Third");
        // Its shortcut only opens it now.
        assert_eq!(act(&engine, "offer", &json!({}), true).unwrap()["intent"]["op"], "ask");
        shut_down();
        prompts::clear_for_tests();
    });
}

#[test]
fn reading_inspecting_and_sending_from_mcp_agents_never_reenters_state() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let origin = json!({"domain": "mcp", "view": {"tab": "agents"}, "generation": 1});
        // Previously panicked with "RefCell already borrowed" when mcp_agents called tests().
        let model = read(&engine, &json!({"origin": origin}));
        assert_eq!(model["enabled"], true);
        assert!(model["context"]["state"].is_string());
        let inspected = act(&engine, "inspect", &json!({"origin": origin}), true).unwrap();
        assert_eq!(inspected["domain"], "mcp");
        let prompts = fake(&engine, vec![], false);
        send(
            &engine,
            &json!({"agentId": "fake", "text": "Check my MCP agents", "origin": origin}),
        )
        .unwrap();
        settle().await;
        assert!(!prompts.borrow().is_empty());
        use_backend(None);
        shut_down();
    });
}

/// Sends `text` to the pretend agent in a new chat with `mode`, and lets it run.
async fn run(engine: &Rc<Engine>, mode: &str, tools: Vec<(&'static str, Value)>) -> Value {
    fake(engine, tools, false);
    act(engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
    act(engine, "set_mode", &json!({"mode": mode}), true).unwrap();
    let session = read(engine, &json!({}))["sessionId"].clone();
    send(engine, &json!({"sessionId": session, "text": "go", "origin": {}})).unwrap();
    settle().await;
    read(engine, &json!({}))
}

fn of_kind<'a>(model: &'a Value, kind: &str) -> Vec<&'a Value> {
    model["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == kind)
        .collect()
}

#[test]
fn full_access_never_asks_and_still_refuses_what_no_assistant_may_do() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::prompts::clear_for_tests();
        let engine = engine(true);
        let calls = vec![
            ("delete", json!({"what": "command", "id": "x"})),
            ("run_action", json!({"action": "x"})),
            ("request", json!({"json": {}})),
        ];
        let model = run(&engine, "full", calls).await;
        assert_eq!(model["state"], "ready", "{model}");
        assert_eq!(model["mode"], "full");
        assert!(of_kind(&model, "confirmation").is_empty());
        let states: Vec<&str> = of_kind(&model, "tool")
            .iter()
            .map(|t| t["state"].as_str().unwrap())
            .collect();
        assert_eq!(states, ["done", "done", "error"], "{model}");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_call_with_full_access_answers_the_questions_it_leads_to_and_an_allowed_one_only_its_own() {
    use super::super::prompts::{self, Agreed};
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        for (mode, agreed) in [("full", Agreed::ToAll), ("direct", Agreed::ToThis)] {
            shut_down();
            prompts::clear_for_tests();
            let engine = engine(true);
            fake(&engine, vec![], true);
            act(&engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
            act(&engine, "set_mode", &json!({"mode": mode}), true).unwrap();
            let session = read(&engine, &json!({}))["sessionId"].clone();
            send(&engine, &json!({"sessionId": session, "text": "go", "origin": {}})).unwrap();
            settle().await;
            let token = with(&engine, |a| a.turn.as_ref().unwrap().token.clone()).unwrap();
            let answer = gate(&engine, &token, "create_chat_command", &json!({"name": "x"}))
                .await
                .unwrap();
            let call = answer["callId"].as_str().unwrap().to_owned();
            let request = json!({"assistantToken": token, "assistantCall": call});
            assert_eq!(approved(&request), Some(agreed));
            assert_eq!(
                approved(&json!({"assistantToken": "guess", "assistantCall": call})),
                None
            );
            done(&engine, &token, &call, true, "x").unwrap();
            assert_eq!(approved(&request), None, "a finished call agrees to nothing more");
        }
        use_backend(None);
        shut_down();
    });
}

#[test]
fn always_allow_covers_that_operation_in_that_chat_only() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::prompts::clear_for_tests();
        let engine = engine(true);
        let twice = vec![
            ("create_chat_command", json!({"name": "a"})),
            ("create_chat_command", json!({"name": "b"})),
            ("run_action", json!({"action": "x"})),
        ];
        let model = run(&engine, "confirm", twice.clone()).await;
        let prompt = of_kind(&model, "confirmation")[0]["promptId"].clone();
        let always = json!({"promptId": prompt, "always": true});
        assert!(act(&engine, "allow", &always, false).is_err(), "only the window allows");
        act(&engine, "allow", &always, true).unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        let asked = of_kind(&model, "confirmation");
        assert_eq!(asked.len(), 2, "{model}");
        assert_eq!(asked[1]["target"], "run_action");
        act(&engine, "allow", &json!({"promptId": asked[1]["promptId"]}), true).unwrap();
        settle().await;
        // Another chat asks again.
        let model = run(&engine, "confirm", twice).await;
        assert_eq!(model["state"], "review");
        act(&engine, "stop", &json!({}), true).unwrap();
        settle().await;
        use_backend(None);
        shut_down();
    });
}

#[test]
fn only_the_window_turns_asking_off() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        assert!(act(&engine, "set_mode", &json!({"mode": "full"}), false).is_err());
        assert!(act(&engine, "set_mode", &json!({"mode": "direct"}), false).is_ok());
        assert!(act(&engine, "set_mode", &json!({"mode": "full"}), true).is_ok());
        shut_down();
    });
}

#[test]
fn the_status_and_its_sounds_follow_the_turn() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::prompts::clear_for_tests();
        PLAYED.take();
        assert_eq!(status(&engine(false)), Value::Null);
        let engine = engine(true);
        assert_eq!(status(&engine)["state"], "idle");
        let model = run(&engine, "confirm", vec![("create_chat_command", json!({"name": "a"}))]).await;
        assert_eq!(status(&engine)["state"], "asking");
        assert_eq!(status(&engine)["detail"], "Create chat command: a");
        assert_eq!(PLAYED.take(), [Sound::Asks]);
        let prompt = of_kind(&model, "confirmation")[0]["promptId"].clone();
        act(&engine, "allow", &json!({"promptId": prompt}), true).unwrap();
        settle().await;
        assert_eq!(status(&engine)["state"], "done");
        assert_eq!(PLAYED.take(), [Sound::Done]);
        act(&engine, "seen", &json!({}), true).unwrap();
        assert_eq!(status(&engine)["state"], "idle");
        // Stopped by the streamer: they know. Sounds off: silent.
        fake(&engine, vec![], true);
        send(&engine, &json!({"agentId": "fake", "text": "again", "origin": {}})).unwrap();
        settle().await;
        assert_eq!(status(&engine)["state"], "working");
        act(&engine, "stop", &json!({}), true).unwrap();
        settle().await;
        assert_eq!(status(&engine)["state"], "idle");
        engine.change(|config| config.ai_assistant.sounds = false);
        run(&engine, "full", vec![]).await;
        assert_eq!(status(&engine)["state"], "done");
        assert!(PLAYED.take().is_empty());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn another_agent_goes_on_with_the_same_chat() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let prompts = Rc::new(RefCell::new(Vec::new()));
        let (made, held) = (prompts.clone(), engine.clone());
        use_backend(Some(Rc::new(move |id: &str| {
            let fake = Fake {
                tools: Vec::new(),
                hold: false,
                prompts: made.clone(),
                engine: held.clone(),
            };
            ["one", "two"]
                .contains(&id)
                .then(|| (id.to_owned(), Rc::new(fake) as Rc<dyn Backend>))
        })));
        send(
            &engine,
            &json!({"agentId": "one", "text": "My name is Zoe", "origin": {}}),
        )
        .unwrap();
        settle().await;
        let session = read(&engine, &json!({}))["sessionId"].clone();
        act(
            &engine,
            "pick",
            &json!({"sessionId": session, "agentId": "two", "model": "big", "effort": "high"}),
            true,
        )
        .unwrap();
        let model = read(&engine, &json!({}));
        assert_eq!(
            (&model["agentId"], &model["model"], &model["effort"]),
            (&json!("two"), &json!("big"), &json!("high"))
        );
        send(
            &engine,
            &json!({"sessionId": session, "text": "Who am I?", "origin": {}}),
        )
        .unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["sessions"].as_array().unwrap().len(), 1, "the same chat");
        assert!(
            prompts.borrow()[1].contains("User: My name is Zoe"),
            "it reads what was said"
        );
        // A new chat starts the same way.
        act(&engine, "new_chat", &json!({}), true).unwrap();
        assert_eq!(read(&engine, &json!({}))["model"], "big");
        assert!(act(&engine, "pick", &json!({"agentId": "gone"}), true).is_err());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn every_recipe_is_whole_and_names_only_tools_that_exist() {
    let tools: Vec<&str> = crate::mcp::TOOLS.iter().map(|tool| tool.0).collect();
    let icons = include_str!("../../../assets/lucide.rs");
    let engine = engine(false);
    let settings = Settings::default();
    let listed = recipes::list(&settings);
    assert_eq!(listed.len(), 17);
    for recipe in &listed {
        for key in ["label", "about", "categoryLabel", "prompt"] {
            assert!(!recipe[key].as_str().unwrap().is_empty(), "{}: {key}", recipe["id"]);
        }
        let icon = recipe["icon"].as_str().unwrap();
        assert!(icons.contains(&format!("\"{icon}\"")), "{icon}");
        let steps = recipes::read(&engine, recipe["id"].as_str().unwrap()).unwrap()["steps"].clone();
        let steps = steps.as_str().unwrap();
        assert!(steps.len() < 4_000 && steps.contains("doctor"), "{}", recipe["id"]);
        // `like_this`: a tool, unless it is an argument or a file.
        for word in steps.split('`').skip(1).step_by(2) {
            if word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                assert!(tools.contains(&word), "{}: {word}", recipe["id"]);
            }
        }
        for sound in steps
            .split("sounds/")
            .skip(1)
            .filter_map(|rest| rest.split_once(".wav"))
        {
            assert!(
                crate::sound::pack::wav(sound.0).is_some(),
                "{}: {}",
                recipe["id"],
                sound.0
            );
        }
    }
}

#[test]
fn a_recipe_sends_its_steps_and_the_streamer_keeps_their_own() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let prompts = fake(&engine, vec![], false);
        send(
            &engine,
            &json!({"agentId": "fake", "recipe": "goal", "text": "100 followers", "origin": {}}),
        )
        .unwrap();
        settle().await;
        {
            let prompt = &prompts.borrow()[0];
            assert!(prompt.contains("<recipe>\nAdd a goal bar") && prompt.ends_with("100 followers"));
        }
        assert_eq!(
            timeline(&engine)[0]["text"],
            "100 followers",
            "the chat shows the request, not the steps"
        );
        assert!(act(&engine, "recipe_save", &json!({"label": "Mine"}), true).is_err());
        let own = json!({"label": "Mine", "prompt": "Do it", "steps": "1. Do it."});
        let id = act(&engine, "recipe_save", &own, true).unwrap()["id"].clone();
        let mut changed = own.clone();
        changed["id"] = id.clone();
        changed["label"] = "Ours".into();
        act(&engine, "recipe_save", &changed, true).unwrap();
        let model = read(&engine, &json!({}));
        assert_eq!(model["recipes"][0]["label"], "Ours");
        assert_eq!(model["recipes"].as_array().unwrap().len(), 18);
        assert_eq!(
            recipes_for_agents(&engine, id.as_str().unwrap()).unwrap()["steps"],
            "1. Do it."
        );
        act(&engine, "recipe_delete", &json!({"id": id}), true).unwrap();
        assert!(act(&engine, "recipe_delete", &json!({"id": id}), true).is_err());
        assert!(act(&engine, "recipe_delete", &json!({"id": "goal"}), true).is_err());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn codex_models_come_from_its_own_list() {
    let cache = json!({"models": [
        {"slug": "gpt-a", "display_name": "GPT A", "description": "Fast", "visibility": "list",
            "default_reasoning_level": "medium", "supported_reasoning_levels": [{"effort": "low"}, {"effort": "medium"}]},
        {"slug": "hidden", "visibility": "hide"}
    ]});
    let models = models::codex_models(&cache, None).unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0]["name"], "GPT A");
    assert_eq!(models[0]["efforts"], json!(["low", "medium"]));
    assert!(models::codex_models(&json!({"models": []}), None).is_none());
}

#[test]
fn an_exact_model_reads_as_people_say_it() {
    let known = [json!({"id": "opus", "exact": "claude-opus-5-6", "name": "Opus 5.6"})];
    for (id, name) in [
        ("claude-opus-5-6", "Opus 5.6"),
        ("claude-haiku-4-5-20251001", "Haiku 4.5"),
        ("claude-sonnet-5-6[1m]", "Sonnet 5.6"),
        ("gpt-6.3-astra", "gpt-6.3-astra"),
        ("claude-next", "claude-next"),
    ] {
        assert_eq!(models::name_of(&known, id), name);
    }
}

#[test]
fn the_chat_says_what_the_agent_is_doing_and_for_how_long() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        fake(&engine, vec![], true);
        assert!(read(&engine, &json!({}))["activity"]["live"].is_null());
        send(&engine, &json!({"agentId": "fake", "text": "hi"})).unwrap();
        let live = || read(&engine, &json!({}))["activity"]["live"].clone();
        assert_eq!(live()["phase"], "starting");
        settle().await;
        assert_eq!(live()["phase"], "writing");
        let turn = read(&engine, &json!({}))["turnId"].as_str().unwrap().to_owned();
        let say = |event| turn::on_event(&turn, event);
        say(Event::Model("claude-opus-5-6".into()));
        say(Event::Sign(Sign::Preparing("overlay_save".into(), 5_000)));
        let now = live();
        assert_eq!(now["phase"], "preparing");
        assert!(now["text"].as_str().unwrap().ends_with("Overlay save (4 KB)"), "{now}");
        assert!(now["heard"].as_u64() >= now["since"].as_u64() && now["quietAfter"].as_u64() > Some(0));
        say(Event::Tool {
            call: "a".into(),
            name: "doctor".into(),
            args: json!({}),
        });
        assert_eq!(
            (&live()["phase"], &live()["text"], &live()["steps"]),
            (&json!("tool"), &json!("Doctor"), &json!(1))
        );
        say(Event::ToolDone {
            call: "a".into(),
            ok: false,
            result: "Failed: /home/you/x.png is gone".into(),
        });
        assert_eq!(live()["phase"], "waiting");
        say(Event::Sign(Sign::Retrying(2, 10)));
        assert!(live()["text"].as_str().unwrap().contains("10"));
        let model = read(&engine, &json!({}));
        assert_eq!(model["modelName"], "Opus 5.6");
        let tool = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "tool")
            .unwrap()
            .clone();
        assert_eq!(
            tool["resultSummary"],
            format!("Failed: {} is gone", tr("ai.tool.hidden"))
        );
        act(&engine, "stop", &json!({}), true).unwrap();
        assert_eq!(live()["phase"], "stopping");
        settle().await;
        assert!(live().is_null());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_favorite_model_is_kept_once_and_can_go() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let star = |on: bool| {
            act(
                &engine,
                "favorite",
                &json!({"agentId": "claude", "model": "opus", "on": on}),
                true,
            )
            .unwrap()
        };
        star(true);
        star(true);
        assert_eq!(read(&engine, &json!({}))["favorites"], json!(["claude/opus"]));
        star(false);
        assert_eq!(read(&engine, &json!({}))["favorites"], json!([]));
        shut_down();
    });
}

/// A pretend agent that plays one part per turn: what it says before it ends, and how it ends.
struct Troubled {
    parts: RefCell<VecDeque<Part>>,
    turns: Turns,
}

type Part = (Vec<Event>, Result<(), String>);

/// The model of a turn that stays until it is told to end.
const STAYS: &str = "stays";

impl Backend for Troubled {
    fn run(
        &self,
        turn: ai_runtime::Turn,
        sink: ai_runtime::Sink,
        stop: Rc<tokio::sync::Notify>,
    ) -> futures_util::future::LocalBoxFuture<'static, Result<(), String>> {
        self.turns.borrow_mut().push((turn.prompt.clone(), turn.resume.clone()));
        let part = self.parts.borrow_mut().pop_front();
        Box::pin(async move {
            let Some((events, end)) = part else {
                // Silent: it never ends, not even when asked to.
                stop.notified().await;
                return std::future::pending().await;
            };
            let waits = events.iter().any(|event| {
                matches!(event, Event::Limit { waiting: true, .. }) || *event == Event::Model(STAYS.into())
            });
            events.into_iter().for_each(|event| sink(event));
            if waits {
                stop.notified().await;
            }
            end
        })
    }
}

/// What each turn was asked, and the provider's chat it went on with.
type Turns = Rc<RefCell<Vec<(String, Option<String>)>>>;

fn troubled(parts: Vec<(Vec<Event>, Result<(), &str>)>) -> Turns {
    let turns = Turns::default();
    let backend = Rc::new(Troubled {
        parts: RefCell::new(
            parts
                .into_iter()
                .map(|(events, end)| (events, end.map_err(str::to_owned)))
                .collect(),
        ),
        turns: turns.clone(),
    });
    use_backend(Some(Rc::new(move |id: &str| {
        ["fake", "other"]
            .contains(&id)
            .then(|| (id.to_owned(), backend.clone() as Rc<dyn Backend>))
    })));
    turns
}

fn ask(engine: &Rc<Engine>) {
    send(
        engine,
        &json!({"agentId": "fake", "text": "Build my scene", "origin": {}}),
    )
    .unwrap();
}

/// Makes the waiting chat due now, and lets it go on.
async fn due(engine: &Rc<Engine>) {
    with_existing(|assistant| {
        for chat in &mut assistant.sessions {
            if let Some(parked) = &mut chat.parked {
                parked.at = parked.at.map(|_| 0);
            }
        }
    });
    recovery::schedule(engine);
    settle().await;
}

fn call(id: &str, name: &str) -> Event {
    Event::Tool {
        call: id.into(),
        name: name.into(),
        args: json!({"name": "BRB"}),
    }
}

#[test]
fn a_lost_connection_goes_on_by_itself_and_repeats_nothing() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        PLAYED.take();
        let engine = engine(true);
        let turns = troubled(vec![
            (
                vec![
                    Event::Provider("P1".into()),
                    Event::Text("First,".into()),
                    call("c1", "create_chat_command"),
                ],
                Err("Connection dropped (ECONNRESET)"),
            ),
            (vec![], Err("API Error: 529 Overloaded")),
            (vec![Event::Text("Done.".into())], Ok(())),
        ]);
        ask(&engine);
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "waiting", "{model}");
        assert_eq!(model["waiting"]["why"], "connection");
        assert!(model["waiting"]["at"].is_u64() && model["error"].is_null());
        assert_eq!(status(&engine)["state"], "waiting");
        assert!(PLAYED.take().is_empty(), "nobody is called for what passes");
        due(&engine).await;
        assert_eq!(read(&engine, &json!({}))["waiting"]["why"], "connection", "still busy");
        due(&engine).await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "ready", "{model}");
        assert_eq!(PLAYED.take(), [Sound::Done]);
        let kinds: Vec<&str> = model["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["kind"].as_str())
            .collect();
        // The request shows once, and going on says so once.
        assert_eq!(
            kinds,
            ["user", "assistant", "tool", "note", "assistant", "end"],
            "{model}"
        );
        let turns = turns.borrow();
        assert_eq!(turns.len(), 3);
        // The agent goes on with its own conversation, and knows which call nobody knows the end of.
        assert_eq!(turns[2].1.as_deref(), Some("P1"));
        assert!(turns[2]
            .0
            .contains("may or may not have taken effect: Create chat command: BRB."));
        assert!(turns[2].0.ends_with("Build my scene"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_usage_limit_waits_for_its_end_and_another_model_goes_on_now() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let until = crate::fmt::now_secs() + 3_600;
        let turns = troubled(vec![
            (
                vec![Event::Limit {
                    until: Some(until),
                    waiting: true,
                }],
                Ok(()),
            ),
            (
                vec![Event::Limit {
                    until: Some(until),
                    waiting: false,
                }],
                Err("You've hit your 5-hour limit"),
            ),
            (vec![Event::Text("Done.".into())], Ok(())),
        ]);
        ask(&engine);
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["waiting"]["why"], "limit", "{model}");
        let at = model["waiting"]["at"].as_u64().unwrap() / 1_000;
        assert!((until..until + 120).contains(&at));
        // Asked to go on too early: it waits again.
        act(&engine, "retry", &json!({"sessionId": model["sessionId"]}), true).unwrap();
        settle().await;
        assert_eq!(read(&engine, &json!({}))["waiting"]["why"], "limit");
        act(&engine, "pick", &json!({"agentId": "other", "model": "big"}), true).unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "ready", "{model}");
        assert_eq!(model["agentId"], "other");
        assert_eq!(turns.borrow().len(), 3);
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_conversation_the_agent_lost_is_read_from_the_chat() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let turns = troubled(vec![
            (
                vec![Event::Provider("P1".into()), Event::Text("A scene is there.".into())],
                Ok(()),
            ),
            (vec![], Err("No conversation found with session ID: P1")),
            (vec![Event::Text("Done.".into())], Ok(())),
        ]);
        ask(&engine);
        settle().await;
        ask_more(&engine, "And a camera");
        settle().await;
        due(&engine).await;
        assert_eq!(read(&engine, &json!({}))["state"], "ready");
        let turns = turns.borrow();
        assert_eq!(turns[1].1.as_deref(), Some("P1"));
        assert_eq!(turns[2].1, None);
        assert!(turns[2].0.contains("Assistant: A scene is there."), "{}", turns[2].0);
        use_backend(None);
        shut_down();
    });
}

fn ask_more(engine: &Rc<Engine>, text: &str) {
    let session = read(engine, &json!({}))["sessionId"].clone();
    send(
        engine,
        &json!({"sessionId": session, "agentId": "fake", "text": text, "origin": {}}),
    )
    .unwrap();
}

#[test]
fn what_only_a_person_can_fix_is_told_and_goes_on_when_they_say_so() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        PLAYED.take();
        let engine = engine(true);
        troubled(vec![
            (vec![], Err("Not logged in. Please run /login")),
            (vec![], Err("Connection error.")),
            (vec![Event::Text("Done.".into())], Ok(())),
        ]);
        ask(&engine);
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "error", "{model}");
        assert!(model["waiting"].is_null());
        assert_eq!(status(&engine)["state"], "failed");
        assert_eq!(PLAYED.take(), [Sound::Stopped]);
        let chat = json!({"sessionId": model["sessionId"]});
        act(&engine, "retry", &chat, true).unwrap();
        settle().await;
        // A wait can be ended: the chat stays as it is, and can still go on later.
        assert_eq!(read(&engine, &json!({}))["state"], "waiting");
        act(&engine, "stop", &chat, true).unwrap();
        due(&engine).await;
        assert_eq!(read(&engine, &json!({}))["state"], "ready");
        assert_eq!(status(&engine)["state"], "idle");
        act(&engine, "retry", &chat, true).unwrap();
        settle().await;
        assert_eq!(status(&engine)["state"], "done");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_silent_agent_is_let_go_and_started_again() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let turns = troubled(vec![]);
        ask(&engine);
        settle().await;
        with_existing(|assistant| assistant.turn.as_mut().unwrap().heard = 0);
        let look = std::time::Duration::from_millis(80);
        tokio::time::sleep(look).await;
        let asked = with_existing(|assistant| assistant.turn.as_ref().is_some_and(|turn| turn.leaving.is_some()));
        assert_eq!(asked, Some(true));
        // It doesn't even end: it is left behind.
        with_existing(|assistant| assistant.turn.as_mut().unwrap().leaving = Some(0));
        tokio::time::sleep(look).await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["waiting"]["why"], "stuck", "{model}");
        assert_eq!(turns.borrow().len(), 1);
        use_backend(None);
        shut_down();
    });
}

/// The chats of a test on disk, in a folder of its own.
struct OnDisk(std::path::PathBuf);

fn written() {
    store::wait_for_saves(std::time::Duration::from_secs(5));
}

impl OnDisk {
    fn new(name: &str) -> OnDisk {
        let dir = std::env::temp_dir().join(format!("streamerz-chats-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        store::PATH.set(Some(dir.join("ai-chats.json")));
        OnDisk(dir)
    }
    /// Streamerz dies: what is in memory is gone, nothing is told.
    fn crash(&self) {
        written();
        let bytes = std::fs::read(self.0.join("ai-chats.json")).unwrap();
        shut_down();
        written();
        std::fs::write(self.0.join("ai-chats.json"), bytes).unwrap();
    }
}

impl Drop for OnDisk {
    fn drop(&mut self) {
        store::PATH.set(None);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn chats_outlive_a_crash_and_the_one_cut_off_goes_on() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let disk = OnDisk::new("crash");
        let engine = engine(true);
        assert!(!store::going());
        fake(&engine, vec![("list_actions", json!({}))], true);
        ask(&engine);
        settle().await;
        assert_eq!(read(&engine, &json!({}))["state"], "streaming");
        disk.crash();
        assert!(!allocated() && store::going());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(disk.0.join("ai-chats.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let turns = troubled(vec![(vec![Event::Text("Done.".into())], Ok(()))]);
        resume_at_start(&engine);
        let model = read(&engine, &json!({}));
        assert_eq!(model["waiting"]["why"], "restart", "{model}");
        due(&engine).await;
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "ready", "{model}");
        assert_eq!(turns.borrow().len(), 1);
        written();
        assert!(!store::going(), "nothing is left to go on with");
        // A deleted chat is gone from the disk too.
        act(&engine, "delete_chat", &json!({"sessionId": model["sessionId"]}), true).unwrap();
        written();
        assert!(!std::fs::read_to_string(disk.0.join("ai-chats.json"))
            .unwrap()
            .contains("Build my scene"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_chat_cut_off_long_ago_waits_for_the_streamer_and_a_damaged_file_is_kept_aside() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let disk = OnDisk::new("old");
        let file = disk.0.join("ai-chats.json");
        let engine = engine(true);
        fake(&engine, vec![], true);
        ask(&engine);
        settle().await;
        with_existing(|assistant| {
            assistant.sessions[0].running = Some(1_000);
            // Opened, never used.
            let used = assistant.active.clone();
            new_session(assistant, "claude", &Settings::default());
            assistant.active = used;
            store::save(assistant);
        });
        disk.crash();
        resume_at_start(&engine);
        let model = read(&engine, &json!({}));
        assert_eq!(model["state"], "waiting", "{model}");
        assert!(model["waiting"]["at"].is_null());
        assert_eq!(model["sessions"].as_array().unwrap().len(), 1, "{model}");
        shut_down();
        written();
        std::fs::write(&file, "{\"going\":true, broken").unwrap();
        resume_at_start(&engine);
        // It opens anew, with nothing to go on with (a computer may have no agent installed).
        let model = read(&engine, &json!({}));
        assert!(model["state"] == "ready" || model["state"] == "no_agent", "{model}");
        assert!(timeline(&engine).is_empty(), "{model}");
        assert!(disk.0.join("ai-chats.json.damaged").exists());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_question_goes_to_the_quick_model_of_an_agent_without_tools() {
    let known = json!([
        {"id": "big", "about": "Our most capable model."},
        {"id": "quick", "about": "Fast, go-to model for coding."},
        {"id": "small", "about": "Fast and affordable model for easier tasks."}]);
    let known = known.as_array().unwrap();
    assert_eq!(once::quick_of(known).unwrap()["id"], "small");
    assert_eq!(once::quick_of(&known[..2]).unwrap()["id"], "quick");
    assert!(once::quick_of(&known[..1]).is_none(), "the agent's own choice");
}
