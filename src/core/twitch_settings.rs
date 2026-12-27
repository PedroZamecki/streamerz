//! Settings Twitch keeps, as they were last read: what the moderation page lists and its forms start from.
use super::moderation::account;
use crate::{engine::Engine, i18n::tr, twitch::TwitchHandle};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc, thread::LocalKey};

#[derive(Default)]
pub(super) struct Held {
    account: String,
    /// Counts each read and change: a form made from an older one is refused.
    pub generation: u64,
    pub busy: bool,
    pub settings: Option<Value>,
    pub error: String,
}

/// Where a kind of settings is held.
pub(super) type Kept = &'static LocalKey<RefCell<Held>>;

/// Lets go of what was read for another account.
pub(super) fn follow_account(kept: Kept, engine: &Engine) {
    let account = account(engine);
    kept.with_borrow_mut(|held| {
        if held.account != account {
            *held = Held {
                account,
                generation: held.generation.wrapping_add(1),
                ..Held::default()
            };
        }
    });
}

/// Starts a read or a change, unless one is on its way. Its number is for `finish`.
pub(super) fn begin(kept: Kept, engine: &Rc<Engine>) -> Result<(u64, TwitchHandle), String> {
    let twitch = engine
        .twitch()
        .ok_or_else(|| tr("moderation.twitch_disconnected").to_string())?;
    follow_account(kept, engine);
    let generation = kept.with_borrow_mut(|held| {
        if held.busy {
            return Err(tr("moderation.working").to_string());
        }
        held.generation = held.generation.wrapping_add(1);
        held.busy = true;
        held.error.clear();
        Ok(held.generation)
    })?;
    crate::host::changed();
    Ok((generation, twitch))
}

/// Takes what Twitch answered. False when it came too late: for another account, or after a newer one.
pub(super) fn finish(kept: Kept, engine: &Engine, generation: u64, result: Result<Value, String>) -> bool {
    let account = account(engine);
    let taken = kept.with_borrow_mut(|held| {
        if held.account != account || held.generation != generation {
            return false;
        }
        held.busy = false;
        (held.settings, held.error) = match result {
            Ok(value) => (Some(value), String::new()),
            Err(error) => (None, error),
        };
        true
    });
    crate::host::changed();
    taken
}

/// The account's settings and their number, when they were read and nothing is on its way.
pub(super) fn ready(kept: Kept, engine: &Engine) -> Option<(u64, Value)> {
    let account = account(engine);
    kept.with_borrow(|held| {
        (held.account == account && !held.busy)
            .then(|| held.settings.clone().map(|settings| (held.generation, settings)))
            .flatten()
    })
}
