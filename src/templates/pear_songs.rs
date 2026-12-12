//! Song requests for Pear Desktop.
use super::{songs, Made};
use crate::i18n::tr;

pub const NAME: &str = "Song requests (Pear Desktop)";
pub(crate) const SPEC: songs::Spec = songs::Spec {
    group: NAME,
    id: "streamerz.pear-song-requests",
    version: "1.0.0",
    sub: crate::pear::S_QUEUE as u64,
    reply: "%pearReply%",
    legacy: false,
};

pub fn made() -> Made {
    let mut meta = songs::meta();
    meta.description = tr("automation.recipe_pear_about").into();
    meta.template = crate::groups::Template {
        id: SPEC.id.into(),
        version: SPEC.version.into(),
        author: "Streamerz".into(),
        requires: vec!["pear".into()],
        hide_actions: true,
        icon: "brand:peardesktop".into(),
        category: "music".into(),
        ..Default::default()
    };
    for def in &mut meta.variables {
        let adapt = |s: &str| s.replace("%spotify", "%pear").replace("Spotify", "Pear Desktop");
        def.description = adapt(&def.description);
        def.label = adapt(&def.label);
        if let Some(s) = def.default.as_str() {
            def.default = match def.name.as_str() {
                "msgRemoved" => tr("pear.removed").into(),
                _ => adapt(s).into(),
            };
        }
        if def.name == "blockedSongs" {
            def.description = tr("pear.blocked").into();
        }
    }
    meta.variables.push(songs::choice(
        "insert",
        tr("pear.insert"),
        &["after_requests", "end_of_queue"],
        "after_requests",
        tr("pear.insert_about"),
    ));
    songs::build(&SPEC, meta, include_bytes!("../../assets/icons/peardesktop.png"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installs_and_upgrades_without_losing_rules_or_replies() {
        let mut c = crate::Config::default();
        let m = made();
        assert_eq!((m.actions.len(), m.commands.len()), (13, 13));
        for a in &m.actions {
            assert_eq!(a.sub_actions[0]["type"], SPEC.sub);
            assert_eq!(a.sub_actions.len(), 5);
            assert!(!serde_json::to_string(a).unwrap().contains("%spotify"));
            for (step, platform) in a.sub_actions[1..].iter().zip(["twitch", "youtube", "kick", "tiktok"]) {
                assert_eq!(step["value"], platform);
            }
        }
        let install = |c: &mut crate::Config, m| songs::install_with_of(c, m, Default::default(), &SPEC).unwrap().0;
        let id = install(&mut c, m);
        let mut meta = crate::groups::meta(&c, NAME);
        assert_eq!(meta.template.requires, ["pear"]);
        assert!(meta.template.hide_actions);
        meta.template.version = "0.9.0".into();
        crate::groups::set_meta(&mut c, NAME, meta).unwrap();
        let mut values = crate::groups::values(&c, NAME);
        values.insert("insert".into(), "end_of_queue".into());
        values.insert("msgAdded".into(), "custom".into());
        crate::groups::set_values(&mut c, NAME, values).unwrap();
        assert_eq!(install(&mut c, made()), id);
        assert_eq!(install(&mut c, made()), id);
        assert_eq!(c.commands.len(), 13);
        assert_eq!(crate::groups::values(&c, NAME)["insert"], "end_of_queue");
        assert_eq!(crate::groups::values(&c, NAME)["msgAdded"], "custom");
        assert_eq!(crate::groups::meta(&c, NAME).template.version, SPEC.version);
    }
}
