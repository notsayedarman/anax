//! Engine process lifecycle and the client side of the daemon protocol.

use crate::config;
use crate::engine;
use crate::engine::state::EngineConfig;
use anax_core::json::Json;
use anyhow::{Result, bail};
use owo_colors::OwoColorize;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Merge flags over the persisted config.
pub fn resolve(
    workspace: Option<PathBuf>,
    socket: Option<PathBuf>,
    vram_mib: Option<u32>,
    reserve_mib: Option<u32>,
) -> Result<EngineConfig> {
    let config = config::Config::load();
    let trusted_pubkey = if config.trusted_pubkey.trim().is_empty() {
        None
    } else {
        Some(
            anax_core::image::hash_from_hex(&config.trusted_pubkey).ok_or_else(|| {
                anyhow::anyhow!(
                    "trusted_pubkey must be 64 hex characters: {}",
                    config.trusted_pubkey
                )
            })?,
        )
    };
    let engine = EngineConfig {
        workspace: workspace.unwrap_or(config.workspace),
        socket: socket.unwrap_or(config.socket),
        vram_mib: vram_mib.unwrap_or(config.vram_mib),
        reserve_mib: reserve_mib.unwrap_or(config.reserve_mib),
        trusted_pubkey,
    };
    if engine.reserve_mib >= engine.vram_mib {
        bail!(
            "reserve {} MiB must be smaller than the {} MiB budget",
            engine.reserve_mib,
            engine.vram_mib
        );
    }
    Ok(engine)
}

/// Foreground daemon.
pub fn run(engine: EngineConfig) -> Result<()> {
    engine::run_daemon(engine).map_err(anyhow::Error::msg)
}

fn pid_of(socket: &Path) -> Option<u32> {
    std::fs::read_to_string(engine::pid_path(socket))
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

fn ping(socket: &Path) -> Option<Json> {
    engine::request(socket, "GET", "/api/health", &Json::Null).ok()
}

/// Spawn the daemon detached, then wait until it answers.
pub fn start(engine: EngineConfig) -> Result<()> {
    let socket = engine.socket.clone();
    if !engine.workspace.exists() {
        bail!(
            "workspace {} does not exist; create it or pass --workspace",
            engine.workspace.display()
        );
    }
    if let Some(health) = ping(&socket) {
        if !crate::is_quiet() {
            println!(
                "{} engine already running on {}",
                "ok".green().bold(),
                socket.display()
            );
            println!("{health}");
        }
        return Ok(());
    }
    let log = config::log_path();
    if let Some(parent) = log.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)?;
    let err = out.try_clone()?;
    let child = Command::new(std::env::current_exe()?)
        .arg("engine")
        .arg("run")
        .arg("--workspace")
        .arg(&engine.workspace)
        .arg("--socket")
        .arg(&engine.socket)
        .arg("--vram-mib")
        .arg(engine.vram_mib.to_string())
        .arg("--reserve-mib")
        .arg(engine.reserve_mib.to_string())
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()?;
    let spinner = indicatif::ProgressBar::new_spinner();
    spinner.set_message(format!("starting engine on {}", socket.display()));
    spinner.enable_steady_tick(Duration::from_millis(100));
    for _ in 0..100 {
        if ping(&socket).is_some() {
            spinner.finish_and_clear();
            if !crate::is_quiet() {
                println!(
                    "{} engine started on {} (pid {}, log {})",
                    "ok".green().bold(),
                    socket.display(),
                    child.id(),
                    log.display()
                );
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    spinner.finish_and_clear();
    bail!(
        "engine did not become ready within 10 s; see {}",
        log.display()
    )
}

#[cfg(unix)]
fn terminate(pid: u32) -> std::io::Result<()> {
    Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status()
        .map(|_| ())
}

#[cfg(windows)]
fn terminate(pid: u32) -> std::io::Result<()> {
    Command::new("taskkill")
        .args(["/PID", &pid.to_string()])
        .status()
        .map(|_| ())
}

/// Stop the daemon named by the socket's pid file.
pub fn stop(engine: &EngineConfig) -> Result<()> {
    let socket = &engine.socket;
    let Some(pid) = pid_of(socket) else {
        if ping(socket).is_some() {
            bail!(
                "an engine answers on {} but has no pid file; stop it from its terminal",
                socket.display()
            );
        }
        if !crate::is_quiet() {
            println!("engine is not running");
        }
        return Ok(());
    };
    terminate(pid)?;
    for _ in 0..50 {
        if std::os::unix::net::UnixStream::connect(socket).is_err() {
            let _ = std::fs::remove_file(engine::pid_path(socket));
            let _ = std::fs::remove_file(socket);
            if !crate::is_quiet() {
                println!("{} engine stopped (pid {pid})", "ok".green().bold());
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bail!("engine (pid {pid}) did not stop within 5 s")
}

pub fn restart(engine: EngineConfig) -> Result<()> {
    stop(&engine)?;
    start(engine)
}

pub fn status(engine: &EngineConfig, json: bool) -> Result<()> {
    let health = ping(&engine.socket);
    let pid = pid_of(&engine.socket);
    if json {
        let body = Json::Obj(
            [
                ("running".to_string(), Json::Bool(health.is_some())),
                (
                    "socket".to_string(),
                    Json::Str(engine.socket.display().to_string()),
                ),
                (
                    "pid".to_string(),
                    pid.map(|p| Json::Num(p as f64)).unwrap_or(Json::Null),
                ),
                ("health".to_string(), health.unwrap_or(Json::Null)),
            ]
            .into_iter()
            .collect(),
        );
        println!("{body}");
        return Ok(());
    }
    let mut table = comfy_table::Table::new();
    table.set_header(vec!["field", "value"]);
    table.add_row(vec![
        "engine",
        if health.is_some() {
            "running"
        } else {
            "stopped"
        },
    ]);
    table.add_row(vec!["socket", &engine.socket.display().to_string()]);
    table.add_row(vec![
        "pid",
        &pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into()),
    ]);
    table.add_row(vec!["workspace", &engine.workspace.display().to_string()]);
    if let Some(h) = &health {
        table.add_row(vec![
            "image",
            if h.get("imageLoaded").and_then(Json::as_bool) == Some(true) {
                "loaded"
            } else {
                "none"
            },
        ]);
        table.add_row(vec![
            "env",
            if h.get("envRunning").and_then(Json::as_bool) == Some(true) {
                "running"
            } else {
                "idle"
            },
        ]);
        table.add_row(vec![
            "version",
            h.get("version").and_then(Json::as_str).unwrap_or("-"),
        ]);
    }
    println!("{table}");
    Ok(())
}

pub fn health(engine: &EngineConfig, json: bool) -> Result<()> {
    let health = engine::request(&engine.socket, "GET", "/api/health", &Json::Null)
        .map_err(anyhow::Error::msg)?;
    if json {
        println!("{health}");
    } else {
        for (key, value) in [
            ("version", health.get("version")),
            ("workspace", health.get("workspace")),
            ("imageLoaded", health.get("imageLoaded")),
            ("envRunning", health.get("envRunning")),
            ("socket", health.get("socket")),
        ] {
            println!(
                "{key:<12} {}",
                value.map(|v| v.to_string()).unwrap_or_else(|| "-".into())
            );
        }
    }
    Ok(())
}

/// Tail the engine log, optionally following it.
pub fn logs(follow: bool, lines: Option<usize>) -> Result<()> {
    let path = config::log_path();
    if !path.exists() {
        bail!("no engine log yet at {}", path.display());
    }
    let n = lines.unwrap_or(40);
    let text = std::fs::read_to_string(&path)?;
    let all: Vec<&str> = text.lines().collect();
    for line in all.iter().skip(all.len().saturating_sub(n)) {
        println!("{line}");
    }
    if follow {
        let mut file = std::fs::File::open(&path)?;
        file.seek(SeekFrom::End(0))?;
        let mut reader = BufReader::new(file);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            print!("{line}");
            use std::io::Write;
            std::io::stdout().flush()?;
        }
    }
    Ok(())
}

/// Follow the engine's event stream, one JSON object per line, until Ctrl-C.
pub fn events(engine: &EngineConfig) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    let mut stream = UnixStream::connect(&engine.socket)
        .map_err(|e| anyhow::anyhow!("engine not reachable on {}: {e}", engine.socket.display()))?;
    stream.write_all(b"{\"method\":\"GET\",\"path\":\"/api/events\"}\n")?;
    stream.flush()?;
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        println!("{line}");
    }
    Ok(())
}
