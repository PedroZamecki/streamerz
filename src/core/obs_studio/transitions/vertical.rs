//! The transitions of the vertical canvas. Aitum Vertical keeps a list of its own and changes scenes with
//! it, so a stinger of OBS's never shows there: the Streamerz module puts one in that list too, with a film
//! as tall as that canvas. What is picked for the main scenes is picked there as well, and a scene's own
//! transition goes to the vertical scene linked to it, unless the streamer keeps the two apart.
use super::*;

/// Aitum's list, the one it uses, and the scenes that have one of their own (by OBS's id).
#[derive(Clone, Debug, Default, PartialEq)]
pub(in super::super) struct Tall {
    pub names: Vec<String>,
    pub current: Option<String>,
    pub own: BTreeMap<String, Own>,
}

/// None without Aitum's list, or without a module that reads it.
pub(in super::super) async fn read(port: &dyn ObsPort, conn: &str, size: masks::Size) -> Option<Tall> {
    let data = json!({"width": size.width, "height": size.height});
    let v = module::call(port, conn, "vertical_transitions", data).await.ok()?;
    if v["state"] != "ready" {
        return None;
    }
    let rows = |key: &str| v[key].as_array().cloned().unwrap_or_default();
    Some(Tall {
        names: rows("transitions")
            .iter()
            .filter_map(|t| t["name"].as_str().map(str::to_owned))
            .collect(),
        current: v["current"].as_str().map(str::to_owned),
        own: rows("scenes")
            .iter()
            .filter_map(|s| {
                let own = (s["transition"].as_str().map(str::to_owned), s["ms"].as_u64());
                Some((s["sceneUuid"].as_str()?.to_owned(), own))
            })
            .collect(),
    })
}

/// Whether the vertical canvas changes along with the main one.
pub(super) fn follows(engine: &Engine, snap: &Snap) -> bool {
    snap.tall.is_some() && !engine.config().window.studio_view.vertical_alone
}

/// What the window and assistants see of it. Null without one.
pub(super) fn model(engine: &Engine, snap: &Snap) -> Value {
    let (Some(tall), Some(portrait)) = (&snap.tall, &snap.portrait) else {
        return Value::Null;
    };
    let own: Map<String, Value> = portrait
        .scenes
        .iter()
        .filter_map(|scene| {
            let (name, ms) = tall.own.get(links::uuid(portrait, scene)?)?;
            Some((
                oid("s", &[scene]),
                json!({"transitionId": name.as_deref().map(|n| oid("t", &[n])), "ms": ms}),
            ))
        })
        .collect();
    let list: Vec<_> = tall
        .names
        .iter()
        .map(|name| json!({"id": oid("t", &[name]), "name": name, "current": tall.current.as_ref() == Some(name)}))
        .collect();
    json!({"list": list, "current": tall.current, "scenes": own, "follows": follows(engine, snap)})
}

async fn send(port: &dyn ObsPort, conn: &str, snap: &Snap, kind: &str, mut data: Value) -> Result<(), String> {
    let size = snap.portrait.as_deref().and_then(|p| p.base);
    let size = size
        .filter(|_| snap.tall.is_some())
        .ok_or(tr("transitions.no_vertical"))?;
    data["width"] = size.width.into();
    data["height"] = size.height.into();
    let answer = module::call(port, conn, kind, data).await;
    if answer
        .as_ref()
        .is_ok_and(|v| v["state"] == "no_list" || v["state"] == "no_canvas")
    {
        return Err(tr("transitions.no_vertical").into());
    }
    told(answer).map(|_| ())
}

/// The film of a stinger made here, as tall as the vertical canvas. Drawn once for each look of it.
pub(super) async fn film(
    engine: &Engine,
    snap: &Snap,
    name: &str,
    cut_ms: Option<u64>,
) -> Result<(PathBuf, Option<stinger::Made>), String> {
    let look = made().get(name).cloned().ok_or_else(|| unknown(name))?;
    let there = look["tall"].as_str().map(|file| folder_of(name).join(file));
    if let Some(there) = there.filter(|path| path.is_file()) {
        return Ok((there, None));
    }
    let html = page_of(name, &look, &Value::Null)?;
    let mut asked = look.clone();
    if let Some(ms) = cut_ms {
        // Both canvases change scene at the same moment.
        asked["cutMs"] = ms.into();
    }
    let size = drawn_size(snap.portrait.as_deref().and_then(|p| p.base), SIDE);
    let drawn = draw(engine, &asked, html.as_deref(), size, 60).await?;
    let path = keep_film(&folder_of(name), "vertical", &drawn.webm)?;
    // Made again meanwhile: that look has another film.
    if made().get(name) == Some(&look) {
        let mut look = look;
        look["tall"] = path.file_name().unwrap_or_default().to_string_lossy().into();
        remember(name, &look)?;
    }
    Ok((path, Some(drawn)))
}

/// Puts one of OBS's transitions in the vertical list too, and picks it there with `pick`. One that is there
/// already keeps its settings.
pub(super) async fn share(
    engine: &Engine,
    port: &dyn ObsPort,
    conn: &str,
    snap: &Snap,
    name: &str,
    pick: bool,
) -> Result<(), String> {
    let mut data = json!({"name": name, "use": pick});
    let there = snap.tall.as_ref().is_some_and(|t| t.names.iter().any(|n| n == name));
    if !there && made().contains_key(name) {
        data["settings"] = json!({"path": film(engine, snap, name, None).await?.0});
    }
    send(port, conn, snap, "vertical_transition_set", data).await
}

/// Changes the settings of the one in the vertical list, adding it when it isn't there.
pub(super) async fn set(
    port: &dyn ObsPort,
    conn: &str,
    snap: &Snap,
    name: &str,
    settings: &Value,
    pick: bool,
) -> Result<(), String> {
    let data = json!({"name": name, "settings": settings, "use": pick});
    send(port, conn, snap, "vertical_transition_set", data).await
}

pub(super) async fn remove(port: &dyn ObsPort, conn: &str, snap: &Snap, name: &str) -> Result<(), String> {
    send(port, conn, snap, "vertical_transition_remove", json!({"name": name})).await
}

/// Gives a vertical scene (by OBS's id) a transition of its own, or takes it away.
pub(super) async fn scene(
    engine: &Engine,
    port: &dyn ObsPort,
    conn: &str,
    snap: &Snap,
    uuid: &str,
    own: &Own,
) -> Result<(), String> {
    if let Some(name) = &own.0 {
        share(engine, port, conn, snap, name, false).await?;
    }
    let mut data = json!({"sceneUuid": uuid, "name": own.0.as_deref().unwrap_or_default()});
    if let Some(ms) = own.1 {
        data["ms"] = ms.into();
    }
    send(port, conn, snap, "vertical_transition_scene", data).await
}

/// The vertical scene linked to a main one, by OBS's id.
pub(super) fn linked(snap: &Snap, main: &str) -> Option<String> {
    let portrait = snap.portrait.as_deref()?;
    let name = snap.native_links.as_ref()?.get(links::uuid(snap, main)?)?;
    links::uuid(portrait, name).map(str::to_owned)
}

/// A scene was linked to a vertical one: that one changes as the main one does.
pub(in super::super) async fn scene_linked(engine: &Engine, port: &dyn ObsPort, conn: &str, main: &str) {
    let Some(snap) = snap(conn).filter(|s| follows(engine, s)) else {
        return;
    };
    let named = snap.scenes.iter().find(|n| links::uuid(&snap, n) == Some(main));
    let Some((own, uuid)) = named.and_then(|n| Some((snap.timing.own.get(n)?, linked(&snap, n)?))) else {
        return;
    };
    also(scene(engine, port, conn, &snap, &uuid, own).await);
}

/// What was asked for is done. What follows it on the vertical canvas only says when it couldn't.
pub(super) fn also(done: Result<(), String>) {
    if let Err(why) = done {
        NOTE.with_borrow_mut(|n| *n = Some(trf("transitions.vertical_failed", &[("why", &why)])));
        crate::host::changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn studio(conn: &str) {
        let mut s = Snap {
            generation: generation(conn),
            scenes: vec!["Game".into(), "Chat".into()],
            transition: Some("Fade".into()),
            transitions: vec![
                ("Fade".into(), "fade_transition".into()),
                ("Swoosh".into(), STINGER.into()),
            ],
            tall: Some(Tall {
                names: vec!["Cut".into(), "Fade".into()],
                current: Some("Fade".into()),
                own: BTreeMap::new(),
            }),
            native_links: Some([("game-id".to_owned(), "Tall game".to_owned())].into()),
            ..Snap::default()
        };
        s.layout["sceneUuids"] = json!({"Game": "game-id", "Chat": "chat-id"});
        let mut portrait = Snap {
            scenes: vec!["Tall game".into()],
            base: Some(masks::Size {
                width: 1080,
                height: 1920,
            }),
            ..Snap::default()
        };
        portrait.layout["sceneUuids"] = json!({"Tall game": "tall-id"});
        s.portrait = Some(Box::new(portrait));
        SNAP.with_borrow_mut(|all| all.insert(conn.into(), s));
    }

    fn asked(obs: &crate::ports::fakes::FakeObs) -> Vec<(String, Value)> {
        let all = obs.requests("CallVendorRequest");
        let ours = all.iter().filter(|r| {
            let kind = r["requestType"].as_str().unwrap_or_default();
            kind.starts_with("vertical_transition_")
        });
        ours.map(|r| {
            let mut data = r["requestData"].clone();
            assert_eq!(
                (data["width"].take(), data["height"].take()),
                (json!(1080), json!(1920))
            );
            data.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            (r["requestType"].as_str().unwrap()[20..].to_owned(), data)
        })
        .collect()
    }

    #[test]
    fn the_vertical_canvas_changes_with_the_main_one_unless_kept_apart() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            for ok in ["SetCurrentSceneTransition", "SetSceneSceneTransitionOverride"] {
                obs.answer(ok, json!({}));
            }
            obs.answer("CallVendorRequest", json!({"responseData":{"state":"ready"}}));
            e.set_obs(obs.clone());
            let conn = "vertical-transitions";
            let act = |action: &'static str, value: Value| {
                studio(conn);
                let e = e.clone();
                async move { run(&e, conn, action, "", &value).await }
            };
            act("transition.use", json!({"name":"Swoosh"})).await.unwrap();
            act(
                "transition.scene",
                json!({"scene":"Game","transition":"Swoosh","ms":900}),
            )
            .await
            .unwrap();
            // No vertical scene is linked to this one.
            act("transition.scene", json!({"scene":"Chat","transition":"Swoosh"}))
                .await
                .unwrap();
            assert_eq!(
                asked(&obs),
                [
                    ("set".to_owned(), json!({"name":"Swoosh","use":true})),
                    ("set".to_owned(), json!({"name":"Swoosh","use":false})),
                    (
                        "scene".to_owned(),
                        json!({"sceneUuid":"tall-id","name":"Swoosh","ms":900})
                    ),
                ]
            );
            // A vertical scene by its own name, and one picked for that canvas alone.
            act("transition.scene", json!({"scene":"Tall game","name":null}))
                .await
                .unwrap();
            act("transition.use", json!({"name":"Cut","canvas":"vertical"}))
                .await
                .unwrap();
            assert_eq!(
                asked(&obs)[3..],
                [
                    ("scene".to_owned(), json!({"sceneUuid":"tall-id","name":""})),
                    ("set".to_owned(), json!({"name":"Cut","use":true})),
                ]
            );
            assert_eq!(obs.requests("SetCurrentSceneTransition").len(), 1);
            e.change(|c| c.window.studio_view.vertical_alone = true);
            act("transition.use", json!({"name":"Swoosh"})).await.unwrap();
            assert_eq!(asked(&obs).len(), 5, "kept apart, the vertical canvas is left alone");
        });
    }

    #[test]
    fn a_vertical_canvas_that_refuses_never_undoes_the_main_one() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("SetCurrentSceneTransition", json!({}));
            obs.answer("CallVendorRequest", json!({"responseData":{"state":"no_list"}}));
            e.set_obs(obs.clone());
            let conn = "vertical-refuses";
            studio(conn);
            NOTE.set(None);
            run(&e, conn, "transition.use", "", &json!({"name":"Swoosh"}))
                .await
                .unwrap();
            let note = NOTE.take().unwrap();
            assert!(note.contains(tr("transitions.no_vertical")), "{note}");
            studio(conn);
            // Asked for there by name, the refusal is the answer.
            let alone = json!({"name":"Fade","canvas":"vertical"});
            assert!(run(&e, conn, "transition.use", "", &alone).await.is_err());
            assert_eq!(
                read(obs.as_ref(), conn, masks::Size { width: 1, height: 2 }).await,
                None
            );
        });
    }
}
