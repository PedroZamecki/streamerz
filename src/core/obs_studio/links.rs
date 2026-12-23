//! A main scene's vertical twin follows it on air. With the Streamerz module in OBS the link is Aitum
//! Vertical's own (kept on the main scene in OBS), so OBS switches the vertical canvas itself with no
//! wait, even with Streamerz closed. Without it Streamerz keeps the link and switches on OBS's event,
//! by UUID on the live connection, so renaming a scene keeps its link and replacing one with a
//! namesake never takes it live.
use super::*;
use std::collections::BTreeMap;

fn key(conn: &str, uuid: &str) -> String {
    format!("{conn}/{uuid}")
}

pub(super) fn uuid<'a>(snap: &'a Snap, name: &str) -> Option<&'a str> {
    snap.layout["sceneUuids"][name].as_str().filter(|s| !s.is_empty())
}

thread_local! {
    // The newest program change per connection: an older one never switches after it.
    static LATEST: RefCell<HashMap<String, u64>> = RefCell::new(HashMap::new());
}

/// Aitum's own links for a vertical canvas of this size, through the Streamerz module: main scene
/// UUID to the vertical scene's name. None when the module isn't in OBS (or can't read them).
pub(super) async fn native(port: &dyn ObsPort, conn: &str, size: masks::Size) -> Option<BTreeMap<String, String>> {
    let got = module::call(
        port,
        conn,
        "scene_links",
        json!({"width":size.width,"height":size.height}),
    )
    .await
    .ok()?;
    if got["state"] != "ready" {
        return None;
    }
    let links = got["links"]
        .as_array()?
        .iter()
        .filter_map(|l| Some((l["sceneUuid"].as_str()?.to_owned(), l["scene"].as_str()?.to_owned())));
    Some(links.collect())
}

thread_local! {
    // The vertical scenes Aitum's own lists were last brought up to, by connection.
    static SHOWN: RefCell<HashMap<String, (u64, Vec<String>)>> = RefCell::new(HashMap::new());
}

/// Aitum Vertical lists only the scenes it made or loaded itself: after a change from outside, the
/// module brings its lists in OBS up to date. Nothing is asked while they already are.
pub(super) async fn show_in_obs(port: &dyn ObsPort, conn: &str) {
    let now = SNAP.with_borrow(|all| {
        let s = all.get(conn).filter(|s| s.native_links.is_some())?;
        Some((s.generation, s.portrait.as_deref()?.scenes.clone()))
    });
    let Some(now) = now else { return };
    if SHOWN.with_borrow(|s| s.get(conn) == Some(&now)) {
        return;
    }
    // An older module doesn't know the request: asked once for these scenes all the same.
    let _ = module::call(port, conn, "aitum_refresh", json!({})).await;
    SHOWN.with_borrow_mut(|s| s.insert(conn.to_owned(), now));
}

/// Aitum keeps its links by name and doesn't hear of a name changed from outside: they follow it here.
pub(super) async fn renamed(port: &dyn ObsPort, conn: &str, old: &str, new: &str) {
    let (mains, size) = SNAP.with_borrow(|all| {
        let links = all
            .get(conn)
            .and_then(|s| Some((s.native_links.as_ref()?, s.portrait.as_deref()?.base?)));
        links.map_or((vec![], None), |(links, size)| {
            let mains = links
                .iter()
                .filter(|(_, v)| *v == old)
                .map(|(m, _)| m.clone())
                .collect();
            (mains, Some(size))
        })
    });
    let Some(size) = size else { return };
    for main in mains {
        let link = json!({"sceneUuid":main,"width":size.width,"height":size.height,"scene":new});
        let _ = module::call(port, conn, "scene_link", link).await;
    }
}

pub(super) fn model(engine: &Engine, conn: &str, snap: &Snap) -> Vec<Value> {
    let Some(v) = snap.portrait.as_deref() else {
        return vec![];
    };
    let config = engine.config();
    let links = &config.window.studio_view.scene_links;
    snap.scenes
        .iter()
        .filter_map(|main| {
            let id = uuid(snap, main)?;
            // OBS's own link wins: it is the one that switches.
            let (target, native) = match snap.native_links.as_ref().and_then(|n| n.get(id)) {
                Some(name) => (v.scenes.iter().find(|n| *n == name)?, true),
                None => {
                    let (canvas, scene) = links.get(&key(conn, id))?;
                    if v.canvas_uuid.as_ref() != Some(canvas) {
                        return None;
                    }
                    (v.scenes.iter().find(|n| uuid(v, n) == Some(scene.as_str()))?, false)
                }
            };
            Some(
                json!({"main":oid("s",&[main]),"vertical":oid("s",&[target]),"canvasId":v.canvas_id,
                "native":native}),
            )
        })
        .collect()
}

/// What a link change names, checked against the studio as the window last read it.
struct Change {
    key: String,
    main: String,
    pair: Option<(String, String)>,
    vertical: String,
    size: Option<masks::Size>,
    native: bool,
}

fn check(conn: &str, id: &str, value: &Value) -> Result<Change, String> {
    // The names an assistant reaches for work too; anything missing says what, not "it changed".
    let canvas = value.get("canvasId").or_else(|| value.get("verticalCanvasId"));
    let vertical = value
        .get("verticalId")
        .or_else(|| value.get("verticalSceneId"))
        .ok_or(tr("studio.link_needs_vertical"))?;
    let id = match id {
        "" => value["mainSceneId"].as_str().unwrap_or_default(),
        id => id,
    };
    SNAP.with_borrow(|all| {
        let s = all.get(conn).ok_or(tr("studio.changed"))?;
        if s.stale
            || value["revision"] != s.revision
            || value["generation"] != s.generation
            || value["connectionId"] != conn
        {
            return Err(trf(
                "studio.changed_now",
                &[
                    ("generation", &s.generation.to_string()),
                    ("revision", &s.revision.to_string()),
                ],
            ));
        }
        let main = scene_name(s, id).ok_or(tr("studio.link_no_scene"))?;
        let main = uuid(s, &main).ok_or(tr("studio.changed"))?.to_owned();
        let v = s.portrait.as_deref().ok_or(tr("studio.link_no_canvas"))?;
        if canvas.is_some_and(|canvas| *canvas != v.canvas_id) {
            return Err(tr("studio.link_no_canvas").into());
        }
        let (pair, name) = match vertical {
            Value::Null => (None, String::new()),
            other => {
                let name = other
                    .as_str()
                    .and_then(|id| scene_name(v, id))
                    .ok_or(tr("studio.link_no_scene"))?;
                let pair = (
                    v.canvas_uuid.clone().ok_or(tr("studio.link_no_canvas"))?,
                    uuid(v, &name).ok_or(tr("studio.changed"))?.to_owned(),
                );
                (Some(pair), name)
            }
        };
        Ok(Change {
            key: key(conn, &main),
            main,
            pair,
            vertical: name,
            size: v.base,
            native: s.native_links.is_some(),
        })
    })
}

pub(super) async fn set(engine: &Rc<Engine>, conn: &str, id: &str, value: &Value) -> Result<Value, String> {
    let change = check(conn, id, value)?;
    let linked = change.pair.is_some();
    let adopt = value["adopt"] == true;
    if adopt
        && (!change.native
            || !linked
            || engine.config().window.studio_view.scene_links.get(&change.key) != change.pair.as_ref())
    {
        return Err(tr("studio.changed").into());
    }
    if let (true, Some(size), Ok(port)) = (change.native, change.size, connected(engine, conn)) {
        let asked = json!({"sceneUuid":change.main,"width":size.width,"height":size.height,"scene":change.vertical});
        let kind = if adopt { "scene_adopt" } else { "scene_link" };
        let got = module::call(port.as_ref(), conn, kind, asked).await;
        if got
            .as_ref()
            .is_ok_and(|got| got["state"] == "ready" && got["scene"] == change.vertical.as_str())
        {
            // OBS holds it now; a copy here would switch the vertical canvas a second time.
            let k = change.key.clone();
            engine.change(move |c| {
                c.window.studio_view.scene_links.remove(&k);
            });
            SNAP.with_borrow_mut(|all| {
                if let Some(native) = all.get_mut(conn).and_then(|s| s.native_links.as_mut()) {
                    if linked {
                        native.insert(change.main.clone(), change.vertical.clone());
                    } else {
                        native.remove(&change.main);
                    }
                }
            });
            if linked {
                transitions::vertical::scene_linked(engine, port.as_ref(), conn, &change.main).await;
            }
            crate::host::changed();
            return Ok(json!({"linked":linked,"native":true}));
        }
        // OBS keeps a link it couldn't drop: unlinking only here would leave it switching.
        let kept = SNAP.with_borrow(|all| {
            all.get(conn)
                .and_then(|s| s.native_links.as_ref())
                .is_some_and(|n| n.contains_key(&change.main))
        });
        if !linked && kept {
            return Err(tr("studio.link_failed").into());
        }
    }
    if adopt {
        return Err(tr("module.conflict").into());
    }
    let Change { key: k, pair, .. } = change;
    engine.change(move |c| {
        let links = &mut c.window.studio_view.scene_links;
        if let Some(pair) = pair {
            links.insert(k, pair);
        } else {
            links.remove(&k);
        }
    });
    crate::host::changed();
    Ok(json!({"linked":linked,"native":false}))
}

/// The vertical scene's name as the studio last read it, when it is still current.
fn known_name(conn: &str, canvas: &str, scene: &str) -> Option<String> {
    SNAP.with_borrow(|all| {
        let s = all.get(conn).filter(|s| !s.stale && s.generation == generation(conn))?;
        let v = s
            .portrait
            .as_deref()
            .filter(|v| v.canvas_uuid.as_deref() == Some(canvas))?;
        v.scenes.iter().find(|n| uuid(v, n) == Some(scene)).cloned()
    })
}

pub(crate) fn program_changed(engine: &Rc<Engine>, conn: &str, event: &Value) {
    let Some(id) = event["sceneUuid"].as_str() else { return };
    let seq = LATEST.with_borrow_mut(|latest| {
        let n = latest.entry(conn.to_owned()).or_default();
        *n += 1;
        *n
    });
    // Aitum switches its own links inside OBS.
    let native = SNAP.with_borrow(|all| {
        all.get(conn)
            .and_then(|s| s.native_links.as_ref())
            .is_some_and(|n| n.contains_key(id))
    });
    let k = key(conn, id);
    let Some(pair) = engine.config().window.studio_view.scene_links.get(&k).cloned() else {
        return;
    };
    if native {
        return;
    }
    let Ok(port) = connected(engine, conn) else { return };
    let before = generation(conn);
    let known = known_name(conn, &pair.0, &pair.1);
    let (engine, conn) = (engine.clone(), conn.to_owned());
    tokio::task::spawn_local(async move {
        let current = || {
            LATEST.with_borrow(|l| l.get(&conn) == Some(&seq))
                && generation(&conn) == before
                && engine.config().window.studio_view.scene_links.get(&k) == Some(&pair)
        };
        let switch = |name: String| {
            let (port, conn) = (port.clone(), conn.clone());
            async move {
                let got = ask(
                    port.as_ref(),
                    &conn,
                    "CallVendorRequest",
                    json!({"vendorName":"aitum-vertical-canvas","requestType":"switch_scene","requestData":{"scene":name}}),
                )
                .await;
                got.is_ok_and(|got| got["responseData"]["success"] != false)
            }
        };
        if !current() {
            return;
        }
        // One request with the name the studio already holds; the scene list only when that name
        // is unknown or went stale (a rename while the Stream page was closed).
        if let Some(name) = known {
            if switch(name).await || !current() {
                return;
            }
        }
        let name = async {
            let list = ask(port.as_ref(), &conn, "GetSceneList", json!({"canvasUuid":pair.0}))
                .await
                .ok()?;
            let scenes = list["scenes"].as_array()?;
            Some(
                scenes.iter().find(|s| s["sceneUuid"] == pair.1)?["sceneName"]
                    .as_str()?
                    .to_owned(),
            )
        }
        .await;
        let done = match name {
            Some(name) if current() => switch(name).await,
            Some(_) => true,
            None => false,
        };
        if !done && generation(&conn) == before {
            NOTE.with_borrow_mut(|n| *n = Some(tr("studio.link_failed").into()));
            crate::host::changed();
        }
    });
}
