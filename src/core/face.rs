//! Camera effects are session choices in the separate OBS module. No startup
//! discovery, saved observations, camera pictures or automatic connections.
use crate::{
    automation::schema::{F, W},
    engine::Engine,
    i18n::{tr, trf},
    model::Obj,
    ports::ObsPort,
};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

pub const VENDOR: &str = "streamerz-face";
// Only the synthetic reference pictures can appear in MCP or the gallery.
macro_rules! gallery {
    ($($id:literal),+ $(,)?) => {
        pub const PRESETS: &[&str] = &[$($id),+];
        fn preview(id: &str) -> Option<&'static [u8]> {
            match id {
                $($id => Some(include_bytes!(concat!("../../assets/faces/", $id, ".png")))),+,
                _ => None,
            }
        }
    };
}
gallery!(
    "midnight", "royal", "kitten", "halo", "rouge", "freckles", "magnify", "bubble", "pinch", "love", "twinkle",
    "flame", "rainbow"
);
pub const TRIGGERS: &[(&str, u32, &str)] = &[
    ("mouth", 99774, "ObsMouthOpen"),
    ("brows", 99775, "ObsBrowsRaised"),
    ("smile", 99776, "ObsSmile"),
    ("blink", 99777, "ObsBlink"),
    ("found", 99778, "ObsFaceFound"),
    ("lost", 99779, "ObsFaceLost"),
];

pub fn event(engine: &Rc<Engine>, connection: &str, name: &str, data: &Value) {
    let Some(&(_, code, title)) = TRIGGERS.iter().find(|t| t.0 == name) else {
        return;
    };
    let Some(source) = data["source"].as_str() else { return };
    if !engine.uses_trigger(code)
        || !engine.uses("obs")
        || !engine.config().obs.connections.iter().any(|c| {
            let info = crate::obs::ObsConnInfo::from_obj(c);
            info.id == connection && is_local(&info.host)
        })
    {
        return;
    }
    let args = Obj::from_iter([
        ("connectionId".into(), connection.into()),
        ("sourceName".into(), source.into()),
    ]);
    engine.fire_actions(code, title, "OBS Studio", "obs", &args, |t| {
        [("connectionId", connection), ("sourceName", source)]
            .into_iter()
            .all(|(k, v)| t.get(k).and_then(Value::as_str).is_none_or(|s| s.is_empty() || s == v))
    });
}

fn events(engine: &Engine) -> u32 {
    TRIGGERS
        .iter()
        .enumerate()
        .fold(0, |bits, (i, t)| bits | (u32::from(engine.uses_trigger(t.1)) << i))
}

fn is_local(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

fn local(engine: &Engine, req: &Value) -> Result<(Rc<dyn ObsPort>, String), String> {
    let port = engine.obs().filter(|_| engine.uses("obs")).ok_or(tr("face.connect"))?;
    let selected = req["connectionId"].as_str().unwrap_or("");
    let id = engine
        .config()
        .obs
        .connections
        .iter()
        .map(crate::obs::ObsConnInfo::from_obj)
        .find(|c| (selected.is_empty() || selected == c.id) && is_local(&c.host) && port.is_connected(Some(&c.id)))
        .ok_or(tr("face.connect"))?
        .id;
    Ok((port, id))
}

async fn cameras(port: &dyn ObsPort, id: &str) -> Result<Value, String> {
    let got = port.send_request(Some(id), "GetInputList", json!({})).await?;
    let (mut cameras, mut pictures) = (Vec::new(), Vec::new());
    for item in got["inputs"].as_array().into_iter().flatten() {
        let Some(name) = item["inputName"].as_str() else {
            continue;
        };
        let kind = item["unversionedInputKind"]
            .as_str()
            .or_else(|| item["inputKind"].as_str());
        match kind {
            Some("dshow_input" | "v4l2_input" | "pipewire-camera-source") => cameras.push(name),
            Some("image_source") => pictures.push(name),
            _ => (),
        }
    }
    Ok(json!({"connectionId":id,"cameras":cameras,"pictures":pictures,"presets":PRESETS}))
}

fn settings(req: &Value, flags: u32) -> Result<Value, String> {
    let invalid = tr("face.invalid");
    let source = req["source"].as_str().filter(|s| !s.trim().is_empty()).ok_or(invalid)?;
    let op = req["op"].as_str().ok_or(invalid)?;
    let mut data = json!({"source":source,"op":op});
    if matches!(op, "off" | "status") {
        return Ok(data);
    }
    if op != "set" {
        return Err(invalid.into());
    }
    let preset = req["preset"].as_str().ok_or(invalid)?;
    if preset == "picture" {
        let picture = req["picture"].as_str().filter(|s| !s.is_empty()).ok_or(invalid)?;
        data["picture"] = picture.into();
        let point = req
            .get("point")
            .map_or(Some(1), |v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
            .filter(|n| *n < 478)
            .ok_or(invalid)?;
        data["point"] = point.into();
    } else if preset.len() > 128 || !preset.split(',').all(|p| PRESETS.contains(&p)) {
        return Err(invalid.into());
    }
    data["preset"] = preset.into();
    data["events"] = flags.into();
    for (key, min, max) in [
        ("size", 10, 300),
        ("x", -200, 200),
        ("y", -200, 200),
        ("angle", -180, 180),
        ("opacity", 0, 100),
        ("faces", 1, 3),
        ("seconds", 0, 3600),
    ] {
        if let Some(val) = req.get(key) {
            let n = val
                .as_i64()
                .or_else(|| val.as_str()?.parse().ok())
                .filter(|n| (min..=max).contains(n))
                .ok_or(invalid)?;
            data[key] = n.into();
        }
    }
    if let Some(tint) = req.get("tint") {
        let hex = tint
            .as_str()
            .and_then(|s| s.strip_prefix('#'))
            .filter(|s| s.len() == 6)
            .ok_or(invalid)?;
        data["tint"] = u32::from_str_radix(hex, 16).map_err(|_| invalid)?.into();
    }
    Ok(data)
}

async fn call(port: &dyn ObsPort, id: &str, data: Value) -> Result<Value, String> {
    let response = port
        .send_request(
            Some(id),
            "CallVendorRequest",
            json!({"vendorName":VENDOR,"requestType":"filter","requestData":data}),
        )
        .await
        .map_err(|why| {
            if why.contains("No vendor") {
                tr("face.missing").to_owned()
            } else {
                why
            }
        })?;
    let out = &response["responseData"];
    match out["state"].as_str() {
        Some("ready") => {
            // Project only public settings and cost. A module reply cannot
            // attach an image or feed arbitrary fields into an action.
            let preset = out["preset"]
                .as_str()
                .filter(|s| *s == "picture" || s.split(',').all(|p| PRESETS.contains(&p)))
                .unwrap_or("");
            Ok(json!({"preset":preset,"workerUs":out["workerUs"].as_u64(),"rate":out["rate"].as_u64()}))
        }
        Some("no_runner") => Err(tr("face.runner").into()),
        Some("retrying") => Err(tr("face.retry").into()),
        Some("no_input") => Err(tr("face.none").into()),
        _ => Err(tr("face.invalid").into()),
    }
}

pub async fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    if req["op"] == "gallery" {
        use base64::Engine as _;
        if let Some(preset) = req["preset"].as_str() {
            let bytes = preview(preset).ok_or(tr("face.invalid"))?;
            return Ok(json!({"preset":preset,"synthetic":true,
                "inlineImage":{"mimeType":"image/png","width":112,"height":112,
                    "data":base64::engine::general_purpose::STANDARD.encode(bytes)}}));
        }
        return Ok(json!({"presets":PRESETS}));
    }
    if req["op"] == "install" {
        return act(engine, "install", json!({}));
    }
    let (port, id) = local(engine, req)?;
    if req["op"] == "list" {
        return cameras(port.as_ref(), &id).await;
    }
    let mut req = req.clone();
    if req["op"] == "next" {
        req["op"] = "status".into();
        let current = call(port.as_ref(), &id, settings(&req, 0)?).await?;
        let index = PRESETS
            .iter()
            .position(|p| current["preset"] == *p)
            .map_or(0, |i| (i + 1) % PRESETS.len());
        req["op"] = "set".into();
        req["preset"] = PRESETS[index].into();
    }
    let data = settings(&req, if req["op"] == "set" { events(engine) } else { 0 })?;
    call(port.as_ref(), &id, data).await
}

pub const FIELDS: &[F] = &[
    ("source", "face.camera", W::Text),
    ("preset", "face.preset", W::Text),
    ("picture", "face.picture", W::Text),
    ("point", "face.point", W::Int),
    ("size", "face.size", W::Int),
    ("x", "face.x", W::Int),
    ("y", "face.y", W::Int),
    ("angle", "face.angle", W::Int),
    ("opacity", "face.opacity", W::Int),
    ("tint", "face.tint", W::Color),
    ("faces", "face.faces", W::Int),
    ("seconds", "face.seconds", W::Int),
];

thread_local! {
    static DISCOVERY: RefCell<Value> = const { RefCell::new(Value::Null) };
}

pub fn form() -> Result<Value, String> {
    let found = DISCOVERY.with_borrow(Clone::clone);
    let source = found["cameras"][0].as_str().ok_or(tr("face.none"))?;
    let item = json!({"source":source,"preset":"midnight","picture":found["pictures"][0].as_str().unwrap_or(""),"point":1,"size":100,"x":0,"y":0,"angle":0,
        "opacity":100,"tint":"#ffffff","faces":1,"seconds":0});
    let fields = FIELDS.iter().map(|f| (f, String::new())).collect::<Vec<_>>();
    let mut form = super::stream::form_json(
        "obs_face",
        tr("face.title"),
        tr("face.apply"),
        &fields,
        item,
        vec![tr("face.privacy").into()],
    );
    let choices = |items: &Value| {
        Value::Array(
            items
                .as_array()
                .into_iter()
                .flatten()
                .map(|name| json!({"id":name,"label":name}))
                .collect(),
        )
    };
    for f in form["fields"].as_array_mut().unwrap() {
        let key = f["key"].as_str().unwrap_or_default().to_owned();
        f["label"] = tr(FIELDS.iter().find(|f| f.0 == key).unwrap().1).into();
        match key.as_str() {
            "source" => {
                f["choices"] = choices(&found["cameras"]);
                f["strict"] = true.into();
                f["allowEmpty"] = false.into();
            }
            "picture" | "point" => {
                f["showIf"] = json!({"field":1,"equals":["picture"]});
                if key == "picture" {
                    f["choices"] = choices(&found["pictures"]);
                    f["strict"] = true.into();
                    f["allowEmpty"] = false.into();
                }
            }
            "preset" => {
                f["gallery"] =
                    json!({"required":true,"icon":"camera","search":tr("face.search"),"empty":tr("face.empty")});
                f["choices"] = json!(PRESETS
                    .iter()
                    .map(|p| json!({"id":p,"picture":format!("faces/{p}.png"),"label":crate::i18n::lookup(&format!("face.{p}")).unwrap_or(p)}))
                    .collect::<Vec<_>>());
                if found["pictures"][0].is_string() {
                    f["choices"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"id":"picture","label":tr("face.picture")}));
                }
            }
            "tint" | "seconds" => (),
            _ => {
                let (min, max) = match key.as_str() {
                    "size" => (10, 300),
                    "opacity" => (0, 100),
                    "angle" => (-180, 180),
                    "faces" => (1, 3),
                    _ => (-200, 200),
                };
                f["widget"] = json!({"kind":"slider","min":min,"max":max,"step":1});
            }
        }
    }
    Ok(form)
}

pub fn section() -> Value {
    DISCOVERY.with_borrow(|found| {
        let mut buttons = vec![
            json!({"id":"face:find","label":tr("face.find"),"icon":"search"}),
            json!({"id":"face:install","label":tr("addons.install"),"icon":"download"}),
        ];
        if found["cameras"][0].is_string() {
            buttons.push(json!({"id":"edit","label":tr("face.title"),"icon":"sliders-horizontal","form":"obs_face"}));
            buttons.push(json!({"id":"face:status","label":tr("face.measure"),"icon":"activity"}));
            buttons.push(json!({"id":"face:off","label":tr("face.off"),"icon":"x"}));
        }
        let about = found["message"].as_str().unwrap_or_else(|| tr("face.privacy"));
        json!({"title":tr("face.title"),"icon":"camera","rows":[{"key":"face","label":tr("face.camera"),"about":about,
            "control":{"type":"buttons","buttons":buttons}}]})
    })
}

pub fn act(engine: &Rc<Engine>, op: &str, mut item: Value) -> Result<Value, String> {
    let engine = engine.clone();
    let op = op.to_owned();
    if matches!(op.as_str(), "set" | "off" | "status") {
        let found = DISCOVERY.with_borrow(Clone::clone);
        item["connectionId"] = found["connectionId"].clone();
        if op != "set" {
            item["source"] = found["selected"].clone();
        }
        item["op"] = op.clone().into();
        settings(&item, 0)?;
    }
    tokio::task::spawn_local(async move {
        let result = match op.as_str() {
            "find" => request(&engine, &json!({"op":"list"})).await,
            "install" => install().await,
            _ => request(&engine, &item).await,
        };
        match result {
            Err(why) => super::prompts::notice(tr("face.title").into(), why),
            Ok(got) => DISCOVERY.with_borrow_mut(|found| {
                if op == "find" {
                    *found = got;
                    found["selected"] = found["cameras"][0].clone();
                    if !found["selected"].is_string() {
                        found["message"] = tr("face.none").into();
                    }
                } else if matches!(op.as_str(), "set" | "off" | "status") {
                    found["selected"] = item["source"].clone();
                    found["message"] = if op == "status" {
                        trf(
                            "face.cost",
                            &[
                                ("source", item["source"].as_str().unwrap_or("")),
                                ("rate", &got["rate"].to_string()),
                                ("us", &got["workerUs"].to_string()),
                            ],
                        )
                        .into()
                    } else {
                        tr("face.privacy").into()
                    };
                }
            }),
        }
        crate::host::changed();
    });
    Ok(json!({"accepted":true}))
}

async fn install() -> Result<Value, String> {
    use crate::obs_setup::{module, restore::obs_processes};
    let mut plan = module::plan(None).map_err(tr)?;
    // No binary is fetched before consent. Derive the separate destination
    // from the checked native OBS plugin root.
    let dir = plan.target.ancestors().nth(4).ok_or(tr("module.unsafe"))?;
    let filename = if cfg!(windows) {
        "streamerz-face.dll"
    } else {
        "streamerz-face.so"
    };
    let target = dir.join("streamerz-face/bin/64bit").join(filename);
    let open = || !obs_processes().is_empty();
    loop {
        let waiting = open();
        let (_, answer) = super::prompts::report_private(super::prompts::Report {
            title: tr("face.title").into(),
            text: tr(if waiting { "module.close" } else { "face.review" }).into(),
            groups: if waiting {
                vec![]
            } else {
                vec![
                    json!({"title":tr("module.destination"),"rows":[{"label":target.display().to_string(),"health":"off"}]}),
                ]
            },
            yes: tr(if waiting {
                "studio.check_again"
            } else {
                "addons.install"
            })
            .into(),
            blocked: false,
        });
        if !answer.await.unwrap_or(false) {
            return Ok(json!({"cancelled":true}));
        }
        if !waiting && !open() {
            break;
        }
    }
    let package = crate::addons::face().await.map_err(|e| e.message())?;
    plan = module::plan(Some(package)).map_err(tr)?;
    if plan.target != target {
        return Err(tr("module.changed").into());
    }
    if plan.needed() {
        plan.install(open)?;
    }
    Ok(json!({"restartNeeded":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::fakes::FakeObs;
    #[test]
    fn opt_in_is_local_and_only_subscribed_edges_fire() {
        use crate::engine::tests::{action, engine, log, run};
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut a = action("face", "Smile", json!([log("T %sourceName%")]));
        a["triggers"] = json!([{"id":"t","type":99776,"enabled":true,"sourceName":"Lens"}]);
        let e = engine(json!({"actions":[a]}));
        let port = Rc::new(FakeObs::default());
        port.connect(None);
        port.answer(
            "CallVendorRequest",
            json!({"responseData":{"state":"ready","preset":"royal"}}),
        );
        e.set_obs(port.clone());
        e.config_sender().send_modify(|c| {
            c.modules_off.clear();
            c.obs.connections =
                serde_json::from_value(json!([{"id":"local","host":"127.0.0.1"},{"id":"remote","host":"studio"}]))
                    .unwrap();
        });
        let logged = run(async move {
            let _ = section();
            request(&e, &json!({"op":"gallery"})).await.unwrap();
            for preset in PRESETS {
                let shot = request(&e, &json!({"op":"gallery","preset":preset})).await.unwrap();
                assert_eq!(shot["synthetic"], true);
                assert_eq!(shot["inlineImage"]["mimeType"], "image/png");
                assert!(shot["inlineImage"]["data"].as_str().unwrap().starts_with("iVBOR"));
            }
            assert!(request(&e, &json!({"op":"gallery","preset":"picture"})).await.is_err());
            assert!(request(&e, &json!({"op":"list","connectionId":"remote"}))
                .await
                .is_err());
            assert!(port.seen.borrow().is_empty());
            request(&e, &json!({"op":"next","source":"Lens"})).await.unwrap();
            let requests = port.requests("CallVendorRequest");
            assert_eq!(requests.len(), 2);
            assert_eq!(requests[0]["requestData"]["op"], "status");
            assert_eq!(
                requests[1]["requestData"],
                json!({"op":"set","source":"Lens","preset":"kitten","events":4})
            );
            let before = serde_json::to_value(&*e.config()).unwrap();
            event(&e, "remote", "smile", &json!({"source":"Lens"}));
            event(&e, "local", "smile", &json!({"source":"Other"}));
            event(&e, "local", "blink", &json!({"source":"Lens"}));
            event(&e, "local", "smile", &json!({"source":"Lens","landmarks":"private"}));
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            assert_eq!(before, serde_json::to_value(&*e.config()).unwrap());
            e.config_sender().send_modify(|c| c.modules_off.push("obs".into()));
            assert!(request(&e, &json!({"op":"list"})).await.is_err());
            assert_eq!(port.seen.borrow().len(), 2);
        });
        assert_eq!(logged, ["T Lens"]);
    }

    #[test]
    fn form_uses_the_camera_and_synthetic_gallery() {
        DISCOVERY.with_borrow_mut(|found| *found = json!({"cameras":["Lens","Second"],"pictures":["Photo"]}));
        let model = form().unwrap();
        let fields = &model["fields"];
        assert_eq!(fields[0]["choices"][1]["id"], "Second");
        assert_eq!(fields[0]["value"], "Lens");
        assert_eq!(fields[1]["gallery"]["required"], true);
        assert_eq!(fields[1]["choices"][0]["picture"], "faces/midnight.png");
        assert_eq!(fields[2]["choices"][0]["id"], "Photo");
        DISCOVERY.with_borrow_mut(|found| *found = Value::Null);
    }

    #[test]
    fn validates_before_writing_and_only_forwards_settings() {
        let mut req = json!({"op":"set","source":"Lens","preset":"royal,rouge","seconds":2,
            "tint":"#aabbcc","image":"private","events":63,"points":[1]});
        assert_eq!(
            settings(&req, 0).unwrap(),
            json!({"op":"set","source":"Lens","preset":"royal,rouge",
            "seconds":2,"tint":0xaabbcc,"events":0})
        );
        for (key, value) in [
            ("size", json!(0)),
            ("seconds", json!(-1)),
            ("faces", json!(4)),
            ("preset", json!("unknown")),
        ] {
            let old = std::mem::replace(&mut req[key], value);
            assert!(settings(&req, 0).is_err());
            req[key] = old;
        }
    }
    #[test]
    fn discovery_never_asks_for_settings_or_pixels() {
        let port = FakeObs::default();
        port.answer(
            "GetInputList",
            json!({"inputs":[{"inputKind":"dshow_input","inputName":"Lens"},
            {"inputKind":"monitor_capture","inputName":"Screen"}]}),
        );
        port.answer(
            "CallVendorRequest",
            json!({"responseData":{"state":"ready","rate":15,"points":[1],"image":"private"}}),
        );
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                assert_eq!(cameras(&port, "local").await.unwrap()["cameras"], json!(["Lens"]));
                let result = call(&port, "local", json!({"op":"status","source":"Lens"}))
                    .await
                    .unwrap();
                assert_eq!(result, json!({"preset":"","rate":15,"workerUs":null}));
                assert_eq!(port.seen.borrow().len(), 2);
                assert_eq!(port.requests("CallVendorRequest")[0]["vendorName"], VENDOR);
            });
    }
}
