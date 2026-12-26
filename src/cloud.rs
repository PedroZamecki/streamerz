//! The opt-in Streamerz account. Platform authorizations never pass through this client.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

const PUBLIC_ORIGIN: &str = "https://streamerz.streamerz-web.workers.dev";
const PUBLIC_PACK_KEYS: &str = include_str!("../assets/marketplace-keys.json");
const API: &str = "/api/v1/desktop";
const SNAPSHOT_LIMIT: usize = 100_000;
const PACK_LIMIT: usize = 4 << 20;

#[cfg(test)]
static TEST_SETUP_ORIGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn origin() -> Option<&'static str> {
    #[cfg(test)]
    if let Some(url) = TEST_SETUP_ORIGIN.get() {
        return Some(url);
    }
    let origin = if crate::brand::IS_DEV {
        option_env!("STREAMERZ_CLOUD_ORIGIN")
            .filter(|origin| !origin.is_empty())
            .unwrap_or(PUBLIC_ORIGIN)
    } else {
        PUBLIC_ORIGIN
    };
    let (scheme, authority) = origin.split_once("://")?;
    let (host, port) = authority
        .split_once(':')
        .map_or((authority, None), |(h, p)| (h, Some(p)));
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || port.is_some_and(|p| p.parse::<u16>().ok().filter(|p| *p > 0).is_none())
    {
        return None;
    }
    (scheme == "https" || (crate::brand::IS_DEV && scheme == "http" && host == "127.0.0.1")).then_some(origin)
}

fn version() -> &'static str {
    option_env!("STREAMERZ_VERSION")
        .filter(|v| numeric_version(v).is_some())
        .unwrap_or("0.0.0")
}

pub struct Pairing {
    login: crate::oauth::Login,
    pub authorization_url: String,
    pub verification_phrase: String,
}

pub struct Approval {
    code: String,
    verifier: String,
    redirect: String,
}

impl Pairing {
    pub async fn wait(self) -> Result<Approval> {
        let redirect = self.login.redirect.clone();
        let verifier = self.login.verifier.clone();
        let code = self.login.checked_code().await.map_err(|e| {
            if e == "access_denied" {
                Error::Api(403, String::new())
            } else {
                Error::Protocol
            }
        })?;
        Ok(Approval {
            code,
            verifier,
            redirect,
        })
    }
}

#[derive(Deserialize)]
struct PairingReply {
    authorization_url: String,
    verification_phrase: String,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

struct Session {
    access: String,
    refresh: String,
    expires: Instant,
}

#[derive(Clone, Deserialize)]
pub struct Account {
    pub display_name: String,
    /// What the Streamerz team turned on for this account: a list of names (`["kick_follows"]`), or an
    /// object of switches.
    #[serde(default)]
    pub features: Value,
}

impl Account {
    pub fn has(&self, feature: &str) -> bool {
        match &self.features {
            Value::Array(list) => list.iter().any(|f| f == feature),
            Value::Object(map) => map.get(feature) == Some(&Value::Bool(true)),
            _ => false,
        }
    }
}

#[derive(Clone, Deserialize)]
pub struct Backup {
    pub id: String,
    pub label: String,
    pub created_at: String,
    pub size_bytes: usize,
    pub checksum_sha256: String,
    pub schema_version: u32,
}

#[derive(Clone, Deserialize)]
pub struct Pack {
    pub id: String,
    pub title: String,
    pub version: String,
}

#[derive(Default)]
pub struct Status {
    pub account: Option<Account>,
    pub session_only: bool,
    pub last_backup_at: Option<String>,
    pub snapshots: Option<Vec<Backup>>,
    pub packs: Option<Vec<Pack>>,
}

#[derive(Default)]
pub struct Cloud {
    pub operation: Mutex<()>,
    pub(crate) session_changed: tokio::sync::Notify,
    session: RefCell<Option<Session>>,
    status: RefCell<Status>,
    pending_backup: RefCell<Option<(String, String)>>,
}

#[derive(Debug)]
pub enum Error {
    Api(u16, String),
    Network,
    Protocol,
    Store,
    UnsupportedBackup,
    UntrustedPack,
}

impl Error {
    pub fn message(&self) -> &'static str {
        crate::i18n::tr(match self {
            Self::Network => "cloud.network",
            Self::Store => "cloud.store_unavailable",
            Self::UnsupportedBackup => "cloud.backup_unsupported",
            Self::UntrustedPack => "cloud.pack_untrusted",
            Self::Api(401, _) => "cloud.session_expired",
            Self::Api(403, _) => "cloud.denied",
            Self::Api(404, _) => "cloud.unavailable",
            Self::Api(409, error) if error == "snapshot_limit_reached" => "cloud.snapshot_limit",
            Self::Api(429, _) => "cloud.try_later",
            Self::Api(503, _) => "cloud.unavailable",
            Self::Api(..) | Self::Protocol => "cloud.failed",
        })
    }
}

type Result<T> = std::result::Result<T, Error>;

fn saved_path() -> Option<PathBuf> {
    let hash = crate::fmt::hex(&Sha256::digest(origin()?.as_bytes()));
    let path = crate::config_path();
    let mut name = path.file_name()?.to_os_string();
    name.push(format!(".cloud-{}", &hash[..16]));
    Some(path.with_file_name(name))
}

fn forget_saved() -> Result<()> {
    if let Some(path) = saved_path() {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Error::Store),
        }
    }
    Ok(())
}

fn random_id() -> Result<String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0; 16];
    SystemRandom::new().fill(&mut bytes).map_err(|_| Error::Protocol)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = crate::fmt::hex(&bytes);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

fn token_value(token: &str) -> bool {
    (32..=256).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

async fn send<T: DeserializeOwned>(method: &str, path: &str, token: Option<&str>, body: &Value) -> Result<T> {
    let origin = origin().ok_or(Error::Protocol)?;
    let body = if body.is_null() {
        Vec::new()
    } else {
        serde_json::to_vec(body).map_err(|_| Error::Protocol)?
    };
    let mut headers = vec![("Accept".into(), "application/json".into())];
    if !body.is_empty() {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    if let Some(token) = token {
        headers.push(("Authorization".into(), format!("Bearer {token}")));
    }
    let response = crate::http::request_once(method, &format!("{origin}{API}{path}"), &headers, &body)
        .await
        .map_err(|_| Error::Network)?;
    if response.status == 204 {
        return serde_json::from_str("null").map_err(|_| Error::Protocol);
    }
    if !(200..300).contains(&response.status) {
        let result = serde_json::from_slice::<Value>(&response.body).unwrap_or(Value::Null);
        let error = result["error"].as_str().filter(|s| s.len() < 80).unwrap_or("");
        return Err(Error::Api(response.status, error.to_owned()));
    }
    serde_json::from_slice(&response.body).map_err(|_| Error::Protocol)
}

impl Cloud {
    #[cfg(test)]
    pub(crate) fn local_test_session(&self, port: u16, access: String) {
        TEST_SETUP_ORIGIN.set(format!("http://127.0.0.1:{port}")).unwrap();
        *self.session.borrow_mut() = Some(Session {
            access,
            refresh: String::new(),
            expires: Instant::now() + Duration::from_secs(180),
        });
    }

    /// Signed in (offline), with an account that has `features`.
    #[cfg(test)]
    pub(crate) fn test_account(&self, features: Value) {
        *self.session.borrow_mut() = Some(Session {
            access: "test".into(),
            refresh: String::new(),
            expires: Instant::now() + Duration::from_secs(180),
        });
        self.status.borrow_mut().account = Some(Account {
            display_name: "Test".into(),
            features,
        });
    }

    pub fn status(&self) -> std::cell::Ref<'_, Status> {
        self.status.borrow()
    }

    /// Whether the signed-in account has `feature` turned on.
    pub fn has_feature(&self, feature: &str) -> bool {
        self.has_session() && self.status.borrow().account.as_ref().is_some_and(|a| a.has(feature))
    }

    pub fn has_session(&self) -> bool {
        self.session.borrow().is_some()
    }

    pub fn has_saved(&self) -> bool {
        saved_path().is_some_and(|path| path.is_file())
    }

    pub fn hide_backups(&self) {
        self.status.borrow_mut().snapshots = None;
    }

    pub fn hide_packs(&self) {
        self.status.borrow_mut().packs = None;
    }

    pub async fn pair(&self, name: &str) -> Result<Pairing> {
        let login = crate::oauth::Login::bind(0, "/callback")
            .await
            .map_err(|_| Error::Protocol)?;
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        let response: PairingReply = send(
            "POST",
            "/pair/start",
            None,
            &json!({
                "device_name": if name.is_empty() { "Streamerz" } else { &name },
                "platform": if cfg!(windows) { "windows" } else { "linux" },
                "app_version": version(),
                "redirect_uri": login.redirect,
                "code_challenge": login.challenge,
                "state": login.state,
            }),
        )
        .await?;
        let allowed = format!("{}/account/?", origin().ok_or(Error::Protocol)?);
        if !response.authorization_url.starts_with(&allowed)
            || response.authorization_url.bytes().any(|b| b.is_ascii_control())
            || response.verification_phrase.len() != 6
            || !response.verification_phrase.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(Error::Protocol);
        }
        Ok(Pairing {
            login,
            authorization_url: response.authorization_url,
            verification_phrase: response.verification_phrase,
        })
    }

    pub async fn finish_pair(&self, approval: Approval) -> Result<()> {
        let issued = send(
            "POST",
            "/token",
            None,
            &json!({
                "grant_type": "authorization_code", "code": approval.code,
                "code_verifier": approval.verifier, "redirect_uri": approval.redirect,
            }),
        )
        .await?;
        self.remember(issued).await?;
        self.account().await
    }

    async fn remember(&self, issued: TokenReply) -> Result<()> {
        if !token_value(&issued.access_token)
            || !token_value(&issued.refresh_token)
            || !(1..=3600).contains(&issued.expires_in)
        {
            return Err(Error::Protocol);
        }
        let refresh = issued.refresh_token.clone();
        let signed_in = self.has_session();
        *self.session.borrow_mut() = Some(Session {
            access: issued.access_token,
            refresh: issued.refresh_token,
            expires: Instant::now() + Duration::from_secs(issued.expires_in),
        });
        if !signed_in {
            self.session_changed.notify_waiters();
        }
        let saved = tokio::task::spawn_blocking(move || {
            let path = saved_path().ok_or(Error::Store)?;
            crate::secrets::save_cloud(&path, refresh.as_bytes()).map_err(|_| Error::Store)
        })
        .await
        .is_ok_and(|saved| saved.is_ok());
        if !saved {
            let _ = forget_saved();
        }
        self.status.borrow_mut().session_only = !saved;
        Ok(())
    }

    async fn access(&self) -> Result<String> {
        self.access_with(true).await
    }

    /// At start: a saved sign-in is unlocked without a keyring prompt and refreshed once, like the
    /// platform logins. Locked keyring or offline, it stays saved and "Resume sign-in" retries.
    pub async fn resume(&self) -> Result<()> {
        let access = self.access_with(false).await?;
        let result = send("GET", "/account", Some(&access), &Value::Null).await;
        if matches!(result, Err(Error::Api(401, _))) {
            let _ = self.forget();
        }
        self.status.borrow_mut().account = Some(result?);
        // What the account may use can change what runs (Kick follows through the relay).
        self.session_changed.notify_waiters();
        Ok(())
    }

    pub(crate) async fn access_with(&self, interactive: bool) -> Result<String> {
        if let Some(token) = self
            .session
            .borrow()
            .as_ref()
            .filter(|s| s.expires > Instant::now() + Duration::from_secs(5))
            .map(|s| s.access.clone())
        {
            return Ok(token);
        }
        let refresh = self.session.borrow().as_ref().map(|session| session.refresh.clone());
        let refresh = match refresh {
            Some(refresh) => refresh,
            None => {
                let path = saved_path()
                    .filter(|path| path.is_file())
                    .ok_or(Error::Api(401, String::new()))?;
                tokio::task::spawn_blocking(move || {
                    let bytes = crate::secrets::load_cloud(&path, interactive).map_err(|_| Error::Store)?;
                    let refresh = String::from_utf8(bytes).map_err(|_| Error::Store)?;
                    token_value(&refresh).then_some(refresh).ok_or(Error::Store)
                })
                .await
                .map_err(|_| Error::Store)??
            }
        };
        let issued = send(
            "POST",
            "/token",
            None,
            &json!({
                "grant_type": "refresh_token", "refresh_token": refresh,
            }),
        )
        .await;
        match issued {
            Ok(issued) => {
                self.remember(issued).await?;
                self.session
                    .borrow()
                    .as_ref()
                    .map(|s| s.access.clone())
                    .ok_or(Error::Protocol)
            }
            Err(error) => {
                if matches!(error, Error::Api(400 | 401 | 403, _)) {
                    let _ = self.forget();
                }
                Err(error)
            }
        }
    }

    async fn authenticated<T: DeserializeOwned>(&self, method: &str, path: &str, body: &Value) -> Result<T> {
        let access = self.access().await?;
        let result = send(method, path, Some(&access), body).await;
        if matches!(result, Err(Error::Api(401, _))) {
            let _ = self.forget();
        }
        result
    }

    pub async fn setup(&self, method: &str, path: &str, body: &Value) -> Result<Value> {
        self.authenticated(method, &format!("/setup/{path}"), body).await
    }

    pub async fn setup_part(&self, hash: &str, bytes: Option<&[u8]>) -> Result<Vec<u8>> {
        let access = self.access().await?;
        let url = format!("{}{API}/setup/parts/{hash}", origin().ok_or(Error::Protocol)?);
        let headers = [
            ("Authorization".into(), format!("Bearer {access}")),
            ("Content-Type".into(), "application/octet-stream".into()),
        ];
        let response = crate::http::request_once(
            if bytes.is_some() { "PUT" } else { "GET" },
            &url,
            &headers,
            bytes.unwrap_or_default(),
        )
        .await
        .map_err(|_| Error::Network)?;
        if !(200..300).contains(&response.status) {
            return Err(Error::Api(response.status, String::new()));
        }
        Ok(response.body)
    }

    pub async fn account(&self) -> Result<()> {
        let account = self.authenticated("GET", "/account", &Value::Null).await?;
        self.status.borrow_mut().account = Some(account);
        self.session_changed.notify_waiters();
        Ok(())
    }

    fn forget(&self) -> Result<()> {
        *self.session.borrow_mut() = None;
        self.session_changed.notify_waiters();
        *self.status.borrow_mut() = Status::default();
        *self.pending_backup.borrow_mut() = None;
        forget_saved()
    }

    pub async fn sign_out(&self) -> Result<()> {
        // Local sign-out succeeds during an outage. A still-active device can also be revoked online.
        let access = self.session.borrow().as_ref().map(|s| s.access.clone());
        let saved = self.has_saved();
        self.forget()?;
        if let Some(access) = access {
            send::<Value>("DELETE", "/session", Some(&access), &Value::Null).await?;
        } else if saved {
            return Err(Error::Api(401, String::new()));
        }
        Ok(())
    }

    pub async fn backups(&self) -> Result<()> {
        #[derive(Deserialize)]
        struct Reply {
            backups: Vec<Backup>,
        }
        let Reply { mut backups } = self.authenticated("GET", "/backups", &Value::Null).await?;
        backups.retain(|backup| valid_id(&backup.id));
        let mut state = self.status.borrow_mut();
        state.last_backup_at = backups.first().map(|backup| backup.created_at.clone());
        state.snapshots = Some(backups);
        Ok(())
    }

    pub async fn upload(&self, snapshot: &Preferences, label: &str) -> Result<()> {
        let payload = serde_json::to_string(snapshot).map_err(|_| Error::UnsupportedBackup)?;
        let hash = crate::fmt::hex(&Sha256::digest(payload.as_bytes()));
        let idempotency = self
            .pending_backup
            .borrow()
            .as_ref()
            .filter(|(pending, _)| pending == &hash)
            .map(|(_, id)| id.clone());
        let idempotency = match idempotency {
            Some(id) => id,
            None => {
                let id = random_id()?;
                *self.pending_backup.borrow_mut() = Some((hash.clone(), id.clone()));
                id
            }
        };
        #[derive(Deserialize)]
        struct Reply {
            checksum_sha256: String,
            size_bytes: usize,
        }
        let reply: Reply = self
            .authenticated(
                "POST",
                "/backups",
                &json!({
                    "idempotency_key": idempotency, "label": label, "desktop_version": version(),
                    "schema_version": 1, "payload": payload,
                }),
            )
            .await?;
        if reply.checksum_sha256 != hash || reply.size_bytes != payload.len() {
            return Err(Error::Protocol);
        }
        *self.pending_backup.borrow_mut() = None;
        Ok(())
    }

    pub async fn snapshot(&self, id: &str) -> Result<Preferences> {
        if !valid_id(id) {
            return Err(Error::Protocol);
        }
        #[derive(Deserialize)]
        struct Saved {
            #[serde(flatten)]
            backup: Backup,
            payload: Value,
        }
        #[derive(Deserialize)]
        struct Reply {
            backup: Saved,
        }
        let Reply { backup } = self
            .authenticated("GET", &format!("/backups/{id}"), &Value::Null)
            .await?;
        if backup.backup.id != id {
            return Err(Error::Protocol);
        }
        let Some(payload) = backup.payload.as_str() else {
            return Err(Error::UnsupportedBackup);
        };
        Preferences::checked(&backup.backup, payload)
    }

    pub async fn packs(&self) -> Result<()> {
        #[derive(Deserialize)]
        struct Reply {
            packs: Vec<Pack>,
        }
        let Reply { mut packs } = self.authenticated("GET", "/packs", &Value::Null).await?;
        packs.retain(|pack| valid_id(&pack.id));
        self.status.borrow_mut().packs = Some(packs);
        Ok(())
    }

    pub async fn pack(&self, id: &str) -> Result<crate::package::Package> {
        if !valid_id(id) {
            return Err(Error::Protocol);
        }
        let delivery: Delivery = self.authenticated("GET", &format!("/packs/{id}"), &Value::Null).await?;
        pinned_pack(
            id,
            &delivery.key_id,
            &delivery.manifest,
            &delivery.signature,
            PackArchive::Base64(delivery.archive),
        )
    }
}

enum PackArchive {
    Base64(String),
    Raw(Vec<u8>),
}

/// Verifies a delivery with the pack key it names, which must be pinned in this build.
fn pinned_pack(
    id: &str,
    key_id: &str,
    manifest: &str,
    signature: &str,
    archive: PackArchive,
) -> Result<crate::package::Package> {
    let pins = if crate::brand::IS_DEV {
        option_env!("STREAMERZ_PACK_PUBLIC_KEYS").unwrap_or(PUBLIC_PACK_KEYS)
    } else {
        PUBLIC_PACK_KEYS
    };
    let pins =
        serde_json::from_str::<std::collections::BTreeMap<String, String>>(pins).map_err(|_| Error::UntrustedPack)?;
    let key = pins.get(key_id).ok_or(Error::UntrustedPack)?;
    verified_pack_archive(id, key, key_id, manifest, signature, archive, version())
}

/// A free pack the site serves as static files (`/packs/index.json`): no account, no API call.
#[derive(Clone, Deserialize)]
pub struct FreePack {
    pub id: String,
    pub version: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
}

const FREE_INDEX_LIMIT: usize = 64 * 1024;

/// One static file from the site, without credentials.
async fn fetch_static(path: &str, limit: usize) -> Result<Vec<u8>> {
    let origin = origin().ok_or(Error::Protocol)?;
    let headers = [("User-Agent".to_string(), "Streamerz".to_string())];
    let response = crate::http::request_once("GET", &format!("{origin}{path}"), &headers, b"")
        .await
        .map_err(|_| Error::Network)?;
    if response.status != 200 {
        return Err(Error::Api(response.status, String::new()));
    }
    if response.body.len() > limit {
        return Err(Error::UntrustedPack);
    }
    Ok(response.body)
}

/// The free packs listed on the site.
pub async fn free_packs() -> Result<Vec<FreePack>> {
    #[derive(Deserialize)]
    struct Index {
        format: u8,
        packs: Vec<FreePack>,
    }
    let index: Index = serde_json::from_slice(&fetch_static("/packs/index.json", FREE_INDEX_LIMIT).await?)
        .map_err(|_| Error::Protocol)?;
    if index.format != 1 {
        return Err(Error::Protocol);
    }
    Ok(index
        .packs
        .into_iter()
        .filter(|pack| valid_id(&pack.id) && numeric_version(&pack.version).is_some())
        .collect())
}

/// Downloads one free pack and checks it exactly like a private delivery.
pub async fn free_pack(pack: &FreePack) -> Result<crate::package::Package> {
    #[derive(Deserialize)]
    struct Descriptor {
        key_id: String,
        manifest: String,
        signature: String,
    }
    if !valid_id(&pack.id) || numeric_version(&pack.version).is_none() {
        return Err(Error::Protocol);
    }
    let folder = format!("/packs/{}/{}", pack.id, pack.version);
    let descriptor: Descriptor =
        serde_json::from_slice(&fetch_static(&format!("{folder}/signed-manifest.json"), 16 * 1024).await?)
            .map_err(|_| Error::UntrustedPack)?;
    let archive = fetch_static(&format!("{folder}/pack.streamerz"), PACK_LIMIT).await?;
    pinned_pack(
        &pack.id,
        &descriptor.key_id,
        &descriptor.manifest,
        &descriptor.signature,
        PackArchive::Raw(archive),
    )
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub theme: crate::host::Theme,
    pub locale: String,
    pub animations: bool,
}

impl Preferences {
    pub fn from_config(config: &crate::Config) -> Self {
        Self {
            theme: config.theme.unwrap_or(if config.dark {
                crate::host::Theme::Dark
            } else {
                crate::host::Theme::Light
            }),
            locale: config.locale.clone(),
            animations: config.animations,
        }
    }

    fn checked(backup: &Backup, payload: &str) -> Result<Self> {
        if backup.schema_version != 1
            || payload.len() > SNAPSHOT_LIMIT
            || payload.len() != backup.size_bytes
            || crate::fmt::hex(&Sha256::digest(payload.as_bytes())) != backup.checksum_sha256
        {
            return Err(Error::UnsupportedBackup);
        }
        let prefs = serde_json::from_str::<Self>(payload).map_err(|_| Error::UnsupportedBackup)?;
        if !prefs.locale.is_empty() && !crate::i18n::all().any(|(code, _)| code == prefs.locale) {
            return Err(Error::UnsupportedBackup);
        }
        Ok(prefs)
    }

    pub fn apply(self, config: &mut crate::Config) {
        config.theme = Some(self.theme);
        config.locale = self.locale;
        config.animations = self.animations;
    }
}

/// The same typed snapshot written to a folder the user picks (a synced folder works as a cloud with
/// no account and no server). Only files named by [`folder_name`] are read back.
pub mod folder {
    use super::{Backup, Preferences, SNAPSHOT_LIMIT};
    use serde::{Deserialize, Serialize};
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};

    const FORMAT: &str = "streamerz-backup";
    const PREFIX: &str = "streamerz-backup-";
    const SUFFIX: &str = ".json";
    /// Older Streamerz backups past this many are removed from the folder; other files never are.
    const KEEP: usize = 10;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        format: String,
        schema_version: u32,
        created_at: i64,
        desktop_version: String,
        checksum_sha256: String,
        payload: String,
    }

    pub struct Entry {
        pub path: PathBuf,
        pub made: i64,
    }

    pub fn folder_name(made: i64) -> String {
        format!("{PREFIX}{made}{SUFFIX}")
    }

    /// The file's bytes: the exact payload string with its checksum, as the cloud format keeps it.
    pub fn encode(snapshot: &Preferences, made: i64) -> Vec<u8> {
        let payload = serde_json::to_string(snapshot).unwrap_or_default();
        let file = File {
            format: FORMAT.into(),
            schema_version: 1,
            created_at: made,
            desktop_version: crate::brand::VERSION.into(),
            checksum_sha256: crate::fmt::hex(&Sha256::digest(payload.as_bytes())),
            payload,
        };
        serde_json::to_vec_pretty(&file).unwrap_or_default()
    }

    pub fn decode(bytes: &[u8]) -> super::Result<Preferences> {
        if bytes.len() > SNAPSHOT_LIMIT * 2 {
            return Err(super::Error::UnsupportedBackup);
        }
        let file: File = serde_json::from_slice(bytes).map_err(|_| super::Error::UnsupportedBackup)?;
        if file.format != FORMAT {
            return Err(super::Error::UnsupportedBackup);
        }
        let backup = Backup {
            id: String::new(),
            label: String::new(),
            created_at: String::new(),
            size_bytes: file.payload.len(),
            checksum_sha256: file.checksum_sha256,
            schema_version: file.schema_version,
        };
        Preferences::checked(&backup, &file.payload)
    }

    /// Streamerz backups in `dir`, newest first. Links and other files are skipped.
    pub fn list(dir: &Path) -> Vec<Entry> {
        let mut found: Vec<Entry> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| {
                let name = entry.file_name();
                let made = name
                    .to_str()?
                    .strip_prefix(PREFIX)?
                    .strip_suffix(SUFFIX)?
                    .parse()
                    .ok()?;
                Some(Entry {
                    path: entry.path(),
                    made,
                })
            })
            .collect();
        found.sort_by_key(|entry| std::cmp::Reverse(entry.made));
        found
    }

    /// Writes the snapshot next to the others (through a temporary file), then trims the oldest.
    pub fn write(dir: &Path, snapshot: &Preferences, made: i64) -> std::io::Result<PathBuf> {
        if !dir.is_dir() {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        let path = dir.join(folder_name(made));
        let part = dir.join(format!("{}.part", folder_name(made)));
        std::fs::write(&part, encode(snapshot, made))?;
        if let Err(error) = std::fs::rename(&part, &path) {
            let _ = std::fs::remove_file(&part);
            return Err(error);
        }
        for old in list(dir).into_iter().skip(KEEP) {
            let _ = std::fs::remove_file(old.path);
        }
        Ok(path)
    }

    /// Reads one backup, refusing anything that isn't a small regular file.
    pub fn read(path: &Path) -> super::Result<Preferences> {
        use std::io::Read;
        let meta = std::fs::symlink_metadata(path).map_err(|_| super::Error::UnsupportedBackup)?;
        if !meta.is_file() || meta.len() > (SNAPSHOT_LIMIT * 2) as u64 {
            return Err(super::Error::UnsupportedBackup);
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take((SNAPSHOT_LIMIT * 2) as u64 + 1).read_to_end(&mut bytes))
            .map_err(|_| super::Error::UnsupportedBackup)?;
        decode(&bytes)
    }
}

#[derive(Deserialize)]
struct Delivery {
    key_id: String,
    manifest: String,
    signature: String,
    archive: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u8,
    key_id: String,
    listing_id: String,
    version: String,
    sha256: String,
    size_bytes: usize,
    min_desktop_version: String,
    permissions: Vec<String>,
}

fn numeric_version(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut number = || {
        let n = parts.next()?;
        (n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit()))
            .then(|| n.parse().ok())
            .flatten()
    };
    let version = (number()?, number()?, number()?);
    parts.next().is_none().then_some(version)
}

#[cfg(test)]
fn verified_pack(id: &str, key: &str, delivery: Delivery, desktop_version: &str) -> Result<crate::package::Package> {
    verified_pack_archive(
        id,
        key,
        &delivery.key_id,
        &delivery.manifest,
        &delivery.signature,
        PackArchive::Base64(delivery.archive),
        desktop_version,
    )
}

fn verified_pack_archive(
    id: &str,
    key: &str,
    key_id: &str,
    manifest_b64: &str,
    signature_b64: &str,
    archive: PackArchive,
    desktop_version: &str,
) -> Result<crate::package::Package> {
    use ring::signature;
    let decode = |value: &str| B64.decode(value).map_err(|_| Error::UntrustedPack);
    let archive_too_large = match &archive {
        PackArchive::Base64(encoded) => encoded.len() > PACK_LIMIT.div_ceil(3) * 4,
        PackArchive::Raw(raw) => raw.len() > PACK_LIMIT,
    };
    if manifest_b64.len() > 8192 || archive_too_large || key.len() != 43 || signature_b64.len() != 86 {
        return Err(Error::UntrustedPack);
    }
    let manifest_bytes = decode(manifest_b64)?;
    signature::UnparsedPublicKey::new(&signature::ED25519, decode(key)?)
        .verify(&manifest_bytes, &decode(signature_b64)?)
        .map_err(|_| Error::UntrustedPack)?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|_| Error::UntrustedPack)?;
    let min = numeric_version(&manifest.min_desktop_version).ok_or(Error::UntrustedPack)?;
    if manifest.format != 1
        || manifest.key_id != key_id
        || manifest.listing_id != id
        || numeric_version(&manifest.version).is_none()
        || numeric_version(desktop_version).is_none_or(|version| version < min)
        || manifest.size_bytes > PACK_LIMIT
        || !manifest.permissions.is_empty()
    {
        return Err(Error::UntrustedPack);
    }
    let archive = match archive {
        PackArchive::Base64(encoded) => decode(&encoded)?,
        PackArchive::Raw(raw) => raw,
    };
    if archive.len() != manifest.size_bytes || crate::fmt::hex(&Sha256::digest(&archive)) != manifest.sha256 {
        return Err(Error::UntrustedPack);
    }
    let entries = crate::zip::read(&archive, PACK_LIMIT as u64).map_err(|_| Error::UntrustedPack)?;
    if entries
        .iter()
        .any(|(name, _)| name != "template.json" && !name.starts_with("files/"))
    {
        return Err(Error::UntrustedPack);
    }
    let mut package = crate::package::unpacked(&entries).map_err(|_| Error::UntrustedPack)?;
    if !package.meta.permissions.is_empty() || !package.meta.commands.is_empty() || !package.meta.timers.is_empty() {
        return Err(Error::UntrustedPack);
    }
    let template_id = format!("{}{id}", crate::package::MARKETPLACE_ID_PREFIX);
    package.meta.template.id = template_id.clone();
    package
        .export
        .get_mut("streamerz")
        .and_then(|value| value["groups"].as_object_mut())
        .and_then(|groups| groups.get_mut(&package.name))
        .ok_or(Error::UntrustedPack)?["template"]["id"] = template_id.into();
    Ok(package)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    const PACK_ID: &str = "2d834083-5e6d-4ead-b11e-005216a47a47";

    #[test]
    fn a_saved_sign_in_that_cannot_be_unlocked_at_start_stays_saved_for_resume() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let cloud = Cloud::default();
        let path = saved_path().unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(matches!(rt.block_on(cloud.resume()), Err(Error::Api(401, _))));
        crate::fileio::make_parent(&path).unwrap();
        std::fs::write(&path, "keyring:not-a-sealed-token").unwrap();
        assert!(matches!(rt.block_on(cloud.resume()), Err(Error::Store)));
        assert!(cloud.has_saved() && cloud.status().account.is_none());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn folder_backups_round_trip_and_refuse_changes_and_strangers() {
        let dir = std::env::temp_dir().join(format!("streamerz-folder-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let prefs = Preferences {
            theme: crate::host::Theme::Light,
            locale: "pt_BR".into(),
            animations: false,
        };
        // Written files read back the same, newest first, and others in the folder are left alone.
        std::fs::write(dir.join("notes.json"), b"{}").unwrap();
        std::fs::create_dir_all(dir.join(folder::folder_name(99))).unwrap();
        for made in 1..=12 {
            folder::write(&dir, &prefs, made).unwrap();
        }
        let found = folder::list(&dir);
        assert_eq!(
            found.iter().map(|e| e.made).collect::<Vec<_>>(),
            (3..=12).rev().collect::<Vec<_>>()
        );
        assert!(dir.join("notes.json").is_file() && dir.join(folder::folder_name(99)).is_dir());
        let back = folder::read(&found[0].path).unwrap();
        assert_eq!(
            serde_json::to_string(&back).unwrap(),
            serde_json::to_string(&prefs).unwrap()
        );
        // A changed payload, an unknown field, another format or an oversized file are refused.
        let text = String::from_utf8(folder::encode(&prefs, 5)).unwrap();
        assert!(folder::decode(text.replace("pt_BR", "en_US").as_bytes()).is_err());
        assert!(folder::decode(text.replacen('{', "{\"extra\": 1, ", 1).as_bytes()).is_err());
        assert!(folder::decode(text.replace("streamerz-backup", "other").as_bytes()).is_err());
        let big = dir.join(folder::folder_name(500));
        std::fs::write(&big, vec![b' '; SNAPSHOT_LIMIT * 2 + 1]).unwrap();
        assert!(folder::read(&big).is_err());
        // A missing folder is an error, not a new folder.
        assert!(folder::write(&dir.join("missing"), &prefs, 1).is_err());
        assert!(!dir.join("missing").exists());
        #[cfg(unix)]
        {
            let link = dir.join(folder::folder_name(600));
            std::os::unix::fs::symlink(&found[0].path, &link).unwrap();
            assert!(folder::list(&dir).iter().all(|e| e.made != 600));
            assert!(folder::read(&link).is_err());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn backup(payload: &str) -> Backup {
        Backup {
            id: PACK_ID.into(),
            label: "".into(),
            created_at: "".into(),
            schema_version: 1,
            size_bytes: payload.len(),
            checksum_sha256: crate::fmt::hex(&Sha256::digest(payload.as_bytes())),
        }
    }

    #[test]
    fn portable_preferences_are_exact_and_do_not_restore_secrets_or_machine_settings() {
        let payload = r#"{"theme":"light","locale":"pt_BR","animations":false}"#;
        let mut local = crate::Config {
            instance_name: "Local rig".into(),
            ..Default::default()
        };
        let prefs = Preferences::checked(&backup(payload), payload).unwrap();
        prefs.apply(&mut local);
        assert_eq!(
            serde_json::to_string(&Preferences::from_config(&local)).unwrap(),
            payload
        );
        assert_eq!(local.instance_name, "Local rig");
        for invalid in [
            r#"{"theme":"light","locale":"en_US","animations":true,"token":"x"}"#,
            r#"{"theme":"automatic","locale":"","animations":true}"#,
            r#"{"theme":"system","locale":"zz_ZZ","animations":false}"#,
            r#"{"theme":"light","locale":"","animations":true,"theme":"dark"}"#,
        ] {
            assert!(Preferences::checked(&backup(invalid), invalid).is_err());
        }
        assert!(Preferences::checked(&backup(payload), &payload.replace("light", "dark")).is_err());
    }

    fn signed_pack(actions: bool) -> (String, Delivery) {
        let mut entries = vec![
            (
                "template.json".into(),
                serde_json::to_vec(&json!({
                    "format": 1, "name": "Reviewed overlay",
                    "meta": {
                        "files": [{"name": "index.html"}],
                        "template": {"id": "untrusted local id", "version": "1.0.0"}
                    }
                }))
                .unwrap(),
            ),
            ("files/index.html".into(), b"<p>Reviewed overlay</p>".to_vec()),
        ];
        if actions {
            entries.push(("actions.json".into(), b"{}".to_vec()));
        }
        let archive = crate::zip::write(&entries).unwrap();
        let key_pair = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).unwrap();
        let manifest = serde_json::to_vec(&json!({
            "format": 1, "key_id": "native-test", "listing_id": PACK_ID, "version": "1.0.0",
            "sha256": crate::fmt::hex(&Sha256::digest(&archive)), "size_bytes": archive.len(),
            "permissions": [], "min_desktop_version": "1.11.0",
        }))
        .unwrap();
        let signature = key_pair.sign(&manifest);
        let delivery = Delivery {
            key_id: "native-test".into(),
            manifest: B64.encode(manifest),
            signature: B64.encode(signature),
            archive: B64.encode(archive),
        };
        (B64.encode(key_pair.public_key()), delivery)
    }

    #[test]
    fn private_delivery_verifies_signature_hash_and_limitations_before_import() {
        let (key, delivery) = signed_pack(false);
        let pack = verified_pack(PACK_ID, &key, delivery, "v1.11.0").unwrap();
        let mut config = crate::Config::default();
        crate::package::install(&mut config, &pack).unwrap();
        assert_eq!(
            crate::groups::meta(&config, &pack.name).template.id,
            format!("streamerz-marketplace:{PACK_ID}")
        );
        assert!(crate::package::pack(&config, &pack.name, false).is_err());

        let (key, delivery) = signed_pack(true);
        assert!(verified_pack(PACK_ID, &key, delivery, "v1.11.0").is_err());
        let (key, delivery) = signed_pack(false);
        assert!(verified_pack(PACK_ID, &key, delivery, "v1.10.2").is_err());
        let (key, mut delivery) = signed_pack(false);
        delivery.signature.replace_range(..1, "!");
        assert!(verified_pack(PACK_ID, &key, delivery, "v1.11.0").is_err());
        let (key, mut delivery) = signed_pack(false);
        delivery.archive.push('x');
        assert!(verified_pack(PACK_ID, &key, delivery, "v1.11.0").is_err());

        // Free packs verify raw archive bytes directly without a base64 round-trip.
        let (key, delivery) = signed_pack(false);
        let raw_bytes = B64.decode(&delivery.archive).unwrap();
        let raw_pack = verified_pack_archive(
            PACK_ID,
            &key,
            &delivery.key_id,
            &delivery.manifest,
            &delivery.signature,
            PackArchive::Raw(raw_bytes.clone()),
            "v1.11.0",
        )
        .unwrap();
        let b64_pack = verified_pack(PACK_ID, &key, delivery, "v1.11.0").unwrap();
        assert_eq!(raw_pack.name, b64_pack.name);
        assert_eq!(raw_pack.meta, b64_pack.meta);
        assert_eq!(raw_pack.export, b64_pack.export);
        assert!(verified_pack_archive(
            PACK_ID,
            &key,
            "native-test",
            &B64.encode(b"{}"),
            &B64.encode([0u8; 64]),
            PackArchive::Raw(vec![0u8; PACK_LIMIT + 1]),
            "v1.11.0",
        )
        .is_err());
    }
    // The web integration runner passes a short-lived local desktop session on stdin.
    #[tokio::test]
    #[ignore = "run through streamerz-web's Supabase integration suite"]
    async fn setup_through_local_worker() {
        use crate::obs_setup::{inventory, online, restore, store, tests, Tokens};
        let mut input = String::new();
        std::io::stdin().read_line(&mut input).unwrap();
        let (port, token) = input.trim().split_once(' ').unwrap();
        let port = port.parse::<u16>().unwrap();
        TEST_SETUP_ORIGIN.set(format!("http://127.0.0.1:{port}")).unwrap();
        let session = || {
            let cloud = Cloud::default();
            *cloud.session.borrow_mut() = Some(Session {
                access: token.to_string(),
                refresh: String::new(),
                expires: Instant::now() + Duration::from_secs(180),
            });
            cloud
        };
        let source = tests::scratch("upload");
        let target = tests::scratch("download");
        let source_root = source.join("store");
        let target_root = target.join("store");
        let places = inventory::tests::fake_obs(&source);
        let inv = inventory::read(&places);
        let tokens = Tokens::here(&places, &inv.install.as_ref().unwrap().root);
        let part = store::StreamerzPart {
            kinds: vec!["scenes".into(), "profiles".into(), "media".into()],
            ..Default::default()
        };
        let m = store::make(
            &source_root,
            &inv,
            &tokens,
            part,
            store::Kind::Manual,
            "private name",
            1765620000,
        )
        .unwrap();
        let first = session();
        online::available().await.unwrap();
        let quota = first.setup("GET", "quota", &Value::Null).await.unwrap();
        let salt = quota["salt"].as_str().unwrap();
        let phrase = "temporary setup round trip";
        let key = online::Key::derive(salt, phrase);
        for round in 0..2 {
            let stats = online::upload(&first, &key, &source_root, m.clone(), &quota)
                .await
                .unwrap();
            assert_eq!(stats["sentParts"] == 0, round == 1);
        }
        let second = session();
        let copies = online::list(&second).await.unwrap();
        assert_eq!(copies.len(), 2);
        assert_eq!(copies[0]["label"], "");
        let id = copies[0]["id"].as_str().unwrap();
        let wrong = online::Key::derive(salt, "wrong");
        assert!(online::download(&second, &wrong, &target_root, id).await.is_err());
        assert!(store::list(&target_root).is_empty());
        let recovered = online::Key::derive(salt, phrase);
        let copy = online::download(&second, &recovered, &target_root, id).await.unwrap();
        assert_eq!(copy.files, m.files);
        assert_eq!(copy.label, "private name");
        let secrets = store::secrets(&target_root, &copy).unwrap();
        assert_eq!(secrets, store::secrets(&source_root, &m).unwrap());
        let dest = tests::places(&target);
        let obs = dest.config.join("obs-studio");
        let plan = restore::plan(
            &target_root,
            &copy,
            &inventory::read(&dest),
            &Tokens::here(&dest, &obs),
            None,
        )
        .unwrap();
        restore::apply(&target_root, &copy, &plan, &secrets).unwrap();
        assert!(obs.join("basic/scenes/Main.json").is_file());
        assert_eq!(
            std::fs::read(dest.home.join("Videos/stinger.webm")).unwrap(),
            vec![7; 300_000]
        );
        for item in copies {
            online::item(&second, item["id"].as_str().unwrap(), true).await.unwrap();
        }
        std::fs::remove_dir_all(source).unwrap();
        std::fs::remove_dir_all(target).unwrap();
    }
}
