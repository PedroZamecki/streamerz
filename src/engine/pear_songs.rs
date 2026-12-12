//! The engine, continued: song requests and player control for Pear Desktop (99910 to 99932). The
//! rules are those of the Spotify requests (`songrequests`); Pear Desktop can take a song out of its
//! queue, so `!remove` removes it there at once, and a request goes after the other requests, ahead of
//! YouTube Music's autoplay. Each operation ends with `pearReply`, the reply from the group's settings.

use super::songs::{level, list, minutes_seconds, place, required, tracks_text, Done};
use super::{s, Ctx, Engine};
use crate::model::Obj;
use crate::pear::{parse, Client, Error, Insert};
use crate::songrequests::{clock, reject, Reason, Rejection, Request, Rules};
use crate::spotify::{Player, Track};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The rules Change a Rule (99932) can set, in its list's order.
pub const PEAR_RULES: [&str; 13] = [
    "who",
    "maxPerUser",
    "maxPerSubscriber",
    "unlimitedWho",
    "maxLength",
    "blockExplicit",
    "explicitWho",
    "skipWho",
    "skipOwn",
    "voteSkipCount",
    "skipCooldown",
    "controlWho",
    "insert",
];

/// The arguments every song request operation sets.
const RESULTS: &[&str] = &[
    "pearTitle",
    "pearArtist",
    "pearVideoId",
    "pearUrl",
    "pearDurationMs",
    "pearPosition",
    "pearTimeToPlay",
    "pearList",
    "pearRequester",
    "pearRequestedBy",
    "pearVotes",
    "pearVolume",
    "pearMaxLength",
    "pearMaxRequests",
    "pearError",
    "pearReply",
];

/// What plays and what comes after it, as the shared request rules see a player.
fn player_of(queue: &parse::Queue, playing: Option<&parse::Playing>, volume: Option<u32>) -> Player {
    let current = queue
        .current
        .map(|c| queue.items[c].song.track())
        .or_else(|| playing.map(|p| p.song.track()));
    Player {
        current,
        playing: playing.is_some_and(|p| !p.paused),
        progress_ms: playing.map_or(0, |p| p.position_ms),
        queue: queue.upcoming().iter().map(|i| i.song.track()).collect(),
        device_id: String::new(),
        volume,
    }
}

impl Engine {
    /// The group with the Pear Desktop request settings: the action's own, else the template's.
    fn pear_group(&self, ctx: &Ctx) -> Result<String, String> {
        let c = self.config();
        let has = |group: &str| !group.is_empty() && crate::groups::values(&c, group).contains_key("blockedArtists");
        if has(&ctx.group) {
            Ok(ctx.group.clone())
        } else if let Some((group, _)) = crate::templates::songs::installed_of(&c, &crate::templates::pear_songs::SPEC)
        {
            Ok(group)
        } else {
            Err("add the Pear Desktop song requests first (Actions, Templates)".into())
        }
    }

    /// Pear Desktop's queue and the song that plays, with the requests brought up to date.
    async fn pear_look(&self, client: &Client) -> Result<(Player, parse::Queue), Error> {
        let queue = client.queue().await?;
        let playing = client.song().await?;
        let player = player_of(&queue, playing.as_ref(), self.pear.now.borrow().volume);
        self.pear.songs.borrow_mut().sync(&player);
        *self.pear.playing.borrow_mut() = player.current.as_ref().map(|t| t.uri.clone());
        Ok((player, queue))
    }

    fn pear_fill(&self, ctx: &mut Ctx, t: &Track) {
        let id = t.uri.strip_prefix("youtube:video:").unwrap_or(&t.uri);
        ctx.args.insert("pearTitle".into(), t.name.clone().into());
        ctx.args.insert("pearArtist".into(), t.artist().into());
        ctx.args.insert("pearVideoId".into(), id.into());
        ctx.args.insert("pearUrl".into(), parse::url(id).into());
        ctx.args
            .insert("pearDurationMs".into(), t.duration_ms.to_string().into());
        let by = self.pear.songs.borrow().requester(&t.uri).map(|r| r.user.clone());
        if let Some(user) = by {
            ctx.args.insert("pearRequester".into(), user.clone().into());
            ctx.args
                .insert("pearRequestedBy".into(), format!(" (requested by @{user})").into());
        }
    }

    /// The song request sub-action for Pear Desktop (99910). `operation`: request (the default),
    /// remove, current, next, queue, pos, skip, voteskip, play, pause, volume, bansong or like.
    pub(super) async fn pear_op(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj) {
        for k in RESULTS {
            ctx.args.insert((*k).into(), "".into());
        }
        ctx.args.insert("pearPlaying".into(), "false".into());
        ctx.args.remove("pearVoteDone");
        ctx.args.remove("pearVolumeSet");
        let result = self.pear_run(ctx, o).await;
        self.pear_events(ctx, s(o, "operation"), &result);
        self.song_queue_changed();
        let text = |ctx: &Ctx, key: &str| self.song_text(ctx, o, key);
        let reply = match &result {
            Ok(()) => {
                let done = ctx.args.get("pearVoteDone").is_some_and(|d| d == "true")
                    || ctx.args.get("pearVolumeSet").is_some_and(|d| d == "true");
                let said = if done { text(ctx, "replyDone") } else { String::new() };
                if said.is_empty() {
                    text(ctx, "reply")
                } else {
                    said
                }
            }
            Err(rej) => {
                let said = if rej.text.trim().is_empty() {
                    "Pear Desktop request failed".to_string()
                } else {
                    rej.text.clone()
                };
                if rej.reason != Reason::Silent {
                    crate::warn(format!("Pear Desktop: {said}"));
                    let mut args = Obj::new();
                    args.insert("pearError".into(), said.clone().into());
                    crate::pear::event(self, crate::pear::T_ERROR, args);
                }
                ctx.args.insert("pearError".into(), said.clone().into());
                match rej.reason.setting() {
                    None => String::new(),
                    Some(key) => {
                        let custom = text(ctx, key);
                        if custom.trim().is_empty() {
                            said
                        } else {
                            custom
                        }
                    }
                }
            }
        };
        ctx.args.insert("pearReply".into(), reply.into());
        ctx.args.insert("pearQueued".into(), result.is_ok().to_string().into());
        ctx.args.insert("pearOk".into(), result.is_ok().to_string().into());
    }

    async fn pear_run(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj) -> Done {
        let operation = s(o, "operation");
        let text = |k: &str| ctx.args.get(k).map(crate::vars::text).unwrap_or_default();
        let (user, user_login) = (text("user"), text("userName"));
        let user_id = Some(text("userId")).filter(|i| !i.is_empty()).unwrap_or_else(|| {
            if user_login.is_empty() {
                user.to_ascii_lowercase()
            } else {
                user_login.to_ascii_lowercase()
            }
        });
        let lvl = level(&ctx.args);
        let (need, name) = required(&self.song_text(ctx, o, "who"));
        let check_own = lvl < need && operation == "skip" && self.song_flag(ctx, o, "skipOwn", true);
        if lvl < need && !(check_own && self.pear.songs.borrow().of(&user_id) > 0) {
            return Err(reject(
                Reason::NotAllowed,
                format!("Sorry, only {name} or higher can do that."),
            ));
        }
        if list(&self.song_text(ctx, o, "blockedUsers")).iter().any(|b| {
            let b = b.trim_start_matches('@');
            b.eq_ignore_ascii_case(&user)
                || (!user_login.is_empty() && b.eq_ignore_ascii_case(&user_login))
                || b == user_id
        }) {
            return Err(reject(Reason::Silent, ""));
        }
        // Recheck access after taking the turn in case the user disconnected while waiting.
        let _turn = self.pear.turn.lock().await;
        let client = crate::pear::client(self).map_err(|e| reject(Reason::Error, e))?;
        let failed = |e: Error| reject(Reason::Error, crate::pear::failed(self, e));
        let empty = |what: &str| reject(Reason::Other("msgEmpty"), what);
        match operation {
            "current" => {
                let playing = client
                    .song()
                    .await
                    .map_err(failed)?
                    .ok_or_else(|| empty("Nothing is playing."))?;
                self.pear_fill(ctx, &playing.song.track());
                ctx.args
                    .insert("pearPlaying".into(), (!playing.paused).to_string().into());
                Ok(())
            }
            "next" => {
                let (player, _) = self.pear_look(&client).await.map_err(failed)?;
                let t = player
                    .queue
                    .first()
                    .ok_or_else(|| empty("There is no next song in the queue."))?;
                self.pear_fill(ctx, t);
                Ok(())
            }
            "queue" => {
                let (player, _) = self.pear_look(&client).await.map_err(failed)?;
                let shown = {
                    let songs = self.pear.songs.borrow();
                    tracks_text(player.queue.iter().take(5).enumerate().map(|(i, t)| {
                        let by = songs
                            .requester(&t.uri)
                            .map(|r| format!(" (@{})", r.user))
                            .unwrap_or_default();
                        (i + 1, format!("{}{by}", t.full()))
                    }))
                };
                if shown.is_empty() {
                    return Err(empty("The queue is empty."));
                }
                ctx.args.insert("pearList".into(), shown.into());
                Ok(())
            }
            "pos" => {
                let (player, _) = self.pear_look(&client).await.map_err(failed)?;
                let shown = {
                    let songs = self.pear.songs.borrow();
                    tracks_text(player.queue.iter().enumerate().filter_map(|(i, t)| {
                        let r = songs.requester(&t.uri).filter(|r| r.user_id == user_id && !r.skip)?;
                        Some((i + 1, r.track.full()))
                    }))
                };
                if shown.is_empty() {
                    return Err(reject(
                        Reason::Other("msgNoPos"),
                        "You have no songs in the current queue.",
                    ));
                }
                ctx.args.insert("pearList".into(), shown.into());
                Ok(())
            }
            "remove" => self.pear_remove(ctx, o, &client, &user_id, lvl).await,
            "skip" => {
                let wait = Duration::from_millis(self.song_limit(ctx, o, "skipCooldownMs"));
                let cooling = || self.pear.last_skip.get().is_some_and(|at| at.elapsed() < wait);
                if !check_own && cooling() {
                    return Err(reject(Reason::Cooldown, "Skipping is on cooldown."));
                }
                let (player, _) = self.pear_look(&client).await.map_err(failed)?;
                if check_own {
                    let own = player.current.as_ref().is_some_and(|c| {
                        self.pear
                            .songs
                            .borrow()
                            .requester(&c.uri)
                            .is_some_and(|r| r.user_id == user_id && !r.skip)
                    });
                    if !own {
                        return Err(reject(
                            Reason::NotAllowed,
                            format!("Sorry, only {name} or higher can do that."),
                        ));
                    }
                    if cooling() {
                        return Err(reject(Reason::Cooldown, "Skipping is on cooldown."));
                    }
                }
                client.next().await.map_err(failed)?;
                self.pear_skipped(ctx, player.current.as_ref());
                Ok(())
            }
            "voteskip" => {
                let wait = Duration::from_millis(self.song_limit(ctx, o, "skipCooldownMs"));
                if self.pear.last_skip.get().is_some_and(|at| at.elapsed() < wait) {
                    return Err(reject(Reason::Cooldown, "Skipping is on cooldown."));
                }
                let needed = self.song_limit(ctx, o, "votesNeeded").max(1) as usize;
                let playing = client
                    .song()
                    .await
                    .map_err(failed)?
                    .ok_or_else(|| empty("Nothing is playing."))?;
                let current = playing.song.track();
                let votes = {
                    let mut v = self.pear.votes.borrow_mut();
                    if v.0 != current.uri {
                        *v = (current.uri.clone(), Default::default());
                    }
                    if !v.1.insert(user_id.clone()) {
                        return Err(reject(Reason::Silent, ""));
                    }
                    v.1.len()
                };
                self.pear_fill(ctx, &current);
                ctx.args.insert("pearVotes".into(), format!("{votes}/{needed}").into());
                if votes >= needed {
                    if let Err(e) = client.next().await {
                        self.pear.votes.borrow_mut().1.remove(&user_id);
                        return Err(failed(e));
                    }
                    self.pear_skipped(ctx, Some(&current));
                    ctx.args.insert("pearVoteDone".into(), "true".into());
                }
                Ok(())
            }
            "play" => client.play().await.map_err(failed),
            "pause" => client.pause().await.map_err(failed),
            "volume" => {
                let said = self.song_text(ctx, o, "query");
                let said = said.trim().trim_end_matches('%').trim();
                if said.is_empty() {
                    let (v, _) = client.volume().await.map_err(failed)?;
                    ctx.args.insert("pearVolume".into(), v.to_string().into());
                    ctx.args.insert("pearVolumeSet".into(), "false".into());
                } else {
                    let v: u32 = said
                        .parse()
                        .map_err(|_| reject(Reason::Other("msgNoVolume"), "Give a volume from 0 to 100."))?;
                    let v = v.min(100);
                    client.set_volume(v).await.map_err(failed)?;
                    ctx.args.insert("pearVolume".into(), v.to_string().into());
                    ctx.args.insert("pearVolumeSet".into(), "true".into());
                }
                Ok(())
            }
            "bansong" => {
                let playing = client
                    .song()
                    .await
                    .map_err(failed)?
                    .ok_or_else(|| empty("Nothing is playing."))?;
                let group = if ctx.group.is_empty() {
                    self.pear_group(ctx)
                        .map_err(|_| reject(Reason::Error, "The song requests need to be in a group to block a song"))?
                } else {
                    ctx.group.clone()
                };
                self.pear_block(&group, &playing.song.video_id);
                client.next().await.map_err(failed)?;
                self.pear_fill(ctx, &playing.song.track());
                Ok(())
            }
            "like" => {
                let playing = client
                    .song()
                    .await
                    .map_err(failed)?
                    .ok_or_else(|| empty("Nothing is playing."))?;
                // Liking a liked song would take the like back.
                if client.like_state().await.map_err(failed)? != "LIKE" {
                    client.like().await.map_err(failed)?;
                }
                crate::pear::event(self, crate::pear::T_SONG_LIKED, crate::pear::song_args(&playing.song));
                self.pear_fill(ctx, &playing.song.track());
                Ok(())
            }
            "" | "request" => {
                self.pear_request(ctx, o, &client, &user, &user_login, &user_id, lvl)
                    .await
            }
            other => Err(reject(
                Reason::Error,
                format!("Unknown song request operation: {other}"),
            )),
        }
    }

    fn pear_skipped(&self, ctx: &mut Ctx, was: Option<&Track>) {
        self.pear.last_skip.set(Some(Instant::now()));
        self.pear.votes.borrow_mut().1.clear();
        if let Some(t) = was {
            self.pear_fill(ctx, t);
        }
    }

    /// Add a video to the group's blocked songs.
    fn pear_block(self: &Rc<Self>, group: &str, video_id: &str) {
        self.change(|c| {
            let mut values = crate::groups::values(c, group);
            let mut blocked = list(values.get("blockedSongs").and_then(Value::as_str).unwrap_or(""));
            if !blocked.iter().any(|b| parse::video_of(b).as_deref() == Some(video_id)) {
                blocked.push(parse::url(video_id));
            }
            values.insert("blockedSongs".into(), blocked.join(", ").into());
            c.action_group_variables.insert(group.into(), Value::Object(values));
        });
    }

    async fn pear_remove(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj, client: &Client, user_id: &str, lvl: u8) -> Done {
        let failed = |e: Error| reject(Reason::Error, crate::pear::failed(self, e));
        let (player, queue) = self.pear_look(client).await.map_err(failed)?;
        let target = self.song_text(ctx, o, "query");
        let target = target.trim();
        let taken = {
            let mut songs = self.pear.songs.borrow_mut();
            // Moderators can take back someone else's: by the number in the queue, or by name.
            if lvl >= 3 && !target.is_empty() {
                match target.parse::<usize>() {
                    Ok(n) => n
                        .checked_sub(1)
                        .and_then(|i| player.queue.get(i))
                        .and_then(|t| songs.take_back_uri(&t.uri)),
                    Err(_) => songs.take_back_of_name(target.trim_start_matches('@')),
                }
            } else {
                songs.take_back_last(user_id)
            }
        };
        let r = taken.ok_or_else(|| reject(Reason::Other("msgNoRemove"), "You have no songs in the queue."))?;
        self.pear_fill(ctx, &r.track);
        let id = r
            .track
            .uri
            .strip_prefix("youtube:video:")
            .unwrap_or_default()
            .to_string();
        let done = if player.current.as_ref().is_some_and(|c| c.uri == r.track.uri) {
            client.next().await
        } else {
            match queue.position_of(&id) {
                Some(index) => client.remove_at(index).await,
                // Already gone from Pear Desktop's queue: nothing to remove there.
                None => Ok(()),
            }
        };
        if let Err(e) = done {
            self.pear.songs.borrow_mut().restore_skip(&r.track.uri);
            return Err(failed(e));
        }
        self.pear.songs.borrow_mut().take_skip(&r.track.uri);
        Ok(())
    }

    /// The song a video id is: from a search for it, else what the queue shows once it is added.
    async fn pear_video(&self, client: &Client, id: &str) -> Result<(parse::Song, bool), Error> {
        let found = client.search(id).await?.into_iter().find(|s| s.video_id == id);
        Ok(match found {
            Some(song) => (song, true),
            None => (
                parse::Song {
                    video_id: id.into(),
                    title: id.into(),
                    ..Default::default()
                },
                false,
            ),
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn pear_request(
        self: &Rc<Self>,
        ctx: &mut Ctx,
        o: &Obj,
        client: &Client,
        user: &str,
        user_login: &str,
        user_id: &str,
        lvl: u8,
    ) -> Done {
        let failed = |e: Error| reject(Reason::Error, crate::pear::failed(self, e));
        if !self.song_flag(ctx, o, "open", true) {
            return Err(reject(
                Reason::Other("msgClosed"),
                "Song requests are closed right now.",
            ));
        }
        let query = self.song_text(ctx, o, "query");
        // The limits of this viewer's role: empty bypass fields default to nobody, not everyone.
        let bypass = |key: &str| {
            let v = self.song_text(ctx, o, key);
            if v.trim().is_empty() {
                5
            } else {
                required(&v).0
            }
        };
        let (explicit_level, unlimited_level) = (bypass("explicitWho"), bypass("unlimitedWho"));
        let mut max = self.song_limit(ctx, o, "maxPerUser");
        if lvl >= 1 {
            let subs = self.song_limit(ctx, o, "maxPerSubscriber");
            if subs > 0 {
                max = subs;
            }
        }
        if lvl >= 4 || lvl >= unlimited_level {
            max = 0;
        }
        let max_length_ms = self.song_limit(ctx, o, "maxLengthMs");
        let rules = Rules {
            max_per_user: max,
            max_length_ms,
            block_explicit: self.song_flag(ctx, o, "blockExplicit", false) && lvl < 4 && lvl < explicit_level,
            blocked_artists: list(&self.song_text(ctx, o, "blockedArtists")),
            blocked_songs: list(&self.song_text(ctx, o, "blockedSongs"))
                .iter()
                .filter_map(|b| parse::video_of(b))
                .map(|id| parse::uri(&id))
                .collect(),
        };
        ctx.args.insert("pearMaxLength".into(), clock(max_length_ms).into());
        ctx.args.insert("pearMaxRequests".into(), max.to_string().into());
        let insert = Insert::parse(&self.song_text(ctx, o, "insert"));
        let (song, known) = match parse::parse_input(&query) {
            parse::Input::Empty => {
                return Err(reject(Reason::NoQuery, "Please specify a song to add to the queue."));
            }
            parse::Input::Unsupported(kind) => {
                let what = match kind {
                    "playlist" => "Playlists can't be requested, send a link to one song.",
                    "channel" => "That is a channel, send a link to one song.",
                    _ => "That link is not a YouTube song.",
                };
                return Err(reject(Reason::Unsupported, what));
            }
            parse::Input::Video(id) => self.pear_video(client, &id).await.map_err(failed)?,
            parse::Input::Search(words) => {
                let results = client.search(&words).await.map_err(failed)?;
                let song = parse::best(&words, &results).ok_or_else(|| reject(Reason::NotFound, "No track found."))?;
                (song, true)
            }
        };
        let mut track = song.track();
        self.pear_fill(ctx, &track);
        let (player, _) = self.pear_look(client).await.map_err(failed)?;
        let waiting: Vec<String> = {
            let songs = self.pear.songs.borrow();
            songs.check(&rules, user_id, &track, &player)?;
            songs
                .pending()
                .filter(|r| !r.skip)
                .filter_map(|r| r.track.uri.strip_prefix("youtube:video:").map(str::to_string))
                .collect()
        };
        let (queue, at) = match client.add(&song.video_id, insert, &waiting).await {
            Ok(done) => done,
            Err(Error::Protocol(why)) => {
                return Err(reject(
                    Reason::Unavailable,
                    format!("Pear Desktop could not add it: {why}."),
                ));
            }
            Err(e) => return Err(failed(e)),
        };
        if !known {
            // Only the queue says what a bare video id is: the rules that need it are checked now.
            if let Some(item) = queue.items.iter().find(|i| i.index == at) {
                track = item.song.track();
                self.pear_fill(ctx, &track);
                let empty = Player::default();
                let check = Rules {
                    max_per_user: 0,
                    ..rules.clone()
                };
                if let Err(rej) = crate::songrequests::Requests::default().check(&check, user_id, &track, &empty) {
                    let _ = client.remove_at(at).await;
                    return Err(rej);
                }
            }
        }
        self.pear.songs.borrow_mut().add(Request {
            user_id: user_id.into(),
            user: user.into(),
            user_login: user_login.into(),
            track: track.clone(),
            skip: false,
        });
        let playing = client.song().await.ok().flatten();
        let after = player_of(&queue, playing.as_ref(), None);
        *self.pear.playing.borrow_mut() = after.current.as_ref().map(|t| t.uri.clone());
        let (position, time) = place(&after, &track, self.pear.songs.borrow().pending().count());
        ctx.args.insert("pearPosition".into(), position.to_string().into());
        ctx.args.insert("pearTimeToPlay".into(), minutes_seconds(time).into());
        ctx.args.insert("pearRequester".into(), user.to_string().into());
        ctx.args
            .insert("pearRequestedBy".into(), format!(" (requested by @{user})").into());
        Ok(())
    }

    /// Fire the triggers of what just happened.
    fn pear_events(self: &Rc<Self>, ctx: &Ctx, operation: &str, result: &Done) {
        let text = |k: &str| ctx.args.get(k).map(crate::vars::text).unwrap_or_default();
        let fire = |kind, reason: &str| {
            let mut args = Obj::new();
            let user = text("user");
            args.insert("pearRequester".into(), user.clone().into());
            if !text("pearVideoId").is_empty() {
                for key in ["pearTitle", "pearArtist", "pearVideoId", "pearUrl"] {
                    args.insert(key.into(), text(key).into());
                }
                args.insert(
                    "pearDurationMs".into(),
                    text("pearDurationMs").parse::<u64>().unwrap_or(0).into(),
                );
            }
            if !reason.is_empty() {
                args.insert("pearReason".into(), reason.into());
            }
            if kind == crate::pear::T_SONG_REQUESTED {
                args.insert("user".into(), user.into());
                for key in ["userName", "userId", "pearTimeToPlay", "pearRequestedBy"] {
                    if let Some(value) = ctx.args.get(key) {
                        args.insert(key.into(), value.clone());
                    }
                }
                args.insert(
                    "pearPosition".into(),
                    text("pearPosition").parse::<u64>().unwrap_or(0).into(),
                );
            }
            crate::pear::event(self, kind, args);
        };
        use crate::pear::*;
        match (operation, result) {
            ("" | "request", Ok(())) => fire(T_SONG_REQUESTED, ""),
            ("" | "request", Err(rej)) if rej.reason != Reason::Silent => fire(T_REQUEST_REFUSED, refusal(rej)),
            ("remove", Ok(())) => fire(T_REQUEST_TAKEN_BACK, ""),
            ("skip", Ok(())) => fire(T_SONG_SKIPPED, "command"),
            ("voteskip", Ok(())) => {
                fire(T_VOTE_SKIP, "");
                if text("pearVoteDone") == "true" {
                    fire(T_SONG_SKIPPED, "vote");
                }
            }
            ("bansong", Ok(())) => fire(T_SONG_BLOCKED, ""),
            _ => {}
        }
    }

    /// A Pear Desktop player sub-action (99911 to 99929): `pearOk`, `pearResult` and `pearError`.
    pub(super) async fn pear_player(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj, kind: u64) {
        let value = self.expand(ctx, s(o, "value"));
        let extra = self.expand(ctx, s(o, "extra"));
        let _turn = if matches!(kind, 99920..=99922) {
            Some(self.pear.turn.lock().await)
        } else {
            None
        };
        let result = match crate::pear::client(self) {
            Err(e) => Err(e),
            Ok(client) => self
                .pear_call(ctx, &client, kind, value.trim(), extra.trim())
                .await
                .map_err(|e| crate::pear::failed(self, e)),
        };
        match result {
            Ok(v) => {
                ctx.args.insert("pearOk".into(), "true".into());
                ctx.args.insert("pearError".into(), "".into());
                ctx.args.insert("pearResult".into(), v);
            }
            Err(e) => {
                super::record_error(&e);
                ctx.args.insert("pearOk".into(), "false".into());
                ctx.args.insert("pearError".into(), e.clone().into());
                ctx.args.insert("pearResult".into(), Value::Null);
                let mut args = Obj::new();
                args.insert("pearError".into(), e.into());
                crate::pear::event(self, crate::pear::T_ERROR, args);
            }
        }
    }

    async fn pear_call(
        self: &Rc<Self>,
        ctx: &mut Ctx,
        client: &Client,
        kind: u64,
        value: &str,
        extra: &str,
    ) -> Result<Value, Error> {
        let number = |text: &str| crate::fmt::parse_number(text).filter(|n| n.is_finite());
        let done = Ok(Value::Bool(true));
        let fill = |ctx: &mut Ctx, song: &parse::Song| {
            for (k, v) in crate::pear::song_args(song) {
                ctx.args.insert(k, v);
            }
        };
        match kind {
            99911 => client.play().await.and(done),
            99912 => client.pause().await.and(done),
            99913 => client.toggle_play().await.and(done),
            99914 => client.next().await.and(done),
            99915 => client.previous().await.and(done),
            99916 => {
                // "+10" and "-10" move by seconds; a plain number goes to that second.
                let seconds = number(value.trim_start_matches('+')).unwrap_or(0.0);
                if value.starts_with('+') {
                    client.go_forward(seconds).await
                } else if value.starts_with('-') {
                    client.go_back(-seconds).await
                } else {
                    client.seek_to(seconds).await
                }
                .and(done)
            }
            99917 | 99918 => {
                let n = number(value.trim_end_matches('%')).unwrap_or(0.0);
                let level = if kind == 99918 {
                    let (now, _) = client.volume().await?;
                    (f64::from(now) + n).clamp(0.0, 100.0)
                } else {
                    n.clamp(0.0, 100.0)
                } as u32;
                client.set_volume(level).await?;
                ctx.args.insert("pearVolume".into(), level.to_string().into());
                Ok(json!(level))
            }
            99919 => client.toggle_mute().await.and(done),
            99920 => {
                let song = match parse::parse_input(value) {
                    parse::Input::Video(id) => self.pear_video(client, &id).await?.0,
                    parse::Input::Search(words) => {
                        let results = client.search(&words).await?;
                        parse::best(&words, &results).ok_or_else(|| Error::Protocol("no song found".into()))?
                    }
                    parse::Input::Unsupported(kind) => {
                        return Err(Error::Protocol(format!("a {kind} is not one song")))
                    }
                    parse::Input::Empty => return Err(Error::Protocol("no song given".into())),
                };
                let waiting: Vec<String> = self
                    .pear
                    .songs
                    .borrow()
                    .pending()
                    .filter_map(|r| r.track.uri.strip_prefix("youtube:video:").map(str::to_string))
                    .collect();
                let (_, at) = client.add(&song.video_id, Insert::parse(extra), &waiting).await?;
                fill(ctx, &song);
                ctx.args.insert("pearPosition".into(), at.to_string().into());
                Ok(serde_json::to_value(&song).unwrap_or_default())
            }
            99921 => {
                let removed = client.remove(value).await?;
                match removed {
                    Some(song) => {
                        let uri = parse::uri(&song.video_id);
                        if self.pear.songs.borrow_mut().take_back_uri(&uri).is_some() {
                            self.pear.songs.borrow_mut().take_skip(&uri);
                            self.song_queue_changed();
                        }
                        fill(ctx, &song);
                        Ok(serde_json::to_value(&song).unwrap_or_default())
                    }
                    None => Err(Error::Protocol("that song is not in the queue".into())),
                }
            }
            99922 => {
                client.clear_queue().await?;
                self.pear.songs.borrow_mut().clear();
                self.song_queue_changed();
                done
            }
            99923 => match client.song().await? {
                Some(p) => {
                    fill(ctx, &p.song);
                    ctx.args.insert("pearPlaying".into(), (!p.paused).to_string().into());
                    ctx.args.insert("pearPositionMs".into(), p.position_ms.into());
                    Ok(serde_json::to_value(&p).unwrap_or_default())
                }
                None => Ok(Value::Null),
            },
            99924 => {
                let queue = client.queue().await?;
                let shown = tracks_text(
                    queue
                        .upcoming()
                        .iter()
                        .enumerate()
                        .map(|(i, q)| (i + 1, q.song.track().full())),
                );
                ctx.args.insert("pearList".into(), shown.into());
                ctx.args.insert("pearCount".into(), queue.upcoming().len().into());
                Ok(serde_json::to_value(&queue).unwrap_or_default())
            }
            99925 => {
                let results = client.search(value).await?;
                if let Some(best) = parse::best(value, &results).or_else(|| results.first().cloned()) {
                    fill(ctx, &best);
                }
                ctx.args.insert("pearCount".into(), results.len().into());
                Ok(serde_json::to_value(&results).unwrap_or_default())
            }
            99926 => {
                if client.like_state().await? != "LIKE" {
                    client.like().await?;
                }
                done
            }
            99927 => client.dislike().await.and(done),
            99928 => client.shuffle().await.and(done),
            99929 => {
                let times = number(value).map_or(1, |n| n.clamp(1.0, 3.0) as u32);
                client.switch_repeat(times).await.and(done)
            }
            _ => Err(Error::Protocol(format!("no Pear Desktop sub-action {kind}"))),
        }
    }

    /// Open or close the requests (99930), forget them (99931) or change a rule (99932).
    pub(super) fn pear_control(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj, kind: u64) {
        let result = match kind {
            99930 => self.pear_group(ctx).and_then(|group| {
                let open = match super::n(o, "state").max(0.0) as u64 {
                    0 => true,
                    1 => false,
                    _ => crate::groups::values(&self.config(), &group).get("open") == Some(&Value::Bool(false)),
                };
                self.group_setting(&group, "open", &open.to_string()).map(|_| {
                    ctx.args.insert("pearRequestsOpen".into(), open.to_string().into());
                })
            }),
            99931 => {
                self.pear.songs.borrow_mut().clear();
                self.song_queue_changed();
                ctx.args.insert("pearOk".into(), "true".into());
                Ok(())
            }
            _ => self.pear_group(ctx).and_then(|group| {
                let rule = PEAR_RULES[(super::n(o, "rule").max(0.0) as usize).min(PEAR_RULES.len() - 1)];
                let said = self.expand(ctx, s(o, "value"));
                self.group_setting(&group, rule, &said).map(|v| {
                    ctx.args.insert("pearRule".into(), rule.into());
                    ctx.args.insert("pearRuleValue".into(), crate::vars::text(&v).into());
                })
            }),
        };
        if let Err(e) = result {
            crate::error(format!("Pear Desktop song requests: {e}"));
        }
    }

    /// The song changed: requests that played are forgotten (one look at the queue, only while there
    /// are requests).
    pub(crate) async fn pear_track_changed(self: &Rc<Self>, playing: Option<String>) {
        *self.pear.votes.borrow_mut() = Default::default();
        if self.pear.songs.borrow().pending().next().is_none() {
            *self.pear.playing.borrow_mut() = playing.map(|id| parse::uri(&id));
            return;
        }
        let _turn = self.pear.turn.lock().await;
        let Ok(client) = crate::pear::client(self) else { return };
        match self.pear_look(&client).await {
            Ok(_) => self.song_queue_changed(),
            Err(err) => {
                crate::pear::failed(self, err);
            }
        }
    }

    /// The requests waiting, for the `songrequests.queue` topic: without the one that plays.
    pub(crate) fn pear_queue_values(&self) -> Vec<Value> {
        let playing = self.pear.playing.borrow();
        self.pear
            .songs
            .borrow()
            .pending()
            .filter(|r| !r.skip && playing.as_deref() != Some(r.track.uri.as_str()))
            .map(|r| json!({"user": r.user, "title": r.track.name, "artist": r.track.artist(), "uri": r.track.uri, "source": "pear"}))
            .collect()
    }

    /// The requests, in play order, for MCP and the WebSocket server.
    pub fn pear_requests(&self) -> Vec<Value> {
        self.pear
            .songs
            .borrow()
            .pending()
            .map(|r| {
                json!({"user": r.user, "title": r.track.name, "artist": r.track.artist(),
                    "videoId": r.track.uri.strip_prefix("youtube:video:").unwrap_or_default(), "skip": r.skip})
            })
            .collect()
    }
}

/// The reason word a refused request's trigger gets.
fn refusal(rej: &Rejection) -> &'static str {
    match rej.reason {
        Reason::NotAllowed => "notallowed",
        Reason::NoQuery | Reason::NotFound | Reason::Unsupported => "notfound",
        Reason::BlockedArtist | Reason::BlockedSong => "blocked",
        Reason::Explicit => "explicit",
        Reason::Unavailable => "unavailable",
        Reason::TooLong => "toolong",
        Reason::Duplicate => "duplicate",
        Reason::MaxRequests => "limit",
        _ => "error",
    }
}
