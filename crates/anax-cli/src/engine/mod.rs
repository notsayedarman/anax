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
pub mod debate;
pub mod env;
pub mod image;
#[cfg(feature = "kv")]
pub mod kv;
pub mod methods;
pub mod native;
pub mod sense;
pub mod state;
pub mod stream;
pub mod sync;

use crate::engine::state::{ApiError, Daemon, EngineConfig};
use anax_core::json::Json;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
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
        (
            "tcp",
            Json::Str(
                app.config
                    .tcp_listen
                    .as_deref()
                    .unwrap_or("")
                    .to_string(),
            ),
        ),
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
        ("POST", "/api/method/rollback") => methods::method_rollback(app, body).map(ok_json),
        ("POST", "/api/method/prune") => methods::method_prune(app, body).map(ok_json),
        ("POST", "/api/method/chamber/add") => methods::chamber_add_cmd(app, body).map(ok_json),
        ("POST", "/api/method/chamber") => methods::chamber_view(app, body).map(ok_json),
        ("POST", "/api/method/learn-online") => methods::learn_online_cmd(app, body).map(ok_json),
        ("POST", "/api/method/curiosity") => methods::curiosity_cmd(app, body).map(ok_json),
        ("POST", "/api/method/disagreement") => methods::disagreement_cmd(app, body).map(ok_json),
        ("POST", "/api/method/provenance") => methods::provenance_cmd(app, body).map(ok_json),
        ("POST", "/api/method/self-mod-check") => methods::self_mod_check_cmd(app, body).map(ok_json),
        ("POST", "/api/method/status") => methods::status_cmd(app, body).map(ok_json),
        ("POST", "/api/method/plan-induction") => methods::plan_induction_cmd(app, body).map(ok_json),
        ("POST", "/api/method/learn-stream") => methods::learn_stream_cmd(app, body).map(ok_json),
        ("POST", "/api/method/self-edit-check") => methods::self_edit_check_cmd(app, body).map(ok_json),
        ("POST", "/api/method/stream-watch/start") => stream::stream_watch_start_cmd(app, body).map(ok_json),
        ("POST", "/api/method/stream-watch/stop") => stream::stream_watch_stop_cmd(app, body).map(ok_json),
        ("POST", "/api/method/stream-watch/status") => stream::stream_watch_status_cmd(app, body).map(ok_json),
        ("POST", "/api/method/run-native") => native::run_native_cmd(app, body).map(ok_json),
        ("POST", "/api/sync/pull") => sync::sync_pull_cmd(app, body).map(ok_json),
        ("POST", "/api/method/ground-induce") => methods::ground_induce_cmd(app, body).map(ok_json),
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
/// Generic over the stream so the Unix socket and the TCP fallback share
/// exactly one protocol implementation.
fn serve_connection<S: Read + Write>(app: &Daemon, mut stream: S) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let line = loop {
            if let Some(pos) = buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buffer.drain(..=pos).collect();
                break String::from_utf8_lossy(&line).trim().to_string();
            }
            match stream.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                Err(_) => return,
            }
        };
        if line.is_empty() {
            continue;
        }
        let response = match Json::parse(&line) {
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

/// Unix transport: a Unix domain socket.
#[cfg(unix)]
pub fn handle_conn(app: &Daemon, stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    serve_connection(app, stream)
}

/// Stream engine events as JSON lines until the client goes away.
fn stream_events<S: Write>(app: &Daemon, mut stream: S) {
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

/// On platforms without Unix sockets, the configured path is a text file
/// holding the loopback address of the daemon (`127.0.0.1:PORT`).
#[cfg(not(unix))]
fn tcp_addr(socket: &Path) -> Result<String, String> {
    std::fs::read_to_string(socket)
        .map(|s| s.trim().to_string())
        .map_err(|e| format!("engine not reachable on {}: {e}", socket.display()))
}

/// Start the stream watcher when `ANAX_STREAM_PATH` names a workspace
/// JSONL file (idea #7 continuous operation). Operator-opt-in; failures are
/// reported on stderr and never block daemon startup.
fn maybe_autowatch(app: &Daemon) {
    if let Ok(rel) = std::env::var("ANAX_STREAM_PATH") {
        match app.stream_watch_start(&rel, 7) {
            Ok(s) => eprintln!(
                "stream watcher on {} (offset {})",
                s.path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| rel.clone()),
                s.offset
            ),
            Err(e) => eprintln!("stream watcher not started: {}", e.message),
        }
    }
}

/// Run the engine daemon in the foreground until killed (TCP loopback).
#[cfg(not(unix))]
pub fn run_daemon(config: EngineConfig) -> Result<(), String> {
    use std::net::TcpListener;
    let socket = config.socket.clone();
    if let Some(parent) = socket.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    if socket.exists() {
        let running = std::fs::read_to_string(&socket)
            .ok()
            .map(|addr| std::net::TcpStream::connect(addr.trim()).is_ok())
            .unwrap_or(false);
        if running {
            return Err(format!(
                "an engine is already listening on {}",
                socket.display()
            ));
        }
        let _ = std::fs::remove_file(&socket);
    }
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("bind loopback: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    std::fs::write(&socket, addr.to_string())
        .map_err(|e| format!("write {}: {e}", socket.display()))?;
    let pid = pid_path(&socket);
    std::fs::write(&pid, std::process::id().to_string())
        .map_err(|e| format!("write {}: {e}", pid.display()))?;
    let app = Arc::new(Daemon::new(config));
    maybe_autowatch(&app);
    println!("anax engine on {} (tcp {addr})", socket.display());
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let app = app.clone();
        std::thread::spawn(move || serve_connection(&app, stream));
    }
    Ok(())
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
    maybe_autowatch(&app);
    println!("anax engine on {}", socket.display());

    // Optional TCP listener for cross-machine sync (idea #20). Serves the
    // same line protocol as the Unix socket on a separate thread.
    if let Some(addr) = &app.config.tcp_listen {
        let app_tcp = app.clone();
        let addr_clone = addr.clone();
        std::thread::spawn(move || {
            use std::net::TcpListener;
            let Ok(listener) = TcpListener::bind(&addr_clone) else {
                eprintln!("tcp listener bind failed for {addr_clone}");
                return;
            };
            let actual = listener.local_addr().unwrap().to_string();
            eprintln!("anax engine tcp listener on {actual}");
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let app = app_tcp.clone();
                std::thread::spawn(move || serve_connection(&app, stream));
            }
        });
    }

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let app = app.clone();
        std::thread::spawn(move || handle_conn(&app, stream));
    }
    Ok(())
}

/// Subscribe to the engine's event stream and hand each line to `on_line`.
/// Returning false from the callback stops the subscription.
#[cfg(unix)]
pub fn subscribe_events(
    socket: &Path,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut stream = UnixStream::connect(socket)?;
    stream.write_all(b"{\"method\":\"GET\",\"path\":\"/api/events\"}\n")?;
    stream.flush()?;
    for line in BufReader::new(stream).lines() {
        if !on_line(&line?) {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn subscribe_events(
    socket: &Path,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> std::io::Result<()> {
    use std::io::Write as _;
    let addr = tcp_addr(socket).map_err(std::io::Error::other)?;
    let mut stream = std::net::TcpStream::connect(addr.trim())?;
    stream.write_all(b"{\"method\":\"GET\",\"path\":\"/api/events\"}\n")?;
    stream.flush()?;
    for line in BufReader::new(stream).lines() {
        if !on_line(&line?) {
            return Ok(());
        }
    }
    Ok(())
}

/// Pid file next to the socket.
pub fn pid_path(socket: &Path) -> std::path::PathBuf {
    socket.with_file_name("engine.pid")
}

/// The request/response exchange over any stream.
fn request_on<S: Read + Write>(
    mut stream: S,
    method: &str,
    path: &str,
    body: &Json,
) -> Result<Json, String> {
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

/// One request to a running daemon. Returns the response body, or the
/// engine's error message.
#[cfg(unix)]
pub fn request(socket: &Path, method: &str, path: &str, body: &Json) -> Result<Json, String> {
    let stream = UnixStream::connect(socket)
        .map_err(|e| format!("engine not reachable on {}: {e}", socket.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    request_on(stream, method, path, body)
}

#[cfg(not(unix))]
pub fn request(socket: &Path, method: &str, path: &str, body: &Json) -> Result<Json, String> {
    let addr = tcp_addr(socket)?;
    let stream = std::net::TcpStream::connect(addr.trim())
        .map_err(|e| format!("engine not reachable on {}: {e}", socket.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    request_on(stream, method, path, body)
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
    fn tcp_transport_serves_the_same_protocol() {
        use std::io::{BufRead, BufReader, Write};
        let app = Arc::new(app());
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let a = app.clone();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            serve_connection(&a, stream);
        });
        let mut client = std::net::TcpStream::connect(addr).unwrap();
        client
            .write_all(b"{\"method\":\"GET\",\"path\":\"/api/health\"}\n")
            .unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut reply = String::new();
        BufReader::new(client).read_line(&mut reply).unwrap();
        let parsed = Json::parse(reply.trim()).unwrap();
        assert_eq!(parsed.get("status").and_then(Json::as_f64), Some(200.0));
        server.join().unwrap();
    }

    #[cfg(unix)]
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
