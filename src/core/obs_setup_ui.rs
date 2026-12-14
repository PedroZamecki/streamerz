//! OBS setup backup dialogs. Only display fields cross into the renderer.
use super::super::pages::size;
use super::super::prompts::{self, Selection};
use crate::i18n::{tr, trf};
use serde_json::{json, Value};

pub(super) fn label(kind: &str) -> &'static str {
    tr(match kind {
        "scenes" => "obs_setup.scenes",
        "profiles" => "obs_setup.profiles",
        "media" => "obs_setup.media",
        "settings" => "obs_setup.settings",
        "actions" => "obs_setup.actions",
        "community" => "obs_setup.community",
        "overlays" => "obs_setup.overlays",
        "sounds" => "obs_setup.sounds",
        _ => return "",
    })
}

fn usage(quota: &Value) -> String {
    trf(
        "obs_setup.usage",
        &[
            ("used", &size(quota["usedBytes"].as_u64().unwrap_or_default())),
            ("limit", &size(quota["limitBytes"].as_u64().unwrap_or_default())),
            ("count", &quota["maxSnapshots"].as_u64().unwrap_or_default().to_string()),
        ],
    )
}

fn checklist(sizes: &[(&str, u64)], online: Option<&Value>) -> Selection {
    let restricted = online.is_some_and(|q| q["media"] != true);
    let mut text = online.map(usage).unwrap_or_default();
    if restricted {
        text.push(' ');
        text.push_str(tr("obs_setup.media_not_in_plan"));
    }
    let rows = sizes
        .iter()
        .map(|&(kind, bytes)| {
            let disabled = restricted && matches!(kind, "media" | "sounds");
            json!({"id":kind, "label":label(kind), "detail":size(bytes), "checked":!disabled, "disabled":disabled})
        })
        .collect();
    Selection {
        title: tr(if online.is_some() {
            "obs_setup.choose_online"
        } else {
            "obs_setup.choose_local"
        })
        .into(),
        text,
        rows,
        checklist: true,
        yes: tr(if online.is_some() {
            "obs_setup.encrypt_upload"
        } else {
            "obs_setup.back_up"
        })
        .into(),
    }
}

pub(super) async fn choose(sizes: &[(&str, u64)], online: Option<&Value>) -> Option<Vec<String>> {
    let answer = prompts::selection(checklist(sizes, online)).await;
    answer
        .as_array()?
        .iter()
        .map(|id| id.as_str().map(str::to_owned))
        .collect()
}

pub(super) async fn unlock() -> Option<String> {
    prompts::secret(
        tr("obs_setup.passphrase").into(),
        tr("obs_setup.passphrase_help").into(),
    )
    .await
}

fn snapshot_label(snapshot: &Value) -> String {
    format!(
        "{} ({})",
        crate::fmt::shown_when(snapshot["made"].as_i64().unwrap_or_default()),
        size(snapshot["size"].as_u64().unwrap_or_default())
    )
}

pub(super) async fn browse(quota: &Value, snapshots: &[Value]) -> Option<(String, String)> {
    let mut text = usage(quota);
    text.push(' ');
    text.push_str(tr(if snapshots.is_empty() {
        "obs_setup.online_empty"
    } else {
        "obs_setup.retention"
    }));
    let rows = snapshots
        .iter()
        .filter_map(|snapshot| {
            let id = snapshot["id"].as_str()?;
            let kinds = snapshot["kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(label)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            Some(json!({"label":snapshot_label(snapshot),"detail":kinds,"buttons":[
                {"id":format!("download:{id}"),"label":tr("obs_setup.download"),"icon":"download"},
                {"id":format!("delete:{id}"),"label":tr("btn.delete"),"icon":"trash-2"}
            ]}))
        })
        .collect();
    let answer = prompts::selection(Selection {
        title: tr("obs_setup.online").into(),
        text,
        rows,
        checklist: false,
        yes: tr("obs_setup.make_online").into(),
    })
    .await;
    if answer == true {
        return Some(("make".into(), String::new()));
    }
    let (action, id) = answer.as_str()?.split_once(':')?;
    if action == "delete" {
        let snapshot = snapshots.iter().find(|s| s["id"] == id)?;
        let question = trf("obs_setup.delete_online", &[("name", &snapshot_label(snapshot))]);
        let confirm = prompts::confirm(question, tr("dialogs.cancel"), tr("btn.delete"));
        crate::host::prompts_changed();
        if !confirm.await.ok()? {
            return None;
        }
    }
    Some((action.into(), id.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_matches_the_advertised_decimal_megabytes() {
        for (limit, text) in [(5_000_000, "5 MB"), (100_000_000, "100 MB"), (300_000_000, "300 MB")] {
            let summary = usage(&json!({"usedBytes": 1_500_000, "limitBytes": limit, "maxSnapshots": 1}));
            assert!(summary.contains(text) && summary.contains("1.5 MB"));
        }
    }

    #[test]
    fn media_restrictions_apply_only_to_online_copies() {
        let sizes = [("scenes", 40), ("media", 20), ("sounds", 10)];
        let free = checklist(&sizes, Some(&json!({"media":false,"salt":"private"})));
        assert!(!serde_json::to_string(&free).unwrap().contains("private"));
        assert_eq!(free.rows[0]["checked"], true);
        for row in &free.rows[1..] {
            assert_eq!(row["checked"], false);
            assert_eq!(row["disabled"], true);
        }
        for quota in [None, Some(json!({"media":true}))] {
            assert!(checklist(&sizes, quota.as_ref())
                .rows
                .iter()
                .all(|r| r["checked"] == true));
        }
    }
}
