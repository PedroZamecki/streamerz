//! AI services asked over the network with the streamer's own key (OpenAI, Anthropic, Gemini, OpenRouter...), or a model
//! that runs on this computer (Ollama, LM Studio). An action's Ask AI uses them like an agent installed here, with no
//! program to start: a small, cheap model answers in a second.
//!
//! With none set up nothing here runs: no connection, no timer, no file. What is asked has two limits, an hour's
//! questions and a day's tokens, kept on disk so that starting again doesn't start them over.
use crate::engine::Engine;
use crate::i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

pub mod page;
mod wire;

/// What a choice of an agent is called when it is one of these.
pub const PREFIX: &str = "service:";

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    /// Where its keys are made. Empty: it needs none.
    pub keys: &'static str,
    pub logo: &'static str,
}

const fn provider(
    id: &'static str,
    name: &'static str,
    url: &'static str,
    keys: &'static str,
    logo: &'static str,
) -> Provider {
    Provider {
        id,
        name,
        url,
        keys,
        logo,
    }
}

pub const PROVIDERS: [Provider; 11] = [
    provider(
        "anthropic",
        "Anthropic",
        "https://api.anthropic.com/v1",
        "https://platform.claude.com/settings/keys",
        "claude",
    ),
    provider(
        "openai",
        "OpenAI",
        "https://api.openai.com/v1",
        "https://platform.openai.com/api-keys",
        "codex",
    ),
    provider(
        "gemini",
        "Google Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
        "https://aistudio.google.com/apikey",
        "gemini",
    ),
    provider(
        "openrouter",
        "OpenRouter",
        "https://openrouter.ai/api/v1",
        "https://openrouter.ai/keys",
        "",
    ),
    provider(
        "groq",
        "Groq",
        "https://api.groq.com/openai/v1",
        "https://console.groq.com/keys",
        "",
    ),
    provider(
        "mistral",
        "Mistral",
        "https://api.mistral.ai/v1",
        "https://console.mistral.ai/api-keys",
        "mistral",
    ),
    provider(
        "deepseek",
        "DeepSeek",
        "https://api.deepseek.com/v1",
        "https://platform.deepseek.com/api_keys",
        "",
    ),
    provider("xai", "xAI", "https://api.x.ai/v1", "https://console.x.ai", ""),
    provider("ollama", "Ollama", "http://127.0.0.1:11434/v1", "", ""),
    provider("lmstudio", "LM Studio", "http://127.0.0.1:1234/v1", "", "lmstudio"),
    provider("other", "", "", "", ""),
];

/// One that is set up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Service {
    pub name: String,
    pub provider: String,
    /// Empty: the provider's own.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// Kept apart and encrypted with the other logins, by the end of its name (`secrets::is_secret`).
    pub key_secret: String,
    /// Empty until the provider's list was read: then the newest small one of it.
    pub model: String,
    pub enabled: bool,
    /// Used by an Ask AI that names no agent.
    pub usual: bool,
    /// The most questions in an hour and tokens in a day. Zero: no limit.
    pub hour: u32,
    pub day: u64,
    /// What a million tokens cost, read and written, to say what was spent.
    #[serde(skip_serializing_if = "is_zero")]
    pub price_in: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub price_out: f64,
}

fn is_zero(n: &f64) -> bool {
    *n == 0.0
}

impl Default for Service {
    fn default() -> Self {
        Service {
            name: String::new(),
            provider: PROVIDERS[0].id.into(),
            url: String::new(),
            key_secret: String::new(),
            model: String::new(),
            enabled: true,
            usual: false,
            hour: 60,
            day: 300_000,
            price_in: 0.0,
            price_out: 0.0,
        }
    }
}

/// By id, which stays: a key locked away finds its own service again, whatever was deleted meanwhile.
pub type Services = BTreeMap<String, Service>;

impl Service {
    pub fn provider(&self) -> &'static Provider {
        PROVIDERS
            .iter()
            .find(|provider| provider.id == self.provider)
            .unwrap_or(&PROVIDERS[PROVIDERS.len() - 1])
    }

    pub fn title(&self) -> String {
        match (self.name.trim(), self.provider().name) {
            ("", "") => self.address().to_owned(),
            ("", name) => name.to_owned(),
            (name, _) => name.to_owned(),
        }
    }

    fn address(&self) -> &str {
        match self.url.trim().trim_end_matches('/') {
            "" => self.provider().url,
            url => url,
        }
    }

    /// Its key goes there with every question: over the network only encrypted.
    fn check(&self) -> Result<(), String> {
        let address = self.address();
        let bad = || tr("ai.service.bad_url").to_owned();
        if address.contains(['@', '?', '#']) || address.chars().any(char::is_whitespace) {
            return Err(bad());
        }
        let (tls, host, ..) = crate::http::parse(address).map_err(|_| bad())?;
        match tls || near(&host) {
            true => Ok(()),
            false => Err(tr("ai.service.plain").into()),
        }
    }

    fn ready(&self) -> Result<(), String> {
        self.check()?;
        if self.key_secret.is_empty() && !self.provider().keys.is_empty() {
            let locked = crate::secrets::is_locked();
            return Err(match locked {
                true => tr("ai.service.locked").to_owned(),
                false => trf("ai.service.no_key", &[("service", &self.title())]),
            });
        }
        if self.model.trim().is_empty() {
            return Err(trf("ai.service.no_model", &[("service", &self.title())]));
        }
        Ok(())
    }

    fn cost(&self, count: &Count) -> f64 {
        (count.read as f64 * self.price_in + count.written as f64 * self.price_out) / 1_000_000.0
    }
}

/// On this computer or its own network.
fn near(host: &str) -> bool {
    use std::net::IpAddr;
    match host.parse() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        Err(_) => host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".local"),
    }
}

// What was asked

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Count {
    pub asked: u32,
    pub read: u64,
    pub written: u64,
}

/// Of one service: this hour's questions, today's and this month's use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Spent {
    hour: u64,
    in_hour: u32,
    date: String,
    pub today: Count,
    pub month: Count,
}

impl Spent {
    /// What is over starts again.
    fn turn(&mut self, hour: u64, date: &str) {
        if self.hour != hour {
            (self.hour, self.in_hour) = (hour, 0);
        }
        if self.date != date {
            self.today = Count::default();
            if self.date.get(..7) != date.get(..7) {
                self.month = Count::default();
            }
            self.date = date.to_owned();
        }
    }
}

type Uses = BTreeMap<String, Spent>;

static WRITER: crate::saver::Saver<(PathBuf, Vec<u8>)> =
    crate::saver::Saver::new(|(path, bytes)| crate::fileio::write_atomic(path, bytes));

/// Before the app quits.
pub fn wait_for_saves(most: Duration) {
    WRITER.finish(most);
}

thread_local! {
    static USES: RefCell<Option<Uses>> = const { RefCell::new(None) };
    /// What was found of each this run, and the models it has.
    static FOUND: RefCell<HashMap<String, Found>> = RefCell::default();
}

#[derive(Clone, Default)]
struct Found {
    looking: bool,
    /// It was tried, and it did.
    answered: bool,
    /// Empty: it answered.
    trouble: String,
    models: Vec<(String, String)>,
}

fn file() -> Option<PathBuf> {
    (!cfg!(test)).then(|| crate::config_path().with_file_name("ai-use.json"))
}

fn now() -> (u64, String) {
    let now = crate::fmt::now_ms();
    (now / 3_600_000, crate::fmt::date(&crate::fmt::now(), "yyyy-MM-dd"))
}

fn uses<T>(use_it: impl FnOnce(&mut Uses) -> T) -> T {
    USES.with_borrow_mut(|uses| {
        use_it(uses.get_or_insert_with(|| {
            let Some((path, bytes)) = file().and_then(|path| Some((path.clone(), std::fs::read(path).ok()?))) else {
                return Uses::default();
            };
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                let _ = std::fs::rename(&path, path.with_extension("json.damaged"));
                Uses::default()
            })
        }))
    })
}

fn keep(uses: &Uses) {
    if let (Some(path), Ok(bytes)) = (file(), serde_json::to_vec(uses)) {
        WRITER.put((path, bytes));
    }
}

/// What it was asked so far. Reads the file only when something was set up.
pub fn spent(id: &str) -> Spent {
    let (hour, date) = now();
    uses(|uses| {
        let mut spent = uses.get(id).cloned().unwrap_or_default();
        spent.turn(hour, &date);
        spent
    })
}

/// Takes one question of the hour, or says which limit there is none left of.
fn take(id: &str, service: &Service) -> Result<(), String> {
    let (hour, date) = now();
    uses(|uses| {
        let spent = uses.entry(id.to_owned()).or_default();
        spent.turn(hour, &date);
        let name = service.title();
        if service.hour > 0 && spent.in_hour >= service.hour {
            let most = service.hour.to_string();
            return Err(trf("ai.service.hour_full", &[("service", &name), ("most", &most)]));
        }
        if service.day > 0 && spent.today.read + spent.today.written >= service.day {
            let most = service.day.to_string();
            return Err(trf("ai.service.day_full", &[("service", &name), ("most", &most)]));
        }
        spent.in_hour += 1;
        spent.today.asked += 1;
        spent.month.asked += 1;
        keep(uses);
        Ok(())
    })
}

/// One that was deleted.
fn forget(id: &str) {
    FOUND.with_borrow_mut(|found| found.remove(id));
    uses(|uses| {
        if uses.remove(id).is_some() {
            keep(uses);
        }
    });
}

fn count(id: &str, read: u64, written: u64) {
    uses(|uses| {
        if let Some(spent) = uses.get_mut(id) {
            for count in [&mut spent.today, &mut spent.month] {
                count.read += read;
                count.written += written;
            }
            keep(uses);
        }
    });
}

// Asking

/// The service meant by an agent's id or name. Nothing named: the usual one, when there is one.
pub fn named(config: &crate::Config, wanted: &str) -> Option<(String, Service)> {
    let wanted = wanted.trim();
    let id = wanted.strip_prefix(PREFIX).unwrap_or(wanted);
    let mut on = config.ai_services.iter().filter(|(_, service)| service.enabled);
    let found = match wanted {
        "" => on.find(|(_, service)| service.usual),
        _ => on.find(|(known, service)| *known == id || service.title().eq_ignore_ascii_case(wanted)),
    };
    found.map(|(id, service)| (id.clone(), service.clone()))
}

/// Those that can be asked, as an agent's id and name.
pub fn agents(config: &crate::Config) -> Vec<(String, String)> {
    let on = config.ai_services.iter().filter(|(_, service)| service.enabled);
    on.map(|(id, service)| (format!("{PREFIX}{id}"), service.title()))
        .collect()
}

/// The models each was found to have, as id and name.
pub fn models(config: &crate::Config) -> Vec<(String, String)> {
    let on = config.ai_services.iter().filter(|(_, service)| service.enabled);
    FOUND.with_borrow(|found| {
        on.filter_map(|(id, service)| Some((service.title(), found.get(id)?)))
            .flat_map(|(name, found)| {
                let models = found.models.iter();
                models.map(move |(id, title)| (id.clone(), format!("{name}: {title}")))
            })
            .collect()
    })
}

/// Why there is no answer.
#[derive(Debug, PartialEq)]
pub struct Trouble {
    pub said: String,
    /// It needs a person, or time: it is left alone until then (ms), or for a while.
    pub rest: Option<Option<u64>>,
}

impl From<String> for Trouble {
    fn from(said: String) -> Self {
        Trouble { said, rest: None }
    }
}

/// Asks one question, within its limits, and counts it.
pub async fn ask(
    id: &str,
    service: &Service,
    model: &str,
    system: &str,
    prompt: &str,
    limit: Duration,
) -> Result<String, Trouble> {
    let mut service = service.clone();
    if !model.trim().is_empty() {
        service.model = model.trim().to_owned();
    }
    service.ready()?;
    take(id, &service)?;
    let answer = wire::ask(&service, system, prompt, limit).await?;
    count(id, answer.read, answer.written);
    answer.text
}

/// Reads its list of models, which costs nothing, and picks one when none was. `try_it` also asks it one short
/// question: a list says nothing of an account without credit.
pub fn look(engine: &Rc<Engine>, id: &str, try_it: bool) -> Result<(), String> {
    let service = engine.config().ai_services.get(id).cloned();
    let service = service.ok_or_else(|| tr("ai.service.gone").to_owned())?;
    let known =
        FOUND.with_borrow_mut(|found| std::mem::replace(&mut found.entry(id.to_owned()).or_default().looking, true));
    if known {
        return Ok(());
    }
    let (engine, id) = (engine.clone(), id.to_owned());
    crate::host::changed();
    tokio::task::spawn_local(async move {
        let result = match service.check() {
            Ok(()) => wire::models(&service).await,
            Err(said) => Err(said.into()),
        };
        let mut found = Found::default();
        match result {
            Ok(models) => {
                if service.model.is_empty() {
                    if let Some(model) = small(&models) {
                        engine.change(|config| {
                            if let Some(service) = config.ai_services.get_mut(&id).filter(|now| now.model.is_empty()) {
                                service.model = model.to_owned();
                            }
                        });
                    }
                }
                found.models = models;
            }
            Err(trouble) => found.trouble = trouble.said,
        }
        // Its list may be kept from a key that can ask all the same.
        let now = engine.config().ai_services.get(&id).cloned();
        if let Some(service) = now.filter(|service| try_it && !service.model.is_empty()) {
            let system = "Answer with one word.";
            let answer = ask(&id, &service, "", system, "Say hello.", Duration::from_secs(60)).await;
            found.trouble = answer.err().map(|trouble| trouble.said).unwrap_or_default();
        }
        found.answered = try_it && found.trouble.is_empty();
        match found.trouble.as_str() {
            "" if try_it => {
                crate::core::ai_assistant::once::rested(&format!("{PREFIX}{id}"));
                crate::say(trf("ai.service.works", &[("service", &service.title())]));
            }
            "" => {}
            trouble => crate::warn(trouble.to_owned()),
        }
        FOUND.with_borrow_mut(|all| all.insert(id, found));
        crate::host::changed();
    });
    Ok(())
}

/// The small, quick one of a list, of the newest there are: enough to answer chat, for a fraction of the price.
fn small(models: &[(String, String)]) -> Option<&str> {
    const OTHER: [&str; 16] = [
        "embed",
        "audio",
        "image",
        "tts",
        "realtime",
        "transcribe",
        "search",
        "live",
        "whisper",
        "moderation",
        "guard",
        "ocr",
        "vision",
        "preview",
        "coder",
        "-exp",
    ];
    let able = || {
        let ids = models.iter().map(|(id, _)| id.as_str());
        ids.filter(|id| !OTHER.iter().any(|word| id.contains(word)))
    };
    // Numbers as numbers, so that 10 comes after 9.
    let newest = |id: &&str| -> Vec<u64> {
        let numbers = id.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty());
        // A date at the end is no version.
        numbers.filter(|n| n.len() < 4).filter_map(|n| n.parse().ok()).collect()
    };
    [
        "haiku",
        "flash-lite",
        "nano",
        "mini",
        "flash",
        "small",
        "instant",
        "fast",
    ]
    .iter()
    .find_map(|word| able().filter(|id| id.contains(word)).max_by_key(newest))
    .or_else(|| able().next())
}

#[cfg(test)]
mod tests;
