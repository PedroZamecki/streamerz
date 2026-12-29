//! The two ways a service is asked: OpenAI's, which nearly all of them speak, and Anthropic's own.
use super::{Service, Trouble};
use crate::http::{request_within, retry_after, Response};
use crate::i18n::{tr, trf};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Duration;

/// The longest answer, what it thinks included.
const ANSWER: u32 = 8192;
/// The most models read of a list.
const MODELS: usize = 1000;

pub struct Answer {
    pub text: Result<String, Trouble>,
    pub read: u64,
    pub written: u64,
}

thread_local! {
    /// Models that refused the wish for a quick answer: asked plainly from then on, at the first try.
    static PLAIN: RefCell<HashSet<String>> = RefCell::default();
}

fn anthropic(service: &Service) -> bool {
    service.provider == "anthropic"
}

fn headers(service: &Service) -> Vec<(String, String)> {
    let mut headers = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    let key = service.key_secret.trim();
    if anthropic(service) {
        headers.push(("anthropic-version".into(), "2026-10-21".into()));
        headers.push(("x-api-key".into(), key.into()));
    } else if !key.is_empty() {
        headers.push(("Authorization".into(), format!("Bearer {key}")));
    }
    headers
}

/// What is sent. `plain` leaves out what only some models take: the wish to think little and to be short.
fn body(service: &Service, system: &str, prompt: &str, plain: bool) -> Value {
    let model = service.model.trim();
    if anthropic(service) {
        let mut body = json!({"model": model, "max_tokens": ANSWER, "system": system,
            "messages": [{"role": "user", "content": prompt}]});
        if !plain {
            body["output_config"] = json!({"effort": "low"});
        }
        return body;
    }
    let mut body = json!({"model": model,
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}]});
    if !plain {
        match service.provider.as_str() {
            "openai" => {
                body["max_completion_tokens"] = ANSWER.into();
                body["reasoning_effort"] = "low".into();
            }
            "gemini" => {
                body["max_tokens"] = ANSWER.into();
                body["reasoning_effort"] = "low".into();
            }
            _ => body["max_tokens"] = ANSWER.into(),
        }
    }
    body
}

/// What the service says is wrong, without its key should it repeat it.
fn said(service: &Service, answer: &Response) -> String {
    let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    // Gemini has it in a list.
    let body = body.get(0).unwrap_or(&body);
    let said = [
        &body["error"]["message"],
        &body["error"],
        &body["message"],
        &body["detail"],
    ]
    .into_iter()
    .find_map(Value::as_str)
    .unwrap_or_default();
    let said = match service.key_secret.trim() {
        "" => said.to_owned(),
        key => said.replace(key, "..."),
    };
    let said: String = said.split_whitespace().collect::<Vec<_>>().join(" ");
    said.chars().take(200).collect()
}

fn refused(service: &Service, answer: &Response) -> Trouble {
    let name = service.title();
    let said = said(service, answer);
    let low = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| low.contains(word));
    let tell = |key: &'static str| trf(key, &[("service", &name), ("model", &service.model), ("said", &said)]);
    let person = |key: &'static str| Trouble {
        said: tell(key),
        rest: Some(None),
    };
    match answer.status {
        401 | 403 => person("ai.service.bad_key"),
        400 if has(&["api key", "api_key"]) => person("ai.service.bad_key"),
        402 => person("ai.service.no_credit"),
        400 | 429 if has(&["credit", "quota", "billing", "balance"]) && retry_after(&answer.headers).is_none() => {
            person("ai.service.no_credit")
        }
        404 => person("ai.service.no_such_model"),
        429 => {
            let wait = retry_after(&answer.headers).unwrap_or(Duration::from_secs(60));
            Trouble {
                said: tell("ai.service.slow_down"),
                rest: Some(Some(crate::fmt::now_ms() + wait.as_millis() as u64)),
            }
        }
        500.. => tell("ai.service.down").into(),
        _ => tell("ai.service.refused").into(),
    }
}

fn unreachable(service: &Service) -> Trouble {
    let near = service.provider().keys.is_empty();
    let key = if near {
        "ai.service.not_running"
    } else {
        "ai.once.connection"
    };
    trf(key, &[("service", &service.title()), ("agent", &service.title())]).into()
}

pub async fn ask(service: &Service, system: &str, prompt: &str, limit: Duration) -> Result<Answer, Trouble> {
    let path = if anthropic(service) {
        "messages"
    } else {
        "chat/completions"
    };
    let url = format!("{}/{path}", service.address());
    let id = format!("{url} {}", service.model);
    let start = std::time::Instant::now();
    let mut plain = PLAIN.with_borrow(|all| all.contains(&id));
    let answer = loop {
        let sent = serde_json::to_vec(&body(service, system, prompt, plain)).unwrap_or_default();
        let left = limit.saturating_sub(start.elapsed());
        let slow = || {
            let seconds = limit.as_secs().to_string();
            Trouble::from(trf(
                "ai.once.slow",
                &[("agent", &service.title()), ("seconds", &seconds)],
            ))
        };
        let answer = request_within("POST", &url, &headers(service), &sent, left)
            .await
            .ok_or_else(slow)?;
        let answer = answer.map_err(|_| unreachable(service))?;
        // It did nothing: once more, with nothing it may not know.
        if matches!(answer.status, 400 | 422) && !plain {
            let trouble = refused(service, &answer);
            if trouble.rest.is_some() {
                return Err(trouble);
            }
            plain = true;
            continue;
        }
        break answer;
    };
    if answer.status != 200 {
        return Err(refused(service, &answer));
    }
    if plain {
        PLAIN.with_borrow_mut(|all| all.insert(id));
    }
    let heard: Value = serde_json::from_slice(&answer.body).map_err(|_| unreachable(service))?;
    Ok(read(service, &heard, system.len() + prompt.len()))
}

/// The words of an answer and what it used. One that says nothing of its use is guessed: four letters a token.
fn read(service: &Service, heard: &Value, asked: usize) -> Answer {
    let pieces = |list: &Value| -> String {
        let list = list.as_array().into_iter().flatten();
        list.filter_map(|piece| piece["text"].as_str()).collect()
    };
    let used = &heard["usage"];
    let number = |key: &str| used[key].as_u64().unwrap_or(0);
    let (text, stop, tokens) = if anthropic(service) {
        let read = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"];
        (
            pieces(&heard["content"]),
            heard["stop_reason"].as_str().unwrap_or_default(),
            (read.map(number).iter().sum(), number("output_tokens")),
        )
    } else {
        let first = &heard["choices"][0];
        let content = &first["message"]["content"];
        (
            content.as_str().map_or_else(|| pieces(content), str::to_owned),
            first["finish_reason"].as_str().unwrap_or_default(),
            (number("prompt_tokens"), number("completion_tokens")),
        )
    };
    let (read, written) = match tokens {
        (0, 0) => (asked as u64 / 4, text.len() as u64 / 4),
        known => known,
    };
    let name = service.title();
    let text = match stop {
        "refusal" | "content_filter" => Err(trf("ai.service.declined", &[("service", &name)]).into()),
        _ if text.trim().is_empty() => {
            let said = tr("ai.service.nothing");
            Err(trf("ai.once.failed", &[("agent", &name), ("said", said)]).into())
        }
        _ => Ok(text),
    };
    Answer { text, read, written }
}

pub async fn models(service: &Service) -> Result<Vec<(String, String)>, Trouble> {
    let more = if anthropic(service) { "?limit=1000" } else { "" };
    let url = format!("{}/models{more}", service.address());
    let limit = Duration::from_secs(15);
    let answer = request_within("GET", &url, &headers(service), b"", limit).await;
    let answer = answer
        .ok_or_else(|| unreachable(service))?
        .map_err(|_| unreachable(service))?;
    if answer.status != 200 {
        return Err(refused(service, &answer));
    }
    let list: Value = serde_json::from_slice(&answer.body).map_err(|_| unreachable(service))?;
    let list = list["data"].as_array().into_iter().flatten().take(MODELS);
    let models: Vec<(String, String)> = list
        .filter_map(|model| {
            let id = model["id"].as_str()?;
            let id = id.strip_prefix("models/").unwrap_or(id);
            let name = [&model["display_name"], &model["name"]]
                .into_iter()
                .find_map(Value::as_str);
            Some((id.to_owned(), name.unwrap_or(id).to_owned()))
        })
        .collect();
    if models.is_empty() {
        return Err(trf("ai.service.no_models", &[("service", &service.title())]).into());
    }
    Ok(models)
}
