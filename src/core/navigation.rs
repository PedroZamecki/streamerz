//! Stable page identities and translated navigation metadata for any frontend.

/// Sections and their pages: (page id, label key, icon).
pub type Page = (&'static str, &'static str, &'static str);
pub type Section = (&'static str, &'static str, &'static [Page]);

pub const NAV: &[Section] = &[
    (
        "Live",
        "nav.section.live",
        &[
            ("Chat", "nav.page.chat", "message-square"),
            ("Stream", "nav.page.stream", "radio"),
            ("Accounts", "nav.page.accounts", "user-round"),
            ("Community", "nav.page.community", "users"),
            ("Moderation", "nav.page.moderation", "shield"),
            ("Polls", "nav.page.polls", "vote"),
            ("Rewards", "nav.page.rewards", "gift"),
        ],
    ),
    (
        "Automation",
        "nav.section.automation",
        &[
            ("Actions", "nav.page.actions", "zap"),
            ("Templates", "nav.page.templates", "layout-template"),
            ("Commands", "nav.page.commands", "terminal"),
            ("Timers", "nav.page.timers", "timer"),
            ("Files", "nav.page.files", "file-text"),
            ("Overlays", "nav.page.overlays", "layers"),
            ("Floating Windows", "windows.title", "app-window"),
            ("Faces", "nav.page.faces", "scan-face"),
            ("Sounds", "nav.page.sounds", "volume-2"),
            ("Queues", "nav.page.queues", "list-ordered"),
            ("Groups", "nav.page.groups", "folder"),
            ("Plugins", "nav.page.plugins", "puzzle"),
        ],
    ),
    (
        "Connections",
        "nav.section.connections",
        &[
            ("Servers", "nav.page.servers", "server"),
            ("Stream Apps", "nav.page.stream_apps", "monitor-play"),
            ("Integrations", "nav.page.integrations", "plug"),
        ],
    ),
    (
        "Data",
        "nav.section.data",
        &[
            ("Globals", "nav.page.globals", "braces"),
            ("History", "nav.page.history", "history"),
        ],
    ),
    (
        "App",
        "nav.section.app",
        &[
            ("Quick Configure", "nav.page.quick_configure", "sliders-horizontal"),
            ("Settings", "nav.page.settings", "settings"),
            ("Addons", "nav.page.addons", "download"),
            ("MCP", "nav.page.mcp", "bot"),
            ("Log", "nav.page.log", "scroll-text"),
            ("Crashes", "nav.page.crashes", "bug"),
            ("Backups", "nav.page.backups", "archive"),
        ],
    ),
];

/// What the window is for: everything, or only moderating a chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Workspace {
    #[default]
    Automation,
    Moderation,
}

impl Workspace {
    pub fn is_automation(&self) -> bool {
        *self == Workspace::Automation
    }
}

/// The pages the moderation workspace keeps: the rest are for building and running a stream.
/// Add-ons has the browser extension that moderates TikTok.
const MODERATION: &[&str] = &["Chat", "Moderation", "Accounts", "Community", "Settings", "Addons"];

/// Whether `page` is in the window's navigation in this workspace.
pub fn shows(workspace: Workspace, page: &str) -> bool {
    workspace.is_automation() || MODERATION.contains(&page)
}

/// A page's domain: its id in lower case with underscores (`Stream Apps` is `stream_apps`).
pub fn domain(page: &str) -> String {
    page.to_lowercase().replace(' ', "_")
}

/// The sidebar page a domain belongs to, if it is one (a dialog's or a popup's domain isn't).
pub fn page_of(domain: &str) -> Option<&'static str> {
    if domain == "donations" {
        return Some("Integrations");
    }
    NAV.iter()
        .flat_map(|(_, _, pages)| pages.iter())
        .map(|(id, _, _)| *id)
        .find(|id| self::domain(id) == domain)
}

/// The icon of a domain's page, as the navigation shows it.
pub fn icon_of(domain: &str) -> Option<&'static str> {
    let page = page_of(domain)?;
    NAV.iter()
        .flat_map(|(_, _, pages)| pages.iter())
        .find(|(id, _, _)| *id == page)
        .map(|(_, _, icon)| *icon)
}

pub fn snapshot(workspace: Workspace) -> serde_json::Value {
    serde_json::json!(NAV.iter().filter_map(|(id, label, pages)| {
        let pages: Vec<_> = pages.iter().filter(|(id, _, _)| shows(workspace, id)).map(|(id, label, icon)| {
            serde_json::json!({"id": id, "label": crate::i18n::tr(label), "icon": icon, "view": crate::core::view::supports(&domain(id))})
        }).collect();
        (!pages.is_empty()).then(|| serde_json::json!({"id": id, "label": crate::i18n::tr(label), "pages": pages}))
    }).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_unique_domain_that_leads_back_to_it() {
        let pages: Vec<&str> = NAV
            .iter()
            .flat_map(|(_, _, pages)| pages.iter())
            .map(|(id, _, _)| *id)
            .collect();
        let mut domains: Vec<String> = pages.iter().map(|page| domain(page)).collect();
        for (page, domain) in pages.iter().zip(&domains) {
            assert_eq!(page_of(domain), Some(*page));
            assert!(!domain.contains(' ') && *domain == domain.to_lowercase(), "{domain}");
        }
        domains.sort();
        domains.dedup();
        assert_eq!(domains.len(), pages.len(), "two pages share a domain");
        assert_eq!(domain("Stream Apps"), "stream_apps");
        assert_eq!(page_of("stream_apps"), Some("Stream Apps"));
        assert_eq!(page_of("user_card"), None);
        assert_eq!(page_of(""), None);
        assert_eq!(page_of("donations"), Some("Integrations"));
        assert_eq!(page_of("quick_configure"), Some("Quick Configure"));
        assert_eq!(NAV[4].2[0].0, "Quick Configure", "first under App");
        assert!(!pages.contains(&"Donations"));
    }

    #[test]
    fn the_moderation_workspace_keeps_only_its_pages_and_drops_empty_sections() {
        let all = snapshot(Workspace::Automation);
        assert_eq!(all.as_array().unwrap().len(), NAV.len());
        let moderation = snapshot(Workspace::Moderation);
        let pages: Vec<&str> = moderation
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|section| section["pages"].as_array().unwrap())
            .map(|page| page["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            pages,
            ["Chat", "Accounts", "Community", "Moderation", "Settings", "Addons"]
        );
        let sections: Vec<&str> = moderation
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap())
            .collect();
        assert_eq!(sections, ["Live", "App"]);
        assert!(shows(Workspace::Moderation, "Chat") && !shows(Workspace::Moderation, "Actions"));
        assert!(shows(Workspace::Automation, "Actions"));
        assert!(!shows(Workspace::Moderation, "Quick Configure"));
    }
}
