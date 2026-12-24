//! Platform limits that apply even when the account is connected.
use super::requirements::Kind;

pub fn note(kind: Kind, code: u32) -> Option<&'static str> {
    use Kind::{SubAction, Trigger};
    Some(crate::i18n::tr(match (kind, code) {
        (Trigger, 35001) => "limits.auth",
        (Trigger, 35002..=35003) => "limits.connection",
        (Trigger, 35008) => "limits.first",
        (Trigger, 35009) => "limits.viewers",
        (Trigger, 35010 | 35012..=35013 | 35025 | 35028..=35031) => "limits.feed",
        (Trigger, 35011) => "limits.follow",
        (Trigger, 35014..=35015) => "limits.subs",
        (Trigger, 35016..=35017) => "limits.gift",
        (Trigger, 35018..=35019) => "limits.mod",
        (Trigger, 35020) => "limits.update",
        (Trigger, 35021..=35022) => "limits.emote",
        (Trigger, 35023) => "limits.count",
        (Trigger, 35024) => "limits.redeem",
        (Trigger, 35026..=35027) => "limits.ads",
        (SubAction, 35001) => "limits.chat",
        (SubAction, 35002) => "limits.reply",
        (SubAction, 35010) => "limits.broadcaster",
        (SubAction, 35011) => "limits.target",
        (SubAction, 35012) => "limits.random",
        (SubAction, 35020..=35022) => "limits.group",
        (SubAction, 35030..=35031) => "limits.channel",
        (SubAction, 35032) => "limits.tags",
        (SubAction, 35033 | 99607) => "limits.tag",
        (SubAction, 35034) => "limits.clear",
        (SubAction, 35040) => "limits.ban",
        (SubAction, 35041 | 35043) => "limits.lift",
        (SubAction, 35042) => "limits.timeout",
        (SubAction, 35044) => "limits.delete",
        (SubAction, 35050) => "limits.commercial",
        (SubAction, 35051) => "limits.adstatus",
        (SubAction, 35101..=35102 | 35104 | 35107 | 35111..=35113 | 99604) => "limits.rewards",
        (SubAction, 35103) => "limits.cost",
        (SubAction, 35105) => "limits.rewardtitle",
        (SubAction, 35106) => "limits.rewarddesc",
        (SubAction, 35108) => "limits.rewardinfo",
        (SubAction, 35109..=35110) => "limits.counter",
        (SubAction, 99601..=99602) => "limits.accept",
        (SubAction, 99603) => "limits.create",
        (SubAction, 99605) => "limits.leaderboard",
        (SubAction, 99606) => "limits.liveinfo",
        (Trigger, 4012) => "limits.ytstats",
        (Trigger, 4018) => "limits.ytsubs",
        (Trigger, 4005) => "limits.ytban",
        (Trigger, 4017) => "limits.ytview",
        (Trigger, 4003..=4004 | 4006..=4011 | 4014..=4015 | 4027..=4029) => "limits.ytchat",
        (SubAction, 4009) => "limits.yttime",
        (SubAction, 4015) => "limits.ytunban",
        (SubAction, 4001 | 4008 | 4016..=4018) => "limits.ytw",
        (SubAction, 4011) => "limits.ytpoll",
        (SubAction, 4012) => "limits.ytend",
        (Trigger, 41002) => "limits.tgift",
        (Trigger, 41003) => "limits.tlikes",
        (Trigger, 41004..=41005) => "limits.tin",
        (Trigger, 41007) => "limits.tjoin",
        (Trigger, 41011) => "limits.ton",
        (Trigger, 41001 | 41006 | 41008..=41010 | 41012..=41016) => "limits.tfeed",
        (SubAction, 43001) => "limits.tsend",
        (SubAction, 43002..=43003) => "limits.tsummary",
        (SubAction, 43010) => "limits.tedit",
        (SubAction, 43011..=43012) => "limits.tpin",
        (Trigger, 124) => "limits.twview",
        (Trigger, 158 | 160) => "limits.twraid",
        (SubAction, 29) => "limits.twshout",
        (SubAction, 99503) => "limits.twwhisper",
        (SubAction, 99521) => "limits.twdelay",
        (SubAction, 561..=563 | 566) => "limits.twpoll",
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kick_item_explains_its_limits() {
        for (kind, table) in [
            (Kind::Trigger, crate::types::TRIGGERS),
            (Kind::SubAction, crate::types::SUB_ACTIONS),
        ] {
            for &(code, name) in table {
                if name.starts_with("Kick") {
                    let text = note(kind, code).unwrap_or_else(|| panic!("{name}"));
                    assert!(!text.is_empty() && !text.starts_with("limits."), "{name}");
                }
            }
        }
    }
}
