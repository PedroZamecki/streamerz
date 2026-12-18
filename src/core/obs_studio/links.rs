//! A main scene can follow through to Aitum even if the Stream page is closed.
//! Resolve by UUID on the live connection, so renaming a scene keeps its link
//! and replacing one with a namesake never takes it live.
use super::*;

fn key(conn: &str, uuid: &str) -> String {
    format!("{conn}/{uuid}")
}

fn uuid<'a>(snap: &'a Snap, name: &str) -> Option<&'a str> {
    snap.layout["sceneUuids"][name].as_str().filter(|s| !s.is_empty())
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
            let (canvas, scene) = links.get(&key(conn, uuid(snap, main)?))?;
            if v.canvas_uuid.as_ref() != Some(canvas) {
                return None;
            }
            let target = v.scenes.iter().find(|n| uuid(v, n) == Some(scene.as_str()))?;
            Some(json!({"main":oid("s",&[main]),"vertical":oid("s",&[target]),"canvasId":v.canvas_id}))
        })
        .collect()
}

pub(super) fn set(engine: &Rc<Engine>, conn: &str, id: &str, value: &Value) -> Result<Value, String> {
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
    let (k, pair) = SNAP.with_borrow(|all| -> Result<_, String> {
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
        let key = key(conn, uuid(s, &main).ok_or(tr("studio.changed"))?);
        let v = s.portrait.as_deref().ok_or(tr("studio.link_no_canvas"))?;
        if canvas.is_some_and(|canvas| *canvas != v.canvas_id) {
            return Err(tr("studio.link_no_canvas").into());
        }
        let pair = match vertical {
            Value::Null => None,
            other => {
                let name = other
                    .as_str()
                    .and_then(|id| scene_name(v, id))
                    .ok_or(tr("studio.link_no_scene"))?;
                Some((
                    v.canvas_uuid.clone().ok_or(tr("studio.link_no_canvas"))?,
                    uuid(v, &name).ok_or(tr("studio.changed"))?.to_owned(),
                ))
            }
        };
        Ok((key, pair))
    })?;
    let linked = pair.is_some();
    engine.change(move |c| {
        let links = &mut c.window.studio_view.scene_links;
        if let Some(pair) = pair {
            links.insert(k, pair);
        } else {
            links.remove(&k);
        }
    });
    crate::host::changed();
    Ok(json!({"linked":linked}))
}

pub(crate) fn program_changed(engine: &Rc<Engine>, conn: &str, event: &Value) {
    let Some(id) = event["sceneUuid"].as_str() else { return };
    let k = key(conn, id);
    let Some(pair) = engine.config().window.studio_view.scene_links.get(&k).cloned() else {
        return;
    };
    let Ok(port) = connected(engine, conn) else { return };
    let before = generation(conn);
    let (engine, conn, id) = (engine.clone(), conn.to_owned(), id.to_owned());
    tokio::task::spawn_local(async move {
        let result = async {
            let list = ask(port.as_ref(), &conn, "GetSceneList", json!({"canvasUuid":pair.0}))
                .await
                .ok()?;
            let name = list["scenes"].as_array()?.iter().find(|s| s["sceneUuid"] == pair.1)?["sceneName"].as_str()?;
            let now = ask(port.as_ref(), &conn, "GetCurrentProgramScene", json!({}))
                .await
                .ok()?;
            if now["currentProgramSceneUuid"] != id
                || generation(&conn) != before
                || engine.config().window.studio_view.scene_links.get(&k) != Some(&pair)
            {
                return Some(());
            }
            let got = ask(
                port.as_ref(),
                &conn,
                "CallVendorRequest",
                json!({"vendorName":"aitum-vertical-canvas","requestType":"switch_scene","requestData":{"scene":name}}),
            )
            .await
            .ok()?;
            (got["responseData"]["success"] != false).then_some(())
        }
        .await;
        if result.is_none() && generation(&conn) == before {
            NOTE.with_borrow_mut(|n| *n = Some(tr("studio.link_failed").into()));
            crate::host::changed();
        }
    });
}
