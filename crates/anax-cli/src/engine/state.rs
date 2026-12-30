//! Shared state for the Anax engine daemon.

use anax_core::json::Json;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};

/// Startup configuration of one engine daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    pub workspace: PathBuf,
    pub vram_mib: u32,
    pub reserve_mib: u32,
    pub socket: PathBuf,
    /// Optional TCP listen address (e.g. "127.0.0.1:0" or "0.0.0.0:8080").
    /// When set, the daemon also binds a TCP listener serving the same
    /// line protocol as the Unix socket, enabling cross-machine sync
    /// (idea #20). Default None: Unix socket only.
    pub tcp_listen: Option<String>,
    /// When set, an opened image must carry a valid signature by this key.
    pub trusted_pubkey: Option<[u8; 32]>,
}

impl EngineConfig {
    pub const DEFAULT_VRAM_MIB: u32 = 2048;
    pub const DEFAULT_RESERVE_MIB: u32 = 64;

    /// Default control socket: `$XDG_RUNTIME_DIR/anax/engine.sock`, else
    /// a per-user directory under the system temp dir.
    pub fn default_socket() -> PathBuf {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
                std::env::temp_dir().join(format!("anax-{user}"))
            });
        base.join("anax").join("engine.sock")
    }

    /// Fixed configuration for unit tests.
    #[cfg(test)]
    pub fn for_test(workspace: PathBuf) -> Self {
        EngineConfig {
            workspace,
            vram_mib: 2048,
            reserve_mib: 64,
            socket: PathBuf::from("/tmp/anax-test.sock"),
            tcp_listen: None,
            trusted_pubkey: None,
        }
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
        Event {
            name: name.into(),
            data,
        }
    }
}

/// An engine error with the status code the daemon reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            code,
            message: message.into(),
        }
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
        let mut map = std::collections::BTreeMap::new();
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

/// Runtime state owned by one daemon process. One image, one environment.
pub struct RuntimeState {
    pub image_path: Option<PathBuf>,
    pub store: Option<anax_core::branch::BranchStore>,
    pub active: Active,
    /// Monotonic overlay sequence per branch (branch writes have no base ledger).
    pub branch_seq: std::collections::BTreeMap<String, u64>,
    pub budget: anax_core::budget::VramBudget,
    pub residency: anax_core::residency::ResidencyTable,
    pub env: Option<crate::engine::env::EnvSession>,
    /// Override for the device's free VRAM (tests, or a deployment that knows
    /// better). None means probe the driver at admission time.
    pub device_free_override: Option<u32>,
    /// Measured high-water marks per organ: (peak VRAM MiB, peak RSS KiB).
    /// Admission for an organ uses its recorded VRAM peak.
    pub organ_peaks: std::collections::BTreeMap<String, (u32, u64)>,
    /// In-process KV context, when the `kv` feature is enabled.
    #[cfg(feature = "kv")]
    pub kv: Option<anax_kv::BranchingKv>,
}

impl std::fmt::Debug for RuntimeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeState")
            .field("image_path", &self.image_path)
            .field("image_loaded", &self.store.is_some())
            .field("active", &self.active)
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}

impl RuntimeState {
    pub fn new(config: &EngineConfig) -> Self {
        let budget = anax_core::budget::VramBudget {
            total_mib: config.vram_mib,
            reserve_mib: config.reserve_mib,
        };
        RuntimeState {
            image_path: None,
            store: None,
            active: Active::Base,
            branch_seq: std::collections::BTreeMap::new(),
            budget,
            residency: anax_core::residency::ResidencyTable::new(budget),
            env: None,
            device_free_override: None,
            organ_peaks: Default::default(),
            #[cfg(feature = "kv")]
            kv: None,
        }
    }

    pub fn image_loaded(&self) -> bool {
        self.store.is_some()
    }
}

/// Free VRAM in MiB as the driver reports it, through the platform adapter.
pub fn probe_device_free_mib() -> Option<u32> {
    crate::platform::vram_free_mib()
}

/// Shared daemon internals behind an `Arc`, so background threads (the
/// stream watcher) can own a clone of the daemon and keep working between
/// requests.
pub(crate) struct DaemonInner {
    pub(crate) state: Mutex<RuntimeState>,
    pub(crate) subscribers: Mutex<Vec<Sender<Event>>>,
    pub(crate) stream_watch: Mutex<Option<crate::engine::stream::WatchHandle>>,
    pub(crate) stream_stats: Mutex<crate::engine::stream::WatchStats>,
}

/// The daemon: configuration, shared state and the event subscriber list.
/// Cloning is cheap (an `Arc` bump plus the config); clones share all state.
#[derive(Clone)]
pub struct Daemon {
    pub config: EngineConfig,
    pub(crate) inner: Arc<DaemonInner>,
}

impl Daemon {
    pub fn new(config: EngineConfig) -> Self {
        let state = RuntimeState::new(&config);
        Daemon {
            config,
            inner: Arc::new(DaemonInner {
                state: Mutex::new(state),
                subscribers: Mutex::new(Vec::new()),
                stream_watch: Mutex::new(None),
                stream_stats: Mutex::new(Default::default()),
            }),
        }
    }

    /// Lock the runtime state. A poisoned lock is recovered: a panic in one
    /// request must not take down the whole daemon.
    pub fn state(&self) -> MutexGuard<'_, RuntimeState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Broadcast one event to every connected subscriber. Dead subscribers
    /// are dropped here. With no subscribers (the CLI-only case) this is a no-op.
    pub fn emit(&self, event: Event) {
        let mut subs = self
            .inner
            .subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        subs.retain(|s| s.send(event.clone()).is_ok());
    }

    /// Register one event subscriber.
    pub fn subscribe(&self) -> std::sync::mpsc::Receiver<Event> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.inner
            .subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(tx);
        rx
    }
}
