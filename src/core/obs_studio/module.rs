//! The optional Streamerz module for OBS (`plugins/obs`, docs/OBS-MODULE.md): requests on the existing
//! OBS connection, under the vendor `streamerz`. Without it, OBS answers that the vendor is missing.

use super::{ask, vendor_missing, ObsPort};
use serde_json::{json, Value};

pub(super) const VENDOR: &str = "streamerz";

/// One module request: its answer, or "missing" (no module in this OBS) or "failed".
pub(super) async fn call(port: &dyn ObsPort, conn: &str, kind: &str, params: Value) -> Result<Value, &'static str> {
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
