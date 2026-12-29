//! Nice or naughty: every five minutes an AI reads what is new in chat, kind viewers win points and rude
//! ones lose them, and `!points` tells anyone theirs. An example of Get Recent Chat, Ask AI and For Each:
//! every step can be changed, and the same three make anything else out of a chat.
use super::{action, command, with, Made};
use crate::edit::{new_sub, new_trigger};
use crate::groups::{Def, Kind, Meta};
use crate::i18n::tr;
use crate::model::Obj;
use serde_json::{json, Value};

pub const GROUP: &str = "Nice or naughty";

fn def(name: &str, label: &'static str, kind: Kind, default: Value, description: &'static str) -> Def {
    Def {
        name: name.into(),
        label: tr(label).into(),
        kind,
        default,
        description: if description.is_empty() {
            String::new()
        } else {
            tr(description).into()
        },
        ..Default::default()
    }
}

fn meta() -> Meta {
    Meta {
        description: tr("automation.recipe_nice_about").into(),
        variables: vec![
            def(
                "rules",
                "nice.rules",
                Kind::Lines,
                json!(tr("nice.rules_default")),
                "nice.rules_tip",
            ),
            def("win", "nice.win", Kind::Integer, json!(10), ""),
            def("lose", "nice.lose", Kind::Integer, json!(10), ""),
            def("announce", "nice.announce", Kind::Boolean, json!(true), ""),
            def(
                "skipUsers",
                "nice.skip",
                Kind::Lines,
                json!("nightbot\nstreamelements\nstreamlabs\nmoobot\nfossabot"),
                "nice.skip_tip",
            ),
        ],
        template: crate::groups::Template {
            id: "streamerz.nice-or-naughty".into(),
            version: "1.0.0".into(),
            author: "Streamerz".into(),
            icon: "lucide:sparkles".into(),
            category: "chat".into(),
            requires: vec!["ai".into()],
            ..Default::default()
        },
        ..Default::default()
    }
}

/// `then` when `input` compares so to `value` (If/Else's operations by number).
fn when(input: &str, operation: u64, value: &str, then: Vec<Obj>) -> Obj {
    with(
        new_sub(120),
        json!({"input": input, "operation": operation, "value": value, "autoType": true,
            "subActions": [with(new_sub(99901), json!({"subActions": then})), new_sub(99902)]}),
    )
}
const EQUAL: u64 = 0;
const DIFFERENT: u64 = 1;
const LESS: u64 = 4;
const MORE: u64 = 5;

fn set(name: &str, value: &str) -> Obj {
    with(new_sub(123), json!({"variableName": name, "value": value}))
}

/// The viewer's points: `source` 0 sets them, 1 adds to them.
fn points(source: u64, value: &str) -> Obj {
    with(
        new_sub(122),
        json!({"destination": 1, "variableName": "points", "persisted": true, "source": source, "value": value,
            "autoType": true}),
    )
}

fn total() -> Obj {
    with(
        new_sub(121),
        json!({"source": 1, "variableName": "points", "persisted": true, "destinationVariable": "total",
            "defaultValue": "0"}),
    )
}

/// Names in one message: more than these make it too long for a chat.
const NAMED: &str = "16";

pub fn made() -> Made {
    let mut made = Made::default();
    let timer = crate::engine::uuid();
    made.timers.extend(
        json!({"id": timer, "name": GROUP, "enabled": true, "repeat": true, "interval": 300,
            "randomInterval": false, "upperInterval": 0, "lines": 0, "counter": 0})
        .as_object()
        .cloned(),
    );
    let say = |text: &str| {
        with(
            new_sub(99720),
            json!({"platforms": crate::engine::PLATFORMS, "text": text, "useBot": true, "fallback": true}),
        )
    };
    let named = |list: &str, said: &str| {
        let more = set(list, &format!("%{list}% {said}"));
        when("%itemIndex%", LESS, NAMED, vec![more])
    };
    let mut judge = action(
        "Nice or naughty",
        &[],
        vec![
            with(new_sub(99340), json!({"which": 0, "skipUsers": "%group.skipUsers%"})),
            with(
                new_sub(99341),
                json!({"prompt": tr("nice.prompt"), "reads": "%chatText%", "answer": 4, "fields": tr("nice.fields"),
                    "least": "$math(0-%group.lose%)$", "most": "%group.win%"}),
            ),
            set("nice", ""),
            set("naughty", ""),
            with(
                new_sub(99342),
                json!({"input": "%aiAnswer%", "subActions": [
                    points(1, "%change%"),
                    total(),
                    when("%total%", LESS, "0", vec![points(0, "0")]),
                    when("%change%", MORE, "0", vec![named("nice", "%user% (+%change%)")]),
                    when("%change%", LESS, "0", vec![named("naughty", "%user% (%change%)")]),
                ]}),
            ),
            when(
                "%group.announce%",
                EQUAL,
                "True",
                vec![
                    when("%nice%", DIFFERENT, "", vec![say(tr("nice.said"))]),
                    when("%naughty%", DIFFERENT, "", vec![say(tr("nice.said_naughty"))]),
                ],
            ),
        ],
    );
    judge.group = GROUP.into();
    judge.triggers = vec![with(new_trigger(701), json!({"timerId": timer}))];

    let mut asked = command("Nice or naughty: points", "!points", "", 5);
    asked.commands[0].insert("group".into(), GROUP.into());
    let id = asked.commands[0]["id"].as_str().unwrap_or_default().to_owned();
    let mut tell = action(
        "Nice or naughty: points",
        &[],
        vec![
            total(),
            with(
                new_sub(99721),
                json!({"messageId": "%msgId%", "text": tr("nice.points"), "useBot": true, "fallback": true}),
            ),
        ],
    );
    tell.group = GROUP.into();
    tell.triggers = vec![with(new_trigger(401), json!({"commandId": id}))];

    made.actions = vec![judge, tell];
    made.commands = asked.commands;
    made.groups.push((GROUP.into(), meta()));
    made
}
