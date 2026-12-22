//! The Anax engine daemon: a local, single-user control server over a
//! Unix domain socket. The CLI is its only client. There is no browser
//! surface and no HTTP. One process owns one active Mind Image and at most one
//! environment session.
//!
//! Protocol: one JSON object per line.
//!
//! ```text
//! request   {"method":"GET"|"POST","path":"/api/...","body":<json>}
//! response  {"status":<u16>,"body":<json>}
//! ```
//!
//! The socket is created with mode 0600, so filesystem permissions replace
//! the host/origin checks a loopback web server needed.

pub mod branch;
pub mod env;
pub mod image;
#[cfg(feature = "kv")]
pub mod kv;
pub mod methods;
pub mod sense;
pub mod state;

use crate::engine::state::{ApiError, Daemon, EngineConfig};
use anax_core::json::Json;
use std::collections::BTreeMap;
#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::time::Duration;

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn ok_json(value: Json) -> Json {
    let mut map = BTreeMap::new();
    map.insert("ok".to_string(), Json::Bool(true));
    if let Json::Obj(fields) = value {
        map.extend(fields);
    } else {
        map.insert("result".to_string(), value);
    }
    Json::Obj(map)
}

fn health(app: &Daemon) -> Json {
    let state = app.state();
    obj(vec![
        ("version", Json::Str(env!("CARGO_PKG_VERSION").into())),
        (
            "workspace",
            Json::Str(app.config.workspace.display().to_string()),
        ),
        ("imageLoaded", Json::Bool(state.image_loaded())),
        ("envRunning", Json::Bool(state.env.is_some())),
        ("socket", Json::Str(app.config.socket.display().to_string())),
    ])
}

/// Route one request. Mirrors the former HTTP route table without transport.
pub fn dispatch(app: &Daemon, method: &str, path: &str, body: &Json) -> Result<Json, ApiError> {
    match (method, path) {
        ("GET", "/api/health") => Ok(ok_json(health(app))),
        ("GET", "/api/state") => Ok(ok_json(image::state_json(app))),
        ("GET", "/api/image") => image::image_json(app).map(ok_json),
        ("GET", "/api/methods") => image::methods_json(app).map(ok_json),
        ("GET", "/api/ledger") => image::ledger(app).map(ok_json),
        ("POST", "/api/image/open") => image::open(app, body).map(ok_json),
        ("POST", "/api/image/create") => image::create(app, body).map(ok_json),
        ("POST", "/api/image/save") => image::save(app).map(ok_json),
        ("POST", "/api/image/verify") => image::verify(app).map(ok_json),
        ("POST", "/api/assimilate") => methods::assimilate(app, body).map(ok_json),
        ("POST", "/api/assimilate-text") => methods::assimilate_text_cmd(app, body).map(ok_json),
        ("POST", "/api/ask") => methods::ask(app, body).map(ok_json),
        ("POST", "/api/apply-text") => methods::apply_text(app, body).map(ok_json),
        ("POST", "/api/ablate") => methods::ablate(app, body).map(ok_json),
        ("POST", "/api/draw") => methods::draw(app, body).map(ok_json),
        ("POST", "/api/env/open") => env::open(app, body).map(ok_json),
        ("POST", "/api/env/step") => env::step(app, body).map(ok_json),
        ("POST", "/api/env/close") => env::close(app).map(ok_json),
        ("POST", "/api/env/map-image") => env::map_image(app, body).map(ok_json),
        ("GET", "/api/branch") => branch::branch_json(app).map(ok_json),
        ("POST", "/api/branch") => branch::branch_op(app, body).map(ok_json),
        ("GET", "/api/resource") => branch::resource_json(app).map(ok_json),
        ("POST", "/api/resource/admit") => branch::admit(app, body).map(ok_json),
        ("POST", "/api/resource/release") => branch::release(app, body).map(ok_json),
        ("POST", "/api/sense") => sense::sense(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("GET", "/api/kv") => kv::show(app).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/open") => kv::open(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/fork") => kv::fork(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/decode") => kv::decode(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/snapshot") => kv::snapshot(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/rollback") => kv::rollback(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/evict") => kv::evict(app, body).map(ok_json),
        #[cfg(feature = "kv")]
        ("POST", "/api/kv/close") => kv::close(app).map(ok_json),
        (_, path) if path.starts_with("/api/") => {
            Err(ApiError::not_found(format!("unknown endpoint {path}")))
        }
        (_, path) => Err(ApiError::not_found(format!("unknown endpoint {path}"))),
    }
}

/// Serve one client connection: read request lines until EOF, answer each.
#[cfg(unix)]
pub fn handle_conn(app: &Daemon, mut stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let read_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut reader = BufReader::new(read_stream);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return,
            Ok(_) => {}
            Err(_) => return,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match Json::parse(trimmed) {
            Ok(request) => {
                let method = request
                    .get("method")
                    .and_then(Json::as_str)
                    .unwrap_or("GET");
                let path = request.get("path").and_then(Json::as_str).unwrap_or("/");
                let body = request.get("body").cloned().unwrap_or(Json::Null);
                if method == "GET" && path == "/api/events" {
                    stream_events(app, stream);
                    return;
                }
                match dispatch(app, method, path, &body) {
                    Ok(body) => obj(vec![("status", Json::Num(200.0)), ("body", body)]),
                    Err(e) => obj(vec![
                        ("status", Json::Num(e.status as f64)),
                        ("body", e.body()),
                    ]),
                }
            }
            Err(e) => {
                let err = ApiError::bad_request(e.to_string());
                obj(vec![
                    ("status", Json::Num(err.status as f64)),
                    ("body", err.body()),
                ])
            }
        };
        if writeln!(stream, "{response}").is_err() {
            return;
        }
        let _ = stream.flush();
    }
}

/// Stream engine events as JSON lines until the client goes away.
#[cfg(unix)]
fn stream_events(app: &Daemon, mut stream: UnixStream) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let events = app.subscribe();
    loop {
        match events.recv_timeout(Duration::from_secs(15)) {
            Ok(event) => {
                let line = obj(vec![("event", Json::Str(event.name)), ("data", event.data)]);
                if writeln!(stream, "{line}").is_err() || stream.flush().is_err() {
                    return;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if writeln!(
                    stream,
                    "{}",
                    obj(vec![
                        ("event", Json::Str("ping".into())),
                        ("data", Json::Null)
                    ])
                )
                .is_err()
                    || stream.flush().is_err()
                {
                    return;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Run the engine daemon in the foreground until killed.
/// The engine daemon needs a Unix domain socket. Elsewhere the CLI still runs
/// every stateless command; daemon-backed ones report this instead.
#[cfg(not(unix))]
pub fn run_daemon(_config: EngineConfig) -> Result<(), String> {
    Err("the engine daemon needs a Unix socket; this platform runs the stateless CLI only".into())
}

#[cfg(not(unix))]
pub fn request(_socket: &Path, _method: &str, _path: &str, _body: &Json) -> Result<Json, String> {
    Err("the engine daemon needs a Unix socket; this platform runs the stateless CLI only".into())
}

#[cfg(unix)]
pub fn run_daemon(config: EngineConfig) -> Result<(), String> {
    let socket = config.socket.clone();
    if let Some(parent) = socket.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
    }
    if socket.exists() {
        match UnixStream::connect(&socket) {
            Ok(_) => {
                return Err(format!(
                    "an engine is already listening on {}",
                    socket.display()
                ));
            }
            Err(_) => {
                // Stale socket from a killed daemon: safe to replace.
                let _ = std::fs::remove_file(&socket);
            }
        }
    }
    let listener =
        UnixListener::bind(&socket).map_err(|e| format!("bind {}: {e}", socket.display()))?;
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("chmod {}: {e}", socket.display()))?;
    let pid_path = pid_path(&socket);
    std::fs::write(&pid_path, std::process::id().to_string())
        .map_err(|e| format!("write {}: {e}", pid_path.display()))?;

    let app = Arc::new(Daemon::new(config));
    println!("anax engine on {}", socket.display());
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let app = app.clone();
        std::thread::spawn(move || handle_conn(&app, stream));
    }
    Ok(())
}

/// Subscribe to the engine's event stream and return its line reader.
/// On platforms without a Unix socket there is nothing to subscribe to.
#[cfg(unix)]
pub fn subscribe_events(socket: &Path) -> std::io::Result<impl BufRead> {
    use std::io::Write as _;
    let mut stream = UnixStream::connect(socket)?;
    stream.write_all(b"{\"method\":\"GET\",\"path\":\"/api/events\"}\n")?;
    stream.flush()?;
    Ok(BufReader::new(stream))
}

#[cfg(not(unix))]
pub fn subscribe_events(_socket: &Path) -> std::io::Result<std::io::Cursor<Vec<u8>>> {
    Ok(std::io::Cursor::new(Vec::new()))
}

/// Pid file next to the socket.
pub fn pid_path(socket: &Path) -> std::path::PathBuf {
    socket.with_file_name("engine.pid")
}

/// One request to a running daemon. Returns the response body, or the
/// engine's error message.
#[cfg(unix)]
pub fn request(socket: &Path, method: &str, path: &str, body: &Json) -> Result<Json, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| format!("engine not reachable on {}: {e}", socket.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let request = obj(vec![
        ("method", Json::Str(method.into())),
        ("path", Json::Str(path.into())),
        ("body", body.clone()),
    ]);
    writeln!(stream, "{request}").map_err(|e| format!("send: {e}"))?;
    stream.flush().map_err(|e| format!("send: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("receive: {e}"))?;
    if line.trim().is_empty() {
        return Err("engine closed the connection without a reply".into());
    }
    let response = Json::parse(line.trim()).map_err(|e| format!("bad reply: {e}"))?;
    let status = response
        .get("status")
        .and_then(Json::as_f64)
        .unwrap_or(500.0);
    let body = response.get("body").cloned().unwrap_or(Json::Null);
    if status >= 400.0 {
        let message = body
            .get("message")
            .and_then(Json::as_str)
            .unwrap_or("engine error")
            .to_string();
        return Err(format!("{message} (status {status:.0})"));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn app() -> Daemon {
        let dir = std::env::temp_dir().join(format!("anax-daemon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Daemon::new(EngineConfig::for_test(dir))
    }

    #[test]
    fn health_round_trips_through_dispatch() {
        let app = app();
        let body = dispatch(&app, "GET", "/api/health", &Json::Null).unwrap();
        assert_eq!(body.get("ok").and_then(Json::as_bool), Some(true));
        assert!(body.get("version").and_then(Json::as_str).is_some());
        assert_eq!(body.get("imageLoaded").and_then(Json::as_bool), Some(false));
    }

    #[test]
    fn unknown_endpoint_is_404_and_branch_needs_an_image() {
        let app = app();
        let err = dispatch(&app, "GET", "/api/nope", &Json::Null).unwrap_err();
        assert_eq!(err.status, 404);
        let body = Json::parse(r#"{"op":"fork","id":"a"}"#).unwrap();
        let err = dispatch(&app, "POST", "/api/branch", &body).unwrap_err();
        assert_eq!(err.status, 409, "no image is open in a fresh daemon");
    }

    #[test]
    fn socket_line_protocol_answers_one_request() {
        let app = Arc::new(app());
        let (server, mut client) = UnixStream::pair().unwrap();
        let a = app.clone();
        let t = std::thread::spawn(move || handle_conn(&a, server));
        client
            .write_all(b"{\"method\":\"GET\",\"path\":\"/api/health\"}\n")
            .unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).unwrap();
        t.join().unwrap();
        let parsed = Json::parse(reply.trim()).unwrap();
        assert_eq!(parsed.get("status").and_then(Json::as_f64), Some(200.0));
        assert_eq!(
            parsed
                .get("body")
                .and_then(|b| b.get("ok"))
                .and_then(Json::as_bool),
            Some(true)
        );
    }
}
