//! Plugins: WebAssembly modules in `plugins/` next to the settings file, run by an interpreter (wasmi)
//! on the engine's thread. Off until turned on: nothing is read or loaded for one that's off.
//!
//! The plugin's side (see PLUGINS.md): it exports `memory`, `alloc(len) -> ptr`, `manifest() -> packed`
//! and `on_event(ptr, len) -> packed` (packed: `ptr << 32 | len` of JSON in its memory, 0 for none). It
//! imports `streamerz.call(ptr, len) -> packed`: a JSON request to Streamerz, answered at once.
//! Everything that changes something (sending chat, running an action, a web request...) runs right
//! after the plugin's event returns; answers to web requests and timers come back as events.

use super::{Ctx, Engine, Flow};
use crate::model::Obj;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use wasmi::{Caller, Config, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

/// Its sub-action type ("Plugin", with `plugin` and `name`) and trigger type ("Plugin Event", with
/// `plugin` and `event`): outside Streamer.bot's codes, so its imports skip them.
pub const SUB_PLUGIN: u64 = 99800;
pub const T_PLUGIN: u32 = 99801;

/// Instructions a plugin may run per event before it's stopped.
const FUEL: u64 = 200_000_000;
/// Most host `call` invocations one event may make before trapping.
const MAX_CALLS: usize = 1024;
/// Largest linear memory a plugin may hold (16 MiB).
const MAX_MEMORY: usize = 16 * 1024 * 1024;
/// Largest `.wasm` file read from disk (32 MiB).
const MAX_WASM_BYTES: u64 = 32 * 1024 * 1024;
/// Largest JSON payload exchanged with a plugin (4 MiB).
const MAX_IO_BYTES: usize = 4 * 1024 * 1024;
/// Most deferred ops (`say`, `http`, `timer`, ...) one event may queue.
const MAX_OPS: usize = 64;
/// Most active timers one plugin may hold at once.
const MAX_TIMERS: usize = 64;

/// A setting, or a sub-action's field.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Field {
    pub key: String,
    pub label: String,
    /// "text", "lines", "number", "bool" or "choice".
    pub kind: String,
    pub choices: Vec<String>,
    pub default: Value,
    pub about: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubDef {
    pub name: String,
    pub about: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TriggerDef {
    pub name: String,
    pub about: String,
}

/// What a plugin says it is and adds.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub about: String,
    pub settings: Vec<Field>,
    pub subactions: Vec<SubDef>,
    pub triggers: Vec<TriggerDef>,
    /// The triggers it wants to hear (Streamer.bot names, e.g. "TwitchChatMessage"; "*" for all).
    pub events: Vec<String>,
}

/// A plugin's settings in the config: on or off, and its settings' values.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginConfig {
    pub enabled: bool,
    pub settings: Obj,
}

/// What a plugin's `call` sees: who it is, and the changes it asked for.
struct Host {
    id: String,
    engine: Weak<Engine>,
    ops: Vec<Value>,
    ops_truncated: bool,
    calls: usize,
    limits: StoreLimits,
    /// The plugin's memory and `alloc`, kept once it has started: a host call reads them here, since
    /// wasmi's `Caller::get_export` is miscompiled on Windows at opt-level 0 (it read a name's length
    /// as a pointer and crashed).
    exports: Option<(Memory, TypedFunc<i32, i32>)>,
}

pub struct Loaded {
    pub id: String,
    pub manifest: Manifest,
    store: Store<Host>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    on_event: TypedFunc<(i32, i32), i64>,
    timers: Vec<(String, tokio::task::AbortHandle)>,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        for (_, t) in &self.timers {
            t.abort();
        }
    }
}

/// Where plugins go.
pub fn dir() -> PathBuf {
    crate::config_path().with_file_name("plugins")
}

/// The plugins there: id (the file's name) and file.
pub fn installed() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "wasm"))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
        .collect();
    out.sort();
    out
}

/// JSON at `packed` (ptr << 32 | len) in `mem`.
fn read(mem: &[u8], packed: i64) -> Option<Value> {
    if packed == 0 {
        return None;
    }
    let (ptr, len) = ((packed as u64 >> 32) as usize, (packed as u64 & 0xffff_ffff) as usize);
    if len == 0 || len > MAX_IO_BYTES {
        return None;
    }
    serde_json::from_slice(mem.get(ptr..ptr.checked_add(len)?)?).ok()
}

/// A host function's answer: `v` written into the plugin's memory (through its `alloc`), packed.
fn write(caller: &mut Caller<'_, Host>, v: &Value) -> i64 {
    let bytes = v.to_string().into_bytes();
    if bytes.len() > MAX_IO_BYTES {
        return 0;
    }
    let Ok(len) = i32::try_from(bytes.len()) else {
        return 0;
    };
    let Some((mem, alloc)) = caller.data().exports else {
        return 0;
    };
    let Ok(ptr) = alloc.call(&mut *caller, len) else {
        return 0;
    };
    if mem.write(&mut *caller, ptr as u32 as usize, &bytes).is_err() {
        return 0;
    }
    ((ptr as u32 as i64) << 32) | (len as u32 as i64)
}

/// Loads the plugin in `path` as `id`; `engine` answers its calls (none: only its manifest is wanted).
pub fn load(id: &str, path: &Path, engine: Weak<Engine>) -> Result<Loaded, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > MAX_WASM_BYTES {
        return Err(format!("{}: plugin file is larger than 32 MB", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    let wasm = wasmi::Engine::new(&cfg);
    let module = Module::new(&wasm, &bytes[..]).map_err(|e| format!("not a plugin: {e}"))?;
    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_MEMORY)
        .table_elements(10_000)
        .memories(4)
        .tables(4)
        .instances(4)
        .build();
    let mut store = Store::new(
        &wasm,
        Host {
            id: id.into(),
            engine,
            ops: Vec::new(),
            ops_truncated: false,
            calls: 0,
            limits,
            exports: None,
        },
    );
    store.limiter(|host| &mut host.limits);
    let mut linker = <Linker<Host>>::new(&wasm);
    linker
        .func_wrap(
            "streamerz",
            "call",
            |mut caller: Caller<'_, Host>, ptr: i32, len: i32| -> Result<i64, wasmi::Error> {
                let host = caller.data_mut();
                host.calls += 1;
                if host.calls > MAX_CALLS {
                    return Err(wasmi::Error::new("plugin exceeded host call limit"));
                }
                // None while the plugin starts: its start function gets no answers.
                let Some((mem, _)) = host.exports else {
                    return Ok(0);
                };
                let req = read(mem.data(&caller), ((ptr as u32 as i64) << 32) | len as u32 as i64);
                let Some(req) = req else { return Ok(0) };
                let answer = answer(caller.data_mut(), req);
                Ok(match answer {
                    Some(v) => write(&mut caller, &v),
                    None => 0,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    store.set_fuel(FUEL).map_err(|e| e.to_string())?;
    let inst: Instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| format!("can't start: {e}"))?;
    let memory = inst.get_memory(&store, "memory").ok_or("no memory export")?;
    let alloc = inst
        .get_typed_func::<i32, i32>(&store, "alloc")
        .map_err(|e| format!("alloc: {e}"))?;
    store.data_mut().exports = Some((memory, alloc));
    let on_event = inst
        .get_typed_func::<(i32, i32), i64>(&store, "on_event")
        .map_err(|e| format!("on_event: {e}"))?;
    let manifest_f = inst
        .get_typed_func::<(), i64>(&store, "manifest")
        .map_err(|e| format!("manifest: {e}"))?;
    let packed = manifest_f.call(&mut store, ()).map_err(|e| format!("manifest: {e}"))?;
    let manifest: Manifest = read(memory.data(&store), packed)
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or("its manifest isn't valid JSON")?;
    Ok(Loaded {
        id: id.into(),
        manifest,
        store,
        memory,
        alloc,
        on_event,
        timers: Vec::new(),
    })
}

/// What a plugin's `call` asks that's answered at once; the rest is kept to run after its event.
fn answer(host: &mut Host, req: Value) -> Option<Value> {
    let op = req["op"].as_str().unwrap_or("");
    let e = host.engine.upgrade();
    match op {
        "global_get" => {
            let e = e?;
            let persisted = req["persisted"].as_bool().unwrap_or(true);
            let name = req["name"].as_str().unwrap_or("");
            Some(
                e.globals_list(persisted)
                    .get(name)
                    .map_or(Value::Null, |g| g["value"].clone()),
            )
        }
        "settings" => {
            let e = e?;
            let c = e.config();
            Some(Value::Object(
                c.plugins.get(&host.id).map(|p| p.settings.clone()).unwrap_or_default(),
            ))
        }
        "now" => Some(json!({"unix": crate::fmt::unix_now().as_secs_f64()})),
        _ => {
            if host.ops.len() < MAX_OPS {
                host.ops.push(req);
            } else if !host.ops_truncated {
                host.ops_truncated = true;
                crate::warn(format!(
                    "Plugin {}: queued more than {MAX_OPS} ops in one event; extras ignored",
                    host.id
                ));
            }
            None
        }
    }
}

impl Loaded {
    /// Gives the plugin `ev`; its answer, and what it asked to do.
    fn deliver(&mut self, ev: &Value) -> Result<(Option<Value>, Vec<Value>), String> {
        let bytes = ev.to_string().into_bytes();
        if bytes.len() > MAX_IO_BYTES {
            return Err("event payload is too large for plugin".into());
        }
        let len = i32::try_from(bytes.len()).map_err(|_| "event payload is too large for plugin".to_string())?;
        let _ = self.store.set_fuel(FUEL);
        {
            let host = self.store.data_mut();
            host.ops.clear();
            host.ops_truncated = false;
            host.calls = 0;
        }
        let ptr = self.alloc.call(&mut self.store, len).map_err(|e| e.to_string())?;
        self.memory
            .write(&mut self.store, ptr as u32 as usize, &bytes)
            .map_err(|e| e.to_string())?;
        let r = self.on_event.call(&mut self.store, (ptr, len));
        let ops = std::mem::take(&mut self.store.data_mut().ops);
        let packed = r.map_err(|e| e.to_string())?;
        Ok((read(self.memory.data(&self.store), packed), ops))
    }
}

impl Engine {
    /// At start: the plugins that are on.
    pub fn plugins_start(self: &Rc<Self>) {
        let on: Vec<String> = self
            .config()
            .plugins
            .iter()
            .filter(|p| p.1.enabled)
            .map(|p| p.0.clone())
            .collect();
        for id in on {
            self.plugin_load(&id);
        }
    }

    fn plugin_load(self: &Rc<Self>, id: &str) {
        match self.plugin_open(id) {
            Ok(p) => self.plugin_started(p),
            Err(e) => crate::error(e),
        }
    }

    /// Plugin `id`'s file, loaded; or why it can't be.
    fn plugin_open(self: &Rc<Self>, id: &str) -> Result<Loaded, String> {
        let (_, path) = installed()
            .into_iter()
            .find(|p| p.0 == id)
            .ok_or_else(|| format!("Plugin {id}: not in {}", dir().display()))?;
        load(id, &path, Rc::downgrade(self)).map_err(|e| format!("Plugin {id}: {e}"))
    }

    /// A loaded plugin runs, and is told its settings.
    fn plugin_started(self: &Rc<Self>, p: Loaded) {
        crate::say(format!("Plugin {} {} on", p.manifest.name, p.manifest.version));
        let id = p.id.clone();
        self.plugins.borrow_mut().push(p);
        let settings = self.plugin_settings(&id);
        self.plugin_event(&id, json!({"kind": "start", "settings": settings}));
    }

    fn plugin_settings(&self, id: &str) -> Value {
        Value::Object(
            self.config()
                .plugins
                .get(id)
                .map(|p| p.settings.clone())
                .unwrap_or_default(),
        )
    }

    /// Turns plugin `id` on or off (and keeps it so); what went wrong is logged.
    pub fn plugin_enable(self: &Rc<Self>, id: &str, on: bool) {
        if let Err(e) = self.plugin_turn(id, on) {
            crate::error(e);
        }
    }

    /// Turns plugin `id` on or off and keeps it so, only once that worked: a plugin that won't load
    /// stays as it was (not retried at every start), and an id no plugin has adds nothing.
    pub fn plugin_turn(self: &Rc<Self>, id: &str, on: bool) -> Result<(), String> {
        if on {
            let p = self.plugin_open(id)?;
            self.plugins.borrow_mut().retain(|p| p.id != id);
            self.change(|c| c.plugins.entry(id.into()).or_default().enabled = true);
            self.plugin_started(p);
            return Ok(());
        }
        let (known, enabled) = {
            let config = self.config();
            let kept = config.plugins.get(id);
            (kept.is_some(), kept.is_some_and(|p| p.enabled))
        };
        if !known && !installed().iter().any(|p| p.0 == id) {
            return Err(format!("Plugin {id}: not in {}", dir().display()));
        }
        self.plugins.borrow_mut().retain(|p| p.id != id);
        if enabled {
            self.change(|c| {
                if let Some(p) = c.plugins.get_mut(id) {
                    p.enabled = false;
                }
            });
        }
        crate::say(format!("Plugin {id} off"));
        Ok(())
    }

    /// New settings for plugin `id`: kept, and told to it.
    pub fn plugin_set(self: &Rc<Self>, id: &str, settings: Obj) {
        self.change(|c| c.plugins.entry(id.into()).or_default().settings = settings.clone());
        self.plugin_event(id, json!({"kind": "settings", "settings": settings}));
    }

    /// The plugins that are on: id and manifest.
    pub fn plugins_on(&self) -> Vec<(String, Manifest)> {
        self.plugins
            .borrow()
            .iter()
            .map(|p| (p.id.clone(), p.manifest.clone()))
            .collect()
    }

    /// Gives plugin `id` the event `ev`, then does what it asked; its answer.
    pub fn plugin_event(self: &Rc<Self>, id: &str, ev: Value) -> Option<Value> {
        let r = {
            let mut ps = self.plugins.borrow_mut();
            let p = ps.iter_mut().find(|p| p.id == id)?;
            p.deliver(&ev)
        };
        match r {
            Ok((reply, ops)) => {
                for op in ops {
                    self.plugin_op(id, op);
                }
                reply
            }
            Err(e) => {
                crate::error(format!("Plugin {id}: {e}"));
                None
            }
        }
    }

    /// A trigger fired: told to the plugins that listen to it (after, on their own: never inside
    /// the code that fired it).
    pub(super) fn plugins_hear(self: &Rc<Self>, name: &str, args: &Obj) {
        let want: Vec<String> = self
            .plugins
            .borrow()
            .iter()
            .filter(|p| p.manifest.events.iter().any(|e| e == "*" || e == name))
            .map(|p| p.id.clone())
            .collect();
        if want.is_empty() {
            return;
        }
        let (e, ev) = (self.clone(), json!({"kind": "trigger", "name": name, "args": args}));
        tokio::task::spawn_local(async move {
            for id in want {
                e.plugin_event(&id, ev.clone());
            }
        });
    }

    /// The Plugin sub-action: the plugin runs it with the action's arguments; what it answers in
    /// `args` is added to them, and `"stop": true` stops the action.
    pub(super) fn plugin_sub(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj) -> Flow {
        let (id, name) = (super::s(o, "plugin").to_string(), super::s(o, "name").to_string());
        let ev = json!({"kind": "subaction", "name": name, "fields": o, "args": ctx.args});
        let Some(reply) = self.plugin_event(&id, ev) else {
            if !self.plugins.borrow().iter().any(|p| p.id == id) {
                crate::warn(format!("Plugin {id} is off: its {name} skipped"));
            }
            return Flow::Continue;
        };
        if let Some(a) = reply["args"].as_object() {
            ctx.args.extend(a.clone());
        }
        if reply["stop"].as_bool() == Some(true) {
            Flow::BreakToRoot
        } else {
            Flow::Continue
        }
    }

    /// Does what plugin `id` asked.
    fn plugin_op(self: &Rc<Self>, id: &str, op: Value) {
        let s = |k: &str| op[k].as_str().unwrap_or("").to_string();
        match s("op").as_str() {
            "log" => crate::say(format!("Plugin {id}: {}", s("text"))),
            "say" => {
                let p = match s("platform").as_str() {
                    "" => "twitch".to_string(),
                    p => p.to_string(),
                };
                self.send_chat(&p, &s("text"), op["bot"].as_bool().unwrap_or(true));
            }
            "run_action" => {
                let args = op["args"].as_object().cloned().unwrap_or_default();
                let found = {
                    let c = self.config();
                    let want = s("action");
                    c.actions
                        .actions
                        .iter()
                        .find(|a| a.id == want || a.name == want)
                        .map(|a| a.id.clone())
                };
                match found {
                    Some(a) => drop(self.start_action(&a, args, None)),
                    None => crate::error(format!("Plugin {id}: no action {}", s("action"))),
                }
            }
            "global_set" => self.put_global(
                &s("name"),
                op["value"].clone(),
                op["persisted"].as_bool().unwrap_or(true),
            ),
            "trigger" => {
                let args = op["args"].as_object().cloned().unwrap_or_default();
                let (pid, ev) = (id.to_string(), s("event"));
                self.fire(T_PLUGIN, "Plugin Event", "Plugins", "plugin", &args, |t| {
                    super::s(t, "plugin") == pid && super::s(t, "event") == ev
                });
            }
            "http" => {
                let (e, id) = (self.clone(), id.to_string());
                tokio::task::spawn_local(async move {
                    let headers: Vec<(String, String)> = op["headers"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                        .collect();
                    let method = match op["method"].as_str() {
                        Some(m) if !m.is_empty() => m.to_uppercase(),
                        _ => "GET".into(),
                    };
                    let body = op["body"].as_str().unwrap_or("").as_bytes().to_vec();
                    let url = op["url"].as_str().unwrap_or("");
                    let ev = match crate::http::request(&method, url, &headers, &body).await {
                        Ok(r) => json!({"kind": "http", "id": op["id"], "status": r.status, "body": r.text()}),
                        Err(err) => json!({"kind": "http", "id": op["id"], "status": 0, "error": err}),
                    };
                    e.plugin_event(&id, ev);
                });
            }
            "timer" => {
                let name = s("id");
                let ms = op["ms"].as_u64().unwrap_or(1000).max(50);
                let repeat = op["repeat"].as_bool().unwrap_or(false);
                let (e, pid, n) = (self.clone(), id.to_string(), name.clone());
                let mut ps = self.plugins.borrow_mut();
                let Some(p) = ps.iter_mut().find(|p| p.id == id) else {
                    return;
                };
                p.timers.retain(|(_, h)| !h.is_finished());
                // One timer per name: a new one replaces it.
                for (_, h) in p.timers.iter().filter(|(k, _)| *k == name) {
                    h.abort();
                }
                p.timers.retain(|(k, _)| *k != name);
                if p.timers.len() >= MAX_TIMERS {
                    crate::warn(format!("Plugin {id}: timer limit ({MAX_TIMERS}) reached"));
                    return;
                }
                let t = tokio::task::spawn_local(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                        e.plugin_event(&pid, json!({"kind": "timer", "id": n}));
                        if !repeat {
                            break;
                        }
                    }
                });
                p.timers.push((name, t.abort_handle()));
            }
            "timer_cancel" => {
                let name = s("id");
                if let Some(p) = self.plugins.borrow_mut().iter_mut().find(|p| p.id == id) {
                    p.timers.retain(|(k, h)| {
                        let keep = *k != name;
                        if !keep {
                            h.abort();
                        }
                        keep
                    });
                }
            }
            other => crate::error(format!("Plugin {id}: no op {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin in WebAssembly text: its manifest, and on any event it logs and asks to send chat.
    const ECHO: &str = r#"(module
      (import "streamerz" "call" (func $call (param i32 i32) (result i64)))
      (memory (export "memory") 1)
      (global $next (mut i32) (i32.const 1024))
      (data (i32.const 0) "{\"name\":\"Echo\",\"version\":\"1.0\",\"events\":[\"TwitchFollow\"],\"subactions\":[{\"name\":\"Hi\"}]}")
      (data (i32.const 200) "{\"op\":\"say\",\"text\":\"hi from echo\"}")
      (data (i32.const 300) "{\"args\":{\"echoed\":true}}")
      (func (export "alloc") (param $n i32) (result i32)
        (local $p i32)
        (local.set $p (global.get $next))
        (global.set $next (i32.add (global.get $next) (local.get $n)))
        (local.get $p))
      (func (export "manifest") (result i64)
        (i64.const 86))
      (func (export "on_event") (param i32 i32) (result i64)
        (drop (call $call (i32.const 200) (i32.const 34)))
        (i64.or (i64.shl (i64.const 300) (i64.const 32)) (i64.const 24))))"#;

    #[test]
    fn runs_a_plugin() {
        let dir = std::env::temp_dir().join(format!("sz-plugin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("echo.wasm");
        std::fs::write(&path, ECHO).unwrap();
        let mut p = load("echo", &path, Weak::new()).unwrap();
        assert_eq!(p.manifest.name, "Echo");
        assert_eq!(p.manifest.subactions[0].name, "Hi");
        let (reply, ops) = p.deliver(&json!({"kind": "subaction"})).unwrap();
        assert_eq!(reply.unwrap()["args"]["echoed"], true);
        assert_eq!(ops[0]["op"], "say");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An answer the host writes into the plugin's memory (through its `alloc`) reaches it: the path
    /// that crashed on Windows.
    #[test]
    fn a_plugin_reads_an_answer() {
        let ask_time = r#"(module
          (import "streamerz" "call" (func $call (param i32 i32) (result i64)))
          (memory (export "memory") 1)
          (global $next (mut i32) (i32.const 1024))
          (data (i32.const 0) "{\"name\":\"Clock\"}")
          (data (i32.const 200) "{\"op\":\"now\"}")
          (func (export "alloc") (param $n i32) (result i32)
            (local $p i32)
            (local.set $p (global.get $next))
            (global.set $next (i32.add (global.get $next) (local.get $n)))
            (local.get $p))
          (func (export "manifest") (result i64) (i64.const 16))
          (func (export "on_event") (param i32 i32) (result i64)
            (call $call (i32.const 200) (i32.const 12))))"#;
        let dir = std::env::temp_dir().join(format!("sz-clock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clock.wasm");
        std::fs::write(&path, ask_time).unwrap();
        let mut p = load("clock", &path, Weak::new()).unwrap();
        let (reply, _) = p.deliver(&json!({})).unwrap();
        assert!(reply.unwrap()["unix"].as_f64().unwrap() > 1.7e9);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plugin_is_kept_on_only_once_it_loads_and_off_only_when_it_exists() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            std::fs::create_dir_all(dir()).unwrap();
            let broken = format!("broken-{}", std::process::id());
            let good = format!("echo-{}", std::process::id());
            std::fs::write(dir().join(format!("{broken}.wasm")), "not a plugin").unwrap();
            std::fs::write(dir().join(format!("{good}.wasm")), ECHO).unwrap();
            let kept = |id: &str| e.config().plugins.get(id).map(|p| p.enabled);

            // A file that won't load, or no file at all: an error and nothing kept to retry at start.
            assert!(e.plugin_turn(&broken, true).unwrap_err().contains("not a plugin"));
            assert_eq!(kept(&broken), None);
            assert!(e.plugin_turn("no-such-plugin", true).is_err());
            assert_eq!(kept("no-such-plugin"), None);
            // Off for an id no plugin has: an error, and no empty entry.
            assert!(e.plugin_turn("no-such-plugin", false).is_err());
            assert_eq!(kept("no-such-plugin"), None);
            // Off for one that is there but was never on: fine, nothing written.
            assert!(e.plugin_turn(&broken, false).is_ok());
            assert_eq!(kept(&broken), None);

            assert!(e.plugin_turn(&good, true).is_ok());
            assert_eq!(kept(&good), Some(true));
            assert!(e.plugins_on().iter().any(|p| p.0 == good));
            assert!(e.plugin_turn(&good, false).is_ok());
            assert_eq!(kept(&good), Some(false));
            assert!(e.plugins_on().is_empty());

            let _ = std::fs::remove_file(dir().join(format!("{broken}.wasm")));
            let _ = std::fs::remove_file(dir().join(format!("{good}.wasm")));
        });
    }

    /// With STREAMERZ_PLUGIN_OUT=<dir>: writes the echo plugin there as a .wasm, to try by hand.
    #[test]
    fn writes_echo_for_trying() {
        if let Some(d) = std::env::var_os("STREAMERZ_PLUGIN_OUT") {
            std::fs::write(Path::new(&d).join("echo.wasm"), wat::parse_str(ECHO).unwrap()).unwrap();
        }
    }

    #[test]
    fn a_runaway_plugin_is_stopped() {
        let spin = r#"(module (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64) (loop (br 0)) (i64.const 0)))"#;
        let mut p = load_wat("spin", spin).unwrap();
        assert!(p.deliver(&json!({})).is_err());
    }

    fn load_wat(name: &str, wat_src: &str) -> Result<Loaded, String> {
        let dir = std::env::temp_dir().join(format!("sz-plugin-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.wasm"));
        std::fs::write(&path, wat_src).unwrap();
        let res = load(name, &path, Weak::new());
        let _ = std::fs::remove_dir_all(dir);
        res
    }

    #[test]
    fn memory_limits_stop_oversized_initial_and_grown_memory() {
        let huge_init = r#"(module (memory (export "memory") 512)
          (data (i32.const 0) "{}")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64) (i64.const 0)))"#;
        assert!(load_wat("huge-init", huge_init).is_err());

        // Attempting to grow past MAX_MEMORY returns -1 (memory.grow fails instead of OOMing).
        let grow = r#"(module (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (data (i32.const 10) "{\"grew\":false}")
          (data (i32.const 40) "{\"grew\":true}")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64)
            (if (result i64) (i32.eq (memory.grow (i32.const 400)) (i32.const -1))
              (then (i64.or (i64.shl (i64.const 10) (i64.const 32)) (i64.const 14)))
              (else (i64.or (i64.shl (i64.const 40) (i64.const 32)) (i64.const 13))))))"#;
        let mut p = load_wat("grow", grow).unwrap();
        let (reply, _) = p.deliver(&json!({})).unwrap();
        assert_eq!(reply.unwrap()["grew"], false);
    }

    #[test]
    fn invalid_guest_pointers_and_lengths_never_panic() {
        let bad_ptrs = r#"(module
          (import "streamerz" "call" (func $call (param i32 i32) (result i64)))
          (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64)
            (drop (call $call (i32.const -1) (i32.const 10)))
            (drop (call $call (i32.const 65500) (i32.const 1000)))
            (drop (call $call (i32.const 0) (i32.const -5)))
            (i64.const -1)))"#;
        let mut p = load_wat("bad-ptrs", bad_ptrs).unwrap();
        let (reply, ops) = p.deliver(&json!({})).unwrap();
        assert!(reply.is_none());
        assert!(ops.is_empty());

        let bad_alloc = r#"(module (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (func (export "alloc") (param i32) (result i32) (i32.const -1))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64) (i64.const 0)))"#;
        let mut p = load_wat("bad-alloc", bad_alloc).unwrap();
        assert!(p.deliver(&json!({"a": 1})).is_err());
    }

    #[test]
    fn host_call_and_ops_limits_stop_abusive_plugins() {
        let spam_ops = r#"(module
          (import "streamerz" "call" (func $call (param i32 i32) (result i64)))
          (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (data (i32.const 20) "{\"op\":\"log\",\"text\":\"x\"}")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64)
            (local $i i32)
            (loop $l
              (drop (call $call (i32.const 20) (i32.const 23)))
              (local.set $i (i32.add (local.get $i) (i32.const 1)))
              (br_if $l (i32.lt_u (local.get $i) (i32.const 100))))
            (i64.const 0)))"#;
        let mut p = load_wat("spam-ops", spam_ops).unwrap();
        let (_, ops) = p.deliver(&json!({})).unwrap();
        assert_eq!(ops.len(), MAX_OPS);

        let spam_calls = r#"(module
          (import "streamerz" "call" (func $call (param i32 i32) (result i64)))
          (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (data (i32.const 20) "{\"op\":\"now\"}")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 2))
          (func (export "on_event") (param i32 i32) (result i64)
            (loop $l
              (drop (call $call (i32.const 20) (i32.const 12)))
              (br $l))
            (i64.const 0)))"#;
        let mut p = load_wat("spam-calls", spam_calls).unwrap();
        let err = p.deliver(&json!({})).unwrap_err();
        assert!(err.contains("host call limit"), "{err}");
    }

    #[test]
    fn load_rejects_missing_exports_and_invalid_manifest() {
        assert!(load_wat("not-wasm", "not valid wasm").is_err());
        assert!(load_wat("no-mem", r#"(module)"#).err().unwrap().contains("memory"));
        let bad_manifest = r#"(module (memory (export "memory") 1)
          (data (i32.const 0) "not-json")
          (func (export "alloc") (param i32) (result i32) (i32.const 100))
          (func (export "manifest") (result i64) (i64.const 8))
          (func (export "on_event") (param i32 i32) (result i64) (i64.const 0)))"#;
        assert!(load_wat("bad-manifest", bad_manifest)
            .err()
            .unwrap()
            .contains("manifest"));
    }
}
