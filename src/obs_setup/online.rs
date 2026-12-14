//! Encrypted copies of the object store. Only the sealed manifest knows the file
//! names, object order, compression, and which parts belong to a file.
use super::store::{self, Manifest, SecretValue};
use crate::{
    cloud::{self, Cloud},
    i18n::tr,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use ring::{aead, hmac, pbkdf2};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    path::Path,
};

const CHUNK: usize = 8 << 20;
const MAX_MANIFEST: u64 = 16 << 20;
const PART: &[u8] = b"Streamerz setup part v1";
const INDEX: &[u8] = b"Streamerz setup manifest v1";

fn invalid() -> String {
    tr("obs_setup.invalid_passphrase").into()
}
fn unavailable() -> String {
    tr("obs_setup.unavailable").into()
}
fn quota_error() -> String {
    tr("obs_setup.quota_exceeded").into()
}
pub fn message(e: cloud::Error) -> String {
    match e {
        cloud::Error::Api(413, _) => quota_error(),
        cloud::Error::Api(403, ref reason) if reason == "media_not_in_plan" => tr("obs_setup.media_not_in_plan").into(),
        cloud::Error::Api(404, ref reason) if reason == "setup_backup_disabled" => unavailable(),
        _ => e.message().into(),
    }
}

pub struct Key([u8; 32]);

impl Key {
    pub fn derive(salt: &str, phrase: &str) -> Self {
        let mut out = [0u8; 32];
        pbkdf2::derive(
            pbkdf2::PBKDF2_HMAC_SHA256,
            std::num::NonZeroU32::new(600_000).unwrap(),
            salt.as_bytes(),
            phrase.as_bytes(),
            &mut out,
        );
        Self(out)
    }
    fn file(salt: &str) -> std::path::PathBuf {
        store::root().join(format!("key-{}.bin", hash(salt.as_bytes())))
    }
    pub fn load(salt: &str) -> Option<Self> {
        Some(Self(
            crate::secrets::load_protected(&Self::file(salt))
                .ok()?
                .try_into()
                .ok()?,
        ))
    }
    pub fn remember(&self, salt: &str) -> Result<(), String> {
        crate::secrets::save_protected(&Self::file(salt), &self.0)
    }

    // A keyed content digest gives identical content identical ciphertext within this account.
    // Bind the domain to the nonce and authenticate it again as associated data.
    fn cipher(&self) -> aead::LessSafeKey {
        let key = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &self.0), b"Streamerz setup AES v1");
        aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, key.as_ref()).unwrap())
    }
    fn seal(&self, domain: &[u8], mut bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        let mut ctx = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, &self.0));
        ctx.update(domain);
        ctx.update(&bytes);
        let nonce: [u8; 12] = ctx.sign().as_ref()[..12].try_into().unwrap();
        self.cipher()
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(domain),
                &mut bytes,
            )
            .map_err(|_| invalid())?;
        bytes.extend_from_slice(&nonce);
        Ok(bytes)
    }
    fn open(&self, domain: &[u8], mut bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        if bytes.len() < 28 {
            return Err(invalid());
        }
        let end = bytes.len() - 12;
        let nonce = aead::Nonce::try_assume_unique_for_key(&bytes[end..]).map_err(|_| invalid())?;
        let len = self
            .cipher()
            .open_in_place(nonce, aead::Aad::from(domain), &mut bytes[..end])
            .map_err(|_| invalid())?
            .len();
        bytes.truncate(len);
        Ok(bytes)
    }
}

fn hash(bytes: &[u8]) -> String {
    crate::fmt::hex(&Sha256::digest(bytes))
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

#[derive(Serialize, Deserialize)]
struct Index {
    snapshot: Manifest,
    secrets: Vec<SecretValue>,
    // One ordered list per object. The server may reorder or deduplicate its own list.
    objects: HashMap<String, Vec<String>>,
}

fn object_id(e: &store::Entry) -> String {
    format!("{}{}", e.hash, if e.deflated { ".z" } else { "" })
}

impl Index {
    fn encode(&self, key: &Key) -> Result<String, String> {
        let data = serde_json::to_vec(self).map_err(|_| invalid())?;
        if data.len() as u64 > MAX_MANIFEST {
            return Err(quota_error());
        }
        let mut zip = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        zip.write_all(&data).map_err(|_| invalid())?;
        let sealed = key.seal(INDEX, zip.finish().map_err(|_| invalid())?)?;
        let encoded = B64.encode(sealed);
        if encoded.len() > 1_000_000 {
            return Err(quota_error());
        }
        Ok(encoded)
    }
    fn decode(encoded: &str, key: &Key) -> Result<Self, String> {
        if encoded.len() > 1_000_000 {
            return Err(invalid());
        }
        let bytes = key.open(INDEX, B64.decode(encoded).map_err(|_| invalid())?)?;
        let reader = flate2::read::DeflateDecoder::new(&bytes[..]).take(MAX_MANIFEST + 1);
        let index: Self = serde_json::from_reader(reader).map_err(|_| invalid())?;
        let m = &index.snapshot;
        if m.format != store::FORMAT
            || m.version != 1
            || m.files.is_empty()
            || m.files.iter().any(|f| {
                !digest(&f.hash)
                    || f.path.split(['/', '\\']).any(|s| s == "..")
                    || index
                        .objects
                        .get(&object_id(f))
                        .is_none_or(|ids| ids.is_empty() || ids.iter().any(|s| !digest(s)))
            })
        {
            return Err(invalid());
        }
        Ok(index)
    }
}

/// Avoid asking users to sign in when the service cannot accept backups.
pub async fn available() -> Result<(), String> {
    let origin = cloud::origin().ok_or_else(unavailable)?;
    let reply = crate::http::request_once("GET", &format!("{origin}/api/v1/capabilities"), &[], b"")
        .await
        .map_err(|_| tr("cloud.network").to_owned())?;
    if reply.status == 200 && serde_json::from_slice::<Value>(&reply.body).is_ok_and(|v| v["setupBackup"] == true) {
        Ok(())
    } else {
        Err(unavailable())
    }
}

pub async fn list(cloud: &Cloud) -> Result<Vec<Value>, String> {
    let v = cloud.setup("GET", "snapshots", &Value::Null).await.map_err(message)?;
    serde_json::from_value(v).map_err(|_| unavailable())
}
pub async fn item(cloud: &Cloud, id: &str, delete: bool) -> Result<Value, String> {
    if !cloud::valid_id(id) {
        return Err(unavailable());
    }
    cloud
        .setup(
            if delete { "DELETE" } else { "GET" },
            &format!("snapshots/{id}"),
            &Value::Null,
        )
        .await
        .map_err(message)
}
fn unpack(response: &Value, key: &Key) -> Result<Index, String> {
    Index::decode(response["manifest"].as_str().ok_or_else(invalid)?, key)
}
pub async fn verify(cloud: &Cloud, key: &Key, id: &str) -> Result<(), String> {
    unpack(&item(cloud, id, false).await?, key).map(|_| ())
}

#[derive(Serialize, Deserialize)]
struct Cached {
    bytes: u64,
    modified: std::time::SystemTime,
    parts: Vec<String>,
}

struct Chunk {
    file: std::path::PathBuf,
    offset: u64,
    len: usize,
}

impl Chunk {
    fn seal(&self, key: &Key) -> Result<Vec<u8>, String> {
        use std::io::Seek;
        let mut input = std::fs::File::open(&self.file).map_err(|e| e.to_string())?;
        input
            .seek(std::io::SeekFrom::Start(self.offset))
            .map_err(|e| e.to_string())?;
        let mut data = Vec::with_capacity(self.len + 28);
        data.resize(self.len, 0);
        input.read_exact(&mut data).map_err(|e| e.to_string())?;
        key.seal(PART, data)
    }
}

struct Upload {
    manifest: String,
    parts: HashMap<String, Chunk>,
    kinds: Vec<String>,
    made: i64,
}

impl Upload {
    /// Compute the whole encrypted size before sending anything. The cache is disposable
    /// and contains no key material. Changing accounts or keys invalidates it.
    fn prepare(root: &Path, key: &Key, snapshot: Manifest, limit: u64) -> Result<Self, String> {
        let cache_path = root.join("sealed-parts.json");
        let cache_id =
            hash(hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &key.0), b"Streamerz setup cache v1").as_ref());
        let mut cache: HashMap<String, Cached> = std::fs::read(&cache_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<(String, HashMap<String, Cached>)>(&b).ok())
            .filter(|(id, _)| id == &cache_id)
            .map(|(_, cache)| cache)
            .unwrap_or_default();
        let secrets = store::secrets(root, &snapshot)?;
        let mut index = Index {
            snapshot,
            secrets,
            objects: HashMap::new(),
        };
        let mut parts = HashMap::new();
        let mut total = 0u64;
        let mut changed = false;
        for entry in &index.snapshot.files {
            let object = object_id(entry);
            if index.objects.contains_key(&object) {
                continue;
            }
            let file = store::object_path(root, &entry.hash, entry.deflated);
            let meta = file.metadata().map_err(|e| e.to_string())?;
            let bytes = meta.len();
            let modified = meta.modified().ok();
            let cached = cache
                .get(&object)
                .filter(|c| c.bytes == bytes && Some(c.modified) == modified);
            let mut ids = Vec::new();
            for i in 0..bytes.div_ceil(CHUNK as u64).max(1) {
                let offset = i * CHUNK as u64;
                let len = (bytes - offset).min(CHUNK as u64) as usize;
                let part = Chunk {
                    file: file.clone(),
                    offset,
                    len,
                };
                let id = match cached.and_then(|c| c.parts.get(i as usize)).filter(|h| digest(h)) {
                    Some(id) => id.clone(),
                    None => {
                        changed = true;
                        hash(&part.seal(key)?)
                    }
                };
                if parts.insert(id.clone(), part).is_none() {
                    total += len as u64 + 28;
                    if total > limit || parts.len() > 10000 {
                        return Err(quota_error());
                    }
                }
                ids.push(id);
            }
            if let Some(modified) = modified.filter(|_| cached.is_none()) {
                cache.insert(
                    object.clone(),
                    Cached {
                        bytes,
                        modified,
                        parts: ids.clone(),
                    },
                );
            }
            index.objects.insert(object, ids);
        }
        let manifest = index.encode(key)?;
        if total + manifest.len() as u64 > limit {
            return Err(quota_error());
        }
        if changed {
            cache.retain(|object, _| index.objects.contains_key(object));
            let _ = crate::fileio::write_json(&cache_path, &(cache_id, cache));
        }
        Ok(Self {
            manifest,
            parts,
            kinds: index.snapshot.kinds,
            made: index.snapshot.made,
        })
    }
}

pub async fn upload(cloud: &Cloud, key: &Key, root: &Path, snapshot: Manifest, quota: &Value) -> Result<Value, String> {
    if quota["media"] != true && snapshot.kinds.iter().any(|k| matches!(k.as_str(), "media" | "sounds")) {
        return Err(tr("obs_setup.media_not_in_plan").into());
    }
    let limit = quota["limitBytes"].as_u64().ok_or_else(unavailable)?;
    let owned = root.to_owned();
    let copy = Key(key.0);
    let mut upload = tokio::task::spawn_blocking(move || Upload::prepare(&owned, &copy, snapshot, limit))
        .await
        .map_err(|e| e.to_string())??;
    let hashes: Vec<_> = upload.parts.keys().cloned().collect();
    for batch in hashes.chunks(1000) {
        let result = cloud
            .setup("POST", "parts/check", &json!({"hashes":batch}))
            .await
            .map_err(message)?;
        let missing: Vec<String> = serde_json::from_value(result["missing"].clone()).map_err(|_| unavailable())?;
        for id in missing {
            let part = upload.parts.remove(&id).ok_or_else(unavailable)?;
            let key = Key(key.0);
            let data = tokio::task::spawn_blocking(move || part.seal(&key))
                .await
                .map_err(|e| e.to_string())??;
            if hash(&data) != id {
                return Err(invalid());
            }
            cloud.setup_part(&id, Some(&data)).await.map_err(message)?;
        }
    }
    let mut result = cloud
        .setup(
            "POST",
            "snapshots",
            &json!({
                "manifest":upload.manifest,"parts":hashes,"label":"","made":upload.made,"kinds":upload.kinds
            }),
        )
        .await
        .map_err(message)?;
    result["sentParts"] = (hashes.len() - upload.parts.len()).into();
    result["keptParts"] = upload.parts.len().into();
    Ok(result)
}

/// Validate each file against its uncompressed digest before publishing the local snapshot.
pub async fn download(cloud: &Cloud, key: &Key, root: &Path, id: &str) -> Result<Manifest, String> {
    let mut index = unpack(&item(cloud, id, false).await?, key)?;
    let mut seen = HashSet::new();
    for entry in &index.snapshot.files {
        let object = object_id(entry);
        if !seen.insert(object.clone()) {
            continue;
        }
        let path = store::object_path(root, &entry.hash, entry.deflated);
        if path.exists() && store::copy_object(root, entry, &mut std::io::sink()).is_ok() {
            continue;
        }
        crate::fileio::make_parent(&path).map_err(|e| e.to_string())?;
        let temp = path.with_file_name(format!("{}.tmp", crate::engine::uuid()));
        let stage = Stage(&temp);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        for id in &index.objects[&object] {
            let bytes = cloud.setup_part(id, None).await.map_err(message)?;
            if hash(&bytes) != *id {
                return Err(invalid());
            }
            file.write_all(&key.open(PART, bytes)?).map_err(|e| e.to_string())?;
        }
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        store::verify_file(&temp, entry)?;
        std::fs::rename(&temp, path).map_err(|e| e.to_string())?;
        drop(stage);
    }
    if let Some(obs) = &mut index.snapshot.obs {
        // Never launch an executable named by a backup from a different computer.
        let places = crate::agents::Places::here();
        obs.install = super::installs(&places).into_iter().next().unwrap_or(super::Install {
            root: places.config.join("obs-studio"),
            kind: "native".into(),
            exe: None,
        });
    }
    store::publish(root, index.snapshot, &index.secrets)
}

struct Stage<'a>(&'a Path);
impl Drop for Stage<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_categories_round_trip_without_picking_up_unselected_files() {
        use crate::obs_setup::{inventory, tests, Tokens};
        let d = tests::scratch("backup-selection");
        let places = inventory::tests::fake_obs(&d);
        let inv = inventory::read(&places);
        let tokens = Tokens::here(&places, &inv.install.as_ref().unwrap().root);
        let root = d.join("snapshots");
        let key = Key([42; 32]);
        for kind in ["scenes", "profiles", "media"] {
            let m = store::make(
                &root,
                &inv,
                &tokens,
                store::StreamerzPart {
                    kinds: vec![kind.into()],
                    ..Default::default()
                },
                store::Kind::Manual,
                "",
                1765620000,
            )
            .unwrap();
            assert_eq!(m.collections.is_empty(), kind != "scenes");
            assert_eq!(m.profiles.is_empty(), kind != "profiles");
            assert_eq!(m.files.iter().any(|f| f.role == "asset"), kind == "media");
            assert_eq!(m.secrets.is_empty(), kind != "profiles");
            assert!(Upload::prepare(&root, &key, m.clone(), 10).is_err());
            let copy = Upload::prepare(&root, &key, m.clone(), 5_000_000).unwrap();
            let decoded = Index::decode(&copy.manifest, &key).unwrap();
            assert_eq!(decoded.snapshot.files, m.files);
            assert_eq!(decoded.secrets, store::secrets(&root, &m).unwrap());
            assert!(Index::decode(&copy.manifest, &Key([43; 32])).is_err());
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn repeatable_only_for_the_same_key_domain_and_content() {
        let key = Key::derive("salt", "phrase");
        let data = b"overlay bytes".to_vec();
        let sealed = key.seal(PART, data.clone()).unwrap();
        assert_eq!(key.seal(PART, data.clone()).unwrap(), sealed);
        assert_eq!(key.open(PART, sealed.clone()).unwrap(), data);
        assert_ne!(key.seal(INDEX, data.clone()).unwrap(), sealed);
        assert!(key.open(INDEX, sealed.clone()).is_err());
        assert!(Key([1; 32]).open(PART, sealed.clone()).is_err());
        let mut bad = sealed;
        bad[0] ^= 1;
        assert!(key.open(PART, bad).is_err());
        assert!(key.open(PART, vec![]).is_err());
    }
}
