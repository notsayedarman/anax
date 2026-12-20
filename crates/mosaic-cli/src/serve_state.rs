//! Shared state for the `mosaic-cli serve` runtime API.

use mosaic_core::json::Json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, MutexGuard};

/// Startup configuration of one runtime server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServeConfig {
    pub host: String,
    pub port: u16,
    pub workspace: PathBuf,
    pub vram_mib: u32,
    pub reserve_mib: u32,
}

impl ServeConfig {
    pub const DEFAULT_PORT: u16 = 8644;
    pub const DEFAULT_VRAM_MIB: u32 = 2048;

    /// Parse `serve [--port N] [--workspace DIR] [--vram-mib N] [--reserve-mib N]`.
    pub fn parse(args: &[String]) -> Result<ServeConfig, String> {
        let mut config = ServeConfig {
            host: "127.0.0.1".into(),
            port: Self::DEFAULT_PORT,
            workspace: std::env::current_dir()
                .map_err(|e| format!("current directory: {e}"))?,
            vram_mib: probe_vram_mib().unwrap_or(Self::DEFAULT_VRAM_MIB),
            reserve_mib: 64,
        };
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let mut value = || {
                it.next()
                    .cloned()
                    .ok_or_else(|| format!("{arg} needs a value"))
            };
            match arg.as_str() {
                "--port" => {
                    config.port = value()?
                        .parse()
                        .map_err(|_| "--port must be a number".to_string())?
                }
                "--workspace" => config.workspace = PathBuf::from(value()?),
                "--vram-mib" => {
                    config.vram_mib = value()?
                        .parse()
                        .map_err(|_| "--vram-mib must be a number".to_string())?
                }
                "--reserve-mib" => {
                    config.reserve_mib = value()?
                        .parse()
                        .map_err(|_| "--reserve-mib must be a number".to_string())?
                }
                other => return Err(format!("unknown argument: {other}")),
            }
        }
        if config.reserve_mib >= config.vram_mib {
            return Err(format!(
                "reserve {} MiB must be smaller than the {} MiB budget",
                config.reserve_mib, config.vram_mib
            ));
        }
        Ok(config)
    }
}

/// One server-sent event.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub data: Json,
}

impl Event {
    pub fn new(name: impl Into<String>, data: Json) -> Self {
        Event { name: name.into(), data }
    }

    /// SSE wire form: `event:` line, one `data:` line, blank line.
    pub fn to_sse(&self) -> String {
        format!("event: {}\ndata: {}\n\n", self.name, self.data)
    }
}

/// An API error with its HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        ApiError { status, code, message: message.into() }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(400, "bad_request", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, "not_found", message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(409, "conflict", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(500, "internal", message)
    }

    /// JSON error body.
    pub fn body(&self) -> Json {
        let mut map = BTreeMap::new();
        map.insert("ok".into(), Json::Bool(false));
        map.insert("code".into(), Json::Str(self.code.into()));
        map.insert("message".into(), Json::Str(self.message.clone()));
        Json::Obj(map)
    }
}

/// Which memory state reads and writes target.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Active {
    #[default]
    Base,
    Branch(String),
}

/// Runtime state owned by one server process. One image, one environment.
pub struct State {
    pub image_path: Option<PathBuf>,
    pub store: Option<mosaic_core::branch::BranchStore>,
    pub active: Active,
    /// Monotonic overlay sequence per branch (branch writes have no base ledger).
    pub branch_seq: BTreeMap<String, u64>,
    pub budget: mosaic_core::budget::VramBudget,
    pub residency: mosaic_core::residency::ResidencyTable,
    pub env: Option<crate::serve_env::EnvSession>,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("image_path", &self.image_path)
            .field("image_loaded", &self.store.is_some())
            .field("active", &self.active)
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}

impl State {
    pub fn new(config: &ServeConfig) -> Self {
        let budget = mosaic_core::budget::VramBudget {
            total_mib: config.vram_mib,
            reserve_mib: config.reserve_mib,
        };
        State {
            image_path: None,
            store: None,
            active: Active::Base,
            branch_seq: BTreeMap::new(),
            budget,
            residency: mosaic_core::residency::ResidencyTable::new(budget),
            env: None,
        }
    }

    pub fn image_loaded(&self) -> bool {
        self.store.is_some()
    }
}

/// The server: configuration, shared state and the SSE subscriber list.
pub struct App {
    pub config: ServeConfig,
    state: Mutex<State>,
    subscribers: Mutex<Vec<Sender<Event>>>,
}

impl App {
    pub fn new(config: ServeConfig) -> Self {
        let state = State::new(&config);
        App {
            config,
            state: Mutex::new(state),
            subscribers: Mutex::new(Vec::new()),
        }
    }

    /// Lock the runtime state. A poisoned lock is recovered: a panic in one
    /// request must not take down the whole server.
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Broadcast one event to every connected SSE client. Dead subscribers
    /// are dropped here.
    pub fn emit(&self, event: Event) {
        let mut subs = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        subs.retain(|s| s.send(event.clone()).is_ok());
    }

    /// Register one SSE client.
    pub fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(tx);
        rx
    }

    /// Number of connected SSE clients (test and diagnostics helper).
    #[cfg(test)]
    pub fn subscriber_count(&self) -> usize {
        self.subscribers.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

/// Total VRAM reported by `nvidia-smi`, if a GPU is present. Same probe as
/// `doctor`; the budget is refused, never guessed, when this returns None.
fn probe_vram_mib() -> Option<u32> {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).lines().next()?.trim().parse().ok()
}
