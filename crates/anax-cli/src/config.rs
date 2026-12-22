//! User configuration and standard paths for the Anax CLI.
//!
//! One JSON file at `$XDG_CONFIG_HOME/anax/config.json` holds the
//! defaults every command starts from; flags override it per invocation.
//! The file is written atomically (temp file, then rename).

use std::path::{Path, PathBuf};
use anax_core::json::Json;
use crate::engine::state::EngineConfig;

/// User home, from the environment (no platform database).
pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("anax")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// Config location before the Anax rename: read-only fallback.
fn legacy_config_path() -> PathBuf {
    config_dir().with_file_name("xenarchy").join("config.json")
}

pub fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/state"))
        .join("anax")
}

pub fn log_path() -> PathBuf {
    state_dir().join("engine.log")
}

/// Agent sessions and other durable application data.
pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("anax")
}

/// Expand a leading `~` against the home directory.
pub fn expand(raw: &str) -> PathBuf {
    if raw == "~" {
        home()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(raw)
    }
}

/// Persisted CLI defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub workspace: PathBuf,
    pub socket: PathBuf,
    pub vram_mib: u32,
    pub reserve_mib: u32,
    pub model_dir: PathBuf,
    pub agent_base_url: String,
    pub agent_model: String,
    pub agent_api_key_env: String,
    /// Hex Ed25519 public key an opened image must be signed by.
    pub trusted_pubkey: String,
}

impl Default for Config {
    fn default() -> Self {
        let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Config {
            model_dir: workspace.join("models"),
            workspace,
            socket: EngineConfig::default_socket(),
            vram_mib: detected_vram_mib().unwrap_or(EngineConfig::DEFAULT_VRAM_MIB),
            reserve_mib: EngineConfig::DEFAULT_RESERVE_MIB,
            agent_base_url: "http://127.0.0.1:8081/v1".into(),
            agent_model: "granite-4.0-h-1b".into(),
            agent_api_key_env: "MOSAIC_API_KEY".into(),
            trusted_pubkey: String::new(),
        }
    }
}

/// Total VRAM the driver reports, if a GPU is present. The budget starts from
/// the real device total, not a constant.
fn detected_vram_mib() -> Option<u32> {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .parse()
        .ok()
}

const KEYS: [&str; 9] = [
    "workspace",
    "socket",
    "vram_mib",
    "reserve_mib",
    "model_dir",
    "agent_base_url",
    "agent_model",
    "agent_api_key_env",
    "trusted_pubkey",
];

impl Config {
    pub fn keys() -> &'static [&'static str] {
        &KEYS
    }

    /// Read the config file over the defaults. Bad entries are ignored, not fatal.
    /// A config from before the Anax rename is read when the new path is absent.
    pub fn load() -> Config {
        let mut config = Config::default();
        let text = std::fs::read_to_string(config_path())
            .or_else(|_| std::fs::read_to_string(legacy_config_path()))
            .unwrap_or_default();
        if let Ok(Json::Obj(map)) = Json::parse(&text) {
            for (key, value) in map {
                let raw = match &value {
                    Json::Str(s) => s.clone(),
                    Json::Num(n) => n.to_string(),
                    _ => continue,
                };
                let _ = config.set(&key, &raw);
            }
        }
        config
    }

    pub fn to_json(&self) -> Json {
        Json::Obj(
            [
                ("workspace", self.workspace.display().to_string()),
                ("socket", self.socket.display().to_string()),
                ("vram_mib", self.vram_mib.to_string()),
                ("reserve_mib", self.reserve_mib.to_string()),
                ("model_dir", self.model_dir.display().to_string()),
                ("agent_base_url", self.agent_base_url.clone()),
                ("agent_model", self.agent_model.clone()),
                ("agent_api_key_env", self.agent_api_key_env.clone()),
                ("trusted_pubkey", self.trusted_pubkey.clone()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), Json::Str(v)))
            .collect(),
        )
    }

    pub fn get(&self, key: &str) -> Option<String> {
        match key {
            "workspace" => Some(self.workspace.display().to_string()),
            "socket" => Some(self.socket.display().to_string()),
            "vram_mib" => Some(self.vram_mib.to_string()),
            "reserve_mib" => Some(self.reserve_mib.to_string()),
            "model_dir" => Some(self.model_dir.display().to_string()),
            "agent_base_url" => Some(self.agent_base_url.clone()),
            "agent_model" => Some(self.agent_model.clone()),
            "agent_api_key_env" => Some(self.agent_api_key_env.clone()),
            "trusted_pubkey" => Some(self.trusted_pubkey.clone()),
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "workspace" => self.workspace = expand(value),
            "socket" => self.socket = expand(value),
            "vram_mib" => self.vram_mib = value.parse().map_err(|_| "vram_mib must be a number")?,
            "reserve_mib" => {
                self.reserve_mib = value.parse().map_err(|_| "reserve_mib must be a number")?
            }
            "model_dir" => self.model_dir = expand(value),
            "agent_base_url" => self.agent_base_url = value.to_string(),
            "agent_model" => self.agent_model = value.to_string(),
            "agent_api_key_env" => self.agent_api_key_env = value.to_string(),
            "trusted_pubkey" => self.trusted_pubkey = value.to_string(),
            other => return Err(format!("unknown key {other}; known: {}", KEYS.join(", "))),
        }
        Ok(())
    }

    /// Write the config atomically.
    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path();
        save_json_atomic(&path, &self.to_json())
    }

    pub fn engine(&self) -> EngineConfig {
        EngineConfig {
            workspace: self.workspace.clone(),
            vram_mib: self.vram_mib,
            reserve_mib: self.reserve_mib,
            socket: self.socket.clone(),
            // Lenient here; `commands::engine::resolve` rejects a malformed key.
            trusted_pubkey: anax_core::image::hash_from_hex(&self.trusted_pubkey),
        }
    }
}

/// Write one JSON value atomically: temp file next to the target, then rename.
pub fn save_json_atomic(path: &Path, value: &Json) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, format!("{value}\n"))?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_roundtrip_and_unknown_key() {
        let mut c = Config::default();
        c.set("workspace", "/tmp/ws").unwrap();
        assert_eq!(c.get("workspace"), Some("/tmp/ws".into()));
        c.set("vram_mib", "1024").unwrap();
        assert_eq!(c.vram_mib, 1024);
        assert!(c.set("nope", "1").is_err());
        assert_eq!(c.get("nope"), None);
        assert_eq!(c.engine().workspace, PathBuf::from("/tmp/ws"));
    }

    #[test]
    fn json_roundtrips_every_key() {
        let mut c = Config::default();
        for key in Config::keys() {
            c.set(key, &c.get(key).unwrap()).unwrap();
        }
        let parsed = Json::parse(&c.to_json().to_string()).unwrap();
        for key in Config::keys() {
            assert!(parsed.get(key).is_some(), "missing {key}");
        }
    }
}
