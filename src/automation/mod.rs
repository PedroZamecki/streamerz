//! Toolkit-independent automation metadata used by every application adapter.

pub mod catalog;
pub mod edits;
pub mod entities;
pub mod labels;
pub mod limits;
pub mod pick_icons;
pub mod requirements;
pub mod schema;

use serde_json::{json, Value};

pub fn action_from_item(mut item: crate::model::Obj) -> Result<crate::model::Action, String> {
    item.entry("enabled").or_insert(true.into());
    item.entry("queue").or_insert(crate::engine::DEFAULT_QUEUE.into());
    let mut action: crate::model::Action =
        serde_json::from_value(Value::Object(item)).map_err(|error| format!("not an action: {error}"))?;
    for trigger in &mut action.triggers {
        prepare_step(trigger, false)?;
    }
    for subaction in &mut action.sub_actions {
        prepare_step(subaction, true)?;
    }
    crate::edit::renumber(&mut action.sub_actions);
    Ok(action)
}

fn prepare_step(step: &mut crate::model::Obj, subaction: bool) -> Result<(), String> {
    let (kind, table) = if subaction {
        ("sub-action", crate::types::SUB_ACTIONS)
    } else {
        ("trigger", crate::types::TRIGGERS)
    };
    let value = step.get("type").ok_or_else(|| format!("{kind} type is required"))?;
    let code = value.as_u64().and_then(|n| u32::try_from(n).ok());
    if code.and_then(|code| crate::types::name(table, code)).is_none() {
        return Err(format!("unknown {kind} type {value}"));
    }
    if step.get("id").and_then(Value::as_str).is_none_or(str::is_empty) {
        step.insert("id".into(), crate::engine::uuid().into());
    }
    if subaction {
        if let Some(children) = step.get_mut("subActions") {
            for child in children.as_array_mut().ok_or("subActions must be an array")? {
                prepare_step(child.as_object_mut().ok_or("sub-action must be an object")?, true)?;
            }
        }
    }
    Ok(())
}

/// Describe a stored automation type without starting a window or connecting to a service.
/// The same schema drives frontend forms and MCP, including preserved imported fields.
pub fn describe(kind: &str, code: u32) -> Result<Value, String> {
    if !matches!(kind, "subaction" | "trigger") {
        return Err(format!("unknown automation kind {kind}"));
    }
    let code = u64::from(code);
    let sub = kind == "subaction";
    let table = if sub {
        crate::types::SUB_ACTIONS
    } else {
        crate::types::TRIGGERS
    };
    let name = crate::types::name(table, code as u32).ok_or(format!("no {} {code}", kind))?;
    use self::{catalog as picker, schema as forms};
    let cat = if sub {
        String::new()
    } else {
        picker::trigger_categorize(name)
    };
    let (about, fields, new) = if sub {
        (
            picker::sub_action_description(code as u32, name, &cat),
            forms::sub_fields(code),
            Value::Object(crate::edit::new_sub(code)),
        )
    } else {
        let title = picker::trigger_clean_title(name);
        (
            picker::trigger_description(code as u32, name, &title, &cat),
            forms::trigger_fields(code),
            Value::Object(crate::edit::new_trigger(code as u32)),
        )
    };
    let form_state = match fields {
        Some([]) => "no_settings",
        Some(_) => "form",
        None => "json",
    };
    let fields: Vec<Value> = fields
        .unwrap_or(&[])
        .iter()
        .filter(|f| !f.0.is_empty())
        .map(|(k, l, w)| json!({"key": k, "label": forms::field_label(l), "holds": w.about()}))
        .collect();

    let item_kind = requirements::Kind::parse(kind).ok_or(format!("unknown automation kind {kind}"))?;
    let needs = requirements::needs_json(&requirements::of(item_kind, code as u32));
    let docs = crate::docs::entry(kind, code as u32)
        .map(|e| e.text)
        .unwrap_or_default();
    Ok(
        json!({"code": code, "name": name, "about": about, "fields": fields, "new": new, "docs": docs,
    "formState": form_state, "available": crate::docs::available(kind, code as u32), "needs": needs, "limit": limits::note(item_kind,code as u32),
    "preservedFields": if sub { forms::preserved_fields(code) } else { &[][..] },
    "note": if form_state == "json" { "Advanced JSON editing; see the built-in reference for limitations." } else { "" }}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stored_type_has_a_headless_description() {
        for (kind, table) in [
            ("trigger", crate::types::TRIGGERS),
            ("subaction", crate::types::SUB_ACTIONS),
        ] {
            for &(code, name) in table {
                let value = describe(kind, code).unwrap();
                assert_eq!(value["name"], name);
                let description = value["about"].as_str().unwrap();
                assert!(!name.trim().is_empty(), "{kind} {code}");
                assert!(!description.trim().is_empty(), "{kind} {code} {name}");
                assert!(
                    !name.contains(['\u{2013}', '\u{2014}']) && !description.contains(['\u{2013}', '\u{2014}']),
                    "{kind} {code} {name}: {description}"
                );
                assert_eq!(value["new"]["type"], code);
                assert!(value["fields"].is_array());
                assert!(value["needs"].is_array());
                assert!(matches!(
                    value["formState"].as_str(),
                    Some("form" | "no_settings" | "json")
                ));
            }
        }
    }

    #[test]
    fn invalid_types_are_rejected_instead_of_describing_a_different_kind() {
        assert!(describe("invalid", 10).is_err());
        assert!(describe("subaction", u32::MAX).is_err());
        assert!(describe("trigger", u32::MAX).is_err());
    }
}
