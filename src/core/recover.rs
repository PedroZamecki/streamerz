//! What a lost connection needs. Most losses pass by themselves: Streamerz keeps trying and says
//! "Reconnecting", with nothing to read or press. The few that trying again can't fix say what to do.
//! While a stream is on, nothing that can wait is brought up.

use super::status::Failure;
use crate::Config;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outlook {
    /// It is being tried again and needs nobody.
    Passing,
    /// Trying again won't fix it: a person has to.
    NeedsYou,
}

/// What the connection `key` (as in the status list) needs after `reason`.
pub fn outlook(config: &Config, key: &str, reason: Failure) -> Outlook {
    let retries = match key.split_once(':') {
        Some(("obs", id)) => reconnects("obs_connection", &config.obs.connections, id),
        Some(("slobs", id)) => reconnects("slobs_connection", &config.slobs.connections, id),
        _ => true,
    };
    match reason {
        Failure::Connect | Failure::Closed if retries => Outlook::Passing,
        _ => Outlook::NeedsYou,
    }
}

/// Whether a stream app's connection connects again by itself, read as its runner reads it.
fn reconnects(kind: &str, connections: &[crate::model::Obj], id: &str) -> bool {
    connections
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        .is_some_and(|item| super::connections::normalize(kind, item).reconnect)
}

/// Whether the person is streaming now, as OBS says: updates and advice wait until they are done.
pub fn on_air() -> bool {
    super::outputs::streaming()
}

/// Waits for the stream to end, when one is on.
pub async fn off_air() {
    super::outputs::streaming_over().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_what_trying_again_cannot_fix_needs_a_person() {
        let mut config = Config::default();
        for item in [
            json!({"id": "a", "reconnect": true, "reconnectOnDisconnect": false}),
            json!({"id": "b", "reconnect": false}),
            // From before there was a choice: the runner tries again.
            json!({"id": "old"}),
        ] {
            config.obs.connections.push(item.as_object().unwrap().clone());
        }
        config
            .slobs
            .connections
            .push(json!({"id": "s"}).as_object().unwrap().clone());
        for (key, reason, needs) in [
            ("twitch", Failure::Closed, Outlook::Passing),
            ("kick", Failure::Connect, Outlook::Passing),
            ("twitch", Failure::Handshake, Outlook::NeedsYou),
            ("twitch", Failure::NotFound, Outlook::NeedsYou),
            ("http", Failure::Bind, Outlook::NeedsYou),
            ("obs:a", Failure::Closed, Outlook::Passing),
            ("obs:a", Failure::Handshake, Outlook::NeedsYou),
            ("obs:old", Failure::Closed, Outlook::Passing),
            ("slobs:s", Failure::Closed, Outlook::NeedsYou),
            // Set not to connect again, so nobody else will.
            ("obs:b", Failure::Closed, Outlook::NeedsYou),
        ] {
            assert_eq!(outlook(&config, key, reason), needs, "{key}");
        }
    }
}
