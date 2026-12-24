//! OBS's own picture of a scene on the Stream page, through the Streamerz module: OBS draws the scene
//! small on the graphics card it already uses and shares it in memory (docs/PROTOCOL.md of streamerz-obs).
//! The mixer's sound levels come the same way. This only opens and closes them; the window reads them, so a picture crosses no pipe or socket.
use super::*;

/// The longest side of a picture, by the quality picked (low, normal, high).
const EDGE: [u64; 3] = [640, 1280, 1920];

thread_local! {
    /// The view open for each canvas: its connection and name in shared memory.
    static OPEN: RefCell<HashMap<String, (String, String)>> = RefCell::default();
    /// Why OBS's shared picture can't be used: the connection's generation it failed in. The window can't
    /// open the memory of an OBS in a sandbox, and then the other views are used.
    static REFUSED: RefCell<Option<(String, u64)>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Offer {
    /// The module in the connected OBS shares its pictures.
    Yes,
    /// The module is installed here, but this OBS hasn't answered yet.
    Soon,
    No,
}

fn offer(module: &Value) -> Offer {
    if module["view"] == true {
        Offer::Yes
    } else if module["state"] == "checking" {
        Offer::Soon
    } else {
        Offer::No
    }
}

/// Only an OBS on this computer can share memory.
pub(super) fn offered(conn: Option<&Conn>) -> Offer {
    let Some(conn) = conn.filter(|c| c.local) else {
        return Offer::No;
    };
    if REFUSED.with_borrow(|r| r.as_ref() == Some(&(conn.id.clone(), generation(&conn.id)))) {
        return Offer::No;
    }
    offer(&module::model(Some(conn)))
}

/// The view the Stream page shows: OBS's own picture, shared or as screenshots, unless the user picked the
/// drawn one. Drawing the layers here can cost more than OBS itself, so that is never chosen for them.
pub(super) fn mode(view: &crate::StudioView) -> &'static str {
    if view.drawn {
        "drawn"
    } else {
        "raw"
    }
}

/// The window couldn't read the picture.
pub(super) fn refuse(conn: &str) {
    REFUSED.set(Some((conn.to_owned(), generation(conn))));
    crate::host::changed();
}

/// Opens the view of a scene for one canvas of the Stream page, in place of the one it had. OBS closes a
/// view nobody reads by itself.
pub(super) async fn open(
    port: &dyn ObsPort,
    conn: &str,
    canvas: &str,
    scene: &str,
    edge: Option<u64>,
    socket: Option<&str>,
    view: &crate::StudioView,
) -> Option<Value> {
    let before = OPEN.with_borrow_mut(|o| o.remove(canvas));
    if let Some((_, name)) = before.filter(|(c, _)| c == conn) {
        let _ = module::call(port, conn, "view_close", json!({"name":name})).await;
    }
    let most = EDGE[usize::from(view.quality.min(2))];
    let edge = edge.unwrap_or(most).clamp(64, most);
    let mut ask = json!({"sceneUuid":scene,"maxEdge":edge});
    // Where the window waits for textures. A module that doesn't know them ignores it.
    if let Some(socket) = socket {
        ask["socket"] = socket.into();
    }
    let mut got = module::call(port, conn, "view_open", ask).await.ok()?;
    if got["state"] != "ready" {
        return None;
    }
    let name = got["name"].as_str()?.to_owned();
    OPEN.with_borrow_mut(|o| o.insert(canvas.to_owned(), (conn.to_owned(), name)));
    got["fps"] = view.feed_fps.into();
    got["edge"] = edge.into();
    Some(got)
}

/// The sound levels of the mixer's inputs in memory, which the window reads by itself. None when this OBS
/// can't: then OBS sends them.
pub(super) async fn levels(engine: &Engine, conn: &str) -> Option<Value> {
    let chosen = chosen(engine).filter(|c| c.id == conn)?;
    if offered(Some(&chosen)) != Offer::Yes || module::model(Some(&chosen))["levels"] != true {
        return None;
    }
    let port = connected(engine, conn).ok()?;
    let inputs: Vec<(String, String)> = SNAP.with_borrow(|all| {
        let mixer = all.get(conn).map(|s| &s.mixer)?;
        Some(mixer.iter().map(|c| (oid("a", &[&c.name]), c.uuid.clone())).collect())
    })?;
    read_levels(port.as_ref(), conn, &inputs).await
}

async fn read_levels(port: &dyn ObsPort, conn: &str, inputs: &[(String, String)]) -> Option<Value> {
    let asked: Vec<_> = inputs.iter().map(|(_, uuid)| json!({"uuid": uuid})).collect();
    let got = module::call(port, conn, "levels_open", json!({"inputs": asked}))
        .await
        .ok()?;
    let ids: Vec<_> = inputs.iter().map(|(id, _)| id).collect();
    (got["state"] == "ready" && got["count"] == ids.len()).then(|| json!({"name": got["name"], "inputs": ids}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obs_own_picture_is_shown_unless_the_drawn_view_was_picked() {
        let mut view = crate::StudioView::default();
        assert_eq!(mode(&view), "raw");
        view.drawn = true;
        assert_eq!(mode(&view), "drawn");
        assert_eq!(offer(&json!({"state":"ready","view":false})), Offer::No);
        assert_eq!(offer(&json!({"state":"checking"})), Offer::Soon);
        assert_eq!(offered(None), Offer::No);
    }

    #[test]
    fn a_canvas_has_one_view_and_another_scene_closes_it_first() {
        crate::engine::tests::run(async {
            let obs = crate::ports::fakes::FakeObs::default();
            let ready = json!({"responseData":{"state":"ready","name":"/streamerz-view-1","width":1280,"height":720,"stride":5120}});
            obs.answer("CallVendorRequest#streamerz/view_open", ready);
            let view = crate::StudioView::default();
            let got = open(&obs, "c", "feed-main", "game", Some(4000), None, &view)
                .await
                .unwrap();
            assert_eq!((got["edge"].as_u64(), got["fps"].as_u64()), (Some(1280), Some(30)));
            open(&obs, "c", "feed-main", "chat", Some(500), Some("/run/s"), &view)
                .await
                .unwrap();
            let asked: Vec<_> = obs
                .requests("CallVendorRequest")
                .iter()
                .map(|r| (r["requestType"].as_str().unwrap().to_owned(), r["requestData"].clone()))
                .collect();
            assert_eq!(asked[1], ("view_close".into(), json!({"name":"/streamerz-view-1"})));
            assert_eq!(asked[2].1, json!({"sceneUuid":"chat","maxEdge":500,"socket":"/run/s"}));
            obs.answer(
                "CallVendorRequest#streamerz/view_open",
                json!({"responseData":{"state":"no_scene"}}),
            );
            assert!(open(&obs, "c", "feed-main", "gone", None, None, &view).await.is_none());
        });
    }

    #[test]
    fn levels_come_through_memory_only_from_an_obs_that_has_them_for_every_input() {
        crate::engine::tests::run(async {
            let obs = crate::ports::fakes::FakeObs::default();
            let answer = |v: Value| obs.answer("CallVendorRequest#streamerz/levels_open", json!({"responseData": v}));
            let inputs = [("a".to_owned(), "mic".to_owned()), ("b".to_owned(), String::new())];
            answer(json!({"state":"ready","name":"/streamerz-levels-1","count":2}));
            let got = read_levels(&obs, "c", &inputs).await.unwrap();
            assert_eq!(got, json!({"name":"/streamerz-levels-1","inputs":["a","b"]}));
            assert_eq!(
                obs.requests("CallVendorRequest")[0]["requestData"],
                json!({"inputs":[{"uuid":"mic"},{"uuid":""}]})
            );
            answer(json!({"state":"no_input"}));
            assert!(read_levels(&obs, "c", &inputs).await.is_none());
        });
    }
}
