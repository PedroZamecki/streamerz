//! OBS's own picture of a scene on the Stream page, through the Streamerz module: OBS draws the scene
//! small on the graphics card it already uses and shares it in memory (docs/PROTOCOL.md of streamerz-obs).
//! This only opens and closes the views; the window reads them, so a picture crosses no pipe or socket.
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

/// The view the Stream page shows: OBS's own picture unless the user picked another, when it's offered.
pub(super) fn mode(view: &crate::StudioView, offer: Offer) -> &'static str {
    match offer {
        Offer::No if !view.raw => "drawn",
        _ if view.drawn => "drawn",
        _ => "raw",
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
    view: &crate::StudioView,
) -> Option<Value> {
    let before = OPEN.with_borrow_mut(|o| o.remove(canvas));
    if let Some((_, name)) = before.filter(|(c, _)| c == conn) {
        let _ = module::call(port, conn, "view_close", json!({"name":name})).await;
    }
    let most = EDGE[usize::from(view.quality.min(2))];
    let edge = edge.unwrap_or(most).clamp(64, most);
    let mut got = module::call(port, conn, "view_open", json!({"sceneUuid":scene,"maxEdge":edge}))
        .await
        .ok()?;
    if got["state"] != "ready" {
        return None;
    }
    let name = got["name"].as_str()?.to_owned();
    OPEN.with_borrow_mut(|o| o.insert(canvas.to_owned(), (conn.to_owned(), name)));
    got["fps"] = view.feed_fps.into();
    got["edge"] = edge.into();
    Some(got)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obs_own_picture_is_shown_when_offered_unless_another_view_was_picked() {
        let view = |raw, drawn| crate::StudioView {
            raw,
            drawn,
            ..Default::default()
        };
        for (offer, raw, drawn, expected) in [
            (Offer::Yes, false, false, "raw"),
            (Offer::Yes, false, true, "drawn"),
            (Offer::Soon, false, false, "raw"),
            (Offer::No, false, false, "drawn"),
            (Offer::No, true, false, "raw"),
        ] {
            assert_eq!(mode(&view(raw, drawn), offer), expected, "{offer:?} {raw} {drawn}");
        }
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
            let got = open(&obs, "c", "feed-main", "game", Some(4000), &view).await.unwrap();
            assert_eq!((got["edge"].as_u64(), got["fps"].as_u64()), (Some(1280), Some(30)));
            open(&obs, "c", "feed-main", "chat", Some(500), &view).await.unwrap();
            let asked: Vec<_> = obs
                .requests("CallVendorRequest")
                .iter()
                .map(|r| (r["requestType"].as_str().unwrap().to_owned(), r["requestData"].clone()))
                .collect();
            assert_eq!(asked[1], ("view_close".into(), json!({"name":"/streamerz-view-1"})));
            assert_eq!(asked[2].1, json!({"sceneUuid":"chat","maxEdge":500}));
            obs.answer(
                "CallVendorRequest#streamerz/view_open",
                json!({"responseData":{"state":"no_scene"}}),
            );
            assert!(open(&obs, "c", "feed-main", "gone", None, &view).await.is_none());
        });
    }
}
