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
    effects: Cell<bool>,
    imported: Cell<bool>,
    /// How many more requests fail, as while OBS is starting.
    busy: Cell<u32>,
    on: RefCell<BTreeMap<String, Value>>,
    seen: RefCell<Vec<Value>>,
    requests: Cell<u32>,
    /// The ids of the microphones in OBS, and what the add-on says of the camera itself.
    mics: RefCell<Vec<&'static str>>,
    camera: RefCell<Value>,
    /// What OBS opened for the camera.
    device: RefCell<Option<&'static str>>,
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
        layers.iter().map(|layer| key_of(layer).to_owned()).collect()
    }
    fn answer(&self, kind: &str, data: &Value) -> Result<Value, String> {
        self.requests.set(self.requests.get() + 1);
        if self.busy.get() > 0 {
            self.busy.set(self.busy.get() - 1);
            return Err("OBS is not ready to perform the request.".into());
        }
        if kind == "GetInputList" {
            let mut inputs = vec![
                json!({"inputName": "Lens", "unversionedInputKind": "v4l2_input"}),
                json!({"inputName": "Phone", "unversionedInputKind": "dshow_input"}),
                json!({"inputName": "Logo", "unversionedInputKind": "image_source"}),
                json!({"inputName": "Desktop", "inputUuid": "desk", "unversionedInputKind": "pulse_output_capture"}),
            ];
            inputs.extend(self.mics.borrow().iter().map(|id| {
                json!({"inputName": format!("Mic {id}"), "inputUuid": id, "unversionedInputKind": "wasapi_input_capture"})
            }));
            return Ok(json!({ "inputs": inputs }));
        }
        if kind == "GetInputSettings" {
            let field = if cfg!(windows) { "video_device_id" } else { "device_id" };
            let device = *self.device.borrow();
            return device
                .map(|device| json!({"inputSettings": {field: device}}))
                .ok_or("No source was found.".into());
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
            "save_design" => return answer(json!({"state":"ready","id":"obs_moon","kind":"look"})),
            "looks" if self.imported.get() => {
                return answer(json!({"state":"ready","standalone":true,
                    "looks":[{"id":"cat","group":"animals"},{"id":"obs_moon","name":"Moon rise","group":"","preview":"/obs/moon.png"}],
                    "effects":[{"id":"bonk","name":"Bonk"},{"id":"obs_cake","name":"Sugar rush"}]}));
            }
            "looks" if self.effects.get() => {
                return answer(json!({"state":"ready",
                "effects":[{"id":"bonk","art":"{\"effect\":{\"duration\":2}}"}], "looks":[{"id":"cat","group":"animals"}]}))
            }
            "check" if data["requireEffect"] == true => return answer(json!({"state":"ready"})),
            "play" | "stop" if self.effects.get() || self.imported.get() => {
                return answer(json!({"state":"ready","layers":[]}))
            }
            "looks" if data["look"] == "unicorn" => return answer(json!({"state": "ready", "looks": []})),
            "looks" => {
                return answer(
                    json!({"state": "ready", "cameraTiming":true,"looks": [{"id": "cat", "art": "{\"parts\":[]}"}]}),
                )
            }
            "try_on" => return answer(json!({"state":"ready","name":"/streamerz-face-0123456789abcdef","revision":1})),
            "preview" => {
                use base64::Engine as _;
                let mut looks = data["layers"].to_string();
                for file in data["layers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|layer| layer["design"].as_str())
                {
                    looks += &std::fs::read_to_string(file).unwrap();
                }
                let bad = looks.contains("broken");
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
            "status" | "watch" | "catch_up" => {}
            other => panic!("{other}"),
        }
        camera["layers"] = layers.into();
        for key in ["events", "faces", "quality"] {
            if !data[key].is_null() {
                camera[key] = data[key].clone();
            }
        }
        let mic = data["micUuid"].as_str().unwrap_or_default();
        let mut said = self.camera.borrow().clone();
        if !said.is_object() {
            said = json!({});
        }
        said["mic"] = if mic.is_empty() {
            "off"
        } else if self.mics.borrow().contains(&mic) {
            "on"
        } else {
            "missing"
        }
        .into();
        // More than Streamerz asked for: none of it may go on from here.
        let more = json!({"state": "ready", "layers": camera["layers"], "rate": 20, "workerUs": 6000, "faces": 1,
            "quality": camera["quality"], "delayMs": if camera["quality"] == "glued" { 67 } else { 0 },
            "pictures": 300, "exact": 299,
            "points": [1, 2], "score": 0.9});
        said.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        answer(said)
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
            "cameraDelayMs",
            "connectionId",
            "exactPictures",
            "facesSeen",
            "fixCamera",
            "layers",
            "lookMicroseconds",
            "looksPerSecond",
            "maxDelayMs",
            "microphone",
            "microphoneState",
            "pictures",
            "processorPercent",
            "quality",
            "retrying",
            "smoothing",
            "sway",
        ];
        assert_eq!(keys, may);
        let sent = studio.asked().pop().unwrap();
        assert_eq!(
            sent,
            json!({"op": "set", "source": "Lens", "events": 0, "layers": [{"look": "cat", "key": "cat"}],
                "maxDelayMs": 70, "smoothing": 50, "sway": false, "catchUp": false, "micUuid": ""})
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
            &json!({"op": "add", "source": "Lens", "layers": [], "events": 4,
                "maxDelayMs": 70, "smoothing": 50, "sway": false, "catchUp": false, "micUuid": ""})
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
            .any(|sent| sent["op"] == "add" && sent["events"] == 0 && sent["source"] == "Lens"));
        assert_eq!(studio.on.borrow()["Phone"]["events"], 0);
        assert_eq!(studio.keys("Phone"), ["cat"]);
    });
    assert_eq!(logged, ["T 99776 Lens", "T 99793 Phone"]);
}

#[test]
fn a_new_collection_never_gets_the_previous_looks() {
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
        studio.asked();
        returned(&engine, "local");
        soon().await;
        assert!(studio.asked().is_empty());
        assert!(studio.keys("Lens").is_empty());
        assert!(state(|s| s.on.is_empty()));
        studio
            .on
            .borrow_mut()
            .insert("Lens".into(), json!({"layers":[{"key":"crown","look":"crown"}]}));
        returned(&engine, "local");
        soon().await;
        assert!(studio.asked().is_empty());
        let reply = request(&engine, &json!({"op":"status","camera":"Lens"})).await.unwrap();
        assert_eq!(reply["layers"][0]["key"], "crown");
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
        let shown = form(&engine, "obs_face", "crown").unwrap();
        assert_eq!(
            shown["fields"].as_array().unwrap().len(),
            super::super::face_page::fields("obs_face").len()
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
        form(&engine, "obs_face_picture", "").unwrap();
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
        assert!(form(&engine, "obs_face", "crown").is_err());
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
            {"id":"6","type":99794,"enabled":true,"sourceName":"Lens","effect":"bonk","speed":"125","size":"90"},
            {"id":"7","type":99795,"enabled":true,"sourceName":"Lens"},
            log("T off (%faceFilters%)")
        ]))]))
        .unwrap();
    });
    let logged = run(async move {
        studio.effects.set(true);
        let args = Obj::from_iter([("wish".into(), "Cat".into()), ("time".into(), "5".into())]);
        assert!(engine.start_action("Steps", args, None));
        soon().await;
        soon().await;
        assert!(studio.keys("Lens").is_empty());
        let sent = studio.asked();
        assert!(sent.iter().any(|sent| sent["op"] == "play"
            && sent["source"] == "Lens"
            && sent["effect"] == "bonk"
            && sent["speed"] == 125
            && sent["size"] == 90));
        assert!(sent.iter().any(|sent| sent["op"] == "stop" && sent["source"] == "Lens"));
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
        // It shows what the stream would, each picture as soon as it is there.
        assert_eq!((&calls[0]["smoothing"], &calls[0]["sway"]), (&json!(50), &json!(false)));
        assert_eq!(private["shared"]["fps"], 60);
        assert_eq!(obs.keys("Lens"), ["dog"]);
        assert!(!super::super::face_page::read().to_string().contains("streamerz-face-"));
        view["camera"] = "Phone".into();
        assert!(try_on::window(&engine, &view).await.is_err());
        assert!(obs.asked().is_empty());
    });
}

/// The editor of one's own looks, with a folder of its own for the files a person opens.
fn made(name: &str, bytes: &[u8]) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("streamerz-made-{}", crate::engine::uuid()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    fileio::write_atomic(&file, bytes).unwrap();
    file
}

fn drafts() -> usize {
    let all = std::fs::read_dir(folder()).into_iter().flatten().flatten();
    all.filter(|entry| entry.file_name().to_string_lossy().starts_with(".draft-"))
        .count()
}

fn shown(page: &Value, key: &str) -> Value {
    let fields = page["form"]["fields"].as_array().unwrap();
    fields
        .iter()
        .find(|field| field["key"] == key)
        .map_or(Value::Null, |field| field["value"].clone())
}

#[test]
fn a_model_is_put_on_moved_saved_and_opened_again_where_it_was() {
    use design::{editor::window, model};
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    let file = made("Moon hat.glb", &model::tests::a_box([1500., 900., 1500.], |_| {}));
    run(async move {
        look_around(&engine, "").await.unwrap();
        let ask = |request: Value| {
            let engine = engine.clone();
            async move { window(&engine, &request).await }
        };
        let before = drafts();
        let page = ask(json!({"op": "open"})).await.unwrap();
        assert_eq!(page["blank"], true);
        let page = ask(json!({"op": "file", "path": file})).await.unwrap();
        assert!(page["problem"].is_null() && page["image"].is_string(), "{page}");
        assert_eq!(
            (shown(&page, "name"), shown(&page, "/on")),
            ("Moon hat".into(), "forehead".into())
        );
        assert!(shown(&page, "scale").as_f64().unwrap() > 100.);
        ask(json!({"op": "change", "fields": {"x": 2.5, "y": 7.0, "nod": -10.0}}))
            .await
            .unwrap();
        // Another place seats it again and tells the sliders so; the turn a person gave it stays.
        let moved = ask(json!({"op": "change", "fields": {"/on": "eyes"}})).await.unwrap();
        assert_eq!(
            (&moved["values"]["x"], &moved["values"]["nod"]),
            (&json!(0.0), &json!(-10.0))
        );
        ask(json!({"op": "change", "fields": {"x": 2.5, "y": 7.0}}))
            .await
            .unwrap();
        studio.asked();
        assert_eq!(ask(json!({"op": "save"})).await.unwrap()["saved"], "own:Moon hat");
        assert!(
            studio.asked().iter().all(|call| call["op"] == "preview"),
            "saving is not putting it on stream"
        );
        assert_eq!(drafts(), before);

        let page = ask(json!({"op": "open", "look": "own:Moon hat"})).await.unwrap();
        assert_eq!(page["editing"], true);
        for (key, value) in [("x", 2.5), ("y", 7.0), ("nod", -10.0)] {
            assert_eq!(shown(&page, key), value, "{key}");
        }
        // Another file and another name: one folder is left, with only what it uses.
        let ball = made("ball.glb", &model::tests::a_box([1.; 3], |_| {}));
        ask(json!({"op": "file", "path": ball, "fields": {"name": "Moon ball"}}))
            .await
            .unwrap();
        ask(json!({"op": "save"})).await.unwrap();
        assert!(!own().contains(&"Moon hat".to_owned()));
        let mut files: Vec<String> = std::fs::read_dir(folder().join("Moon ball"))
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, ["ball.glb", "look.json", "preview.png"]);
        request(&engine, &json!({"op": "delete_look", "look": "own:Moon ball"}))
            .await
            .unwrap();
        assert_eq!(drafts(), before);
    });
}

#[test]
fn a_form_changes_only_what_was_changed_in_it() {
    use design::editor::window;
    let _guard = guard();
    let (engine, _studio) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        let name = "Untouched 9";
        let art = json!({"on": "forehead", "note": {"by": "me"},
            "variables": {"ink": {"default": "#e9af51"}, "big": {"min": 0.2, "max": 1.5, "default": 0.65}},
            "parts": [{"shape": "ball", "size": "$big", "color": "$ink", "at": [0, 11, 3], "odd": 7}],
            "keys": [{"seconds": 0, "move": [0, 0, 0]}, {"seconds": 1, "move": [0, 2, 0], "scale": 1.5}, {"seconds": 2}]});
        request(&engine, &json!({"op": "write", "name": name, "art": art}))
            .await
            .unwrap();
        let page = window(&engine, &json!({"op": "open", "look": format!("own:{name}")}))
            .await
            .unwrap();
        // The whole form comes back, as the window sends it, with two things changed.
        let mut fields = json!({});
        for field in page["form"]["fields"].as_array().unwrap() {
            fields[field["key"].as_str().unwrap()] = field["value"].clone();
        }
        fields["/variables/ink/default"] = "#102030ff".into();
        fields["y"] = 1.0.into();
        window(&engine, &json!({"op": "save", "fields": fields})).await.unwrap();
        let mut want = art.clone();
        want["variables"]["ink"]["default"] = "#102030".into();
        let kept = request(&engine, &json!({"op": "art", "look": format!("own:{name}")}))
            .await
            .unwrap()["art"]
            .clone();
        for key in ["on", "note", "variables", "parts"] {
            assert_eq!(kept[key], want[key], "{key}");
        }
        // One that moves by itself is moved whole.
        let up: Vec<Value> = (0..3).map(|n| kept["keys"][n]["move"][1].clone()).collect();
        assert_eq!(up, [json!(1.0), json!(3.0), json!(1.0)]);
        assert_eq!(kept["keys"][1]["scale"], 1.5);
        request(&engine, &json!({"op": "delete_look", "look": format!("own:{name}")}))
            .await
            .unwrap();
    });
}

#[test]
fn a_refused_look_is_kept_open_and_the_saved_one_stays() {
    use design::editor::{waiting, window};
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        let ask = |request: Value| {
            let engine = engine.clone();
            async move { window(&engine, &request).await }
        };
        ask(json!({"op": "open"})).await.unwrap();
        assert!(ask(json!({"op": "save"})).await.is_err(), "a bare head");
        ask(json!({"op": "add", "what": "parts", "fields": {"name": "Stays 4"}}))
            .await
            .unwrap();
        ask(json!({"op": "save"})).await.unwrap();
        let good = own_art("Stays 4").unwrap();

        ask(json!({"op": "open", "look": "own:Stays 4"})).await.unwrap();
        ask(json!({"op": "raw", "on": true})).await.unwrap();
        let wrong = ask(json!({"op": "change", "fields": {"raw": "{"}})).await.unwrap();
        assert!(wrong["problem"].is_string() && wrong["image"].is_null(), "{wrong}");
        ask(json!({"op": "change", "fields": {"raw": "{\"parts\":[{\"shape\":\"broken\"}]}"}}))
            .await
            .unwrap();
        assert!(ask(json!({"op": "save"})).await.is_err(), "the add-on refuses it");
        assert_eq!(own_art("Stays 4").unwrap(), good);
        // OBS closed: it says so, and the draft waits for it.
        studio.down.set(true);
        assert!(ask(json!({"op": "save"})).await.is_err());
        assert!(waiting());
        studio.down.set(false);
        ask(json!({"op": "change", "fields": {"raw": "{\"parts\":[{\"shape\":\"cube\"}]}"}}))
            .await
            .unwrap();
        ask(json!({"op": "save"})).await.unwrap();
        assert!(own_art("Stays 4").unwrap().contains("cube") && !waiting());
        let files = std::fs::read_dir(folder().join("Stays 4")).unwrap().count();
        assert_eq!(files, 2, "the look and its picture");

        // Streamerz stops half way: the next run goes on with it, in place of the one it was opened from.
        ask(json!({"op": "open", "look": "own:Stays 4"})).await.unwrap();
        ask(json!({"op": "add", "what": "magic"})).await.unwrap();
        design::editor::crash();
        assert!(waiting());
        let page = ask(json!({"op": "resume"})).await.unwrap();
        assert_eq!(
            (&page["editing"], shown(&page, "name")),
            (&json!(true), "Stays 4".into())
        );
        assert_eq!(shown(&page, "/magic/0/what"), "heart");

        // A name that is taken is said, and a file that isn't a model leaves what was there.
        ask(json!({"op": "open", "look": "own:Stays 4", "copy": true}))
            .await
            .unwrap();
        assert!(ask(json!({"op": "save", "fields": {"name": "stays 4"}})).await.is_err());
        assert!(ask(json!({"op": "file", "path": made("no.glb", b"nothing")}))
            .await
            .is_err());
        assert!(ask(json!({"op": "file", "path": folder()})).await.is_err());
        assert_eq!(ask(json!({"op": "resume"})).await.unwrap()["blank"], false);
        ask(json!({"op": "close"})).await.unwrap();
        assert!(!waiting());
        request(&engine, &json!({"op": "delete_look", "look": "own:Stays 4"}))
            .await
            .unwrap();
    });
}

#[test]
fn how_it_follows_goes_to_every_camera_with_something_on_and_is_kept() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        for camera in ["Lens", "Phone"] {
            request(&engine, &json!({"op": "set", "camera": camera, "look": "cat"}))
                .await
                .unwrap();
        }
        assert!(
            studio.asked().iter().all(|call| call["quality"].is_null()),
            "the usual one isn't said"
        );
        let said = request(&engine, &json!({"op": "status", "camera": "Lens", "quality": "glued"}))
            .await
            .unwrap();
        assert_eq!(
            (&said["quality"], &said["cameraDelayMs"]),
            (&json!("glued"), &json!(67))
        );
        let told: Vec<Value> = studio.asked().into_iter().filter(|call| call["op"] == "add").collect();
        assert_eq!(told.len(), 2);
        assert!(told
            .iter()
            .all(|call| call["quality"] == "glued" && call["layers"] == json!([])));
        assert_eq!(
            (studio.keys("Lens"), studio.keys("Phone")),
            (vec!["cat".to_owned()], vec!["cat".to_owned()])
        );
        assert_eq!(engine.config().face_quality, "glued");
        // Another run of Streamerz: what is put on goes with it, and going back is said too.
        state(|state| state.quality.clear());
        look_around(&engine, "").await.unwrap();
        request(&engine, &json!({"op": "set", "camera": "Lens", "look": "dog"}))
            .await
            .unwrap();
        assert_eq!(studio.asked().pop().unwrap()["quality"], "glued");
        assert!(
            request(&engine, &json!({"op": "status", "camera": "Lens", "quality": "best"}))
                .await
                .is_err()
        );
        request(
            &engine,
            &json!({"op": "status", "camera": "Lens", "quality": "automatic"}),
        )
        .await
        .unwrap();
        assert_eq!(engine.config().face_quality, "");
        look_around(&engine, "").await.unwrap();
        request(&engine, &json!({"op": "add", "camera": "Lens", "look": "crown"}))
            .await
            .unwrap();
        assert_eq!(studio.asked().pop().unwrap()["quality"], "automatic");
    });
}

/// An older add-on doesn't give the looks that came with it: the reason is said, and a new look can still be started.
#[test]
fn a_look_that_cannot_be_copied_leaves_the_start_of_a_new_one() {
    use design::{editor::window, model};
    let _guard = guard();
    let (engine, _studio) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        let page = window(&engine, &json!({"op": "open", "look": "unicorn", "copy": true}))
            .await
            .unwrap();
        assert_eq!(page["problem"], tr("face.make.unread"), "{page}");
        assert_eq!(page["blank"], true, "{page}");
        let hat = made("After all.glb", &model::tests::a_box([2., 1., 2.], |_| {}));
        let page = window(&engine, &json!({"op": "file", "path": hat})).await.unwrap();
        assert_eq!(shown(&page, "name"), "After all");
        window(&engine, &json!({"op": "close"})).await.unwrap();
    });
}

#[test]
fn a_shared_look_says_what_it_holds_and_is_kept_only_when_saved() {
    use design::{editor::window, model};
    let _guard = guard();
    let (engine, _studio) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        let ask = |request: Value| {
            let engine = engine.clone();
            async move { window(&engine, &request).await }
        };
        let hat = made("Gift hat.glb", &model::tests::a_box([2., 1., 2.], |_| {}));
        ask(json!({"op": "open", "path": hat})).await.unwrap();
        ask(json!({"op": "save"})).await.unwrap();
        // The form writes one file, with the extension it needs.
        let file = hat.with_file_name("for a friend");
        let form = super::super::face_page::form(&engine, "obs_face_share", "own:Gift hat").unwrap();
        assert!(form["fields"][0]["value"]
            .as_str()
            .unwrap()
            .ends_with("Gift hat.streamerz"));
        super::super::face_page::save(&engine, "obs_face_share", "own:Gift hat", &json!({"file": file})).unwrap();
        let file = file.with_extension("streamerz");
        let first = own_art("Gift hat").unwrap();

        // It says what the file holds and changes nothing, until the window comes back with a yes.
        let said = ask(json!({"op": "open", "path": file})).await.unwrap();
        let question = said["ask"].as_str().unwrap();
        assert!(
            question.contains("Gift hat") && question.contains("gift-hat.glb"),
            "{question}"
        );
        assert!(ask(json!({"op": "resume"})).await.is_err(), "nothing was opened");
        let page = ask(json!({"op": "open", "path": file, "agreed": true})).await.unwrap();
        assert_eq!(shown(&page, "name"), "Gift hat 2");
        ask(json!({"op": "save"})).await.unwrap();
        assert_eq!(
            own_art("Gift hat 2").unwrap().parse::<Value>().unwrap(),
            first.parse::<Value>().unwrap()
        );

        // Anything else is refused before a question, and nothing in it gets out of its folder.
        let art = |file: &str| json!({"model": file}).to_string().into_bytes();
        let about = |format: u32| {
            json!({"format": format, "kind": "look", "name": "Trap"})
                .to_string()
                .into_bytes()
        };
        for (files, newer) in [
            (vec![("template.json", b"{}".to_vec())], false),
            (vec![("about.json", about(1))], false),
            (
                vec![
                    ("about.json", about(1)),
                    ("look.json", art("../up.glb")),
                    ("../up.glb", b"glTF".to_vec()),
                ],
                false,
            ),
            (vec![("about.json", about(1)), ("look.json", art("gone.glb"))], false),
            (vec![("about.json", about(2)), ("look.json", b"{}".to_vec())], true),
        ] {
            let files: Vec<(String, Vec<u8>)> = files.into_iter().map(|(name, data)| (name.to_owned(), data)).collect();
            let trap = match crate::zip::write(&files) {
                Ok(zip) => made("trap.streamerz", &zip),
                Err(_) => continue,
            };
            let page = ask(json!({"op": "open", "path": trap})).await.unwrap();
            assert_eq!((&page["blank"], page["problem"].is_string()), (&json!(true), true));
            assert_eq!(page["problem"] == tr("face.make.shared.newer"), newer);
        }
        ask(json!({"op": "close"})).await.unwrap();
        for name in ["own:Gift hat", "own:Gift hat 2"] {
            request(&engine, &json!({"op": "delete_look", "look": name}))
                .await
                .unwrap();
        }
    });
}

#[test]
fn each_camera_keeps_how_it_is_followed() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    *studio.mics.borrow_mut() = vec!["one", "two"];
    run(async move {
        let set = |camera: &str| json!({"op": "set", "camera": camera, "look": "cat"});
        let last = || studio.asked().pop().unwrap();
        // The usual: the first microphone, found by itself, also before the page was ever open.
        let said = request(&engine, &set("Lens")).await.unwrap();
        let sent = last();
        assert_eq!(
            (
                &sent["micUuid"],
                &sent["maxDelayMs"],
                &sent["smoothing"],
                &sent["catchUp"]
            ),
            (&json!("one"), &json!(70), &json!(50), &json!(false))
        );
        assert_eq!(said["microphone"], "Mic one");
        assert!(engine.config().camera_timing.is_empty(), "the usual isn't saved");

        let mut ask = json!({"op": "status", "camera": "Lens", "microphone": "Mic two", "smoothing": 25, "sway": true, "maxDelayMs": 35});
        request(&engine, &ask).await.unwrap();
        let sent = last();
        assert_eq!(
            (&sent["op"], &sent["micUuid"]),
            (&json!("add"), &json!("two")),
            "told at once"
        );
        assert_eq!((&sent["smoothing"], &sent["maxDelayMs"]), (&json!(25), &json!(35)));
        assert_eq!((&said["sway"], &sent["sway"]), (&json!(false), &json!(true)));
        for (field, wrong) in [
            ("sway", json!("much")),
            ("maxDelayMs", json!(201)),
            ("smoothing", json!(-1)),
            ("microphone", json!("Mic nine")),
        ] {
            let mut ask = json!({"op": "status", "camera": "Lens"});
            ask[field] = wrong;
            assert!(request(&engine, &ask).await.is_err(), "{field}");
        }
        request(&engine, &set("Phone")).await.unwrap();
        assert_eq!(last()["smoothing"], 50, "another camera has its own");

        // The one that was picked is gone: the look goes on, and the next page says so.
        *studio.mics.borrow_mut() = vec!["one"];
        let said = request(&engine, &set("Lens")).await.unwrap();
        assert_eq!(
            (&said["microphone"], &said["microphoneState"]),
            (&Value::Null, &json!("missing"))
        );
        assert_eq!(studio.keys("Lens"), ["cat"]);
        // The usual finds another one.
        ask["microphone"] = "automatic".into();
        request(&engine, &ask).await.unwrap();
        *studio.mics.borrow_mut() = vec!["three"];
        studio.asked();
        let said = request(&engine, &set("Lens")).await.unwrap();
        assert_eq!(
            (&said["microphone"], &last()["micUuid"]),
            (&json!("Mic three"), &json!("three"))
        );
        ask["microphone"] = "off".into();
        request(&engine, &ask).await.unwrap();
        assert_eq!(last()["micUuid"], "");

        let form = super::super::face_page::form(&engine, "obs_face_camera", "Lens").unwrap();
        let fields = form["fields"].as_array().unwrap();
        assert_eq!(fields.len(), super::super::face_page::fields("obs_face_camera").len());
        assert_eq!((&fields[0]["value"], &fields[3]["value"]), (&json!(35), &json!("off")));
        assert_eq!(fields[3]["choices"][0]["label"], "Automatic (Mic three)");
        ask = json!({"op": "status", "camera": "Lens", "microphone": "automatic", "smoothing": 50, "sway": false,
            "maxDelayMs": 70});
        request(&engine, &ask).await.unwrap();
        assert!(
            engine.config().camera_timing.is_empty(),
            "back to the usual leaves nothing"
        );
    });
}

#[test]
fn the_page_says_what_is_wrong_with_a_camera_and_only_that() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        look_around(&engine, "").await.unwrap();
        state(|state| state.camera = "Lens".into());
        let row = |key: &str| {
            let sections = super::super::face_page::sections(&engine);
            let rows = sections
                .iter()
                .flat_map(|s| s["rows"].as_array().cloned().unwrap_or_default());
            rows.into_iter().find(|row| row["key"] == key).unwrap()
        };
        let buttons = |row: &Value| -> Vec<String> {
            let all = row["control"]["buttons"].as_array().unwrap();
            all.iter().map(|b| b["id"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(buttons(&row("face.speed")), ["measure"]);
        let good = json!({"cameraFps": 30, "obsFps": 60, "ageMs": 0, "ageKnown": true, "late": 0});
        for (change, says, offers) in [
            (json!({}), "30 pictures", vec!["measure"]),
            (json!({"cameraFps": 24, "obsFps": 24}), "24 pictures", vec!["measure"]),
            (
                json!({"ageKnown": false}),
                "If it looks late",
                vec!["measure", "catch_up"],
            ),
            (json!({"ageMs": 433}), "0.4 s behind", vec!["measure", "catch_up"]),
            (json!({"caughtMs": 433}), "It was 0.4 s behind", vec!["measure"]),
            (json!({"cameraFps": 15}), "A dark room, its USB port", vec!["measure"]),
            (json!({"cameraFps": 0}), "No pictures", vec!["measure"]),
            (
                json!({"cameraFps": 20, "late": 12}),
                "OBS itself is late: 12",
                vec!["measure"],
            ),
        ] {
            let mut now = good.clone();
            now.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            *studio.camera.borrow_mut() = now;
            request(&engine, &json!({"op": "measure", "camera": "Lens"}))
                .await
                .unwrap();
            let row = row("face.speed");
            let about = row["about"].as_str().unwrap();
            assert!(about.contains(says), "{change}: {about}");
            assert_eq!(buttons(&row), offers, "{change}");
        }
        // Why it is slow is said only when its driver was asked.
        for (slows, says) in [(true, "when the room is dark"), (false, "not because the room is dark")] {
            state(|state| {
                state.cost = json!({"cameraFps": 15, "obsFps": 30, "ageKnown": true, "slowsInTheDark": slows});
            });
            let row = row("face.speed");
            assert!(row["about"].as_str().unwrap().contains(says));
            assert_eq!(buttons(&row).contains(&"keep_rate".to_owned()), slows);
        }
        // How many of the last pictures had the face found in them, once a look is on. One missing is not all.
        for (pictures, exact, says) in [(300, 300, "100% of"), (300, 299, "99% of"), (0, 0, "")] {
            state(|state| {
                let on = state.on.entry(("local".into(), "Lens".into())).or_default();
                on.layers = vec![json!({"look": "cat", "key": "cat"})];
                state.cost = json!({"quality": "automatic", "delayMs": 0, "pictures": pictures, "exact": exact});
            });
            let about = row("quality")["about"].as_str().unwrap().to_owned();
            assert!(
                if says.is_empty() {
                    !about.contains('%')
                } else {
                    about.contains(says)
                },
                "{about}"
            );
        }
        assert!(engine.config().camera_timing.is_empty(), "a look at it changes nothing");
    });
}

#[test]
fn a_camera_is_kept_quick_only_after_a_yes_and_again_after_each_start() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        // Never a real one: this path is no camera, so the driver is left alone.
        *studio.device.borrow_mut() = Some("/dev/null");
        let ask = |on: bool| json!({"op": "status", "camera": "Lens", "fixCamera": on});
        for (yes, kept) in [(false, false), (true, true)] {
            let asked = {
                let engine = engine.clone();
                tokio::task::spawn_local(async move { request(&engine, &ask(true)).await })
            };
            soon().await;
            assert!(
                !timing::options(&engine, &("local".into(), "Lens".into())).fix,
                "not before the answer"
            );
            crate::core::prompts::answer(crate::core::prompts::list().last().unwrap().id, json!(yes)).unwrap();
            asked.await.unwrap().unwrap();
            assert_eq!(timing::options(&engine, &("local".into(), "Lens".into())).fix, kept);
        }
        let sent = studio.asked();
        assert_eq!(sent.iter().rfind(|sent| sent["op"] == "add").unwrap()["catchUp"], true);
        // Taking the looks off leaves that on.
        request(&engine, &json!({"op": "set", "camera": "Lens", "look": "cat"}))
            .await
            .unwrap();
        request(&engine, &json!({"op": "off", "camera": "Lens"})).await.unwrap();
        let sent = studio.asked().pop().unwrap();
        assert_eq!((&sent["op"], &sent["catchUp"]), (&json!("set"), &json!(true)));
        assert!(studio.keys("Lens").is_empty() && state(|state| state.on.is_empty()));
        // OBS starts, and its scenes come a moment later.
        *studio.device.borrow_mut() = None;
        returned(&engine, "local");
        *studio.device.borrow_mut() = Some("/dev/null");
        soon().await;
        let sent = studio.asked().pop().unwrap();
        assert_eq!((&sent["op"], &sent["catchUp"]), (&json!("add"), &json!(true)));
        request(&engine, &ask(false)).await.unwrap();
        assert!(
            studio.asked().iter().any(|sent| sent["op"] == "off"),
            "nothing stays on the camera"
        );
        returned(&engine, "local");
        soon().await;
        assert!(studio.asked().is_empty());
    });
}

#[test]
fn effects_require_support_and_validate_before_play() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        let ask = |op: &str| json!({"op":op,"effect":"bonk","camera":"Lens"});
        assert_eq!(
            request(&engine, &ask("play")).await.unwrap_err(),
            tr("face.effect.update")
        );
        studio.effects.set(true);
        assert_eq!(
            request(&engine, &ask("effect")).await.unwrap()["art"]["effect"]["duration"],
            2
        );
        assert_eq!(request(&engine, &ask("check_effect")).await.unwrap()["valid"], true);
        assert_eq!(
            request(&engine, &ask("preview_effect")).await.unwrap()["drawnHead"],
            true
        );
        assert!(request(&engine, &json!({"op":"save_effect","name":"Broken","art":{}}))
            .await
            .is_err());
        assert!(request(&engine, &json!({"op":"play","effect":"bonk","speed":0}))
            .await
            .is_err());
        assert!(studio.asked().iter().all(|data| data["op"] != "play"));
        request(&engine, &ask("play")).await.unwrap();
        request(&engine, &ask("stop")).await.unwrap();
        assert_eq!(studio.asked().last().unwrap()["op"], "stop");
    });
}

#[test]
fn obs_gallery_accepts_an_editor_design_and_works_before_listing() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        assert_eq!(layer(&json!({"look":"obs_moon"})).unwrap()["look"], "obs_moon");
        assert!(layer(&json!({"look":"obs_../bad"})).is_err());
        assert!(request(&engine, &json!({"op":"save_design","look":"cat"}))
            .await
            .is_err());
        request(&engine, &json!({"op":"write","name":"Moon","art":{"tone":{"gray":1}}}))
            .await
            .unwrap();
        let result = request(&engine, &json!({"op":"save_design","look":"own:Moon"}))
            .await
            .unwrap();
        assert_eq!(result["design"], "obs_moon");
        assert!(result["id"].is_null());
        let sent = studio.asked().pop().unwrap();
        assert_eq!(sent["name"], "Moon");
        assert_eq!(sent["design"], json!(design::path("Moon").unwrap().unwrap()));
        design::remove("Moon").unwrap();
    });
}

#[test]
fn what_was_imported_in_obs_is_in_the_pickers_and_on_the_page() {
    let _guard = guard();
    let (engine, studio) = studio(&[]);
    run(async move {
        studio.imported.set(true);
        event(&engine, "local", "gallery", &json!({"source": ""}));
        soon().await;
        assert_eq!(studio.asked().len(), 1);
        let named = |key: &str, id: &str| {
            crate::catalog::choices(key)
                .into_iter()
                .find(|c| c.0 == id)
                .map(|c| c.1)
        };
        assert_eq!(named("obs.face_looks", "obs_moon").as_deref(), Some("Moon rise"));
        assert_eq!(named("obs.face_looks", "cat"), Some(look_name("cat")));
        assert_eq!(named("obs.face_effects", "obs_cake").as_deref(), Some("Sugar rush"));
        assert_eq!(find_look("moon RISE").unwrap(), "obs_moon");
        look_around(&engine, "").await.unwrap();
        let sections = super::super::face_page::sections(&engine);
        let tile = sections
            .iter()
            .flat_map(|s| s["tiles"].as_array().into_iter().flatten())
            .find(|t| t["look"] == "obs_moon")
            .unwrap();
        assert_eq!(
            (tile["label"].as_str(), tile["picture"].as_str()),
            (Some("Moon rise"), Some("/obs/moon.png"))
        );
        request(&engine, &json!({"op":"play","effect":"sugar rush","camera":"Lens"}))
            .await
            .unwrap();
        assert_eq!(studio.asked().last().unwrap()["effect"], "obs_cake");
    });
    crate::catalog::forget("obs.face_looks");
    crate::catalog::forget("obs.face_effects");
}
