//! Keep measurements out of the preview. Sample only on open or request.
use super::*;

fn sample_row(index: usize, sample: &Value) -> Value {
    let mut name = text(&sample["source"]).to_owned();
    if !text(&sample["filter"]).is_empty() {
        name.push_str(&format!(" / {}", text(&sample["filter"])));
    }
    let ms = |v: &Value| {
        v.as_f64().map_or_else(
            || tr("studio.profile_unavailable").to_owned(),
            |n| streamerz_common::fmt::shown_decimal(n, 2),
        )
    };
    json!({"id":index.to_string(),"cells":[
        {"text":name,"health":if sample["heavy"]==true{"attention"}else{"up"}},
        {"text":ms(&sample["cpuMs"])},{"text":ms(&sample["gpuMs"])}
    ]})
}

impl Sections {
    fn performance_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let st = &self.model["studio"];
        let t = &st["telemetry"];
        let mut body = stack_col();
        if t["fps"].is_number() {
            let stats = trf(
                "studio.stats",
                &[
                    ("fps", &format!("{:.0}", num(&t["fps"]))),
                    (
                        "ms",
                        &streamerz_common::fmt::shown_decimal(num(&t["renderMs"]).into(), 1),
                    ),
                ],
            );
            body = body.child(heading(&stats, cx));
        }
        body = body.child(notice::note(tr("studio.profile_guide"), cx));
        let report = &st["profile"];
        let samples = list(&report["rows"]);
        let msg = match text(&report["state"]) {
            "missing" => return body.child(self.module_setup(cx)),
            "failed" => Some("studio.failed"),
            "ready" if samples.is_empty() => Some("studio.profile_empty"),
            "ready" => None,
            _ => Some("studio.measuring"),
        };
        if let Some(key) = msg {
            return body.child(notice::info(tr(key), cx));
        }
        let w = dialog::fit_width(680., window) - 2. * SPACE_LG;
        let cols = vec![
            json!({"key":"name","label":tr("studio.profile_source"),"width":w-208.}),
            json!({"key":"cpu","label":tr("studio.profile_cpu"),"width":104}),
            json!({"key":"gpu","label":tr("studio.profile_gpu"),"width":104}),
        ];
        let rows = samples.iter().enumerate().map(|(i, s)| sample_row(i, s)).collect();
        let budget = streamerz_common::fmt::shown_decimal(num(&report["budgetMs"]).into(), 2);
        body = body.child(notice::note(&trf("studio.profile_budget", &[("ms", &budget)]), cx));
        if report["truncated"] == true {
            body = body.child(notice::note(tr("studio.profile_limit"), cx));
        }
        body.child(self.studio_columns_table("performance", cols, rows, (w, 10), window, cx))
    }

    pub(super) fn performance_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        self.studio_send("studio.profile", "", json!({}));
        window.open_dialog(cx, move |shell, window, cx| {
            let (body, busy) = page
                .update(cx, |p, cx| {
                    (
                        p.performance_body(window, cx),
                        p.model["studio"]["profile"]["state"] == "measuring",
                    )
                })
                .unwrap_or_else(|_| (stack_col(), true));
            let owner = page.clone();
            let measure = Button::new("sample")
                .small()
                .label(tr("studio.sample"))
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |p, _| p.studio_send("studio.profile", "", json!({})));
                });
            let close = Button::new("close-performance")
                .small()
                .primary()
                .label(tr("dialogs.close"))
                .on_click(|_, window, cx| dialog::dismiss(window, cx));
            let content = div()
                .id("performance-body")
                .max_h(px(dialog::fit_height(180., 160., 560., window)))
                .overflow_y_scroll()
                .child(body);
            dialog::shell(shell, tr("studio.profile"), 680., window, cx)
                .child(dialog::body(content))
                .footer(dialog::footer(Some(measure.into_any_element()), close, cx))
        });
    }
}
