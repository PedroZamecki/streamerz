//! The window is the only reader of the camera. Other callers can ask an already open
//! mirror to change looks, and get back just the name once the window has shown it.
use super::*;

/// Raw OBS requests in actions and tools cannot create or control the window's view.
pub(crate) fn private(kind: &str, data: &Value) -> bool {
    kind.trim().eq_ignore_ascii_case("CallVendorRequest")
        && data["vendorName"] == VENDOR
        && data["requestData"]["op"] == "try_on"
}

pub(super) struct Pick {
    id: String,
    look: String,
    camera: Camera,
    reply: tokio::sync::oneshot::Sender<()>,
}

pub(in crate::core) fn pending() -> Value {
    state(|s| match &s.pick {
        Some(p) if !p.reply.is_closed() && p.camera.0 == s.connection && p.camera.1 == s.camera => {
            json!({"ticket": p.id, "look": p.look})
        }
        _ => Value::Null,
    })
}

pub(super) async fn pick(req: &Value) -> Result<Value, String> {
    let look = find_look(req["look"].as_str().unwrap_or_default())?;
    let id = crate::engine::uuid();
    let (reply, heard) = tokio::sync::oneshot::channel();
    state(|s| {
        let camera = (s.connection.clone(), s.camera.clone());
        if camera.1.is_empty()
            || req["camera"].as_str().is_some_and(|c| c != camera.1)
            || req["connectionId"].as_str().is_some_and(|c| c != camera.0)
        {
            return Err(tr("face.try.first").to_owned());
        }
        s.pick = Some(Pick {
            id: id.clone(),
            look: look.clone(),
            camera,
            reply,
        });
        Ok(())
    })?;
    crate::host::changed();
    let shown = matches!(tokio::time::timeout(Duration::from_secs(3), heard).await, Ok(Ok(())));
    state(|s| {
        s.pick.take_if(|p| p.id == id);
    });
    if !shown {
        return Err(tr("face.try.first").into());
    }
    Ok(json!({"tried": look}))
}

/// Only reached from the inherited window pipe. Never put the shared memory name in the page model.
pub async fn window(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    if let Some(ticket) = req["shown"].as_str() {
        if let Some(pick) = state(|s| s.pick.take_if(|p| p.id == ticket)) {
            let _ = pick.reply.send(());
        }
        return Ok(json!({}));
    }
    let (key, on) = state(|s| {
        let key = (s.connection.clone(), s.camera.clone());
        let on = s.on.get(&key).cloned().unwrap_or_default();
        (key, on)
    });
    if key.0.is_empty() || key.1.is_empty() || req["camera"] != key.1 || req["connectionId"] != key.0 {
        return Err(tr("face.no_camera").into());
    }
    let (port, _) = local(engine, &key.0)?;
    let look = req["look"].as_str().unwrap_or_default();
    // One being made is drawn over what is on, in the place of the saved one it changes.
    let layers = if look == "draft" {
        let new = design::editor::layer()?.into_iter().collect();
        over(on.layers, new)
    } else if look.is_empty() || on.layers.iter().any(|l| key_of(l) == look) {
        on.layers
    } else {
        over(on.layers, vec![layer(&json!({"look":look}))?])
    };
    let how = timing::options(engine, &key);
    let data = json!({"op":"try_on", "source":key.1, "faces":on.faces.max(1), "layers":layers,
        "name":req["name"].as_str().unwrap_or_default(), "smoothing":how.smoothing, "sway":how.sway});
    let said = tokio::time::timeout(Duration::from_secs(2), vendor(&*port, &key.0, data))
        .await
        .map_err(|_| tr("face.try.lost"))??;
    let name = said["name"]
        .as_str()
        .filter(|n| !n.is_empty())
        .ok_or(tr("face.try.lost"))?;
    // OBS draws one each time it draws its own. Looking twice as often as most do shows each as soon as it is there.
    Ok(json!({"shared":{"name":name, "fps":60}, "revision":said["revision"]}))
}
