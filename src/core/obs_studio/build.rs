//! A whole look in one go: the scenes of a plan on the main canvas and, when OBS has one, the
//! vertical canvas, each pair linked, with an overlay's pages placed bottom to top and the camera
//! fitted where the plan says. It runs the same studio actions an assistant would call one by
//! one, so the person approves it once. What is already there is kept: run again, it adds only
//! what is missing.
use super::*;

/// The size a plan's rectangles are written for, per canvas.
const MAIN: (f64, f64) = (1920., 1080.);
const VERTICAL: (f64, f64) = (1080., 1920.);
/// A layer that stands for the streamer's camera input.
const CAMERA: &str = "@camera";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Scene {
    name: String,
    vertical_name: String,
    layers: Vec<String>,
    /// None: no vertical twin.
    vertical: Option<Vec<String>>,
    camera: Option<Rect>,
    vertical_camera: Option<Rect>,
}

fn rect(v: &Value) -> Option<Rect> {
    let n = |k: &str| v[k].as_f64().filter(|n| n.is_finite());
    let r = Rect {
        x: n("x")?,
        y: n("y")?,
        w: n("w")?,
        h: n("h")?,
    };
    (r.w > 0. && r.h > 0.).then_some(r)
}

fn files(v: &Value, what: &str) -> Result<Vec<String>, String> {
    v.as_array()
        .ok_or_else(|| trf("studio.bad_value", &[("name", what)]))?
        .iter()
        .map(|f| {
            f.as_str()
                .filter(|f| *f == CAMERA || crate::groups::valid_file_path(f))
                .map(str::to_owned)
                .ok_or_else(|| trf("studio.bad_value", &[("name", what)]))
        })
        .collect()
}

/// The plan: `{"scenes": [{name, layers, vertical, verticalName, camera, verticalCamera}]}`.
pub(super) fn plan(v: &Value) -> Result<Vec<Scene>, String> {
    let scenes = v["scenes"]
        .as_array()
        .filter(|s| !s.is_empty() && s.len() <= 32)
        .ok_or_else(|| trf("studio.bad_value", &[("name", "scenes")]))?;
    scenes
        .iter()
        .map(|s| {
            let name = create::name(s)?.to_owned();
            let vertical = match &s["vertical"] {
                Value::Null => Some(files(&s["layers"], "layers")?),
                Value::Bool(false) => None,
                list => Some(files(list, "vertical")?),
            };
            Ok(Scene {
                vertical_name: s["verticalName"]
                    .as_str()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map_or_else(|| format!("Vertical {name}"), str::to_owned),
                layers: files(&s["layers"], "layers")?,
                vertical,
                camera: rect(&s["camera"]),
                vertical_camera: rect(&s["verticalCamera"]),
                name,
            })
        })
        .collect()
}

/// The OBS input a page becomes: `Matrix frame vertical` for `frame-vertical.html`.
pub(super) fn input_name(overlay: &str, file: &str) -> String {
    let stem = file.rsplit('/').next().unwrap_or(file);
    let stem = stem.strip_suffix(".html").unwrap_or(stem);
    format!("{overlay} {}", stem.replace(['-', '_'], " "))
}

/// What one layer of a scene needs, given the scene's own items and the inputs OBS has.
pub(super) fn layer_value(
    overlay: &str,
    file: &str,
    camera: Option<&str>,
    items: &[String],
    inputs: &[String],
) -> Result<Option<Value>, String> {
    let name = if file == CAMERA {
        let Some(camera) = camera else { return Ok(None) };
        if !inputs.iter().any(|n| n == camera) {
            return Err(trf("studio.build_no_camera", &[("name", camera)]));
        }
        camera.to_owned()
    } else {
        input_name(overlay, file)
    };
    if items.contains(&name) {
        return Ok(None);
    }
    Ok(Some(if inputs.contains(&name) {
        json!({"kind":"existing","sourceId":oid("i",&[&name])})
    } else {
        json!({"kind":"overlay","name":name,"group":overlay,"file":file})
    }))
}

/// The transform that fills `r` (in a canvas of `design` size, drawn on one of `base` size) with a
/// source of `sw` x `sh`, cropping what spills over evenly on both sides.
pub(super) fn cover(r: &Rect, design: (f64, f64), base: (f64, f64), sw: f64, sh: f64) -> Option<Value> {
    if sw <= 0. || sh <= 0. {
        return None;
    }
    let k = base.0 / design.0;
    let (x, y, w, h) = (r.x * k, r.y * k, r.w * k, r.h * k);
    let s = (w / sw).max(h / sh);
    let crop = |src: f64, shown: f64| ((src - shown / s) / 2.).max(0.).floor();
    let (cx, cy) = (crop(sw, w), crop(sh, h));
    Some(
        json!({"positionX":x.round(),"positionY":y.round(),"scaleX":s,"scaleY":s,
        "cropLeft":cx,"cropRight":cx,"cropTop":cy,"cropBottom":cy}),
    )
}

/// Where a layer just put on top of `items` (bottom first, without it) belongs: right above the
/// highest layer the plan puts under it, else right under the lowest it puts over it. None: the top.
pub(super) fn slot(items: &[String], plan: &[String], mine: usize) -> Option<usize> {
    let under = |n: &String| plan[..mine].contains(n);
    let over = |n: &String| plan[mine + 1..].contains(n);
    let to = match items.iter().rposition(under) {
        Some(p) => p + 1,
        None => items.iter().position(over)?,
    };
    (to < items.len()).then_some(to)
}

struct Run<'a> {
    engine: &'a Rc<Engine>,
    conn: String,
    origin: &'a str,
    done: Vec<String>,
    errors: Vec<String>,
}

impl Run<'_> {
    /// One studio action on a fresh reading, as an assistant's own call would be.
    async fn step(&mut self, action: &str, item: &str, mut value: Value) -> Result<Value, String> {
        refresh(self.engine).await;
        value["connectionId"] = self.conn.clone().into();
        Box::pin(run(self.engine, action, item, &value, self.origin)).await
    }

    fn read<T>(&self, f: impl FnOnce(&Snap) -> Option<T>) -> Option<T> {
        SNAP.with_borrow(|all| all.get(&self.conn).and_then(f))
    }

    async fn scene(&mut self, name: &str, canvas: &str) -> bool {
        let there = self.read(|s| Some(target_canvas(s, canvas).ok()?.scenes.iter().any(|n| n == name)));
        if there == Some(true) {
            return true;
        }
        match self
            .step("scene.create", "", json!({"name":name,"canvasId":canvas}))
            .await
        {
            Ok(_) => {
                self.done.push(trf("studio.build_scene", &[("name", name)]));
                true
            }
            Err(e) => {
                self.errors.push(format!("{name}: {e}"));
                false
            }
        }
    }

    async fn place(
        &mut self,
        overlay: &str,
        camera: Option<&str>,
        canvas: &str,
        scene: &str,
        layers: &[String],
        at: Option<&Rect>,
    ) {
        let sid = oid("s", &[scene]);
        if let Err(e) = self.step("scene.inspect", &sid, json!({"canvasId":canvas})).await {
            self.errors.push(format!("{scene}: {e}"));
            return;
        }
        let names: Vec<String> = layers
            .iter()
            .map(|f| {
                if f == CAMERA {
                    camera.unwrap_or_default().to_owned()
                } else {
                    input_name(overlay, f)
                }
            })
            .collect();
        for (at_plan, file) in layers.iter().enumerate() {
            refresh(self.engine).await;
            let (items, inputs) = self
                .read(|s| {
                    let t = target_canvas(s, canvas).ok()?;
                    let items = t.layout["items"]
                        .as_array()?
                        .iter()
                        .filter_map(|i| i["name"].as_str().map(str::to_owned))
                        .collect::<Vec<_>>();
                    Some((items, s.inputs.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>()))
                })
                .unwrap_or_default();
            let mut value = match layer_value(overlay, file, camera, &items, &inputs) {
                Ok(Some(v)) => v,
                Ok(None) => continue,
                Err(e) => {
                    self.errors.push(format!("{scene}: {e}"));
                    continue;
                }
            };
            value["canvasId"] = canvas.into();
            value["sceneId"] = sid.clone().into();
            if let Err(e) = self.step("layer.create", &sid, value).await {
                self.errors.push(format!("{scene} / {file}: {e}"));
                continue;
            }
            let shown = if file == CAMERA {
                camera.unwrap_or_default().to_owned()
            } else {
                input_name(overlay, file)
            };
            self.done
                .push(trf("studio.build_layer", &[("name", &shown), ("scene", scene)]));
            if file == CAMERA {
                if let Some(r) = at {
                    self.fit(canvas, scene, &shown, r).await;
                }
            }
            self.order(canvas, scene, &names, at_plan).await;
        }
    }

    /// A layer added to a scene that already has some of the plan goes back to its place in it.
    async fn order(&mut self, canvas: &str, scene: &str, names: &[String], mine: usize) {
        refresh(self.engine).await;
        let found = self.read(|s| {
            let items = target_canvas(s, canvas).ok()?.layout["items"].as_array()?.clone();
            let (new, others) = items.split_last()?;
            if new["name"] != names[mine].as_str() {
                return None;
            }
            let others: Vec<String> = others
                .iter()
                .map(|i| i["name"].as_str().unwrap_or_default().to_owned())
                .collect();
            let to = slot(&others, names, mine)?;
            Some((oid("l", &[scene, &new["id"].as_i64()?.to_string()]), others.len() - to))
        });
        let Some((id, index)) = found else { return };
        let value = json!({"canvasId":canvas,"sceneId":oid("s",&[scene]),"index":index});
        if let Err(e) = self.step("layer.reorder", &id, value).await {
            self.errors.push(format!("{scene} / {}: {e}", names[mine]));
        }
    }

    async fn fit(&mut self, canvas: &str, scene: &str, source: &str, r: &Rect) {
        refresh(self.engine).await;
        let found = self.read(|s| {
            let t = target_canvas(s, canvas).ok()?;
            let base = t.base?;
            let item = t.layout["items"]
                .as_array()?
                .iter()
                .rev()
                .find(|i| i["name"] == source)?;
            let id = oid("l", &[scene, &item["id"].as_i64()?.to_string()]);
            let design = if canvas == "main" { MAIN } else { VERTICAL };
            let patch = cover(
                r,
                design,
                (f64::from(base.width), f64::from(base.height)),
                item["sourceWidth"].as_f64().unwrap_or_default(),
                item["sourceHeight"].as_f64().unwrap_or_default(),
            )?;
            Some((id, patch))
        });
        let Some((id, patch)) = found else {
            self.errors
                .push(trf("studio.build_camera_size", &[("name", source), ("scene", scene)]));
            return;
        };
        let value = json!({"canvasId":canvas,"sceneId":oid("s",&[scene]),"op":"patch","patch":patch});
        if let Err(e) = self.step("layer.transform", &id, value).await {
            self.errors.push(format!("{scene} / {source}: {e}"));
        }
    }
}

/// `studio.build`: `{overlay, camera?, scenes?}`; without scenes, the overlay's own `scenes.json`.
pub(super) async fn build(engine: &Rc<Engine>, conn: &str, value: &Value, origin: &str) -> Result<Value, String> {
    let overlay = value["overlay"]
        .as_str()
        .filter(|o| !o.is_empty())
        .ok_or_else(|| trf("studio.bad_value", &[("name", "overlay")]))?
        .to_owned();
    let scenes = {
        let c = engine.config();
        if !crate::overlays::list(&c).iter().any(|(g, _)| *g == overlay) {
            return Err(trf("studio.build_no_overlay", &[("name", &overlay)]));
        }
        if !c.http.auto_start {
            return Err(tr("overlays.server_off").into());
        }
        match &value["scenes"] {
            Value::Null => {
                let bytes = crate::groups::read_file(&c, &overlay, "scenes.json")
                    .ok_or_else(|| trf("studio.build_no_plan", &[("name", &overlay)]))?;
                plan(&serde_json::from_slice(&bytes).map_err(|_| trf("studio.bad_value", &[("name", "scenes.json")]))?)?
            }
            scenes => plan(&json!({"scenes": scenes}))?,
        }
    };
    let camera = value["camera"].as_str().filter(|c| !c.is_empty());
    let mut run = Run {
        engine,
        conn: conn.to_owned(),
        origin,
        done: Vec::new(),
        errors: Vec::new(),
    };
    refresh(engine).await;
    // A camera OBS doesn't have is said once, before anything is made.
    if let Some(camera) = camera {
        if run.read(|s| Some(s.inputs.iter().any(|(n, _)| n == camera))) != Some(true) {
            return Err(trf("studio.build_no_camera", &[("name", camera)]));
        }
    }
    let portrait = run.read(|s| s.portrait.as_ref().map(|p| p.canvas_id.clone()));
    for scene in &scenes {
        if !run.scene(&scene.name, "main").await {
            continue;
        }
        let vertical = match (&portrait, &scene.vertical) {
            (Some(canvas), Some(layers)) if run.scene(&scene.vertical_name, canvas).await => {
                Some((canvas.clone(), layers))
            }
            _ => None,
        };
        let linked = |canvas: &str| {
            SNAP.with_borrow(|all| {
                all.get(conn).is_some_and(|s| {
                    links::model(engine, conn, s).iter().any(|l| {
                        l["main"] == oid("s", &[&scene.name])
                            && l["vertical"] == oid("s", &[&scene.vertical_name])
                            && l["canvasId"] == canvas
                    })
                })
            })
        };
        if let Some((canvas, _)) = vertical.as_ref().filter(|(c, _)| !linked(c)) {
            let link = json!({"canvasId":canvas,"verticalId":oid("s",&[&scene.vertical_name])});
            match run.step("scene.link", &oid("s", &[&scene.name]), link).await {
                Ok(_) => run.done.push(trf(
                    "studio.build_link",
                    &[("name", &scene.name), ("vertical", &scene.vertical_name)],
                )),
                Err(e) => run.errors.push(format!("{}: {e}", scene.name)),
            }
        }
        run.place(
            &overlay,
            camera,
            "main",
            &scene.name,
            &scene.layers,
            scene.camera.as_ref(),
        )
        .await;
        if let Some((canvas, layers)) = vertical {
            run.place(
                &overlay,
                camera,
                &canvas,
                &scene.vertical_name,
                layers,
                scene.vertical_camera.as_ref(),
            )
            .await;
        }
    }
    crate::host::changed();
    Ok(
        json!({"overlay": overlay, "vertical": portrait.is_some(), "done": run.done, "errors": run.errors,
        "complete": run.errors.is_empty()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_reads_its_scenes_and_twins_and_refuses_paths_out() {
        let scenes = plan(&json!({"scenes":[
            {"name":"BRB","layers":["background.html","brb.html"],"vertical":["background-vertical.html"]},
            {"name":"Gaming","layers":["@camera","frame.html"],"camera":{"x":10,"y":20,"w":300,"h":200},"vertical":false},
            {"name":"Chat","layers":["chat.html"],"verticalName":"Chat 9:16"}
        ]}))
        .unwrap();
        assert_eq!(scenes[0].vertical_name, "Vertical BRB");
        assert_eq!(
            scenes[0].vertical.as_deref(),
            Some(&["background-vertical.html".to_owned()][..])
        );
        assert_eq!(scenes[1].vertical, None);
        assert_eq!(
            scenes[1].camera,
            Some(Rect {
                x: 10.,
                y: 20.,
                w: 300.,
                h: 200.
            })
        );
        assert_eq!(scenes[2].vertical_name, "Chat 9:16");
        assert_eq!(scenes[2].vertical, Some(vec!["chat.html".to_owned()]));
        assert!(plan(&json!({"scenes":[{"name":"X","layers":["../secret.html"]}]})).is_err());
        assert!(plan(&json!({"scenes":[]})).is_err());
        assert!(plan(&json!({"scenes":[{"layers":[]}]})).is_err());
    }

    #[test]
    fn a_layer_is_made_once_reused_after_and_skipped_when_the_scene_has_it() {
        assert_eq!(input_name("Matrix", "frame-vertical.html"), "Matrix frame vertical");
        let made = layer_value("Matrix", "frame.html", None, &[], &[]).unwrap().unwrap();
        assert_eq!(
            made,
            json!({"kind":"overlay","name":"Matrix frame","group":"Matrix","file":"frame.html"})
        );
        let inputs = vec!["Matrix frame".to_owned(), "Webcam".to_owned()];
        let reused = layer_value("Matrix", "frame.html", None, &[], &inputs)
            .unwrap()
            .unwrap();
        assert_eq!(reused, json!({"kind":"existing","sourceId":oid("i",&["Matrix frame"])}));
        let here = vec!["Matrix frame".to_owned()];
        assert_eq!(layer_value("Matrix", "frame.html", None, &here, &inputs).unwrap(), None);
        // The camera goes in only when the person named one, and only one OBS has.
        assert_eq!(layer_value("Matrix", CAMERA, None, &[], &inputs).unwrap(), None);
        let cam = layer_value("Matrix", CAMERA, Some("Webcam"), &[], &inputs)
            .unwrap()
            .unwrap();
        assert_eq!(cam["sourceId"], oid("i", &["Webcam"]));
        assert!(layer_value("Matrix", CAMERA, Some("Nope"), &[], &inputs)
            .unwrap_err()
            .contains("Nope"));
    }

    #[test]
    fn a_layer_added_later_goes_back_to_its_place_in_the_plan() {
        let plan: Vec<String> = ["bg", "Camera", "frame", "alerts"].map(String::from).to_vec();
        let have = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // The camera, added after the rest, goes right above the background.
        assert_eq!(slot(&have(&["bg", "frame", "alerts"]), &plan, 1), Some(1));
        // A user's own layer above everything stays above.
        assert_eq!(slot(&have(&["bg", "frame", "alerts", "Mine"]), &plan, 1), Some(1));
        // Nothing of the plan under it: under the lowest that goes over it.
        assert_eq!(slot(&have(&["Game", "frame", "alerts"]), &plan, 1), Some(1));
        // Already the top of the plan, or a fresh scene: stays.
        assert_eq!(slot(&have(&["bg", "Camera", "frame"]), &plan, 3), None);
        assert_eq!(slot(&have(&["Game"]), &plan, 1), None);
    }

    #[test]
    fn the_camera_fills_its_frame_cropping_evenly_on_any_canvas_size() {
        let r = Rect {
            x: 100.,
            y: 50.,
            w: 800.,
            h: 450.,
        };
        // A 4:3 camera in a 16:9 frame on a 1280x720 canvas: scaled to the width, top and bottom cropped.
        let p = cover(&r, MAIN, (1280., 720.), 640., 480.).unwrap();
        let k: f64 = 1280. / 1920.;
        assert_eq!(p["positionX"], (100. * k).round());
        let s = p["scaleX"].as_f64().unwrap();
        assert!((s * 640. - 800. * k).abs() < 1e-6);
        let shown = (480. - 2. * p["cropTop"].as_f64().unwrap()) * s;
        assert!((shown - 450. * k).abs() <= 2. * s, "{p}");
        assert_eq!(p["cropLeft"], 0.);
        assert_eq!(cover(&r, MAIN, MAIN, 0., 0.), None);
    }
}
