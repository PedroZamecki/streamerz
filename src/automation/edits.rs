//! Parse form edits in the core. Frontends send changed fields, never persistence rules.

use super::schema::{field_label, parse_duration_field, F, W};
use crate::model::Obj;
use serde_json::{json, Value};

pub fn shown(widget: &W, value: Option<&Value>) -> Value {
    match widget {
        // A switch may follow a setting of its group ("%group.questions%").
        W::Bool if follows(value) => text(value).into(),
        W::Bool => Value::Bool(value.and_then(Value::as_bool).unwrap_or(false)),
        W::Bit(bit) => Value::Bool(value.and_then(Value::as_u64).unwrap_or(0) & bit != 0),
        W::Pick(_) => value.cloned().unwrap_or(json!(0)),
        W::Duration(unit) => value
            .and_then(Value::as_u64)
            .map(|number| Value::String(crate::groups::format_duration(number.saturating_mul(*unit))))
            .unwrap_or_else(|| text(value).into()),
        W::Lines => value
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .map(|value| text(Some(value)))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
            .into(),
        W::Map => value
            .and_then(Value::as_object)
            .map(|values| {
                values
                    .iter()
                    .map(|(key, value)| format!("{key}={}", text(Some(value))))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
            .into(),
        W::MouseButton => value.and_then(Value::as_u64).unwrap_or(0).into(),
        W::Checks(_) => value.filter(|v| v.is_array()).cloned().unwrap_or_else(|| json!([])),
        _ => text(value).replace("\r\n", "\n").into(),
    }
}

/// Whether a switch holds a variable and not on or off.
pub fn follows(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|text| text.contains('%'))
}

fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(value)) => value.clone(),
        Some(value) => value.to_string(),
    }
}

pub const SECRET_MASK: &str = "[redacted]";

pub fn keep_secrets(item: &mut Obj, original: &Obj, keys: impl Iterator<Item = &'static str>) {
    for key in keys {
        if item
            .get(key)
            .is_none_or(|value| value.is_null() || matches!(value.as_str(), Some("" | SECRET_MASK)))
        {
            if let Some(old) = original.get(key) {
                item.insert(key.into(), old.clone());
            } else if item
                .get(key)
                .is_some_and(|value| value == SECRET_MASK || value.is_null())
            {
                item.shift_remove(key);
            }
        }
    }
}

pub fn apply(fields: &[F], original: &Obj, changes: &[Value]) -> Result<Obj, String> {
    let mut draft = original.clone();
    let mut seen = std::collections::HashSet::with_capacity(changes.len());
    for change in changes {
        let index = change["field"]
            .as_u64()
            .and_then(|field| usize::try_from(field).ok())
            .ok_or_else(|| crate::i18n::tr("forms.invalid_field").to_owned())?;
        if !seen.insert(index) {
            return Err(crate::i18n::tr("forms.invalid_field").into());
        }
        let field = fields
            .get(index)
            .ok_or_else(|| crate::i18n::tr("forms.invalid_field").to_owned())?;
        let (key, label, widget) = field;
        if key.is_empty() {
            return Err(crate::i18n::tr("forms.invalid_field").into());
        }
        let value = &change["value"];
        // Unchanged controls must keep missing fields, numeric types and imported unknown data.
        if *value == shown(widget, original.get(*key)) || (matches!(widget, W::Secret) && value.is_null()) {
            continue;
        }
        let invalid = || crate::i18n::trf("forms.invalid_value", &[("label", field_label(label))]);
        let input = || value.as_str().ok_or_else(invalid);
        let parsed = match widget {
            W::Bool => match value.as_str().map(str::trim) {
                Some(typed) if typed.contains('%') => typed.into(),
                Some("true" | "True") => true.into(),
                Some("" | "false" | "False") => false.into(),
                _ => value.as_bool().ok_or_else(invalid)?.into(),
            },
            W::Bit(bit) => {
                let enabled = value.as_bool().ok_or_else(invalid)?;
                let flags = draft.get(*key).and_then(Value::as_u64).unwrap_or(0) & !bit;
                (if enabled { flags | bit } else { flags }).into()
            }
            // A slider gives a number, a box its text.
            W::Int if value.is_number() => {
                if let Some(number) = value.as_i64() {
                    number.into()
                } else if let Some(number) = value.as_f64().filter(|_| value.is_f64()) {
                    let number = number.round();
                    if !(i64::MIN as f64..-(i64::MIN as f64)).contains(&number) {
                        return Err(invalid());
                    }
                    (number as i64).into()
                } else {
                    return Err(invalid());
                }
            }
            W::Num if value.is_number() => value.clone(),
            W::Int => {
                let input = input()?.trim();
                if input.is_empty() {
                    json!(0)
                } else {
                    input
                        .parse::<i64>()
                        .map(Value::from)
                        .map_err(|_| crate::i18n::trf("forms.whole_number", &[("label", field_label(label))]))?
                }
            }
            W::Num => {
                let input = input()?.trim();
                let number = if input.is_empty() {
                    0.0
                } else {
                    input
                        .parse::<f64>()
                        .map_err(|_| crate::i18n::trf("forms.number", &[("label", field_label(label))]))?
                };
                serde_json::Number::from_f64(number)
                    .map(Value::Number)
                    .ok_or_else(invalid)?
            }
            W::Pick(options) => {
                let index = value
                    .as_u64()
                    .filter(|index| *index < options.len() as u64)
                    .ok_or_else(invalid)?;
                index.into()
            }
            W::Duration(unit) => parse_duration_field(input()?, *unit)?,
            W::Multi => input()?.replace("\r\n", "\n").replace('\n', "\r\n").into(),
            W::Lines => {
                if let Some(values) = value.as_array() {
                    if !values.iter().all(Value::is_string) {
                        return Err(invalid());
                    }
                    Value::Array(values.clone())
                } else {
                    input()?.lines().map(Value::from).collect()
                }
            }
            W::Map => Value::Object(
                input()?
                    .lines()
                    .filter_map(|line| line.split_once('='))
                    .map(|(key, value)| (key.trim().to_owned(), value.into()))
                    .filter(|(key, _)| !key.is_empty())
                    .collect(),
            ),
            W::Expression(_)
            | W::Suggest(_)
            | W::Entity(_)
            | W::ActionGroup
            | W::Overlay
            | W::CommandGroup
            | W::Who
            | W::Message(_)
            | W::Color => input()?.trim().into(),
            W::Checks(options) => {
                let ticked = value.as_array().ok_or_else(invalid)?;
                let ticked: Vec<&str> = ticked.iter().filter_map(Value::as_str).collect();
                Value::Array(
                    options
                        .iter()
                        .filter(|o| ticked.contains(o))
                        .map(|o| Value::from(*o))
                        .collect(),
                )
            }
            W::Action
            | W::Queue
            | W::Timer
            | W::FileWatcher
            | W::FileTail
            | W::Command
            | W::UserGroup
            | W::UserGroupId
            | W::Client
            | W::Server
            | W::ObsConnection
            | W::SlobsConnection
            | W::Sub
            | W::Trigger => {
                let input = input()?.trim();
                if input.is_empty() {
                    draft.shift_remove(*key);
                    continue;
                }
                input.into()
            }
            W::Text | W::Secret => input()?.into(),
            W::MouseButton => value.as_u64().filter(|button| *button <= 5).ok_or_else(invalid)?.into(),
            W::Keys => {
                let key = &value["key"];
                let code = key.as_i64().or_else(|| key.as_str()?.parse().ok());
                // An explicit zero turns an existing shortcut off. A new trigger needs a key.
                let code = code
                    .filter(|code| *code != 0 || original.contains_key("keyCode"))
                    .ok_or_else(invalid)?;
                // A mask, or a check box for each.
                let modifiers = match value["modifiers"].as_u64() {
                    Some(mask) => mask,
                    None if value["ctrl"].is_boolean() => crate::hotkeys::mask_of(value),
                    None => return Err(invalid()),
                };
                draft.insert("modifierMask".into(), modifiers.into());
                code.into()
            }
            W::Access(_) => return Err(crate::i18n::tr("forms.invalid_field").into()),
        };
        match draft.get_mut(*key) {
            Some(value) => *value = parsed,
            None => {
                let at = draft
                    .keys()
                    .position(|key| ["subActions", "id"].contains(&key.as_str()))
                    .unwrap_or(draft.len());
                draft.shift_insert(at, (*key).into(), parsed);
            }
        }
    }
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use W::*;

    #[test]
    fn clear_turns_a_saved_trigger_off_without_removing_it() {
        let fields = &[("keyCode", "field.keys", Keys)];
        let changes = &[json!({"field":0,"value":{"key":"0","ctrl":false}})];
        assert!(apply(fields, &Obj::new(), changes).is_err());
        let original = json!({"keyCode":65, "modifierMask":2, "id":"same"});
        let edited = apply(fields, original.as_object().unwrap(), changes).unwrap();
        assert_eq!(Value::Object(edited), json!({"keyCode":0,"modifierMask":0,"id":"same"}));
    }

    #[test]
    fn integer_edits_preserve_precision_and_reject_overflow() {
        let fields = &[("count", "Count", Int)];
        let change = |value| apply(fields, &Obj::new(), &[json!({"field": 0, "value": value})]);
        for value in [i64::MIN, 9_007_199_254_740_993, i64::MAX] {
            assert_eq!(change(json!(value)).unwrap()["count"], value);
        }
        assert_eq!(change(json!(2.6)).unwrap()["count"], 3);
        assert!(change(json!(u64::MAX)).is_err());
        assert!(change(json!(9_223_372_036_854_775_808.0)).is_err());
    }

    #[test]
    fn edits_preserve_unknown_fields_missing_defaults_and_other_flags() {
        let fields: &[F] = &[
            ("name", "Name", Text),
            ("enabled", "Enabled", Bool),
            ("sources", "Twitch", Bit(1)),
            ("sources", "Kick", Bit(2)),
            ("count", "Count", Int),
        ];
        let original = json!({"id": "original", "name": "name", "sources": 8, "count": 7, "unknown": {"keep": true}})
            .as_object()
            .unwrap()
            .clone();
        let changed = apply(
            fields,
            &original,
            &[
                json!({"field":0,"value":"edited"}),
                json!({"field":1,"value":false}),
                json!({"field":2,"value":true}),
                json!({"field":3,"value":true}),
                json!({"field":4,"value":"7"}),
            ],
        )
        .unwrap();
        assert_eq!(changed["sources"], 11);
        assert!(!changed.contains_key("enabled"));
        assert_eq!(changed["count"], original["count"]);
        assert_eq!(changed["unknown"], original["unknown"]);
        assert_eq!(original["name"], "name");
    }

    #[test]
    fn validation_failure_is_atomic_and_does_not_accept_non_finite_numbers() {
        let fields: &[F] = &[
            ("name", "Name", Text),
            ("count", "Count", Int),
            ("amount", "Amount", Num),
        ];
        let original = json!({"name":"before","count":1}).as_object().unwrap().clone();
        assert!(apply(
            fields,
            &original,
            &[json!({"field":0,"value":"after"}), json!({"field":1,"value":"bad"})]
        )
        .is_err());
        assert_eq!(original["name"], "before");
        assert!(apply(fields, &original, &[json!({"field":2,"value":"NaN"})]).is_err());
        assert!(apply(fields, &original, &[json!({"field":99,"value":"bad"})]).is_err());
        assert!(apply(
            fields,
            &original,
            &[json!({"field":0,"value":"after"}), json!({"field":0,"value":"before"})]
        )
        .is_err());
    }
}
