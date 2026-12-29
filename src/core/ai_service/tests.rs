use super::page::{act, entity, request};
use super::*;
use crate::core::ai_assistant::once::{self, Question};
use crate::engine::tests::{engine, run};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const KEY: &str = "made-up-key-123";

type Asked = Rc<RefCell<Vec<(String, Value)>>>;

/// A service on this computer that gives these answers, one after the other, the last one from then on.
async fn fake(answers: Vec<(u16, &'static str, Value)>) -> (String, Asked) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let asked = Asked::default();
    let seen = asked.clone();
    tokio::task::spawn_local(async move {
        let mut answers = answers.into_iter().peekable();
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut got = Vec::new();
            let (head, body) = loop {
                let mut piece = [0; 4096];
                let n = socket.read(&mut piece).await.unwrap_or(0);
                got.extend_from_slice(&piece[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let low = head.to_lowercase();
                    let long = low
                        .split("content-length: ")
                        .nth(1)
                        .and_then(|n| n.lines().next()?.parse().ok());
                    if body.len() >= long.unwrap_or(0) || n == 0 {
                        break (head.to_owned(), body.to_owned());
                    }
                }
                if n == 0 {
                    break Default::default();
                }
            };
            if head.is_empty() {
                continue;
            }
            seen.borrow_mut()
                .push((head, serde_json::from_str(&body).unwrap_or_default()));
            let last = answers.peek().cloned();
            let (status, more, answer) = answers.next().or(last).unwrap_or((500, "", Value::Null));
            if answers.peek().is_none() {
                answers = vec![(status, more, answer.clone())].into_iter().peekable();
            }
            let answer = answer.to_string();
            let long = answer.len();
            let sent =
                format!("HTTP/1.1 {status} X\r\nContent-Length: {long}\r\nConnection: close\r\n{more}\r\n{answer}");
            let _ = socket.write_all(sent.as_bytes()).await;
        }
    });
    (address, asked)
}

fn said(text: &str) -> (u16, &'static str, Value) {
    let answer = json!({"choices": [{"message": {"content": text}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 900, "completion_tokens": 60}});
    (200, "", answer)
}

fn trouble(status: u16, more: &'static str, said: &str) -> (u16, &'static str, Value) {
    (status, more, json!({"error": {"message": said}}))
}

fn with(url: &str, more: Value) -> Rc<Engine> {
    let mut service = json!({"provider": "other", "name": "Mine", "url": url, "keySecret": KEY, "model": "small-1",
        "usual": true});
    service
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let engine = engine(json!({"actions": []}));
    engine.change(|config| {
        config
            .ai_services
            .insert("one".into(), serde_json::from_value(service).unwrap());
    });
    engine
}

async fn put(engine: &Rc<Engine>, agent: &str) -> Result<String, String> {
    let question = Question {
        agent: agent.into(),
        system: "Be kind.".into(),
        prompt: "hi".into(),
        limit: Duration::from_secs(5),
        ..Default::default()
    };
    once::ask(engine, question).await
}

fn alone(test: impl std::future::Future<Output = ()> + 'static) {
    let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    run(test);
}

async fn looked(id: &str) -> Found {
    for _ in 0..500 {
        let found = FOUND.with_borrow(|all| all.get(id).cloned());
        if let Some(found) = found.filter(|found| !found.looking) {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("it never ended");
}

#[test]
fn a_question_is_answered_and_counted() {
    alone(async {
        let (url, asked) = fake(vec![said("hello there")]).await;
        let engine = with(&url, json!({"priceIn": 1.0, "priceOut": 10.0}));
        // By its id, its name, and as the usual one.
        for agent in ["service:one", "mine", ""] {
            assert_eq!(put(&engine, agent).await.unwrap(), "hello there");
        }
        let (head, body) = asked.borrow()[0].clone();
        assert!(head.starts_with("POST /v1/chat/completions "), "{head}");
        assert!(head.contains(&format!("Bearer {KEY}")));
        assert_eq!(body["model"], "small-1");
        assert_eq!(body["messages"][1], json!({"role": "user", "content": "hi"}));
        let told = request(&engine, &json!({})).unwrap()["services"][0].clone();
        assert_eq!(told["today"]["questions"], 3);
        assert_eq!(told["today"]["tokensRead"], 2700);
        assert_eq!(told["month"]["dollars"], 0.0045);
        assert_eq!(told["askedThisHour"], 3);
    });
}

#[test]
fn anthropic_is_asked_its_own_way() {
    alone(async {
        let answer = json!({"content": [{"type": "thinking", "thinking": ""}, {"type": "text", "text": "hey"}],
            "stop_reason": "end_turn", "usage": {"input_tokens": 10, "output_tokens": 5}});
        let no = json!({"content": [], "stop_reason": "refusal", "usage": {"input_tokens": 10, "output_tokens": 0}});
        let (url, asked) = fake(vec![(200, "", answer), (200, "", no)]).await;
        let engine = with(&url, json!({"provider": "anthropic"}));
        assert_eq!(put(&engine, "").await.unwrap(), "hey");
        let (head, body) = asked.borrow()[0].clone();
        let head = head.to_lowercase();
        assert!(head.starts_with("post /v1/messages "), "{head}");
        assert!(head.contains(&format!("x-api-key: {KEY}")) && head.contains("anthropic-version: "));
        assert!(!head.contains("authorization"));
        assert_eq!(body["system"], "Be kind.");
        assert_eq!(
            put(&engine, "").await.unwrap_err(),
            trf("ai.service.declined", &[("service", "Mine")])
        );
    });
}

#[test]
fn it_stops_at_its_limits() {
    alone(async {
        let (url, asked) = fake(vec![said("yes")]).await;
        let engine = with(&url, json!({"hour": 2, "day": 0}));
        put(&engine, "").await.unwrap();
        put(&engine, "").await.unwrap();
        let full = trf("ai.service.hour_full", &[("service", "Mine"), ("most", "2")]);
        assert_eq!(put(&engine, "").await.unwrap_err(), full);
        // Raised, it goes on at once: a limit is no failure to rest from.
        request(
            &engine,
            &json!({"op": "set", "service": "Mine", "settings": {"hour": 0, "day": 1000}}),
        )
        .unwrap();
        let full = trf("ai.service.day_full", &[("service", "Mine"), ("most", "1000")]);
        assert_eq!(put(&engine, "").await.unwrap_err(), full);
        let posts = asked
            .borrow()
            .iter()
            .filter(|(head, _)| head.starts_with("POST"))
            .count();
        assert_eq!(posts, 2);
    });
}

#[test]
fn a_new_hour_and_a_new_day_start_again() {
    let count = Count {
        asked: 3,
        read: 10,
        written: 1,
    };
    let mut spent = Spent {
        hour: 5,
        in_hour: 3,
        date: "2026-12-30".into(),
        today: count,
        month: count,
    };
    spent.turn(6, "2026-12-30");
    assert_eq!((spent.in_hour, spent.today), (0, count));
    spent.turn(30, "2026-12-31");
    assert_eq!((spent.today, spent.month), (Count::default(), count));
    spent.turn(54, "2027-01-01");
    assert_eq!(spent.month, Count::default());
}

#[test]
fn a_wrong_key_is_tried_once_and_never_repeated() {
    alone(async {
        let wrong = trouble(401, "", "Incorrect API key provided: made-up-key-123");
        let (url, asked) = fake(vec![wrong, said("fine")]).await;
        let engine = with(&url, json!({}));
        let first = put(&engine, "").await.unwrap_err();
        assert!(!first.contains(KEY), "{first}");
        assert_eq!(put(&engine, "").await.unwrap_err(), first);
        assert_eq!(asked.borrow().len(), 1);
        assert_eq!(
            request(&engine, &json!({})).unwrap()["services"][0]["health"],
            "attention"
        );
        // A new key is asked at once.
        let changes = json!([{"field": 1, "value": "another-made-up"}]);
        let edit = json!({"request": "StreamerzEditEntity", "kind": "ai_service:edit:one", "changes": changes});
        entity(&engine, &edit).unwrap();
        looked("one").await;
        assert_eq!(put(&engine, "").await.unwrap(), "fine");
    });
}

#[test]
fn a_busy_service_is_left_alone_as_long_as_it_asks() {
    alone(async {
        let busy = trouble(429, "Retry-After: 1\r\n", "Rate limit");
        let (url, asked) = fake(vec![busy, said("fine")]).await;
        let engine = with(&url, json!({}));
        assert!(put(&engine, "").await.is_err());
        assert!(put(&engine, "").await.is_err());
        assert_eq!(asked.borrow().len(), 1);
        tokio::time::sleep(Duration::from_millis(1100)).await;
        assert_eq!(put(&engine, "").await.unwrap(), "fine");
    });
}

#[test]
fn its_own_failure_passes_by_itself() {
    alone(async {
        let (url, _) = fake(vec![trouble(503, "", "overloaded"), said("fine")]).await;
        let engine = with(&url, json!({}));
        assert!(put(&engine, "").await.is_err());
        assert_eq!(put(&engine, "").await.unwrap(), "fine");
        // Nobody there, and then somebody.
        let engine = with("http://127.0.0.1:9/v1", json!({}));
        assert!(put(&engine, "").await.is_err());
        assert!(once::resting_now("service:one").is_none());
    });
}

#[test]
fn a_model_that_refuses_the_extras_is_asked_plainly() {
    alone(async {
        let (url, asked) = fake(vec![trouble(400, "", "Unknown parameter: 'max_tokens'"), said("fine")]).await;
        let engine = with(&url, json!({}));
        assert_eq!(put(&engine, "").await.unwrap(), "fine");
        assert_eq!(put(&engine, "").await.unwrap(), "fine");
        let extras: Vec<bool> = asked
            .borrow()
            .iter()
            .map(|(_, body)| body["max_tokens"].is_u64())
            .collect();
        assert_eq!(extras, [true, false, false]);
        assert_eq!(
            request(&engine, &json!({})).unwrap()["services"][0]["today"]["questions"],
            2
        );
    });
}

#[test]
fn a_key_never_comes_out_and_never_goes_elsewhere() {
    alone(async {
        let engine = with("https://example.com/v1", json!({"enabled": false}));
        let kind = "ai_service:edit:one";
        let form = entity(&engine, &json!({"request": "StreamerzEntityForm", "kind": kind})).unwrap();
        let list = request(&engine, &json!({})).unwrap();
        let page = page::model(&engine);
        for shown in [&form, &list, &page] {
            assert!(!shown.to_string().contains(KEY));
        }
        assert_eq!(list["services"][0]["hasKey"], true);
        let key = || engine.config().ai_services["one"].key_secret.clone();
        // Saved as it was shown, it stays.
        let same = json!([{"field": 1, "value": form["fields"][1]["value"]}, {"field": 4, "value": "Other"}]);
        entity(
            &engine,
            &json!({"request": "StreamerzEditEntity", "kind": kind, "changes": same}),
        )
        .unwrap();
        assert_eq!(key(), KEY);
        let set = |settings: Value| request(&engine, &json!({"op": "set", "service": "one", "settings": settings}));
        assert_eq!(
            set(json!({"keySecret": "x"})).unwrap_err(),
            tr("ai.service.key_by_hand")
        );
        assert_eq!(
            set(json!({"url": "http://example.com/v1"})).unwrap_err(),
            tr("ai.service.plain")
        );
        assert_eq!(key(), KEY);
        set(json!({"url": "https://elsewhere.example/v1"})).unwrap();
        assert_eq!(key(), "");
    });
}

#[test]
fn an_address_is_near_or_encrypted() {
    let check = |url: &str| {
        let service = Service {
            provider: "other".into(),
            url: url.into(),
            ..Default::default()
        };
        service.check().is_ok()
    };
    for good in [
        "https://a.example/v1",
        "http://127.0.0.1:1/v1",
        "http://192.168.0.9:80",
        "http://[::1]:1/v1",
        "http://pc.local/v1",
    ] {
        assert!(check(good), "{good}");
    }
    for bad in [
        "",
        "a.example",
        "ftp://a.example",
        "http://a.example/v1",
        "http://8.8.8.8/v1",
        "https://a@b.example",
        "https://a.example/v1?key=1",
        "http://localhost.example/v1",
        "https://a.example/v 1",
    ] {
        assert!(!check(bad), "{bad}");
    }
}

#[test]
fn a_new_one_finds_its_model_and_is_the_usual_one() {
    alone(async {
        let list =
            json!({"data": [{"id": "big-9"}, {"id": "mini-9"}, {"id": "mini-10-2026-01-01"}, {"id": "mini-11-tts"}]});
        let (url, _) = fake(vec![(200, "", list), said("Hello")]).await;
        let engine = engine(json!({"actions": []}));
        let new = json!({"op": "new", "settings": {"provider": "ollama", "url": url}});
        let told = request(&engine, &new).unwrap()["service"].clone();
        let id = told["id"].as_str().unwrap();
        assert_eq!(told["usual"], true);
        assert_eq!(looked(id).await.models.len(), 4);
        assert_eq!(engine.config().ai_services[id].model, "mini-10-2026-01-01");
        assert_eq!(
            once::agents(&engine.config())[0],
            (format!("service:{id}"), "Ollama".into())
        );
        act(&engine, "service_toggle", id).unwrap();
        assert!(put(&engine, &format!("service:{id}")).await.is_err());
        act(&engine, "service_delete", id).unwrap();
        assert!(engine.config().ai_services.is_empty());
        assert_eq!(
            spent(id),
            Spent {
                date: spent(id).date,
                hour: spent(id).hour,
                ..Default::default()
            }
        );
    });
}

#[test]
fn a_test_asks_and_says_why_it_fails() {
    alone(async {
        let list = json!({"data": [{"id": "small-1"}]});
        let poor = trouble(400, "", "Your credit balance is too low");
        let (url, _) = fake(vec![(200, "", list.clone()), poor, (200, "", list), said("Hello")]).await;
        let engine = with(&url, json!({}));
        let health = || request(&engine, &json!({})).unwrap()["services"][0]["health"].clone();
        act(&engine, "service_test", "one").unwrap();
        assert!(looked("one").await.trouble.contains("credit"));
        assert_eq!(health(), "down");
        act(&engine, "service_test", "one").unwrap();
        assert!(looked("one").await.answered);
        assert_eq!(health(), "up");
    });
}
