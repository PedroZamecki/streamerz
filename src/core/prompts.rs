//! Pending core interactions survive a renderer restart and can be answered through MCP.
use serde::Serialize;
use serde_json::Value;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use tokio::sync::oneshot;

#[derive(Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Report(Report),
    Selection(Selection),
    Secret {
        title: String,
        prompt: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        ticket: Option<u64>,
    },
    Input {
        title: String,
        prompt: String,
        text: String,
    },
    Confirm {
        text: String,
        no: String,
        yes: String,
    },
    Choice {
        title: String,
        options: Vec<Choice>,
    },
    /// Something is happening elsewhere (a browser login). Answering cancels it.
    Wait {
        title: String,
        text: String,
        /// A page to open again, and a code to copy, when the wait needs them.
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        copy: Option<String>,
    },
    /// Something to read. Any answer closes it.
    Notice {
        title: String,
        text: String,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        markdown: bool,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        meta: Vec<NoticeMeta>,
    },
}
/// A checklist or a list with row actions. The footer submits checked IDs or the main action.
#[derive(Clone, PartialEq, Serialize)]
pub struct Selection {
    pub title: String,
    pub text: String,
    pub rows: Vec<Value>,
    pub yes: String,
    pub checklist: bool,
}
impl Selection {
    fn accepts(&self, value: &Value) -> bool {
        if self.checklist {
            return value.as_array().is_some_and(|ids| {
                !ids.is_empty()
                    && ids.len() <= self.rows.len()
                    && ids.iter().enumerate().all(|(i, id)| {
                        id.is_string()
                            && !ids[..i].contains(id)
                            && self.rows.iter().any(|row| row["id"] == *id && row["disabled"] != true)
                    })
            });
        }
        value == true
            || value.is_string()
                && self.rows.iter().any(|row| {
                    row["buttons"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|button| button["id"] == *value)
                })
    }
}

/// A grouped review. With no main action it is a read-only result.
#[derive(Clone, PartialEq, Serialize)]
pub struct Report {
    pub title: String,
    pub text: String,
    pub groups: Vec<Value>,
    pub yes: String,
    pub blocked: bool,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct NoticeMeta {
    pub key: String,
    pub value: String,
}
#[derive(Clone, PartialEq, Serialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}
#[derive(Clone, Serialize)]
pub struct Prompt {
    pub id: u64,
    #[serde(flatten)]
    pub content: Content,
}
enum Reply {
    Selection(oneshot::Sender<Value>),
    Text(oneshot::Sender<Option<String>>),
    Confirm(oneshot::Sender<bool>),
    Abort(tokio::task::AbortHandle),
    /// Nobody waits for the answer.
    Notice,
}
impl Reply {
    fn closed(&self) -> bool {
        match self {
            Self::Selection(sender) => sender.is_closed(),
            Self::Text(sender) => sender.is_closed(),
            Self::Confirm(sender) => sender.is_closed(),
            Self::Abort(handle) => handle.is_finished(),
            Self::Notice => false,
        }
    }
}
/// Who agreed to what is running, so the same isn't asked twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agreed {
    /// The streamer allowed this very operation: its own yes or no question is answered.
    ToThis,
    /// The streamer told the assistant never to ask: reviews with more to say are answered too.
    ToAll,
}

tokio::task_local! {
    static AGREED: Agreed;
}

fn agreed() -> Option<Agreed> {
    AGREED.try_with(|agreed| *agreed).ok()
}

/// Runs `task` as something already agreed to.
pub async fn agreed_to<F: std::future::Future>(agreed: Agreed, task: F) -> F::Output {
    AGREED.scope(agreed, task).await
}

/// `spawn_local` for what asks from a task of its own: who agreed goes along.
pub fn spawn(task: impl std::future::Future<Output = ()> + 'static) -> tokio::task::JoinHandle<()> {
    match agreed() {
        Some(agreed) => tokio::task::spawn_local(AGREED.scope(agreed, task)),
        None => tokio::task::spawn_local(task),
    }
}

fn yes() -> oneshot::Receiver<bool> {
    let (sender, receiver) = oneshot::channel();
    let _ = sender.send(true);
    receiver
}

#[derive(Default)]
struct Broker {
    entries: Vec<(Prompt, Reply)>,
    /// Prompts only the window may see and answer (an assistant's request to change something:
    /// the assistant reaches the public API too, so it could otherwise approve itself).
    private: Vec<u64>,
}
impl Broker {
    fn insert(&mut self, content: Content, reply: Reply) -> u64 {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let id = SERIAL.fetch_add(1, Ordering::Relaxed);
        self.entries.push((Prompt { id, content }, reply));
        id
    }
    /// A notice to read, unless the same one is already waiting (a button pressed again, a login
    /// that fails the same way twice): one OK closes it.
    fn notice(&mut self, content: Content) {
        if !self.entries.iter().any(|(prompt, _)| prompt.content == content) {
            self.insert(content, Reply::Notice);
        }
    }
    fn list(&mut self) -> Vec<Prompt> {
        self.entries.retain(|(_, reply)| !reply.closed());
        let entries = &self.entries;
        self.private
            .retain(|id| entries.iter().any(|(prompt, _)| prompt.id == *id));
        self.entries.iter().map(|(prompt, _)| prompt.clone()).collect()
    }
    fn answer(&mut self, id: u64, value: Value, private_pipe: bool) -> Result<(), String> {
        let index = self
            .entries
            .iter()
            .position(|(prompt, _)| prompt.id == id)
            .ok_or("prompt is no longer waiting")?;
        if !private_pipe && self.private.contains(&id) {
            return Err("this prompt can only be answered in the Streamerz window".into());
        }
        let (prompt, reply) = &self.entries[index];
        match &prompt.content {
            Content::Secret {
                ticket: Some(ticket), ..
            } if value.is_null()
                || (value["ticket"] == *ticket && value["text"].as_str().is_some_and(|s| !s.trim().is_empty())) => {}
            Content::Selection(model) if value.is_null() || model.accepts(&value) => {}
            Content::Report(report)
                if report.yes.is_empty() || value == false || (!report.blocked && value == true) => {}
            Content::Input { .. } if value.is_null() || value.is_string() => {}
            Content::Confirm { .. } if value.is_boolean() => {}
            Content::Wait { .. } => {}
            // A notice is only acknowledged, whatever comes with the OK.
            Content::Notice { .. } => {}
            Content::Choice { options, .. }
                if value.is_null()
                    || value
                        .as_str()
                        .is_some_and(|id| options.iter().any(|option| option.id == id)) => {}
            _ => return Err("invalid prompt answer".into()),
        }
        if reply.closed() {
            self.entries.remove(index);
            return Err("prompt is no longer waiting".into());
        }
        let (_, reply) = self.entries.remove(index);
        self.private.retain(|private| *private != id);
        match reply {
            Reply::Selection(sender) => {
                let _ = sender.send(value);
            }
            Reply::Text(sender) => {
                let text = value.as_str().or_else(|| value["text"].as_str());
                let _ = sender.send(text.map(str::to_owned));
            }
            Reply::Confirm(sender) => {
                let _ = sender.send(value.as_bool().unwrap_or(false));
            }
            Reply::Abort(handle) => handle.abort(),
            Reply::Notice => {}
        }
        Ok(())
    }
}
static BROKER: Mutex<Broker> = Mutex::new(Broker {
    entries: Vec::new(),
    private: Vec::new(),
});

pub async fn selection(model: Selection) -> Value {
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(Content::Selection(model), Reply::Selection(sender));
    }
    crate::host::prompts_changed();
    receiver.await.unwrap_or_default()
}

/// Only the renderer gets the ticket. The answer never becomes part of the prompt.
pub async fn secret(title: String, prompt: String) -> Option<String> {
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(
            Content::Secret {
                title,
                prompt,
                ticket: Some(crate::math::secure_u64()),
            },
            Reply::Text(sender),
        );
    }
    crate::host::prompts_changed();
    receiver.await.ok().flatten()
}

pub fn report(report: Report) -> oneshot::Receiver<bool> {
    if skips(&report) {
        return yes();
    }
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut broker) = BROKER.lock() {
        if report.yes.is_empty() {
            broker.notice(Content::Report(report));
        } else {
            broker.insert(Content::Report(report), Reply::Confirm(sender));
        }
    }
    crate::host::prompts_changed();
    receiver
}

/// A review only the window can answer, with its id so the asker can withdraw it.
pub fn report_private(report: Report) -> (u64, oneshot::Receiver<bool>) {
    report_entry(report, true)
}

/// A review anyone allowed to answer prompts can answer, with its id.
pub fn report_with_id(report: Report) -> (u64, oneshot::Receiver<bool>) {
    report_entry(report, false)
}

/// Whether a review is answered already: only by "never ask", and never one that can't go ahead.
fn skips(report: &Report) -> bool {
    agreed() == Some(Agreed::ToAll) && !report.yes.is_empty() && !report.blocked
}

fn report_entry(report: Report, private: bool) -> (u64, oneshot::Receiver<bool>) {
    if skips(&report) {
        return (0, yes());
    }
    let (sender, receiver) = oneshot::channel();
    let id = BROKER.lock().map_or(0, |mut broker| {
        let id = broker.insert(Content::Report(report), Reply::Confirm(sender));
        if private {
            broker.private.push(id);
        }
        id
    });
    crate::host::prompts_changed();
    (id, receiver)
}

pub fn input(title: String, prompt: String, text: String) -> oneshot::Receiver<Option<String>> {
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(Content::Input { title, prompt, text }, Reply::Text(sender));
    }
    receiver
}
pub fn confirm(text: String, no: &str, yes: &str) -> oneshot::Receiver<bool> {
    if agreed().is_some() && !yes.is_empty() {
        return self::yes();
    }
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(
            Content::Confirm {
                text,
                no: no.into(),
                yes: yes.into(),
            },
            Reply::Confirm(sender),
        );
    }
    receiver
}
pub fn youtube(streams: Vec<(String, String)>) -> oneshot::Receiver<Option<String>> {
    let (sender, receiver) = oneshot::channel();
    let options = streams
        .into_iter()
        .map(|(id, title)| Choice {
            label: format!("{title} ({id})"),
            id,
        })
        .collect();
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(
            Content::Choice {
                title: crate::i18n::tr("youtube.choose_stream_title").into(),
                options,
            },
            Reply::Text(sender),
        );
    }
    receiver
}
/// A cancellable wait for `handle`'s task; it goes away with the task.
pub fn wait(title: String, text: String, handle: tokio::task::AbortHandle) {
    wait_with(title, text, handle, None, None);
}
/// A wait that also offers a page to open and a code to copy (a device login).
pub fn wait_with(
    title: String,
    text: String,
    handle: tokio::task::AbortHandle,
    link: Option<String>,
    copy: Option<String>,
) {
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(
            Content::Wait {
                title,
                text,
                link,
                copy,
            },
            Reply::Abort(handle),
        );
    }
    crate::host::prompts_changed();
}
/// One of `options`, by its id; None when cancelled.
pub fn choice(title: String, options: Vec<Choice>) -> oneshot::Receiver<Option<String>> {
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut broker) = BROKER.lock() {
        broker.insert(Content::Choice { title, options }, Reply::Text(sender));
    }
    crate::host::prompts_changed();
    receiver
}
/// Text to read, closed with OK.
pub fn notice(title: String, text: String) {
    if let Ok(mut broker) = BROKER.lock() {
        broker.notice(Content::Notice {
            title,
            text,
            markdown: false,
            meta: Vec::new(),
        });
    }
    crate::host::prompts_changed();
}
/// Markdown text to read, with optional metadata tags, closed with OK.
pub fn markdown_notice(title: String, meta: Vec<NoticeMeta>, text: String) {
    if let Ok(mut broker) = BROKER.lock() {
        broker.notice(Content::Notice {
            title,
            text,
            markdown: true,
            meta,
        });
    }
    crate::host::prompts_changed();
}
pub fn list() -> Vec<Prompt> {
    BROKER.lock().map(|mut broker| broker.list()).unwrap_or_default()
}

pub fn public_list() -> Vec<Prompt> {
    let private = BROKER.lock().map(|broker| broker.private.clone()).unwrap_or_default();
    let mut prompts = list();
    prompts.retain(|prompt| !private.contains(&prompt.id));
    for prompt in &mut prompts {
        if let Content::Secret { ticket, .. } = &mut prompt.content {
            *ticket = None;
        }
        if let Content::Wait { text, link, copy, .. } = &mut prompt.content {
            if copy.take().is_some() {
                *text =
                    "Complete authorization in the browser window opened by Streamerz, or cancel this prompt.".into();
                *link = None;
            }
        }
    }
    prompts
}
/// Answer from inside the app (the window, a running task).
pub fn answer(id: u64, value: Value) -> Result<(), String> {
    answer_from(id, value, true)
}

/// Answer from a client: only the window's own pipe reaches the private prompts.
pub fn answer_from(id: u64, value: Value, private_pipe: bool) -> Result<(), String> {
    BROKER
        .lock()
        .map_err(|_| "prompts are unavailable")?
        .answer(id, value, private_pipe)?;
    crate::host::prompts_changed();
    Ok(())
}

/// Drop every waiting prompt: tests share the process-wide broker.
#[cfg(test)]
pub fn clear_for_tests() {
    if let Ok(mut broker) = BROKER.lock() {
        broker.entries.clear();
        broker.private.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn selections_reject_disabled_unknown_duplicate_and_empty_answers() {
        let mut model = Selection {
            title: String::new(),
            text: String::new(),
            yes: String::new(),
            checklist: true,
            rows: vec![json!({"id":"scenes"}), json!({"id":"media","disabled":true})],
        };
        assert!(model.accepts(&json!(["scenes"])));
        for value in [
            json!(true),
            json!([]),
            json!(["scenes", "scenes"]),
            json!(["media"]),
            json!(["unknown"]),
        ] {
            assert!(!model.accepts(&value));
        }
        model.checklist = false;
        model.rows = vec![json!({"buttons":[{"id":"download:one"}]})];
        assert!(model.accepts(&json!(true)));
        assert!(model.accepts(&json!("download:one")));
        assert!(!model.accepts(&json!("download:two")));
    }

    #[test]
    fn a_secret_only_accepts_the_renderers_ticket_and_never_prefills_the_answer() {
        let mut broker = Broker::default();
        let (sender, mut receiver) = oneshot::channel();
        broker.insert(
            Content::Secret {
                title: "Backup".into(),
                prompt: "Unlock".into(),
                ticket: Some(42),
            },
            Reply::Text(sender),
        );
        let id = broker.list()[0].id;
        for value in [
            json!("sample"),
            json!({"ticket":41,"text":"sample"}),
            json!({"ticket":42,"text":" "}),
        ] {
            assert!(broker.answer(id, value, true).is_err());
            assert!(!serde_json::to_string(&broker.list()).unwrap().contains("sample"));
        }
        broker.answer(id, json!({"ticket":42,"text":" sample "}), true).unwrap();
        assert_eq!(receiver.try_recv().unwrap().as_deref(), Some(" sample "));
        assert!(broker.list().is_empty());
    }

    #[test]
    fn blocked_reports_can_only_be_cancelled() {
        let mut broker = Broker::default();
        let (sender, mut result) = oneshot::channel();
        broker.insert(
            Content::Report(Report {
                title: "Preview".into(),
                text: String::new(),
                groups: vec![],
                yes: "Restore".into(),
                blocked: true,
            }),
            Reply::Confirm(sender),
        );
        let id = broker.list()[0].id;
        assert!(broker.answer(id, true.into(), true).is_err());
        broker.answer(id, false.into(), true).unwrap();
        assert!(!result.try_recv().unwrap());
    }

    #[test]
    fn reads_keep_prompts_until_a_valid_single_answer_and_prune_cancelled_callers() {
        let mut broker = Broker::default();
        let (sender, mut receiver) = oneshot::channel();
        broker.insert(
            Content::Input {
                title: "title".into(),
                prompt: "question".into(),
                text: "default".into(),
            },
            Reply::Text(sender),
        );
        let id = broker.list()[0].id;
        assert_eq!(broker.list()[0].id, id);
        assert!(broker.answer(id, true.into(), true).is_err());
        assert_eq!(broker.list().len(), 1);
        broker.answer(id, "answer".into(), true).unwrap();
        assert_eq!(receiver.try_recv().unwrap(), Some("answer".into()));
        assert!(broker.answer(id, Value::Null, true).is_err());
        let (sender, receiver) = oneshot::channel();
        broker.insert(
            Content::Confirm {
                text: "question".into(),
                no: "No".into(),
                yes: "Yes".into(),
            },
            Reply::Confirm(sender),
        );
        drop(receiver);
        assert!(broker.list().is_empty());
    }
    #[test]
    fn a_notice_closes_with_its_ok_whatever_comes_with_it() {
        // A login's "Successfully logged in" once answered "invalid prompt answer" to its OK.
        for answer in [Value::Null, json!(""), json!(true)] {
            let mut broker = Broker::default();
            broker.insert(
                Content::Notice {
                    title: "Twitch Login".into(),
                    text: "Logged in".into(),
                    markdown: false,
                    meta: Vec::new(),
                },
                Reply::Notice,
            );
            let id = broker.list()[0].id;
            assert_eq!(broker.answer(id, answer, true), Ok(()));
            assert!(broker.list().is_empty());
        }
    }

    #[test]
    fn choices_preserve_ids_and_cancellation_differs_from_an_empty_answer() {
        let mut broker = Broker::default();
        let (sender, mut receiver) = oneshot::channel();
        broker.insert(
            Content::Choice {
                title: "Pick".into(),
                options: vec![Choice {
                    id: "stream".into(),
                    label: "Live".into(),
                }],
            },
            Reply::Text(sender),
        );
        let id = broker.list()[0].id;
        assert!(broker.answer(id, "unknown".into(), true).is_err());
        broker.answer(id, Value::Null, true).unwrap();
        assert_eq!(receiver.try_recv().unwrap(), None);
        let (sender, mut receiver) = oneshot::channel();
        broker.insert(
            Content::Input {
                title: "title".into(),
                prompt: "question".into(),
                text: "default".into(),
            },
            Reply::Text(sender),
        );
        let id = broker.list()[0].id;
        broker.answer(id, "".into(), true).unwrap();
        assert_eq!(receiver.try_recv().unwrap(), Some(String::new()));
    }

    #[test]
    fn markdown_notice_serializes_markdown_flag_and_meta_while_plain_notice_omits_them() {
        let mut broker = Broker::default();
        broker.insert(
            Content::Notice {
                title: "Plain".into(),
                text: "keep_underscores_literal".into(),
                markdown: false,
                meta: Vec::new(),
            },
            Reply::Notice,
        );
        broker.insert(
            Content::Notice {
                title: "Toast Activation".into(),
                text: "### Fields\n\nNone.".into(),
                markdown: true,
                meta: vec![
                    NoticeMeta {
                        key: "Kind".into(),
                        value: "trigger".into(),
                    },
                    NoticeMeta {
                        key: "Code".into(),
                        value: "708".into(),
                    },
                ],
            },
            Reply::Notice,
        );
        let listed = serde_json::to_value(broker.list()).unwrap();
        let plain = &listed[0];
        assert_eq!(plain["title"], "Plain");
        assert!(plain.get("markdown").is_none());
        assert!(plain.get("meta").is_none());

        let md = &listed[1];
        assert_eq!(md["title"], "Toast Activation");
        assert_eq!(md["markdown"], true);
        assert_eq!(md["meta"][0]["key"], "Kind");
        assert_eq!(md["meta"][0]["value"], "trigger");
        assert_eq!(md["meta"][1]["key"], "Code");
        assert_eq!(md["meta"][1]["value"], "708");
    }

    fn plain(title: &str, text: &str) -> Content {
        Content::Notice {
            title: title.into(),
            text: text.into(),
            markdown: false,
            meta: Vec::new(),
        }
    }

    #[test]
    fn the_same_notice_twice_waits_once_and_closes_with_one_ok() {
        let mut broker = Broker::default();
        broker.notice(plain("Unlock logins", "The keyring stayed locked."));
        broker.notice(plain("Unlock logins", "The keyring stayed locked."));
        assert_eq!(broker.list().len(), 1);
        // Another text is another notice.
        broker.notice(plain("Unlock logins", "No keyring was found."));
        let listed = broker.list();
        assert_eq!(listed.len(), 2);
        broker.answer(listed[0].id, Value::Null, true).unwrap();
        assert_eq!(broker.list().len(), 1);
        // Once read, it can be said again.
        broker.notice(plain("Unlock logins", "The keyring stayed locked."));
        assert_eq!(broker.list().len(), 2);
    }

    #[test]
    fn a_prompt_is_answered_once_and_a_wait_goes_with_its_task() {
        crate::engine::tests::run(async {
            let mut broker = Broker::default();
            let (sender, mut receiver) = oneshot::channel();
            broker.insert(
                Content::Confirm {
                    text: "Sure?".into(),
                    no: "No".into(),
                    yes: "Yes".into(),
                },
                Reply::Confirm(sender),
            );
            let id = broker.list()[0].id;
            assert!(
                broker.answer(id, json!("yes"), true).is_err(),
                "a confirm takes true or false"
            );
            broker.answer(id, json!(true), true).unwrap();
            assert_eq!(receiver.try_recv(), Ok(true));
            assert_eq!(
                broker.answer(id, json!(true), true),
                Err("prompt is no longer waiting".into())
            );
            // Answering a wait cancels its task; a task that ends takes its wait away.
            let task = tokio::task::spawn_local(std::future::pending::<()>());
            broker.insert(plain_wait("Logging in"), Reply::Abort(task.abort_handle()));
            let id = broker.list()[0].id;
            broker.answer(id, Value::Null, true).unwrap();
            assert!(task.await.unwrap_err().is_cancelled());
            let done = tokio::task::spawn_local(async {});
            broker.insert(plain_wait("Logging in"), Reply::Abort(done.abort_handle()));
            done.await.unwrap();
            assert!(broker.list().is_empty());
            // An id never given is not waiting.
            assert!(broker.answer(u64::MAX, Value::Null, true).is_err());
        });
    }

    fn plain_wait(title: &str) -> Content {
        Content::Wait {
            title: title.into(),
            text: String::new(),
            link: None,
            copy: None,
        }
    }
}
