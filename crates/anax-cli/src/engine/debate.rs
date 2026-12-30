//! Multi-daemon debate transport (idea #16): query N engine daemons over
//! their sockets via `POST /api/ask` and majority-vote the answers with the
//! same strict-majority rule as in-process `routing::debate_answer`.
//! Unreachable or erroring daemons abstain (`None`) but still count toward
//! the majority denominator.

use anax_core::json::Json;
use anax_core::routing;
use std::path::{Path, PathBuf};

/// The outcome of one debate round: one vote per queried daemon (in order)
/// and the majority winner `(value, votes)` when one exists.
#[derive(Debug, Clone, PartialEq)]
pub struct DebateOutcome {
    pub votes: Vec<Option<f64>>,
    pub winner: Option<(f64, usize)>,
}

/// Ask one daemon for its routed value. Errors (unreachable, no method)
/// propagate as `Err(message)`; a reply without a numeric `value` is `Ok(None)`.
pub fn ask_daemon(socket: &Path, inputs: &[f64]) -> Result<Option<f64>, String> {
    let body = Json::Obj(
        [(
            "inputs".to_string(),
            Json::Arr(inputs.iter().map(|v| Json::Num(*v)).collect()),
        )]
        .into_iter()
        .collect(),
    );
    let reply = crate::engine::request(socket, "POST", "/api/ask", &body)?;
    Ok(reply.get("value").and_then(Json::as_f64))
}

/// Debate over N daemon sockets: ask each in order, abstain on error,
/// majority-vote with `routing::debate_values`.
pub fn debate_over_sockets(sockets: &[PathBuf], inputs: &[f64]) -> DebateOutcome {
    let votes: Vec<Option<f64>> = sockets
        .iter()
        .map(|s| ask_daemon(s, inputs).ok().flatten())
        .collect();
    let winner = routing::debate_values(&votes, sockets.len());
    DebateOutcome { votes, winner }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::image::{create, mutate, obj};
    use crate::engine::state::{Daemon, EngineConfig};
    use anax_core::image::{Facet, FacetKind};
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-debate-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Start a real daemon in a thread on a temp Unix socket, with one
    /// verified arity-2 method committed. Returns (workspace, socket).
    fn start_daemon(tag: &str, method: &str) -> (PathBuf, PathBuf) {
        let ws = temp_workspace(tag);
        let mut config = EngineConfig::for_test(ws.clone());
        let socket = ws.join(format!("{tag}.sock"));
        config.socket = socket.clone();
        let app = Arc::new(Daemon::new(config));
        create(&app, &obj(vec![("path", Json::Str("mind.mosaic".into()))])).unwrap();
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 97,
                    kind: FacetKind::Procedure,
                    name: "m".into(),
                    content: method.into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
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

    #[test]
    fn debate_over_three_daemons_picks_majority() {
        let (ws_a, a) = start_daemon("add-a", "(add v0 v1)");
        let (ws_b, b) = start_daemon("add-b", "(add v0 v1)");
        let (ws_c, c) = start_daemon("mul-c", "(mul v0 v1)");
        let outcome = debate_over_sockets(&[a, b, c], &[2.0, 3.0]);
        assert_eq!(outcome.votes, vec![Some(5.0), Some(5.0), Some(6.0)]);
        assert_eq!(outcome.winner, Some((5.0, 2)));
        for ws in [ws_a, ws_b, ws_c] {
            let _ = std::fs::remove_dir_all(ws);
        }
    }

    #[test]
    fn debate_abstentions_count_against_majority() {
        let (ws, a) = start_daemon("solo", "(add v0 v1)");
        let missing = ws.join("no-such-daemon.sock");
        let outcome = debate_over_sockets(&[a, missing], &[2.0, 3.0]);
        assert_eq!(outcome.votes, vec![Some(5.0), None]);
        assert_eq!(
            outcome.winner, None,
            "strict majority of 2 needs both votes"
        );
        let _ = std::fs::remove_dir_all(ws);
    }
}
