//! The face filters against a stand-in for OBS with the add-on in it.

use super::*;
use crate::{
    engine::tests::{action, engine, log, run},
    ports::Fut,
};
use std::cell::Cell;

/// OBS with the add-on: it keeps what is on each camera, as the real one does.
#[derive(Default)]
struct Studio {
    down: Cell<bool>,
    missing: Cell<bool>,
    /// How many more requests fail, as while OBS is starting.
    busy: Cell<u32>,
    on: RefCell<BTreeMap<String, Value>>,
    seen: RefCell<Vec<Value>>,
    requests: Cell<u32>,
}

impl Studio {
    fn asked(&self) -> Vec<Value> {
        self.seen.take()
    }
    fn keys(&self, camera: &str) -> Vec<String> {
        let on = self.on.borrow();
        let layers = on
            .get(camera)
            .and_then(|on| on["layers"].as_array().cloned())
            .unwrap_or_default();
        layers.iter().map(key_of).collect()
    }
    fn answer(&self, kind: &str, data: &Value) -> Result<Value, String> {
        self.requests.set(self.requests.get() + 1);
        if self.busy.get() > 0 {
            self.busy.set(self.busy.get() - 1);
            return Err("OBS is not ready to perform the request.".into());
        }
        if kind == "GetInputList" {
            return Ok(json!({"inputs": [
                {"inputName": "Lens", "unversionedInputKind": "v4l2_input"},
                {"inputName": "Phone", "unversionedInputKind": "dshow_input"},
                {"inputName": "Logo", "unversionedInputKind": "image_source"},
                {"inputName": "Mic", "unversionedInputKind": "pulse_input_capture"}]}));
        }
        assert_eq!(
            (kind, &data["vendorName"]),
            ("CallVendorRequest", &json!(VENDOR)),
            "nothing else is asked of OBS"
        );
        if self.missing.get() {
            return Err("No vendor was found by that name.".into());
        }
        let data = &data["requestData"];
        self.seen.borrow_mut().push(data.clone());
        let answer = |out: Value| Ok(json!({"responseData": out}));
        match data["op"].as_str().unwrap() {
            "looks" => return answer(json!({"state": "ready", "looks": [{"id": "cat", "art": "{\"parts\":[]}"}]})),
            "try_on" => return answer(json!({"state":"ready","name":"/streamerz-face-0123456789abcdef","revision":1})),
            "preview" => {
                use base64::Engine as _;
                let bad = data["layers"].to_string().contains("broken");
                let rgb = base64::engine::general_purpose::STANDARD.encode([9; 12]);
                return answer(if bad {
                    json!({"state": "refused", "why": "line 1"})
                } else {
                    json!({"state": "ready", "size": 2, "rgb": rgb})
                });
            }
            _ => {}
        }
        let source = data["source"].as_str().unwrap();
        if source == "Gone" {
            return answer(json!({"state": "no_input"}));
        }
        let mut on = self.on.borrow_mut();
        let camera = on
            .entry(source.into())
            .or_insert_with(|| json!({"layers": [], "events": 0, "faces": 1}));
        let told: Vec<Value> = data["layers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|layer| {
                let mut layer = layer.clone();
                if let Some(left) = layer.as_object_mut().unwrap().remove("seconds") {
                    layer["left"] = left;
                }
                layer
            })
            .collect();
        let mut layers = camera["layers"].as_array().unwrap().clone();
        match data["op"].as_str().unwrap() {
            "set" => layers = told,
            "add" => {
                layers.retain(|old| !told.iter().any(|new| new["key"] == old["key"]));
                layers.extend(told);
            }
            "remove" => layers.retain(|old| old["key"] != data["key"]),
            "off" => layers.clear(),
            "status" => {}
            other => panic!("{other}"),
        }
        camera["layers"] = layers.into();
        for key in ["events", "faces"] {
            if data[key].is_number() {
                camera[key] = data[key].clone();
            }
        }
        // More than Streamerz asked for: none of it may go on from here.
        answer(
            json!({"state": "ready", "layers": camera["layers"], "rate": 20, "workerUs": 6000, "faces": 1,
            "points": [1, 2], "score": 0.9}),
        )
    }
}

impl ObsPort for Studio {
    fn send_request<'a>(&'a self, id: Option<&'a str>, kind: &'a str, data: Value) -> Fut<'a, Result<Value, String>> {
        assert_eq!(id, Some("local"), "only the OBS of this computer is asked");
        Box::pin(async move { self.answer(kind, &data) })
    }
    fn is_connected(&self, _: Option<&str>) -> bool {
        !self.down.get()
    }
    fn connect(&self, _: Option<&str>) {}
    fn disconnect(&self, _: Option<&str>) {}
    fn reload(&self) {}
}

/// Two connections, one of them to another computer, and an action for each `(trigger, camera)`.
fn studio(triggers: &[(u32, &str)]) -> (Rc<Engine>, Rc<Studio>) {
    STATE.take();
    let actions: Vec<Value> = triggers
        .iter()
        .enumerate()
        .map(|(at, (code, camera))| {
            let mut one = action(
                &format!("a{at}"),
                &format!("A{at}"),
                json!([log(&format!("T {code} %sourceName%"))]),
            );
            one["triggers"] = json!([{"id": "t", "type": code, "enabled": true, "sourceName": camera}]);
            one
        })
        .collect();
    let engine = engine(json!({ "actions": actions }));
    let studio = Rc::new(Studio::default());
    engine.set_obs(studio.clone());
    engine.config_sender().send_modify(|c| {
        c.modules_off.clear();
        c.obs.connections =
            serde_json::from_value(json!([{"id": "remote", "host": "studio"}, {"id": "local", "host": "127.0.0.1"}]))
                .unwrap();
    });
    (engine, studio)
}

async fn soon() {
    tokio::time::sleep(Duration::from_millis(60)).await;
}

fn guard() -> std::sync::MutexGuard<'static, ()> {
    crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

#[test]
fn unused_it_asks_obs_for_nothing() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        follow(&engine);
        returned(&engine, "local");
        event(&engine, "local", "smile", &json!({"source": "Lens"}));
        request(&engine, &json!({"op": "gallery"})).await.unwrap();
        request(&engine, &json!({"op": "gallery", "look": "cat"}))
            .await
            .unwrap();
        soon().await;
        assert_eq!(studio.requests.get(), 0);
        assert!(state(|state| state.on.is_empty()));
        engine.config_sender().send_modify(|c| c.modules_off.push("obs".into()));
        assert!(request(&engine, &json!({"op": "list"})).await.is_err());
        assert_eq!(studio.requests.get(), 0);
    });
}

#[test]
fn looks_go_on_beside_each_other_and_come_off() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        let ask = |request_: Value| {
            let engine = engine.clone();
            async move { request(&engine, &request_).await }
        };
        ask(json!({"op": "add", "look": "crown", "camera": "Lens", "size": 120, "color": "#ff0080"}))
            .await
            .unwrap();
        let sent = studio.asked().pop().unwrap();
        assert_eq!(sent["events"], 0);
        assert_eq!(
            sent["layers"],
            json!([{"look": "crown", "key": "crown", "size": 120, "color": 0xff0080}])
        );
        // The one with something on is meant when none is named. Glasses go beside a crown, a hat in its place.
        ask(json!({"op": "add", "look": "Shades"})).await.unwrap();
        let other = LOOKS
            .iter()
            .find(|look| look.group == "hats" && look.id != "crown")
            .unwrap()
            .id;
        ask(json!({"op": "add", "look": other})).await.unwrap();
        assert_eq!(studio.keys("Lens"), ["shades", other]);
        // For some seconds it covers nothing up, and isn't remembered.
        let said = ask(json!({"op": "add", "look": "crown", "seconds": 5})).await.unwrap();
        assert_eq!(said["layers"][2]["secondsLeft"], 5);
        assert_eq!(studio.keys("Lens"), ["shades", other, "crown+"]);
        assert_eq!(state(|state| state.on.values().next().unwrap().layers.len()), 2);
        // Another that stays leaves its time alone.
        ask(json!({"op": "add", "look": "love"})).await.unwrap();
        assert_eq!(studio.keys("Lens"), ["shades", other, "love", "crown+"]);
        ask(json!({"op": "remove", "look": "crown"})).await.unwrap();
        ask(json!({"op": "remove", "key": other})).await.unwrap();
        assert_eq!(studio.keys("Lens"), ["shades", "love"]);
        ask(json!({"op": "next", "group": "glasses"})).await.unwrap();
        let next = studio.keys("Lens");
        assert_eq!(
            (next.len(), streamerz_common::faces::look(&next[0]).unwrap().group),
            (1, "glasses")
        );
        ask(json!({"op": "set", "look": "crown,love", "faces": 2}))
            .await
            .unwrap();
        assert_eq!(
            (studio.keys("Lens"), studio.on.borrow()["Lens"]["faces"].clone()),
            (vec!["crown".into(), "love".into()], json!(2))
        );
        studio.asked();
        // The last one off lets go of the camera.
        ask(json!({"op": "remove", "look": "crown"})).await.unwrap();
        ask(json!({"op": "remove", "look": "love"})).await.unwrap();
        assert_eq!(studio.asked().pop().unwrap()["op"], "off");
        assert!(state(|state| state.on.is_empty()));
    });
}

#[test]
fn only_what_was_asked_comes_back() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        let said = request(
            &engine,
            &json!({"op": "set", "look": "cat", "camera": "Lens", "points": [1], "events": 511}),
        )
        .await
        .unwrap();
        let mut keys: Vec<&String> = said.as_object().unwrap().keys().collect();
        keys.sort();
        let may = [
            "camera",
            "connectionId",
            "facesSeen",
            "layers",
            "lookMicroseconds",
            "looksPerSecond",
            "processorPercent",
            "retrying",
        ];
        assert_eq!(keys, may);
        let sent = studio.asked().pop().unwrap();
        assert_eq!(
            sent,
            json!({"op": "set", "source": "Lens", "events": 0, "layers": [{"look": "cat", "key": "cat"}]})
        );
        let shot = request(&engine, &json!({"op": "picture", "look": "cat", "turn": 20}))
            .await
            .unwrap();
        assert_eq!(shot["drawnHead"], true);
        assert!(shot["inlineImage"]["data"].as_str().unwrap().starts_with("iVBOR"));
        let sent = studio.asked().pop().unwrap();
        assert!(sent["source"].is_null(), "a picture never names a camera: {sent}");
        // Nothing of it reaches the settings.
        let config = serde_json::to_string(&*engine.config()).unwrap();
        assert!(!config.contains("\"cat\"") && !config.contains("workerUs"));
    });
}

#[test]
fn wrong_asks_never_reach_obs() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        for wrong in [
            json!({"look": "nobody"}),
            json!({"look": "cat", "size": 0}),
            json!({"look": "cat", "seconds": -1}),
            json!({"look": "cat", "color": "#12"}),
            json!({"look": "cat", "faces": 4}),
            json!({"file": "relative.png"}),
            json!({"file": "/a.png", "on": "elbow"}),
            json!({"look": "cat", "connectionId": "remote"}),
            json!({}),
        ] {
            let mut ask = wrong.clone();
            ask["op"] = "set".into();
            ask["camera"] = "Lens".into();
            assert!(request(&engine, &ask).await.is_err(), "{wrong}");
        }
        assert_eq!(studio.requests.get(), 0);
        assert!(request(&engine, &json!({"op": "dance", "camera": "Lens"}))
            .await
            .is_err());
        let why = request(&engine, &json!({"op": "set", "look": "cat", "camera": "Gone"}))
            .await
            .unwrap_err();
        assert_eq!(why, tr("face.no_camera"));
        assert!(state(|state| state.on.is_empty()));
    });
}

#[test]
fn a_word_reaches_only_the_actions_that_wait_for_it() {
    let _guard = guard();
    let (engine, studio) = studio(&[(99776, "Lens"), (99793, "")]);
    let logged = run(async move {
        // The smile names a camera: it is followed with nothing on. The kiss waits for a look.
        follow(&engine);
        soon().await;
        let sent = studio.asked();
        assert_eq!(
            sent.last().unwrap(),
            &json!({"op": "add", "source": "Lens", "layers": [], "events": 4})
        );
        follow(&engine);
        soon().await;
        assert!(studio.asked().is_empty(), "nothing changed, nothing is said");
        request(&engine, &json!({"op": "set", "look": "cat", "camera": "Phone"}))
            .await
            .unwrap();
        soon().await;
        assert_eq!(studio.on.borrow()["Phone"]["events"], 64);
        event(&engine, "remote", "smile", &json!({"source": "Lens"}));
        event(&engine, "local", "smile", &json!({"source": "Phone"}));
        event(&engine, "local", "blink", &json!({"source": "Lens"}));
        event(&engine, "local", "smile", &json!({}));
        event(
            &engine,
            "local",
            "smile",
            &json!({"source": "Lens", "points": "secret"}),
        );
        soon().await;
        event(&engine, "local", "kiss", &json!({"source": "Phone"}));
        soon().await;
        // The action is switched off: the camera is let go.
        engine.config_sender().send_modify(|c| {
            c.actions.actions.iter_mut().for_each(|action| action.enabled = false);
        });
        studio.asked();
        follow(&engine);
        soon().await;
        assert!(studio
            .asked()
            .iter()
            .any(|sent| sent["op"] == "off" && sent["source"] == "Lens"));
        assert_eq!(studio.on.borrow()["Phone"]["events"], 0);
        assert_eq!(studio.keys("Phone"), ["cat"]);
    });
    assert_eq!(logged, ["T 99776 Lens", "T 99793 Phone"]);
}

#[test]
fn what_was_on_goes_on_again_when_obs_returns() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        request(
            &engine,
            &json!({"op": "set", "look": "cat,shades", "camera": "Lens", "faces": 2}),
        )
        .await
        .unwrap();
        request(
            &engine,
            &json!({"op": "add", "look": "crown", "seconds": 9, "camera": "Lens"}),
        )
        .await
        .unwrap();
        // OBS closes in the middle, and is slow to start.
        studio.down.set(true);
        assert!(request(&engine, &json!({"op": "next"})).await.is_err());
        studio.on.take();
        studio.down.set(false);
        studio.busy.set(2);
        returned(&engine, "local");
        soon().await;
        assert_eq!(studio.keys("Lens"), ["cat", "shades"]);
        assert_eq!(studio.on.borrow()["Lens"]["faces"], 2);
        // Only the connection dropped: what is there stays as it is.
        studio.asked();
        returned(&engine, "local");
        soon().await;
        assert_eq!(studio.keys("Lens"), ["cat", "shades"]);
        assert!(studio
            .asked()
            .iter()
            .all(|sent| sent["layers"].as_array().is_none_or(Vec::is_empty)));
        // It never answers: it gives up after a while, and the next return tries again.
        studio.on.take();
        studio.busy.set(50);
        returned(&engine, "local");
        soon().await;
        assert!(studio.busy.replace(0) > 30, "it doesn't go on asking");
        returned(&engine, "local");
        soon().await;
        assert_eq!(studio.keys("Lens"), ["cat", "shades"]);
    });
}

#[test]
fn without_the_add_on_it_says_so_once() {
    let _guard = guard();
    let (engine, studio) = studio(&[(99776, "Lens")]);
    run(async move {
        studio.missing.set(true);
        follow(&engine);
        soon().await;
        assert_eq!(studio.requests.get(), 1, "no use in asking again");
        let found = request(&engine, &json!({"op": "list"})).await.unwrap();
        assert_eq!(
            (&found["cameras"], &found["pictures"]),
            (&json!(["Lens", "Phone"]), &json!(["Logo"]))
        );
        assert!(["missing", "restart"].contains(&found["addon"].as_str().unwrap()));
        let why = request(&engine, &json!({"op": "set", "look": "cat"}))
            .await
            .unwrap_err();
        assert_eq!(why, tr("face.missing"));
    });
}

#[test]
fn ones_own_look_is_kept_only_when_it_can_be_read() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        let ask = |request_: Value| {
            let engine = engine.clone();
            async move { request(&engine, &request_).await }
        };
        let name = "Test look 7";
        assert!(ask(json!({"op": "save_look", "name": name, "art": "broken"}))
            .await
            .is_err());
        for bad in ["", "../up", ".hidden", "cat", "a/b"] {
            assert!(
                ask(json!({"op": "save_look", "name": bad, "art": "{}"})).await.is_err(),
                "{bad}"
            );
        }
        assert!(!own().contains(&name.to_owned()));
        ask(json!({"op": "save_look", "name": name, "art": {"parts": []}}))
            .await
            .unwrap();
        assert!(own().contains(&name.to_owned()));
        assert_eq!(
            ask(json!({"op": "art", "look": "test look 7"})).await.unwrap()["art"],
            json!({"parts": []})
        );
        ask(json!({"op": "set", "look": name, "camera": "Lens"})).await.unwrap();
        let sent = studio.asked().pop().unwrap();
        assert_eq!(
            sent["layers"],
            json!([{"art": "{\"parts\":[]}", "key": "own:Test look 7"}])
        );
        assert!(ask(json!({"op": "delete_look", "look": "cat"})).await.is_err());
        ask(json!({"op": "delete_look", "look": name})).await.unwrap();
        assert!(!own().contains(&name.to_owned()));
        assert!(!own_file(name, "png").exists());
    });
}

#[test]
fn without_obs_the_page_says_what_to_do_only_when_there_is_something_to_do() {
    use super::super::{face_page::sections, status};
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        studio.down.set(true);
        let said = || {
            let page = json!(sections(&engine)).to_string();
            (
                page.contains(tr("face.connect")),
                page.contains(tr("face.addon.restart")),
            )
        };
        assert_eq!(said(), (true, false), "never connected");
        // Just installed, with no OBS to start again.
        state(|state| state.addon = Addon::Restart);
        assert_eq!(said(), (true, false));
        status::record_failure("obs:local", status::Failure::Closed);
        assert_eq!(said(), (false, false), "it comes back by itself");
        studio.down.set(false);
        assert_eq!(said(), (false, true));
    });
}

#[test]
fn the_page_shows_what_is_there_and_does_what_it_says() {
    use super::super::face_page::{act, form, save, sections, set};
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        let _ = sections(&engine);
        soon().await;
        let page = sections(&engine);
        let text = json!(page).to_string();
        assert!(!text.contains("\"\\u") && text.contains("faces/cat.webp"));
        let tiles: usize = page
            .iter()
            .filter_map(|section| section["tiles"].as_array())
            .map(Vec::len)
            .sum();
        assert!(tiles >= LOOKS.len());
        assert!(
            page.iter().all(|section| section["title"].as_str() != Some("")),
            "every group has a name"
        );
        studio.asked();
        soon().await;
        let _ = sections(&engine);
        assert!(studio.asked().is_empty(), "a page that is only looked at asks once");

        set(&engine, "camera", &json!(1)).unwrap();
        act(&engine, "wear:crown").unwrap();
        soon().await;
        assert_eq!(studio.keys("Phone"), ["crown"]);
        let shown = form("obs_face", "crown").unwrap();
        assert_eq!(
            shown["fields"].as_array().unwrap().len(),
            super::super::face_page::FIELDS.len()
        );
        for field in shown["fields"].as_array().unwrap() {
            let usual = NUMBERS
                .iter()
                .find(|number| field["key"] == number.0)
                .map(|number| number.3);
            if field["widget"]["kind"] == "slider" {
                assert_eq!(field["value"].as_i64(), usual, "{field}");
            }
        }
        assert!(save(&engine, "obs_face", "crown", &json!({"size": 900})).is_err());
        save(
            &engine,
            "obs_face",
            "crown",
            &json!({"size": 150, "recolor": true, "color": "#00ff00"}),
        )
        .unwrap();
        soon().await;
        assert_eq!(studio.on.borrow()["Phone"]["layers"][0]["size"], 150);
        assert_eq!(studio.on.borrow()["Phone"]["layers"][0]["color"], 0xff00);
        form("obs_face_picture", "").unwrap();
        save(
            &engine,
            "obs_face_picture",
            "",
            &json!({"picture": "Logo", "on": "forehead"}),
        )
        .unwrap();
        soon().await;
        assert_eq!(studio.keys("Phone"), ["crown", "picture:Logo"]);
        act(&engine, "take:picture:Logo").unwrap();
        soon().await;
        act(&engine, "wear:crown").unwrap();
        soon().await;
        assert!(studio.keys("Phone").is_empty());
        assert!(form("obs_face", "crown").is_err());
        assert!(act(&engine, "dance").is_err());
    });
}

#[test]
fn the_steps_of_an_action_put_looks_on_and_off() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    let steps = |steps: Value| {
        let mut one = action("steps", "Steps", steps);
        one["triggers"] = json!([]);
        one
    };
    engine.config_sender().send_modify(|c| {
        c.actions.actions = serde_json::from_value(json!([steps(json!([
            {"id": "1", "type": 99770, "enabled": true, "sourceName": "Lens", "look": "%wish%", "size": "120", "alone": true},
            log("T on %faceFilters%"),
            {"id": "2", "type": 99772, "enabled": true, "sourceName": "Lens", "group": "animals"},
            log("T next %faceFilters%"),
            {"id": "3", "type": 99773, "enabled": true, "sourceName": "Lens", "look": "love", "seconds": "%time%"},
            log("T for a while %faceFilters%"),
            {"id": "4", "type": 99771, "enabled": true, "sourceName": "Lens", "look": "love"},
            log("T less %faceFilters%"),
            {"id": "5", "type": 99771, "enabled": true, "sourceName": "Lens"},
            log("T off (%faceFilters%)")
        ]))]))
        .unwrap();
    });
    let logged = run(async move {
        let args = Obj::from_iter([("wish".into(), "Cat".into()), ("time".into(), "5".into())]);
        assert!(engine.start_action("Steps", args, None));
        soon().await;
        soon().await;
        assert!(studio.keys("Lens").is_empty());
        let sent = studio.asked();
        assert!(sent
            .iter()
            .any(|sent| sent["op"] == "set" && sent["layers"][0]["size"] == 120));
        assert!(sent
            .iter()
            .any(|sent| sent["layers"][0]["seconds"] == 5 && sent["layers"][0]["key"] == "love+"));
    });
    let after = LOOKS.iter().skip_while(|look| look.id != "cat").nth(1).unwrap().id;
    let (cat, after, love) = (look_name("cat"), look_name(after), look_name("love"));
    assert_eq!(
        logged,
        [
            format!("T on {cat}"),
            format!("T next {after}"),
            format!("T for a while {after}, {love}"),
            format!("T less {after}"),
            "T off ()".into()
        ]
    );
}

#[test]
fn every_name_is_written_in_every_language() {
    for (kind, names) in [("look", IDS), ("group", GROUPS), ("place", PLACES)] {
        for name in names {
            assert!(lookup(&format!("face.{kind}.{name}")).is_some(), "{name}");
        }
    }
    // A viewer may ask for a look by its name: no two have the same one, and each fits under its picture.
    for file in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/locales")).unwrap() {
        let path = file.unwrap().path();
        let words: Obj = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let names: Vec<&str> = IDS
            .iter()
            .filter_map(|id| words.get(&format!("face.look.{id}"))?.as_str())
            .collect();
        let unlike: std::collections::BTreeSet<String> = names.iter().map(|name| name.to_lowercase()).collect();
        assert_eq!(unlike.len(), names.len(), "{}", path.display());
        assert!(
            names.iter().all(|name| name.chars().count() <= 15),
            "{}: {names:?}",
            path.display()
        );
    }
}

#[test]
fn a_trial_never_replaces_the_look_viewers_see() {
    let _guard = guard();
    let (engine, obs) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        request(&engine, &json!({"op":"set","camera":"Lens","look":"dog"}))
            .await
            .unwrap();
        obs.asked();
        let mut view = json!({"camera":"Lens","connectionId":"local","look":"cat"});
        let private = try_on::window(&engine, &view).await.unwrap();
        assert_eq!(private["revision"], 1);
        let calls = obs.asked();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["op"], "try_on");
        assert_eq!(calls[0]["layers"][0]["look"], "cat");
        assert_eq!(obs.keys("Lens"), ["dog"]);
        assert!(!super::super::face_page::read().to_string().contains("streamerz-face-"));
        view["camera"] = "Phone".into();
        assert!(try_on::window(&engine, &view).await.is_err());
        assert!(obs.asked().is_empty());
    });
}
