//! `mosaic-cli serve`: the loopback HTTP/JSON runtime API and its SSE feed.
//!
//! One process owns one active Mind Image (and later one environment session).
//! Every request is handled on its own thread; the state is a mutex. The
//! server binds loopback only and validates the Host header.

use crate::serve_state::{ApiError, App, ServeConfig};
use crate::serve_branch;
use crate::serve_env;
use crate::serve_image;
use crate::serve_methods;
use crate::serve_sense;
use mosaic_core::json::Json;
use std::collections::BTreeMap;
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

const MAX_HEADER_BYTES: u64 = 16 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

/// One parsed HTTP request.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(&name.to_ascii_lowercase()).map(String::as_str)
    }

    /// The body as JSON, or a structured 400.
    pub fn json(&self) -> Result<Json, ApiError> {
        let text = std::str::from_utf8(&self.body)
            .map_err(|_| ApiError::bad_request("body is not utf-8"))?;
        Json::parse(text).map_err(|e| ApiError::bad_request(e.to_string()))
    }
}

/// A malformed or oversized request.
#[derive(Debug)]
pub enum HttpError {
    BadRequest(String),
    TooLarge(String),
    Io(std::io::Error),
}

impl HttpError {
    pub fn status(&self) -> u16 {
        match self {
            HttpError::BadRequest(_) => 400,
            HttpError::TooLarge(_) => 413,
            HttpError::Io(_) => 500,
        }
    }

    pub fn message(&self) -> String {
        match self {
            HttpError::BadRequest(m) | HttpError::TooLarge(m) => m.clone(),
            HttpError::Io(e) => format!("io: {e}"),
        }
    }
}

impl From<std::io::Error> for HttpError {
    fn from(e: std::io::Error) -> Self {
        HttpError::Io(e)
    }
}

/// Read one request: bounded header block, then exactly Content-Length bytes.
pub fn read_request(reader: &mut impl BufRead) -> Result<Request, HttpError> {
    let mut head = Vec::new();
    {
        let mut limited = reader.take(MAX_HEADER_BYTES);
        limited.by_ref().read_until(b'\n', &mut head)?;
        if head.is_empty() {
            return Err(HttpError::BadRequest("empty request".into()));
        }
        loop {
            let mut line = Vec::new();
            limited.read_until(b'\n', &mut line)?;
            if line.is_empty() || line == b"\r\n" || line == b"\n" {
                break;
            }
            head.extend_from_slice(&line);
            if head.len() as u64 >= MAX_HEADER_BYTES {
                return Err(HttpError::TooLarge("headers too large".into()));
            }
        }
    }
    let text = String::from_utf8(head).map_err(|_| HttpError::BadRequest("headers not utf-8".into()))?;
    let mut lines = text.split("\r\n").flat_map(|l| l.split('\n'));
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or_else(|| HttpError::BadRequest("missing method".into()))?.to_string();
    let target = parts.next().ok_or_else(|| HttpError::BadRequest("missing target".into()))?.to_string();
    if !target.starts_with('/') {
        return Err(HttpError::BadRequest("target must start with /".into()));
    }
    let (raw_path, raw_query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let path = percent_decode(raw_path)
        .and_then(|p| normalize_path(&p))
        .ok_or_else(|| HttpError::BadRequest("bad path".into()))?;
    let mut query = BTreeMap::new();
    for pair in raw_query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k = percent_decode(k).ok_or_else(|| HttpError::BadRequest("bad query".into()))?;
        let v = percent_decode(v).ok_or_else(|| HttpError::BadRequest("bad query".into()))?;
        query.insert(k, v);
    }
    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| HttpError::BadRequest("bad header".into()))?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }
    if headers.contains_key("transfer-encoding") {
        return Err(HttpError::BadRequest("transfer-encoding is not supported".into()));
    }
    let len: usize = match headers.get("content-length") {
        Some(v) => v.parse().map_err(|_| HttpError::BadRequest("bad content-length".into()))?,
        None => 0,
    };
    if len > MAX_BODY_BYTES {
        return Err(HttpError::TooLarge("body too large".into()));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            HttpError::BadRequest("body shorter than Content-Length".into())
        } else {
            HttpError::Io(e)
        }
    })?;
    Ok(Request { method, path, query, headers, body })
}

/// Percent-decode a URL component. `None` on invalid escapes or non-UTF-8.
pub fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = bytes.get(i + 1..i + 3)?;
                let text = std::str::from_utf8(hex).ok()?;
                out.push(u8::from_str_radix(text, 16).ok()?);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Clean a decoded request path: must stay absolute, no `..`, no empty components.
pub fn normalize_path(path: &str) -> Option<String> {
    if !path.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p if p.contains('\0') || p.contains('\\') => return None,
            p => parts.push(p),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

/// A loopback request must name this server (DNS-rebinding guard).
pub fn host_allowed(host: &str, port: u16) -> bool {
    let expected = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    expected.iter().any(|e| e.eq_ignore_ascii_case(host))
}

/// What a route returns: one JSON response, or a long-lived SSE stream.
#[derive(Debug)]
pub enum Reply {
    Json(u16, Json),
    Sse,
}

fn ok_json(value: Json) -> Reply {
    let mut map = BTreeMap::new();
    map.insert("ok".to_string(), Json::Bool(true));
    if let Json::Obj(fields) = value {
        map.extend(fields);
    } else {
        map.insert("result".to_string(), value);
    }
    Reply::Json(200, Json::Obj(map))
}

/// Route one request. Health and the event stream exist in this task.
pub fn route(app: &App, req: &Request) -> Result<Reply, ApiError> {
    let host = req.header("host").unwrap_or("");
    if !host_allowed(host, app.config.port) {
        return Err(ApiError::new(403, "forbidden", "Host header does not name this server"));
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/health") => {
            let state = app.state();
            let mut map = BTreeMap::new();
            map.insert("version".into(), Json::Str(env!("CARGO_PKG_VERSION").into()));
            map.insert("workspace".into(), Json::Str(app.config.workspace.display().to_string()));
            map.insert("imageLoaded".into(), Json::Bool(state.image_loaded()));
            map.insert("envRunning".into(), Json::Bool(state.env.is_some()));
            Ok(ok_json(Json::Obj(map)))
        }
        ("GET", "/api/state") => Ok(ok_json(serve_image::state_json(app))),
        ("GET", "/api/image") => serve_image::image_json(app).map(ok_json),
        ("GET", "/api/methods") => serve_image::methods_json(app).map(ok_json),
        ("GET", "/api/ledger") => serve_image::ledger(app).map(ok_json),
        ("POST", "/api/image/open") => serve_image::open(app, &req.json()?).map(ok_json),
        ("POST", "/api/image/create") => serve_image::create(app, &req.json()?).map(ok_json),
        ("POST", "/api/image/save") => serve_image::save(app).map(ok_json),
        ("POST", "/api/image/verify") => serve_image::verify(app).map(ok_json),
        ("POST", "/api/assimilate") => serve_methods::assimilate(app, &req.json()?).map(ok_json),
        ("POST", "/api/assimilate-text") => {
            serve_methods::assimilate_text_cmd(app, &req.json()?).map(ok_json)
        }
        ("POST", "/api/ask") => serve_methods::ask(app, &req.json()?).map(ok_json),
        ("POST", "/api/apply-text") => serve_methods::apply_text(app, &req.json()?).map(ok_json),
        ("POST", "/api/ablate") => serve_methods::ablate(app, &req.json()?).map(ok_json),
        ("POST", "/api/draw") => serve_methods::draw(app, &req.json()?).map(ok_json),
        ("POST", "/api/env/open") => serve_env::open(app, &req.json()?).map(ok_json),
        ("POST", "/api/env/step") => serve_env::step(app, &req.json()?).map(ok_json),
        ("POST", "/api/env/close") => serve_env::close(app).map(ok_json),
        ("POST", "/api/env/map-image") => serve_env::map_image(app, &req.json()?).map(ok_json),
        ("GET", "/api/branch") => serve_branch::branch_json(app).map(ok_json),
        ("POST", "/api/branch") => serve_branch::branch_op(app, &req.json()?).map(ok_json),
        ("GET", "/api/resource") => serve_branch::resource_json(app).map(ok_json),
        ("POST", "/api/resource/admit") => serve_branch::admit(app, &req.json()?).map(ok_json),
        ("POST", "/api/resource/release") => serve_branch::release(app, &req.json()?).map(ok_json),
        ("POST", "/api/sense") => serve_sense::sense(app, &req.json()?).map(ok_json),
        ("GET", "/api/events") => Ok(Reply::Sse),
        (_, path) if path.starts_with("/api/") => Err(ApiError::not_found(format!("unknown endpoint {path}"))),
        _ => Err(ApiError::not_found("not found")),
    }
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn write_json_response(stream: &mut TcpStream, status: u16, body: &Json) -> std::io::Result<()> {
    let body = body.to_string();
    write!(
        stream,
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        status_text(status),
        body.len()
    )?;
    stream.flush()
}

fn write_sse_head(stream: &mut TcpStream) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nX-Accel-Buffering: no\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()
}

/// Serve one SSE client until it disconnects. Heartbeats keep it alive and
/// detect a dead peer.
fn stream_events(app: &App, mut stream: TcpStream) -> std::io::Result<()> {
    let rx = app.subscribe();
    // A stalled reader must not pin the connection thread forever.
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    write_sse_head(&mut stream)?;
    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(event) => {
                stream.write_all(event.to_sse().as_bytes())?;
                stream.flush()?;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                stream.write_all(b": ping\n\n")?;
                stream.flush()?;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Handle one accepted connection.
pub fn handle_conn(app: &App, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let read = {
        let mut reader = std::io::BufReader::new(&stream);
        read_request(&mut reader)
    };
    match read {
        Ok(req) => match route(app, &req) {
            Ok(Reply::Json(status, body)) => {
                let _ = write_json_response(&mut stream, status, &body);
            }
            Ok(Reply::Sse) => {
                let stream = stream.try_clone().unwrap_or(stream);
                let _ = stream_events(app, stream);
            }
            Err(e) => {
                let _ = write_json_response(&mut stream, e.status, &e.body());
            }
        },
        Err(e) => {
            let body = ApiError::new(e.status(), "bad_request", e.message()).body();
            let _ = write_json_response(&mut stream, e.status(), &body);
        }
    }
}

pub(crate) fn serve_cmd(args: &[String]) {
    let config = ServeConfig::parse(args).unwrap_or_else(|e| {
        eprintln!("serve: {e}");
        std::process::exit(2)
    });
    let listener = TcpListener::bind((config.host.as_str(), config.port)).unwrap_or_else(|e| {
        eprintln!("bind {}:{}: {e}", config.host, config.port);
        std::process::exit(1)
    });
    let addr = listener
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| format!("{}:{}", config.host, config.port));
    let app = Arc::new(App::new(config));
    println!("mosaic runtime API on http://{addr}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let app = app.clone();
        std::thread::spawn(move || handle_conn(&app, stream));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve_state::Event;
    use std::io::Cursor;
    use std::path::PathBuf;

    fn app() -> App {
        App::new(ServeConfig {
            host: "127.0.0.1".into(),
            port: 8644,
            workspace: PathBuf::from("/tmp/opencode/gantry-ws"),
            vram_mib: 2048,
            reserve_mib: 64,
        })
    }

    fn request(raw: &str) -> Request {
        read_request(&mut Cursor::new(raw.as_bytes())).unwrap()
    }

    #[test]
    fn parses_a_get_request() {
        let r = request("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:8644\r\n\r\n");
        assert_eq!(r.method, "GET");
        assert_eq!(r.path, "/api/health");
        assert_eq!(r.header("host"), Some("127.0.0.1:8644"));
        assert!(r.body.is_empty());
    }

    #[test]
    fn parses_a_post_body_and_query() {
        let r = request(
            "POST /api/ask?mode=x&n=2 HTTP/1.1\r\nHost: localhost:8644\r\nContent-Length: 7\r\n\r\n{\"a\":1}",
        );
        assert_eq!(r.path, "/api/ask");
        assert_eq!(r.query["mode"], "x");
        assert_eq!(r.query["n"], "2");
        assert_eq!(r.json().unwrap().get("a").and_then(Json::as_f64), Some(1.0));
    }

    #[test]
    fn rejects_oversized_content_length() {
        let raw = format!("POST /x HTTP/1.1\r\nHost: h\r\nContent-Length: {}\r\n\r\n", MAX_BODY_BYTES + 1);
        let e = read_request(&mut Cursor::new(raw.as_bytes())).unwrap_err();
        assert_eq!(e.status(), 413);
    }

    #[test]
    fn rejects_truncated_body() {
        let raw = "POST /x HTTP/1.1\r\nHost: h\r\nContent-Length: 10\r\n\r\nshort";
        let e = read_request(&mut Cursor::new(raw.as_bytes())).unwrap_err();
        assert_eq!(e.status(), 400, "a truncated body is a client error, not a server error");
    }

    #[test]
    fn rejects_transfer_encoding() {
        let raw = "POST /x HTTP/1.1\r\nHost: h\r\nTransfer-Encoding: chunked\r\n\r\n";
        let e = read_request(&mut Cursor::new(raw.as_bytes())).unwrap_err();
        assert_eq!(e.status(), 400);
    }

    #[test]
    fn host_must_name_the_loopback_server() {
        assert!(host_allowed("127.0.0.1:8644", 8644));
        assert!(host_allowed("localhost:8644", 8644));
        assert!(!host_allowed("evil.example:8644", 8644));
        assert!(!host_allowed("127.0.0.1:9999", 8644));
        assert!(!host_allowed("", 8644));
    }

    #[test]
    fn parent_segments_are_rejected() {
        assert_eq!(normalize_path("/a/b"), Some("/a/b".into()));
        assert_eq!(normalize_path("/a/./b/"), Some("/a/b".into()));
        assert_eq!(normalize_path("/"), Some("/".into()));
        assert_eq!(normalize_path("/a/../b"), None);
        assert_eq!(normalize_path("/a\\b"), None);
        assert_eq!(normalize_path("relative"), None);
    }

    #[test]
    fn percent_decoding_roundtrips_and_rejects_bad_input() {
        assert_eq!(percent_decode("a%20b%2Fc"), Some("a b/c".into()));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%ff"), None, "not utf-8");
        assert_eq!(percent_decode("plain"), Some("plain".into()));
    }

    #[test]
    fn sse_frames_have_event_and_data() {
        let e = Event::new("image.changed", Json::Str("v2".into()));
        assert_eq!(e.to_sse(), "event: image.changed\ndata: \"v2\"\n\n");
    }

    #[test]
    fn health_route_reports_workspace() {
        let app = app();
        let r = request("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:8644\r\n\r\n");
        match route(&app, &r).unwrap() {
            Reply::Json(status, body) => {
                assert_eq!(status, 200);
                assert_eq!(body.get("ok").and_then(Json::as_bool), Some(true));
                assert_eq!(body.get("workspace").and_then(Json::as_str), Some("/tmp/opencode/gantry-ws"));
                assert_eq!(body.get("imageLoaded").and_then(Json::as_bool), Some(false));
            }
            Reply::Sse => panic!("health must be JSON"),
        }
    }

    #[test]
    fn unknown_api_route_is_404() {
        let app = app();
        let r = request("GET /api/nope HTTP/1.1\r\nHost: 127.0.0.1:8644\r\n\r\n");
        assert_eq!(route(&app, &r).unwrap_err().status, 404);
    }

    #[test]
    fn bad_host_is_403() {
        let app = app();
        let r = request("GET /api/health HTTP/1.1\r\nHost: evil.example\r\n\r\n");
        assert_eq!(route(&app, &r).unwrap_err().status, 403);
    }

    #[test]
    fn serve_config_parses_flags() {
        let args: Vec<String> = ["--port", "9000", "--workspace", "/tmp/x", "--reserve-mib", "32"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let c = ServeConfig::parse(&args).unwrap();
        assert_eq!(c.port, 9000);
        assert_eq!(c.workspace, PathBuf::from("/tmp/x"));
        assert_eq!(c.reserve_mib, 32);
        assert_eq!(c.host, "127.0.0.1");
    }

    #[test]
    fn live_socket_round_trip() {
        let app = Arc::new(app());
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let a = app.clone();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handle_conn(&a, stream);
            }
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .write_all(b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:8644\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("\"imageLoaded\":false"), "{response}");
    }

    #[test]
    fn live_sse_delivers_events() {
        let app = Arc::new(app());
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let a = app.clone();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handle_conn(&a, stream);
            }
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        client
            .write_all(b"GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:8644\r\n\r\n")
            .unwrap();
        for _ in 0..200 {
            if app.subscriber_count() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        app.emit(Event::new("test.event", Json::Str("hello".into())));
        let mut seen = String::new();
        let mut buf = [0u8; 1024];
        while !seen.contains("event: test.event") {
            let n = client.read(&mut buf).unwrap();
            assert!(n > 0, "stream closed: {seen}");
            seen.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        assert!(seen.contains("data: \"hello\""), "{seen}");
    }
}
