//! A small stand-in for the parts of Tauri that Pocket Sync's backend used.
//!
//! The frontend runs in a normal browser and talks to this process over a
//! localhost HTTP server: commands are `POST /api/invoke/<name>` and events go
//! both ways over a WebSocket at `/api/ws`. The Rust side keeps the familiar
//! `State`, `Emitter`, `Listener` and `Manager` shapes so the existing command
//! code needs only light changes.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::ops::Deref;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::broadcast;

pub use bridge_macros::{command, generate_handler};
pub use serde_json;

pub mod server;

pub mod async_runtime {
    pub use tokio::spawn;
    pub use tokio::task::spawn_blocking;
}

// ---------- errors ----------

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error(e.to_string())
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

// ---------- commands ----------

pub type CmdFuture = Pin<Box<dyn Future<Output = Result<Value, Value>> + Send>>;
pub type CmdFn = fn(Bridge, Value) -> CmdFuture;
pub type Handler = Arc<dyn Fn(&str) -> Option<CmdFn> + Send + Sync>;

#[doc(hidden)]
pub fn __arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, Value> {
    let v = args.get(key).cloned().unwrap_or(Value::Null);
    serde_json::from_value(v)
        .map_err(|e| Value::String(format!("invalid argument `{key}`: {e}")))
}

pub trait IntoCmdResult {
    fn into_cmd_result(self) -> Result<Value, Value>;
}

impl<T: Serialize, E: Serialize> IntoCmdResult for Result<T, E> {
    fn into_cmd_result(self) -> Result<Value, Value> {
        match self {
            Ok(v) => serde_json::to_value(v).map_err(|e| Value::String(e.to_string())),
            Err(e) => Err(serde_json::to_value(e).unwrap_or(Value::String("error".into()))),
        }
    }
}

// ---------- state ----------

/// Borrow of a managed value, mirroring `tauri::State`.
pub struct State<'a, T: Send + Sync + 'static> {
    value: Arc<T>,
    _p: PhantomData<&'a ()>,
}

impl<'a, T: Send + Sync + 'static> State<'a, T> {
    pub fn from_bridge(bridge: &'a Bridge) -> Self {
        bridge.state::<T>()
    }
    pub fn inner(&self) -> &T {
        &self.value
    }
}

impl<T: Send + Sync + 'static> Deref for State<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Send + Sync + 'static> Clone for State<'_, T> {
    fn clone(&self) -> Self {
        State { value: self.value.clone(), _p: PhantomData }
    }
}

// ---------- events ----------

pub type EventId = u32;

pub struct Event {
    id: EventId,
    payload: String,
}

impl Event {
    pub fn payload(&self) -> &str {
        &self.payload
    }
    pub fn id(&self) -> EventId {
        self.id
    }
}

type ListenerFn = Arc<dyn Fn(Event) + Send + Sync>;

struct ListenerEntry {
    id: EventId,
    once: bool,
    f: ListenerFn,
}

// ---------- the bridge ----------

struct Inner {
    states: RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
    listeners: Mutex<HashMap<String, Vec<ListenerEntry>>>,
    next_id: AtomicU32,
    to_clients: broadcast::Sender<String>,
    data_dir: PathBuf,
}

/// Stands in for Tauri's `AppHandle`, `Window` and `WebviewWindow`.
#[derive(Clone)]
pub struct Bridge(Arc<Inner>);

pub type AppHandle = Bridge;
pub type Window = Bridge;
pub type WebviewWindow = Bridge;

impl Bridge {
    pub fn new(data_dir: PathBuf) -> Self {
        let (tx, _) = broadcast::channel(4096);
        Bridge(Arc::new(Inner {
            states: RwLock::new(HashMap::new()),
            listeners: Mutex::new(HashMap::new()),
            next_id: AtomicU32::new(1),
            to_clients: tx,
            data_dir,
        }))
    }

    pub fn data_dir(&self) -> PathBuf {
        self.0.data_dir.clone()
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<String> {
        self.0.to_clients.subscribe()
    }

    /// Deliver an event that arrived from the browser to Rust listeners.
    pub fn dispatch(&self, event: &str, payload: String) {
        let to_call: Vec<(EventId, ListenerFn)> = {
            let mut map = self.0.listeners.lock().unwrap();
            let Some(list) = map.get_mut(event) else { return };
            let calls = list.iter().map(|l| (l.id, l.f.clone())).collect();
            list.retain(|l| !l.once);
            calls
        };
        for (id, f) in to_call {
            f(Event { id, payload: payload.clone() });
        }
    }

    fn add_listener(&self, event: String, once: bool, f: ListenerFn) -> EventId {
        let id = self.0.next_id.fetch_add(1, Ordering::Relaxed);
        self.0
            .listeners
            .lock()
            .unwrap()
            .entry(event)
            .or_default()
            .push(ListenerEntry { id, once, f });
        id
    }
}

pub trait Emitter {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<(), Error>;
}

impl Emitter for Bridge {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<(), Error> {
        let msg = serde_json::json!({ "event": event, "payload": payload });
        // No connected browser is not an error: the event is simply dropped.
        let _ = self.0.to_clients.send(msg.to_string());
        Ok(())
    }
}

pub trait Listener {
    fn listen<F: Fn(Event) + Send + Sync + 'static>(&self, event: impl Into<String>, f: F) -> EventId;
    fn once<F: FnOnce(Event) + Send + 'static>(&self, event: impl Into<String>, f: F) -> EventId;
    fn unlisten(&self, id: EventId);
}

impl Listener for Bridge {
    fn listen<F: Fn(Event) + Send + Sync + 'static>(&self, event: impl Into<String>, f: F) -> EventId {
        self.add_listener(event.into(), false, Arc::new(f))
    }

    fn once<F: FnOnce(Event) + Send + 'static>(&self, event: impl Into<String>, f: F) -> EventId {
        let cell = Mutex::new(Some(f));
        self.add_listener(
            event.into(),
            true,
            Arc::new(move |e| {
                if let Some(f) = cell.lock().unwrap().take() {
                    f(e)
                }
            }),
        )
    }

    fn unlisten(&self, id: EventId) {
        let mut map = self.0.listeners.lock().unwrap();
        for list in map.values_mut() {
            list.retain(|l| l.id != id);
        }
    }
}

pub struct PathResolver(PathBuf);

impl PathResolver {
    fn sub(&self, name: &str) -> Result<PathBuf, Error> {
        let p = self.0.join(name);
        std::fs::create_dir_all(&p)?;
        Ok(p)
    }
    pub fn app_cache_dir(&self) -> Result<PathBuf, Error> {
        self.sub("cache")
    }
    pub fn app_local_data_dir(&self) -> Result<PathBuf, Error> {
        self.sub("settings")
    }
    pub fn app_data_dir(&self) -> Result<PathBuf, Error> {
        self.sub("settings")
    }
    pub fn app_log_dir(&self) -> Result<PathBuf, Error> {
        self.sub("logs")
    }
}

pub trait Manager {
    fn state<T: Send + Sync + 'static>(&self) -> State<'_, T>;
    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>>;
    fn manage<T: Send + Sync + 'static>(&self, value: T) -> bool;
    fn path(&self) -> PathResolver;
    fn get_webview_window(&self, label: &str) -> Option<Bridge>;
}

impl Manager for Bridge {
    fn state<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        self.try_state::<T>().unwrap_or_else(|| {
            panic!("state not managed: {}", std::any::type_name::<T>())
        })
    }

    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>> {
        let map = self.0.states.read().unwrap();
        let any = map.get(&TypeId::of::<T>())?.clone();
        let value = any.downcast::<T>().ok()?;
        Some(State { value, _p: PhantomData })
    }

    fn manage<T: Send + Sync + 'static>(&self, value: T) -> bool {
        let mut map = self.0.states.write().unwrap();
        if map.contains_key(&TypeId::of::<T>()) {
            return false;
        }
        map.insert(TypeId::of::<T>(), Arc::new(value));
        true
    }

    fn path(&self) -> PathResolver {
        PathResolver(self.0.data_dir.clone())
    }

    fn get_webview_window(&self, _label: &str) -> Option<Bridge> {
        Some(self.clone())
    }
}
