//! Distributed Mind Image sync transport (idea #20): pull a peer daemon's
//! image over its socket (`GET /api/image`), reconstruct it locally
//! (replaying the ledger so every hash is re-verified), and fast-forward
//! the local image when the peer's ledger extends ours
//! (`ledger_prefix_compatible`). Divergent histories are refused (409)
//! and the local image is left untouched. Transport is socket-to-socket
//! on one machine/user; the peer socket path is operator-supplied, same
//! trust domain as the daemon socket itself (0600).

use crate::engine::image::body_str;
use crate::engine::state::{Active, ApiError, Daemon, Event};
use anax_core::image::{Facet, FacetKind, MindImage, hex};
use anax_core::json::Json;
use std::path::{Path, PathBuf};

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn facet_kind(text: &str) -> Result<FacetKind, String> {
    match text {
        "Skill" => Ok(FacetKind::Skill),
        "Belief" => Ok(FacetKind::Belief),
        "Policy" => Ok(FacetKind::Policy),
        "Procedure" => Ok(FacetKind::Procedure),
        other => Err(format!("unknown facet kind from peer: {other}")),
    }
}

/// Reconstruct a Mind Image from a peer's `GET /api/image` body. The ledger
/// is replayed through `append_ledger` and every recomputed hash must
/// match the peer-reported hash, so a tampered or truncated reply fails.
pub fn image_from_json(body: &Json) -> Result<MindImage, String> {
    let identity = body
        .get("identity")
        .ok_or_else(|| "peer image missing identity".to_string())?;
    let mind_id = identity
        .get("mindId")
        .and_then(Json::as_str)
        .ok_or_else(|| "peer identity missing mindId".to_string())?;
    let version = identity
        .get("version")
        .and_then(Json::as_f64)
        .unwrap_or(1.0) as u64;
    let mut image = MindImage::new(mind_id, version);
    if let Some(keep) = body
        .get("policy")
        .and_then(|p| p.get("keepPreviousImages"))
        .and_then(Json::as_f64)
    {
        image.policy.keep_previous_images = keep as u32;
    }
    let compartments = body
        .get("compartments")
        .and_then(Json::as_object)
        .ok_or_else(|| "peer image missing compartments".to_string())?;
    for (name, facets) in compartments {
        for f in facets.as_array().unwrap_or(&[]) {
            let get = |k: &str| f.get(k);
            let kind = facet_kind(get("kind").and_then(Json::as_str).unwrap_or(""))?;
            image.add_facet(
                name.clone(),
                Facet {
                    id: get("id").and_then(Json::as_f64).unwrap_or(0.0) as u64,
                    kind,
                    name: get("name")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_string(),
                    content: get("content")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_string(),
                    verified: get("verified").and_then(Json::as_bool).unwrap_or(false),
                },
            );
        }
    }
    let records = body
        .get("ledger")
        .and_then(Json::as_array)
        .ok_or_else(|| "peer image missing ledger".to_string())?;
    let mut expected_hashes = Vec::with_capacity(records.len());
    for (i, r) in records.iter().enumerate() {
        let op = r
            .get("op")
            .and_then(Json::as_str)
            .ok_or_else(|| format!("ledger record {i} missing op"))?;
        let detail = r
            .get("detail")
            .and_then(Json::as_str)
            .ok_or_else(|| format!("ledger record {i} missing detail"))?;
        expected_hashes.push(
            r.get("hash")
                .and_then(Json::as_str)
                .ok_or_else(|| format!("ledger record {i} missing hash"))?
                .to_string(),
        );
        image.append_ledger(op, detail);
    }
    image
        .verify_ledger()
        .map_err(|seq| format!("peer ledger chain broken at seq {seq}"))?;
    for (rec, expected) in image.ledger.iter().zip(&expected_hashes) {
        if hex(&rec.hash) != *expected {
            return Err(format!(
                "peer ledger hash mismatch at seq {} (tampered or divergent reply)",
                rec.seq
            ));
        }
    }
    Ok(image)
}

/// Fetch and reconstruct a peer daemon's image over its socket.
pub fn fetch_peer_image(socket: &Path) -> Result<MindImage, String> {
    let body = crate::engine::request(socket, "GET", "/api/image", &Json::Null)?;
    image_from_json(&body)
}

/// Fetch a peer image over a TCP loopback endpoint (`host:port`) — the
/// multi-daemon transport form of socket sync (idea #20): same line
/// protocol as the Unix socket, dialed outbound to a distinct loopback
/// port. (The local daemon still exposes no network listener; its own
/// control socket remains Unix/0600. A TCP-serving peer uses the same
/// request/response protocol over its loopback listener.)
pub fn fetch_peer_image_tcp(addr: &str) -> Result<MindImage, String> {
    let stream = std::net::TcpStream::connect(addr)
        .map_err(|e| format!("peer not reachable on {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(120)));
    let body = crate::engine::request_on(stream, "GET", "/api/image", &Json::Null)?;
    image_from_json(&body)
}

/// `POST /api/sync/pull {socket}` or `{tcp}`
///
/// Fast-forward sync (idea #20): fetch the peer image at `socket` (Unix
/// socket path) or `tcp` (loopback `host:port` endpoint), verify
/// ledger-prefix compatibility, and replace the local base image when the
/// peer is strictly ahead. Divergent histories are refused (409) without
/// modifying the local image. Requires the base view (not a branch).
/// The synced image starts unsigned (the peer's signature, if any, is not
/// carried over the JSON transport).
pub fn sync_pull_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let peer = if let Some(addr) = body.get("tcp").and_then(Json::as_str) {
        fetch_peer_image_tcp(addr).map_err(ApiError::internal)?
    } else {
        let socket = PathBuf::from(body_str(body, "socket")?);
        fetch_peer_image(&socket).map_err(ApiError::internal)?
    };
    let mut state = app.state();
    let path = state
        .image_path
        .clone()
        .ok_or_else(|| ApiError::conflict("no image is open"))?;
    if state.active != Active::Base {
        return Err(ApiError::conflict(
            "sync pull requires the base view, not a branch",
        ));
    }
    let local = state
        .store
        .as_ref()
        .ok_or_else(|| ApiError::conflict("no image is open"))?
        .base()
        .clone();
    if !local.ledger_prefix_compatible(&peer) {
        return Err(ApiError::conflict(
            "divergent histories: sync refused (local image untouched)",
        ));
    }
    let local_records = local.ledger.len();
    let peer_records = peer.ledger.len();
    if peer_records <= local_records {
        return Ok(obj(vec![
            ("advanced", Json::Bool(false)),
            ("localRecords", Json::Num(local_records as f64)),
            ("peerRecords", Json::Num(peer_records as f64)),
            ("recordsAdded", Json::Num(0.0)),
        ]));
    }
    let added = peer_records - local_records;
    anax_core::journal::save_durable(&peer, &path)
        .map_err(|e| ApiError::internal(format!("saving {}: {e}", path.display())))?;
    state
        .store
        .as_mut()
        .expect("checked above")
        .set_base(peer);
    app.emit(Event::new(
        "image.changed",
        obj(vec![
            ("path", Json::Str(path.display().to_string())),
            ("scope", Json::Str("sync".into())),
            ("recordsAdded", Json::Num(added as f64)),
        ]),
    ));
    Ok(obj(vec![
        ("advanced", Json::Bool(true)),
        ("localRecords", Json::Num(local_records as f64)),
        ("peerRecords", Json::Num(peer_records as f64)),
        ("recordsAdded", Json::Num(added as f64)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::image::{create, mutate, obj as engine_obj, view};
    use crate::engine::state::EngineConfig;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-sync-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn seed_records(app: &Daemon, records: &[(&str, &str)], facet: bool) {
        mutate(app, |image| {
            if facet {
                image.add_facet(
                    "methods/arity2",
                    Facet {
                        id: 99,
                        kind: FacetKind::Procedure,
                        name: "sum".into(),
                        content: "(add v0 v1)".into(),
                        verified: true,
                    },
                );
            }
            for (op, detail) in records {
                image.append_ledger(*op, *detail);
            }
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
    }

    /// Start a peer daemon on a temp socket from an exact snapshot of a
    /// base image file (the realistic sync setup: one image, replicated,
    /// then both sides evolve), applying `extra` ledger records.
    fn start_peer_from(
        tag: &str,
        image_bytes: &[u8],
        extra: &[(&str, &str)],
        facet: bool,
    ) -> (PathBuf, PathBuf) {
        let ws = temp_workspace(tag);
        let mut config = EngineConfig::for_test(ws.clone());
        let socket = ws.join(format!("{tag}.sock"));
        config.socket = socket.clone();
        let app = Arc::new(Daemon::new(config));
        std::fs::write(ws.join("mind.mosaic"), image_bytes).unwrap();
        crate::engine::image::open(
            &app,
            &engine_obj(vec![("path", Json::Str("mind.mosaic".into()))]),
        )
        .unwrap();
        seed_records(&app, extra, facet);
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let app = app.clone();
                std::thread::spawn(move || crate::engine::handle_conn(&app, stream));
            }
        });
        (ws, socket)
    }

    fn local_daemon(tag: &str, records: &[(&str, &str)]) -> (PathBuf, Daemon) {
        let ws = temp_workspace(tag);
        let app = Daemon::new(EngineConfig::for_test(ws.clone()));
        create(
            &app,
            &engine_obj(vec![("path", Json::Str("mind.mosaic".into()))]),
        )
        .unwrap();
        seed_records(&app, records, false);
        (ws, app)
    }

    fn pull(app: &Daemon, socket: &Path) -> Result<Json, ApiError> {
        sync_pull_cmd(
            app,
            &obj(vec![(
                "socket",
                Json::Str(socket.display().to_string()),
            )]),
        )
    }

    #[test]
    fn pull_fast_forwards_compatible_peer() {
        let prefix = [("assimilate.commit", "one"), ("experience.refine", "two")];
        let (local_ws, local) = local_daemon("local", &prefix);
        let bytes = std::fs::read(local_ws.join("mind.mosaic")).unwrap();
        let (peer_ws, peer) =
            start_peer_from("peer", &bytes, &[("experience.refine", "peer-extra")], true);
        let result = pull(&local, &peer).unwrap();
        assert_eq!(result.get("advanced"), Some(&Json::Bool(true)));
        assert_eq!(result.get("recordsAdded").and_then(Json::as_f64), Some(1.0));
        let image = view(&local.state()).unwrap();
        assert_eq!(image.ledger.len(), 4, "init + one + two + peer-extra");
        assert!(image.compartments["methods/arity2"]
            .iter()
            .any(|f| f.verified && f.content == "(add v0 v1)"));
        // Second pull: already up to date.
        let again = pull(&local, &peer).unwrap();
        assert_eq!(again.get("advanced"), Some(&Json::Bool(false)));
        std::fs::remove_dir_all(&local_ws).unwrap();
        std::fs::remove_dir_all(&peer_ws).unwrap();
    }

    #[test]
    fn pull_rejects_divergent_history_untouched() {
        // Base snapshot [init] taken before either side appends.
        let (local_ws, local) = local_daemon("local2", &[]);
        let bytes = std::fs::read(local_ws.join("mind.mosaic")).unwrap();
        seed_records(
            &local,
            &[("assimilate.commit", "one"), ("experience.refine", "two")],
            false,
        );
        // Peer appends a different record at the same position: diverged.
        let (peer_ws, peer) = start_peer_from(
            "peer2",
            &bytes,
            &[("assimilate.commit", "one"), ("experience.refine", "DIFFERENT")],
            false,
        );
        let err = pull(&local, &peer).unwrap_err();
        assert_eq!(err.status, 409);
        let image = view(&local.state()).unwrap();
        assert_eq!(image.ledger.len(), 3, "local image untouched");
        assert_eq!(image.ledger[2].detail, "two");
        std::fs::remove_dir_all(&local_ws).unwrap();
        std::fs::remove_dir_all(&peer_ws).unwrap();
    }

    /// Peer daemon served on a distinct loopback TCP port instead of a
    /// Unix socket (idea #20 transport): same line protocol.
    fn start_peer_tcp(
        tag: &str,
        image_bytes: &[u8],
        extra: &[(&str, &str)],
        facet: bool,
    ) -> (PathBuf, String) {
        let ws = temp_workspace(tag);
        let mut config = EngineConfig::for_test(ws.clone());
        config.tcp_listen = Some("127.0.0.1:0".to_string());
        let app = Arc::new(Daemon::new(config));
        std::fs::write(ws.join("mind.mosaic"), image_bytes).unwrap();
        crate::engine::image::open(
            &app,
            &engine_obj(vec![("path", Json::Str("mind.mosaic".into()))]),
        )
        .unwrap();
        seed_records(&app, extra, facet);
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let app = app.clone();
                std::thread::spawn(move || crate::engine::serve_connection(&app, stream));
            }
        });
        (ws, addr)
    }

    #[test]
    fn pull_over_tcp_fast_forwards() {
        let prefix = [("assimilate.commit", "one"), ("experience.refine", "two")];
        let (local_ws, local) = local_daemon("tcplocal", &prefix);
        let bytes = std::fs::read(local_ws.join("mind.mosaic")).unwrap();
        let (peer_ws, addr) =
            start_peer_tcp("tcppeer", &bytes, &[("experience.refine", "peer-extra")], true);
        let pull_tcp = |app: &Daemon| {
            sync_pull_cmd(
                app,
                &obj(vec![("tcp", Json::Str(addr.clone()))]),
            )
        };
        let result = pull_tcp(&local).unwrap();
        assert_eq!(result.get("advanced"), Some(&Json::Bool(true)));
        assert_eq!(result.get("recordsAdded").and_then(Json::as_f64), Some(1.0));
        let image = view(&local.state()).unwrap();
        assert_eq!(image.ledger.len(), 4, "init + one + two + peer-extra");
        assert!(image.compartments["methods/arity2"]
            .iter()
            .any(|f| f.verified && f.content == "(add v0 v1)"));
        let again = pull_tcp(&local).unwrap();
        assert_eq!(again.get("advanced"), Some(&Json::Bool(false)));
        std::fs::remove_dir_all(&local_ws).unwrap();
        std::fs::remove_dir_all(&peer_ws).unwrap();
    }

    /// End-to-end: a daemon configured with `tcp_listen` serves the line
    /// protocol over TCP, and another daemon fast-forwards from it via
    /// `sync pull --tcp` (idea #20 cross-machine transport over loopback).
    #[test]
    fn sync_over_tcp_listener_daemon() {
        let prefix = [("assimilate.commit", "one"), ("experience.refine", "two")];
        let (local_ws, local) = local_daemon("tcplistener-local", &prefix);
        let bytes = std::fs::read(local_ws.join("mind.mosaic")).unwrap();

        // Peer daemon with an extra record, serving on a TCP listener.
        let (peer_ws, tcp_addr) = start_peer_tcp("tcplistener-peer", &bytes,
            &[("experience.refine", "peer-extra")], true);

        // Verify health over TCP reports the listener.
        use std::io::{BufRead, BufReader, Write};
        let mut stream = std::net::TcpStream::connect(&tcp_addr).unwrap();
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
        writeln!(
            stream,
            "{{\"method\":\"GET\",\"path\":\"/api/health\"}}"
        )
        .unwrap();
        stream.flush().unwrap();
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        let parsed = anax_core::json::Json::parse(reply.trim()).unwrap();
        let body = parsed.get("body").unwrap();
        assert!(
            body.get("tcp").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false),
            "health should report a non-empty TCP listen address when tcp_listen is configured"
        );

        // Sync pull from the TCP-serving peer.
        let pull_tcp = |app: &Daemon| {
            sync_pull_cmd(
                app,
                &obj(vec![("tcp", Json::Str(tcp_addr.clone()))]),
            )
        };
        let result = pull_tcp(&local).unwrap();
        assert_eq!(result.get("advanced"), Some(&Json::Bool(true)));
        assert_eq!(result.get("recordsAdded").and_then(Json::as_f64), Some(1.0));
        let image = view(&local.state()).unwrap();
        assert_eq!(image.ledger.len(), 4, "init + one + two + peer-extra");
        let again = pull_tcp(&local).unwrap();
        assert_eq!(again.get("advanced"), Some(&Json::Bool(false)));
        std::fs::remove_dir_all(&local_ws).unwrap();
        std::fs::remove_dir_all(&peer_ws).unwrap();
    }
}
