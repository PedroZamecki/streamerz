//! What makes a chat pleasant to work with: messages in line, questions, plans, what changed and its undo,
//! attachments, drafts and going back. Each with the ways it can go wrong.

use super::*;

type Job = Rc<dyn Fn(&mut crate::Config)>;

/// A pretend agent that really changes the setup: each call runs its job when it is let through.
struct Maker {
    jobs: Vec<(&'static str, Value, Job)>,
    engine: Rc<Engine>,
    prompts: Rc<RefCell<Vec<String>>>,
    images: Rc<RefCell<usize>>,
}

impl Backend for Maker {
    fn run(
        &self,
        turn: ai_runtime::Turn,
        sink: ai_runtime::Sink,
        _stop: Rc<tokio::sync::Notify>,
    ) -> futures_util::future::LocalBoxFuture<'static, Result<(), String>> {
        let (jobs, engine) = (self.jobs.clone(), self.engine.clone());
        self.prompts.borrow_mut().push(turn.prompt.clone());
        *self.images.borrow_mut() += turn.images.len();
        Box::pin(async move {
            let token = turn
                .mcp
                .as_ref()
                .unwrap()
                .env
                .iter()
                .find(|(key, _)| key == "STREAMERZ_ASSISTANT")
                .unwrap()
                .1
                .clone();
            sink(Event::Text("First I look.".into()));
            for (index, (name, args, job)) in jobs.into_iter().enumerate() {
                let call = format!("c{index}");
                sink(Event::Tool {
                    call: call.clone(),
                    name: name.into(),
                    args: args.clone(),
                });
                let answer = gate(&engine, &token, name, &args).await?;
                if let Some(id) = answer["callId"].as_str() {
                    engine.change(|config| job(config));
                    done(&engine, &token, id, true, "{}")?;
                }
                sink(Event::ToolDone {
                    call,
                    ok: answer["allow"] == true,
                    result: answer.to_string(),
                });
            }
            sink(Event::Text("\n\nThen I tell.".into()));
            Ok(())
        })
    }
}

fn job(change: impl Fn(&mut crate::Config) + 'static) -> Job {
    Rc::new(change)
}

type Told = (Rc<RefCell<Vec<String>>>, Rc<RefCell<usize>>);

fn maker(engine: &Rc<Engine>, jobs: Vec<(&'static str, Value, Job)>) -> Told {
    let (prompts, images) = Told::default();
    let backend = Rc::new(Maker {
        jobs,
        engine: engine.clone(),
        prompts: prompts.clone(),
        images: images.clone(),
    });
    use_backend(Some(Rc::new(move |id: &str| {
        (id == "fake").then(|| ("Fake".to_owned(), backend.clone() as Rc<dyn Backend>))
    })));
    (prompts, images)
}

fn command(id: &str, name: &str) -> crate::model::Obj {
    json!({"id": id, "name": name, "enabled": true})
        .as_object()
        .unwrap()
        .clone()
}

fn say_to(engine: &Rc<Engine>, session: &str, text: &str) -> Value {
    send(engine, &json!({"sessionId": session, "agentId": if session.is_empty() { "fake" } else { "" }, "text": text, "origin": {}})).unwrap()
}

fn session(engine: &Rc<Engine>) -> String {
    read(engine, &json!({}))["sessionId"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn end(engine: &Rc<Engine>) -> Value {
    timeline(engine)
        .into_iter()
        .rfind(|entry| entry["kind"] == "end")
        .unwrap_or_default()
}

fn waiting(engine: &Rc<Engine>) -> Vec<String> {
    read(engine, &json!({}))["queue"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|one| one["text"].as_str().unwrap().to_owned())
        .collect()
}

fn asked_of(turns: &Turns) -> Vec<String> {
    let last = |prompt: &String| prompt.rsplit("Request:\n").next().unwrap_or_default().to_owned();
    turns.borrow().iter().map(|(prompt, _)| last(prompt)).collect()
}

/// A turn that says something and stays until it is stopped.
fn stays() -> (Vec<Event>, Result<(), &'static str>) {
    (vec![Event::Text("On it".into()), Event::Model(STAYS.into())], Ok(()))
}

/// Direct permission, for a chat not started yet.
fn direct(engine: &Rc<Engine>) {
    engine.change(|config| config.ai_assistant.approval_mode = Mode::Direct);
}

#[test]
fn the_chat_reads_in_the_order_things_happened() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        maker(&engine, vec![("list_actions", json!({}), job(|_| ()))]);
        say_to(&engine, "", "Look");
        settle().await;
        let shown: Vec<(String, String)> = timeline(&engine)
            .iter()
            .map(|entry| {
                (
                    entry["kind"].as_str().unwrap().into(),
                    entry["markdown"].as_str().unwrap_or_default().into(),
                )
            })
            .collect();
        let expected = [
            ("user", ""),
            ("assistant", "First I look."),
            ("tool", ""),
            ("assistant", "Then I tell."),
            ("end", ""),
        ];
        assert_eq!(shown, expected.map(|(kind, text)| (kind.to_owned(), text.to_owned())));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn what_changed_is_listed_once_and_each_part_can_go_back() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        engine.change(|config| config.commands = vec![command("old", "Old"), command("gone", "Gone")]);
        direct(&engine);
        maker(
            &engine,
            vec![
                (
                    "create_chat_command",
                    json!({}),
                    job(|config| config.commands.push(command("new", "Dice"))),
                ),
                // Twice: it is listed once, and back means to before the first.
                (
                    "patch_entity",
                    json!({}),
                    job(|config| config.commands[0] = command("old", "Older")),
                ),
                (
                    "patch_entity",
                    json!({}),
                    job(|config| config.commands[0] = command("old", "Oldest")),
                ),
                // Made and taken away again: nothing is left to tell.
                (
                    "save",
                    json!({}),
                    job(|config| config.timers.push(command("t", "Tick"))),
                ),
                ("save", json!({}), job(|config| config.timers.clear())),
                ("core_setting", json!({"key": "theme"}), job(|_| ())),
            ],
        );
        say_to(&engine, "", "Do things");
        settle().await;
        let card = end(&engine);
        let listed = |card: &Value| -> Vec<(String, String, bool, String)> {
            let text = |change: &Value, key: &str| change[key].as_str().unwrap_or_default().to_owned();
            card["changes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|change| {
                    (
                        text(change, "what"),
                        text(change, "name"),
                        change["undo"] == true,
                        text(change, "state"),
                    )
                })
                .collect()
        };
        let row =
            |what: &str, name: &str, undo, state: &str| (what.to_owned(), name.to_owned(), undo, state.to_owned());
        assert_eq!(
            listed(&card),
            [
                row("created", "Dice", true, ""),
                row("changed", "Oldest", true, ""),
                row("done", "Core setting", false, "")
            ],
            "{card}"
        );
        assert_eq!(
            (card["state"].as_str(), card["steps"].as_u64()),
            (Some("done"), Some(6))
        );
        assert!(!card.to_string().contains("before"), "what it goes back to stays here");
        // The streamer changes one of them: that one is left alone, the other goes back.
        engine.change(|config| {
            config.commands.iter_mut().for_each(|one| {
                if one["id"] == "new" {
                    one.insert("name".into(), "My dice".into());
                }
            })
        });
        let undo = |change: &str| {
            let value = json!({"sessionId": session(&engine), "entryId": card["id"], "changeId": change});
            act(&engine, "undo", &value, true)
        };
        assert_eq!(undo("").unwrap()["undone"], 1);
        assert_eq!(
            listed(&end(&engine))[..2],
            [
                row("created", "Dice", true, "stale"),
                row("changed", "Oldest", true, "undone")
            ]
        );
        let names: Vec<String> = engine
            .config()
            .commands
            .iter()
            .map(|one| one["name"].as_str().unwrap().into())
            .collect();
        assert_eq!(names, ["Old", "Gone", "My dice"]);
        assert!(undo("").is_err(), "nothing left to take back");
        // The agent hears of it with the next message, once.
        let (prompts, _) = maker(&engine, vec![]);
        say_to(&engine, &session(&engine), "Next");
        settle().await;
        say_to(&engine, &session(&engine), "Again");
        settle().await;
        let told = |at: usize| prompts.borrow()[at].contains("The streamer undid what you did to: Oldest.");
        assert!(told(0) && !told(1));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn an_overlay_goes_back_with_its_files_and_values() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let write = |config: &mut crate::Config, text: &str| {
            let mut meta = crate::groups::meta(config, "Undo test");
            meta.files = vec![crate::groups::text_file("index.html", text)];
            crate::groups::set_meta(config, "Undo test", meta).unwrap();
        };
        engine.change(|config| {
            write(config, "<b>one</b>");
            config
                .action_group_variables
                .insert("Undo test".into(), json!({"color": "red"}));
        });
        direct(&engine);
        // The same length: only the words of the file say that it changed.
        maker(
            &engine,
            vec![(
                "overlay_save",
                json!({"overlay": "Undo test"}),
                job(move |config| {
                    write(config, "<b>two</b>");
                    config
                        .action_group_variables
                        .insert("Undo test".into(), json!({"color": "blue"}));
                }),
            )],
        );
        say_to(&engine, "", "Blue");
        settle().await;
        let card = end(&engine);
        assert_eq!(
            (
                card["changes"][0]["kind"].as_str(),
                card["changes"][0]["undo"].as_bool()
            ),
            (Some("overlay"), Some(true)),
            "{card}"
        );
        let value = json!({"sessionId": session(&engine), "entryId": card["id"], "changeId": card["changes"][0]["id"]});
        act(&engine, "undo", &value, true).unwrap();
        let page = crate::groups::read_file(&engine.config(), "Undo test", "index.html").unwrap();
        assert_eq!(page, b"<b>one</b>");
        assert_eq!(engine.config().action_group_variables["Undo test"]["color"], "red");
        engine.change(|config| crate::groups::remove(config, "Undo test"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn messages_wait_in_line_and_go_out_in_order() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let turns = troubled(vec![
            stays(),
            (vec![Event::Text("b".into())], Ok(())),
            (vec![Event::Text("c".into())], Ok(())),
            (vec![Event::Text("other".into())], Ok(())),
        ]);
        say_to(&engine, "", "first");
        settle().await;
        let first = session(&engine);
        assert_eq!(say_to(&engine, &first, "second")["state"], "queued");
        say_to(&engine, &first, "third");
        // A new chat can be started meanwhile: its message waits too, and says for what.
        act(&engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
        let other = session(&engine);
        say_to(&engine, &other, "elsewhere");
        let model = read(&engine, &json!({}));
        assert_eq!(
            (model["queue"]["after"].as_str(), model["workingId"].as_str()),
            (Some("first"), Some(first.as_str()))
        );
        assert_eq!(model["sessions"][0]["state"], "queued");
        // The first one ends by itself.
        with_existing(|assistant| assistant.turn.as_ref().unwrap().stop.notify_one());
        settle().await;
        settle().await;
        assert_eq!(asked_of(&turns), ["first", "second", "third", "elsewhere"]);
        assert!(waiting(&engine).is_empty());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn stop_holds_what_waits_and_send_now_goes_into_the_work() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let turns = troubled(vec![stays(), stays(), (vec![Event::Text("done".into())], Ok(()))]);
        say_to(&engine, "", "first");
        settle().await;
        let id = session(&engine);
        say_to(&engine, &id, "second");
        say_to(&engine, &id, "third");
        let queued = |at: usize| read(&engine, &json!({}))["queue"]["items"][at]["id"].clone();
        // The third goes out now: the work goes on with it, so nothing says it was stopped.
        act(
            &engine,
            "send_now",
            &json!({"sessionId": id, "queuedId": queued(1)}),
            true,
        )
        .unwrap();
        settle().await;
        assert_eq!(asked_of(&turns), ["first", "third"]);
        assert!(turns.borrow()[1].0.contains("The streamer interrupted your work"));
        assert!(timeline(&engine).iter().all(|entry| entry["kind"] != "end"));
        assert_eq!(waiting(&engine), ["second"]);
        // Stop: what waits is the streamer's to send.
        act(&engine, "stop", &json!({}), true).unwrap();
        settle().await;
        assert_eq!(end(&engine)["state"], "stopped");
        assert_eq!(read(&engine, &json!({}))["queue"]["held"], true);
        assert_eq!(turns.borrow().len(), 2);
        // Taken back into the message box, or sent.
        let taken = act(
            &engine,
            "take_queued",
            &json!({"sessionId": id, "queuedId": queued(0)}),
            true,
        )
        .unwrap();
        assert_eq!(taken["text"], "second");
        assert!(waiting(&engine).is_empty());
        assert!(act(&engine, "send_now", &json!({"sessionId": id, "queuedId": "q1"}), true).is_err());
        say_to(&engine, &id, "fourth");
        settle().await;
        assert_eq!(asked_of(&turns).last().unwrap(), "fourth");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn what_waits_in_line_outlives_a_crash_and_is_sent_once() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let disk = OnDisk::new("queue");
        let engine = engine(true);
        troubled(vec![stays()]);
        say_to(&engine, "", "first");
        settle().await;
        say_to(&engine, &session(&engine), "second");
        disk.crash();
        let turns = troubled(vec![(vec![], Ok(())), (vec![Event::Text("ok".into())], Ok(()))]);
        assert!(store::going());
        resume_at_start(&engine);
        due(&engine).await;
        settle().await;
        let asked = asked_of(&turns);
        assert!(asked[0].contains("cut off") && asked[0].ends_with("first"), "{asked:?}");
        assert_eq!(asked[1..], ["second"]);
        written();
        assert!(!store::going());
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_problem_only_the_streamer_can_fix_holds_the_line_and_says_how() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let turns = troubled(vec![stays()]);
        say_to(&engine, "", "first");
        settle().await;
        say_to(&engine, &session(&engine), "second");
        turn::on_event(
            &with_existing(|a| a.turn.as_ref().unwrap().id.clone()).unwrap(),
            Event::Failed("Not logged in · Please run /login".into()),
        );
        with_existing(|assistant| {
            let turn = assistant.turn.as_mut().unwrap();
            turn.cut = Some(recovery::Why::Person);
            turn.stop.notify_one();
        });
        settle().await;
        let card = end(&engine);
        assert_eq!(
            (card["state"].as_str(), card["signIn"].as_bool()),
            (Some("error"), Some(true)),
            "{card}"
        );
        assert_eq!((waiting(&engine).len(), turns.borrow().len()), (1, 1));
        assert_eq!(read(&engine, &json!({}))["queue"]["held"], true);
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_question_waits_for_its_answer_and_only_the_window_gives_one() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        let asks = json!({"questions": [
            {"question": "Which look?", "options": [{"label": "Neon", "about": "Bright"}, "Calm"]},
            {"question": "Which scenes?", "options": ["Start", "BRB"], "multiple": true}]});
        let (prompts, _) = maker(&engine, vec![(ask::TOOL, asks, job(|_| ()))]);
        say_to(&engine, "", "Make a look");
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(
            (model["state"].as_str(), model["activity"]["state"].as_str()),
            (Some("review"), Some("asking"))
        );
        assert_eq!(model["activity"]["detail"], "Which look?");
        let card = timeline(&engine)
            .into_iter()
            .find(|entry| entry["kind"] == "question")
            .unwrap();
        assert_eq!(card["questions"][0]["options"][1]["label"], "Calm");
        let answer = |answers: Value, window: bool| {
            act(
                &engine,
                "answer",
                &json!({"entryId": card["id"], "answers": answers}),
                window,
            )
        };
        assert!(
            answer(json!(["Neon", ["Start"]]), false).is_err(),
            "whoever asks can't answer"
        );
        assert!(answer(json!(["Neon"]), true).is_err() && answer(json!(["Neon", []]), true).is_err());
        answer(json!(["Neon", ["Start", "BRB"]]), true).unwrap();
        settle().await;
        let card = timeline(&engine)
            .into_iter()
            .find(|entry| entry["kind"] == "question")
            .unwrap();
        assert_eq!(
            (card["state"].as_str(), &card["answers"][0]),
            (Some("answered"), &json!("Neon"))
        );
        assert_eq!(end(&engine)["state"], "done");
        assert_eq!(prompts.borrow().len(), 1, "the same turn went on");
        // Stop closes one nobody answered.
        say_to(&engine, &session(&engine), "Again");
        settle().await;
        act(&engine, "stop", &json!({}), true).unwrap();
        settle().await;
        let last = timeline(&engine)
            .into_iter()
            .rfind(|entry| entry["kind"] == "question")
            .unwrap();
        assert_eq!(
            (last["state"].as_str(), read(&engine, &json!({}))["state"].as_str()),
            (Some("expired"), Some("ready"))
        );
        use_backend(None);
        shut_down();
    });
}

#[test]
fn declining_with_words_tells_the_agent_what_to_do_instead() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        super::super::super::prompts::clear_for_tests();
        let engine = engine(true);
        maker(
            &engine,
            vec![("create_chat_command", json!({"name": "dice"}), job(|_| ()))],
        );
        say_to(&engine, "", "A command");
        settle().await;
        let card = timeline(&engine)
            .into_iter()
            .find(|entry| entry["kind"] == "confirmation")
            .unwrap();
        act(
            &engine,
            "decline",
            &json!({"promptId": card["promptId"], "reason": "Call it !roll"}),
            true,
        )
        .unwrap();
        settle().await;
        let tool = timeline(&engine)
            .into_iter()
            .find(|entry| entry["kind"] == "tool")
            .unwrap();
        let step = act(
            &engine,
            "step",
            &json!({"sessionId": session(&engine), "entryId": tool["id"]}),
            true,
        )
        .unwrap();
        assert!(
            step["result"].as_str().unwrap().contains("who said: Call it !roll"),
            "{step}"
        );
        assert_eq!(step["args"][0]["value"], "dice");
        let card = timeline(&engine)
            .into_iter()
            .find(|entry| entry["kind"] == "confirmation")
            .unwrap();
        assert_eq!(
            (card["state"].as_str(), card["reason"].as_str()),
            (Some("declined"), Some("Call it !roll"))
        );
        use_backend(None);
        shut_down();
    });
}

#[test]
fn a_plan_changes_nothing_until_the_streamer_says_go() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        direct(&engine);
        let made = job(|config| config.commands.push(command("new", "Dice")));
        let (prompts, _) = maker(
            &engine,
            vec![
                ("list_actions", json!({}), job(|_| ())),
                ("create_chat_command", json!({}), made),
            ],
        );
        act(&engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
        act(&engine, "set_mode", &json!({"mode": "plan"}), true).unwrap();
        let id = session(&engine);
        let before = engine.config().commands.len();
        say_to(&engine, &id, "A dice command");
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(
            (engine.config().commands.len(), model["plan"].as_bool()),
            (before, Some(true)),
            "{model}"
        );
        assert!(prompts.borrow()[0].contains("wants a plan first"));
        assert!(
            act(&engine, "do_plan", &json!({"sessionId": id}), false).is_err(),
            "only the window says go"
        );
        act(&engine, "do_plan", &json!({"sessionId": id}), true).unwrap();
        settle().await;
        let model = read(&engine, &json!({}));
        assert_eq!(
            (model["mode"].as_str(), model["plan"].as_bool()),
            (Some("direct"), Some(false))
        );
        assert_eq!(engine.config().commands.len(), before + 1);
        assert!(!prompts.borrow()[1].contains("wants a plan first"));
        use_backend(None);
        shut_down();
    });
}

#[test]
fn going_back_to_a_message_forgets_what_followed_and_says_what_stays() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        direct(&engine);
        let made = job(|config| config.commands.push(command("new", "Dice")));
        let (prompts, _) = maker(&engine, vec![("create_chat_command", json!({}), made)]);
        say_to(&engine, "", "Hello");
        settle().await;
        let id = session(&engine);
        say_to(&engine, &id, "A dice comand");
        settle().await;
        let asked = timeline(&engine)
            .into_iter()
            .rfind(|entry| entry["kind"] == "user")
            .unwrap();
        maker(&engine, vec![]);
        let value = json!({"sessionId": id, "text": "A dice command", "from": asked["id"], "origin": {}});
        send(&engine, &value).unwrap();
        settle().await;
        let said: Vec<String> = timeline(&engine)
            .iter()
            .filter(|entry| entry["kind"] == "user")
            .map(|entry| entry["text"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(said, ["Hello", "A dice command"]);
        assert_eq!(prompts.borrow().len(), 2);
        // One that isn't there changes nothing.
        assert!(send(
            &engine,
            &json!({"sessionId": id, "text": "x", "from": "m0", "origin": {}})
        )
        .is_err());
        assert_eq!(
            timeline(&engine).iter().filter(|entry| entry["kind"] == "user").count(),
            2
        );
        use_backend(None);
        shut_down();
    });
}

#[test]
fn attached_files_go_along_and_only_what_was_attached() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let disk = OnDisk::new("files");
        let engine = engine(true);
        let (prompts, images) = maker(&engine, vec![]);
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let file = |value: Value| act(&engine, "attach", &value, true).map(|done| done["file"].clone());
        let picture = file(json!({"name": "../logo of me.png", "base64": png})).unwrap();
        std::fs::write(disk.0.join("notes.txt"), "Colours: teal").unwrap();
        std::fs::write(disk.0.join("horn.mp3"), "sound").unwrap();
        let notes = file(json!({"path": disk.0.join("notes.txt")})).unwrap();
        let sound = file(json!({"path": disk.0.join("horn.mp3")})).unwrap();
        assert!(std::path::Path::new(picture["path"].as_str().unwrap()).starts_with(disk.0.join("ai-files")));
        assert_eq!(
            sound["path"],
            json!(disk.0.join("horn.mp3")),
            "a sound stays where it is"
        );
        // A program connected to Streamerz can't have a file of this computer read into the chat.
        let notes_path = json!({"path": disk.0.join("notes.txt")});
        assert!(act(&engine, "attach", &notes_path, false).is_err());
        assert!(act(&engine, "attach", &json!({"name": "a.txt", "base64": "aGk="}), false).is_ok());
        assert!(file(json!({"path": disk.0})).is_err() && file(json!({"path": "/no/such/file.png"})).is_err());
        let sent = |files: Value| {
            send(
                &engine,
                &json!({"agentId": "fake", "text": "", "files": files, "origin": {}}),
            )
        };
        // A large one is shown to the agent as its smaller copy, and an overlay gets the picture itself.
        let view = |path: &Value| act(&engine, "attach_view", &json!({"path": path, "base64": png}), true);
        assert!(view(&json!("/etc/hostname")).is_err());
        assert_eq!(files::seen(&files::of(&json!([picture])).unwrap()).len(), 1);
        let mut huge = files::of(&json!([picture])).unwrap();
        huge[0].size = 9_000_000;
        assert!(files::seen(&huge).is_empty());
        view(&picture["path"]).unwrap();
        assert!(files::seen(&huge)[0].to_str().unwrap().ends_with(".view.jpg"));
        // A path nobody attached reads no file.
        let mut made_up = notes.clone();
        made_up["path"] = "/etc/hostname".into();
        assert!(sent(json!([made_up])).is_err());
        sent(json!([picture, notes, sound])).unwrap();
        settle().await;
        let prompt = prompts.borrow()[0].clone();
        assert!(
            prompt.contains("Colours: teal")
                && prompt.contains("horn.mp3\"/>")
                && prompt.ends_with(tr("ai.files.look")),
            "{prompt}"
        );
        assert_eq!(*images.borrow(), 1);
        assert_eq!(timeline(&engine)[0]["files"][0]["name"], "../logo of me.png");
        assert!(
            attachment(&json!({}), picture["id"].as_str().unwrap()).is_none(),
            "only the running turn takes one"
        );
        use_backend(None);
        shut_down();
    });
}

#[test]
fn what_was_typed_is_there_after_a_crash() {
    let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(async {
        shut_down();
        let disk = OnDisk::new("typed");
        let engine = engine(true);
        maker(&engine, vec![]);
        act(&engine, "draft", &json!({"sessionId": "", "text": "Half a th"}), true).unwrap();
        disk.crash();
        assert_eq!(read(&engine, &json!({}))["typed"]["text"], "Half a th");
        // Sent: nothing is left of it, and each chat has its own.
        say_to(&engine, "", "Half a thought");
        settle().await;
        let id = session(&engine);
        assert_eq!(read(&engine, &json!({}))["typed"]["text"], "");
        act(&engine, "draft", &json!({"sessionId": id, "text": "More"}), true).unwrap();
        act(&engine, "new_chat", &json!({"agentId": "fake"}), true).unwrap();
        assert_eq!(read(&engine, &json!({}))["typed"]["text"], "");
        assert_eq!(read(&engine, &json!({"sessionId": id}))["typed"]["text"], "More");
        use_backend(None);
        shut_down();
    });
}

#[test]
fn chats_are_found_by_what_was_said_and_read_as_text() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        maker(&engine, vec![("list_actions", json!({}), job(|_| ()))]);
        say_to(&engine, "", "Something about ALERTS here");
        settle().await;
        let id = session(&engine);
        say_to(&engine, "", "Another matter");
        settle().await;
        let found = |query: &str| act(&engine, "find_chats", &json!({"query": query}), true).unwrap()["chats"].clone();
        assert_eq!(
            found("alerts"),
            json!([{"id": id, "snippet": "Something about ALERTS here"}])
        );
        assert_eq!(found("then i tell").as_array().unwrap().len(), 2);
        assert_eq!(found("nothing like it"), json!([]));
        let text = act(&engine, "copy_chat", &json!({"sessionId": id}), true).unwrap()["text"].clone();
        let text = text.as_str().unwrap();
        assert!(
            text.starts_with("# Something about ALERTS here\n")
                && text.contains("- List actions")
                && text.contains("Then I tell."),
            "{text}"
        );
        use_backend(None);
        shut_down();
    });
}

#[test]
fn the_streamers_own_things_are_found_and_named_to_the_agent() {
    crate::engine::tests::run(async {
        shut_down();
        let engine = engine(true);
        engine.change(|config| config.commands = vec![command("c1", "Dice roll"), command("c2", "Discord")]);
        let (prompts, _) = maker(&engine, vec![]);
        let items = act(&engine, "find_items", &json!({"query": "dic"}), true).unwrap()["items"].clone();
        assert_eq!(
            (items.as_array().unwrap().len(), items[0]["id"].as_str()),
            (1, Some("c1")),
            "{items}"
        );
        send(
            &engine,
            &json!({"agentId": "fake", "text": "Louder @Dice roll", "mentions": [items[0]], "origin": {}}),
        )
        .unwrap();
        settle().await;
        assert!(prompts.borrow()[0].contains("- @Dice roll is the command with id c1"));
        use_backend(None);
        shut_down();
    });
}
