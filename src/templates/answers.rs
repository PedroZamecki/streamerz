//! An AI that answers chat: what is asked of it is gathered for a few seconds and answered with one question, as
//! replies. Who it hears, what it knows, how it talks and how often it speaks are settings.
use super::{action, with, Made};
use crate::edit::{new_sub, new_trigger};
use crate::groups::{Def, Kind, Meta};
use crate::i18n::tr;
use serde_json::{json, Value};

pub const GROUP: &str = "AI answers chat";

fn def(name: &str, label: &'static str, kind: Kind, default: Value, about: &str) -> Def {
    Def {
        name: name.into(),
        label: tr(label).into(),
        kind,
        default,
        description: about.into(),
        ..Default::default()
    }
}

fn number(name: &str, label: &'static str, default: u32, most: f64, about: &str) -> Def {
    Def {
        min: Some(if matches!(name, "most" | "answers") { 1.0 } else { 0.0 }),
        max: Some(most),
        ..def(name, label, Kind::Slider, json!(default), about)
    }
}

fn section(title: &'static str, first: Def) -> Def {
    Def {
        section: tr(title).into(),
        ..first
    }
}

fn meta() -> Meta {
    Meta {
        description: tr("automation.recipe_answers_about").into(),
        variables: vec![
            section(
                "answers.hears",
                def("mentions", "field.gather_mentions", Kind::Boolean, json!(true), ""),
            ),
            def(
                "words",
                "answers.words",
                Kind::Lines,
                json!("!ask"),
                tr("answers.words_tip"),
            ),
            def(
                "questions",
                "answers.questions",
                Kind::Boolean,
                json!(false),
                tr("answers.questions_tip"),
            ),
            def(
                "skipUsers",
                "nice.skip",
                Kind::Lines,
                json!("nightbot\nstreamelements\nstreamlabs\nmoobot\nfossabot"),
                tr("nice.skip_tip"),
            ),
            section(
                "answers.says",
                def(
                    "about",
                    "answers.about",
                    Kind::Lines,
                    json!(tr("answers.about_default")),
                    tr("answers.about_tip"),
                ),
            ),
            def(
                "tone",
                "answers.tone",
                Kind::Lines,
                json!(tr("answers.tone_default")),
                "",
            ),
            def(
                "live",
                "answers.live",
                Kind::Boolean,
                json!(true),
                tr("answers.live_tip"),
            ),
            section(
                "answers.often",
                number("wait", "answers.wait", 10, 120.0, tr("answers.wait_tip")),
            ),
            number("most", "answers.most", 15, 50.0, tr("answers.most_tip")),
            number("answers", "answers.answers", 3, 10.0, ""),
            number("pause", "answers.pause", 20, 600.0, tr("answers.pause_tip")),
            number("viewerPause", "answers.viewer", 60, 1800.0, tr("answers.viewer_tip")),
            section(
                "answers.which",
                Def {
                    accept: "ai.agents".into(),
                    ..def("agent", "answers.agent", Kind::Text, json!(""), tr("answers.agent_tip"))
                },
            ),
            Def {
                accept: "ai.models".into(),
                ..def("model", "answers.model", Kind::Text, json!(""), tr("answers.model_tip"))
            },
        ],
        template: crate::groups::Template {
            id: "streamerz.ai-answers-chat".into(),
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

pub fn made() -> Made {
    let say = with(
        new_sub(99721),
        json!({"messageId": "%msgId%", "text": "%answer%", "useBot": true, "fallback": true}),
    );
    let note = with(
        new_sub(1020),
        json!({"logLevel": 2, "message": tr("answers.would_say")}),
    );
    // If/Else, by the number of its comparison: 0 is equal, 1 is different.
    let when = |input: &str, operation: u64, value: &str, then: Value, other: Value| {
        with(
            new_sub(120),
            json!({"input": input, "operation": operation, "value": value, "autoType": true,
                "subActions": [with(new_sub(99901), json!({"subActions": then})),
                    with(new_sub(99902), json!({"subActions": other}))]}),
        )
    };
    let out = when("%group.live%", 0, "True", json!([say]), json!([note]));
    let mut answer = action(
        "AI answers chat",
        &[],
        vec![
            with(
                new_sub(99341),
                json!({"prompt": tr("answers.prompt"), "reads": "%chatText%", "answer": 4,
                    "fields": tr("answers.fields"), "maxLength": 300, "agent": "%group.agent%",
                    "model": "%group.model%"}),
            ),
            with(
                new_sub(99342),
                json!({"input": "%aiAnswer%", "most": "%group.answers%",
                    "subActions": [when("%answer%", 1, "", json!([out]), json!([]))]}),
            ),
        ],
    );
    answer.group = GROUP.into();
    answer.triggers = vec![with(
        new_trigger(99343),
        json!({"words": "%group.words%", "questions": "%group.questions%", "mentions": "%group.mentions%",
            "wait": "%group.wait%", "most": "%group.most%", "pause": "%group.pause%",
            "viewerPause": "%group.viewerPause%", "skipUsers": "%group.skipUsers%", "skipCommands": true}),
    )];
    Made {
        actions: vec![answer],
        groups: vec![(GROUP.into(), meta())],
        ..Default::default()
    }
}
