//! An explicit sample over the existing OBS connection. The optional OBS module
//! owns the deadline, even if this client disconnects before the second call.

use super::{ask, connected, generation, now_ms, vendor_missing, Engine, ObsPort};
use crate::i18n::tr;
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc, time::Duration};

const VENDOR: &str = "streamerz-profiler";
const MAX_ROWS: usize = 128;

struct Snapshot {
    connection: String,
    generation: u64,
    report: Value,
}

thread_local! {
    // Retain just one report, never a history of user-chosen source names.
    static LAST: RefCell<Option<Snapshot>> = const { RefCell::new(None) };
}

pub(super) fn latest(conn: Option<&str>) -> Value {
    LAST.with_borrow(|last| {
        last.as_ref()
            .filter(|s| Some(s.connection.as_str()) == conn && s.generation == generation(&s.connection))
            .map_or(Value::Null, |s| s.report.clone())
    })
}

fn report(data: &Value) -> Option<Value> {
    let budget = data["budgetMs"].as_f64().filter(|n| (0.1..=1000.0).contains(n))?;
    let raw = data["rows"].as_array()?;
    let mut rows = Vec::new();
    for row in raw.iter().take(512) {
        let name = |key: &str| row[key].as_str().filter(|s| s.len() <= 1024);
        let ms = |key: &str| row[key].as_u64().map(|ns| ns as f64 / 1_000_000.);
        let source = name("source")?;
        if source.is_empty() {
            return None;
        }
        let filter = name("filter")?;
        let tick = ms("tickNs")?;
        let cpu = ms("cpuNs")? + tick;
        let gpu = Some(ms("gpuNs")?).filter(|n| *n > 0.);
        let cost = cpu.max(gpu.unwrap_or_default());
        rows.push((
            cost,
            json!({
                "source":source,"filter":filter,"tickMs":tick,"cpuMs":cpu,"gpuMs":gpu,
                "heavy":cost >= budget / 4.
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let rows = rows.into_iter().take(MAX_ROWS).map(|(_, row)| row).collect::<Vec<_>>();
    Some(json!({"state":"ready", "measuredAt":now_ms(), "budgetMs":budget,
        "rows":rows,"truncated":raw.len()>MAX_ROWS || data["truncated"]==true}))
}

async fn request(port: &dyn ObsPort, conn: &str, kind: &str, params: Value) -> Result<Value, &'static str> {
    let mut response = ask(
        port,
        conn,
        "CallVendorRequest",
        json!({"vendorName":VENDOR, "requestType":kind, "requestData":params}),
    )
    .await
    .map_err(|e| if vendor_missing(&e) { "missing" } else { "failed" })?;
    response.get_mut("responseData").map(Value::take).ok_or("failed")
}

async fn measure(port: &dyn ObsPort, conn: &str, epoch: u64) -> Result<Value, &'static str> {
    let start = request(port, conn, "begin", json!({})).await?;
    // An existing profiling session can be read directly, without changing it.
    if start["state"] == "ready" {
        return report(&start).ok_or("failed");
    }
    let token = start["token"].as_u64().filter(|t| *t > 0).ok_or("failed")?;
    // One sampling interval. No repeated reads, even if the remote session ends.
    tokio::time::sleep(Duration::from_secs(1)).await;
    if epoch != generation(conn) {
        return Err("failed");
    }
    let data = request(port, conn, "read", json!({"token":token})).await?;
    if data["state"] != "ready" || data["token"] != token {
        return Err("failed");
    }
    report(&data).ok_or("failed")
}

pub(super) async fn sample(engine: &Rc<Engine>, conn: &str) -> Result<Value, String> {
    let port = connected(engine, conn)?;
    let epoch = generation(conn);
    let busy = LAST.with_borrow_mut(|last| {
        if last
            .as_ref()
            .is_some_and(|s| s.report["state"] == "measuring" && s.generation == generation(&s.connection))
        {
            return true;
        }
        *last = Some(Snapshot {
            connection: conn.into(),
            generation: epoch,
            report: json!({"state":"measuring"}),
        });
        false
    });
    if busy {
        return Err(tr("studio.pending").into());
    }
    // A cancelled request must not leave the dialog stuck in the measuring state.
    struct Pending<'a>(&'a str, u64);
    impl Drop for Pending<'_> {
        fn drop(&mut self) {
            LAST.with_borrow_mut(|last| {
                if let Some(s) = last {
                    if s.connection == self.0 && s.generation == self.1 && s.report["state"] == "measuring" {
                        s.report = json!({"state":"failed"});
                    }
                }
            });
            crate::host::changed();
        }
    }
    let _pending = Pending(conn, epoch);
    crate::host::changed();
    let result = measure(port.as_ref(), conn, epoch)
        .await
        .unwrap_or_else(|state| json!({"state":state}));
    if generation(conn) != epoch {
        return Err(tr("studio.changed").into());
    }
    LAST.with_borrow_mut(|last| {
        if let Some(s) = last {
            if s.connection == conn && s.generation == epoch {
                s.report = result.clone();
            }
        }
    });
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_by_frame_cost_without_adding_cpu_to_gpu() {
        let data = json!({"budgetMs":20., "rows":[
            {"source":"Camera","filter":"","tickNs":1_000_000,"cpuNs":3_000_000,"gpuNs":4_000_000},
            {"source":"Camera","filter":"Blur","tickNs":0,"cpuNs":100,"gpuNs":5_000_000},
            {"source":"Chat","filter":"","tickNs":0,"cpuNs":200,"gpuNs":0,"settings":"private"}
        ]});
        let result = report(&data).unwrap();
        let rows = &result["rows"];
        assert_eq!(rows[0]["filter"], "Blur");
        assert_eq!(rows[0]["heavy"], true);
        assert_eq!(rows[1]["cpuMs"], 4.);
        assert_eq!(rows[1]["heavy"], false);
        assert!(rows[2]["gpuMs"].is_null());
        assert!(!result.to_string().contains("private"));
    }

    #[test]
    fn incomplete_samples_are_never_treated_as_free_sources() {
        assert!(report(&json!({"budgetMs":20.,"rows":[{"source":"Camera","filter":""}]})).is_none());
        assert!(report(&json!({"budgetMs":0,"rows":[]})).is_none());
    }

    #[test]
    fn retain_the_heaviest_rows_even_when_the_report_is_full() {
        let data = json!({"budgetMs":33., "rows":(0..=MAX_ROWS)
            .map(|i| json!({"source":format!("Layer {i}"), "filter":"", "tickNs":0,"cpuNs":i, "gpuNs":0}))
            .collect::<Vec<_>>()});
        let result = report(&data).unwrap();
        assert_eq!(result["rows"].as_array().unwrap().len(), MAX_ROWS);
        assert_eq!(result["rows"][0]["source"], format!("Layer {MAX_ROWS}"));
        assert_eq!(result["truncated"], true);
    }

    #[tokio::test]
    async fn reject_unexpected_responses_without_a_second_call() {
        let port = crate::ports::fakes::FakeObs::default();
        port.answer("CallVendorRequest", json!("unexpected"));
        assert_eq!(measure(&port, "main", generation("main")).await.unwrap_err(), "failed");
        assert_eq!(port.requests("CallVendorRequest").len(), 1);
    }

    #[test]
    fn cancellation_allows_a_new_sample_and_success_is_scoped_to_the_connection() {
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let port = Rc::new(crate::ports::fakes::FakeObs::default());
            port.connected.set(true);
            port.answer("CallVendorRequest", json!({"responseData":{"token":123}}));
            engine.set_obs(port.clone());
            let task = tokio::task::spawn_local({
                let engine = engine.clone();
                async move { sample(&engine, "main").await }
            });
            tokio::task::yield_now().await;
            assert_eq!(latest(Some("main"))["state"], "measuring");
            assert!(sample(&engine, "main").await.is_err());
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
            assert_eq!(latest(Some("main"))["state"], "failed");

            let params = json!({"connectionId":"main"});
            let (result, ()) = tokio::join!(
                super::super::run(&engine, "studio.profile", "", &params, "mcp"),
                async {
                    tokio::task::yield_now().await;
                    port.answer(
                        "CallVendorRequest",
                        json!({"responseData":{"token":123,"state":"ready","rows":[],"budgetMs":20.}}),
                    );
                }
            );
            assert_eq!(result.unwrap()["state"], "ready");
            assert_eq!(latest(Some("main"))["state"], "ready");
            assert!(latest(Some("other")).is_null());
            let requests = port.requests("CallVendorRequest");
            assert_eq!(requests.len(), 3);
            assert_eq!(
                requests[2],
                json!({"vendorName":VENDOR,"requestType":"read","requestData":{"token":123}})
            );
        });
    }

    #[tokio::test]
    async fn existing_profiler_needs_only_one_read() {
        let port = crate::ports::fakes::FakeObs::default();
        port.answer(
            "CallVendorRequest",
            json!({"responseData":{"state":"ready","budgetMs":16.67,"rows":[]}}),
        );
        let result = measure(&port, "main", generation("main")).await.unwrap();
        assert_eq!(result["state"], "ready");
        assert_eq!(
            port.requests("CallVendorRequest"),
            [json!({"vendorName":VENDOR,"requestType":"begin","requestData":{}})]
        );
    }
}
