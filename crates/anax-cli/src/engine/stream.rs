//! Background JSONL stream watcher (idea #7, continuous operation): polls a
//! workspace file and feeds newly completed lines through online
//! assimilation (`experience::learn_stream`) as they arrive, so a live
//! interaction stream updates methods incrementally with no batch boundary.
//!
//! Semantics: only newline-terminated lines are consumed (a partial last
//! line waits for its newline); the byte offset advances only after a
//! batch is applied, so a failure (e.g. no image open yet) retries on the
//! next poll instead of losing rows. A truncated/rotated file (len <
//! offset) restarts from offset 0.

use crate::engine::image::{body_str, body_usize, mutate, workspace_path};
use crate::engine::state::{ApiError, Daemon, Event};
use anax_core::assimilate::Example;
use anax_core::experience;
use anax_core::json::Json;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Poll cadence of the watcher thread.
pub const POLL_INTERVAL: Duration = Duration::from_millis(100);

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cumulative watcher counters, persisted across stop/start for status.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct WatchStats {
    pub path: Option<PathBuf>,
    pub offset: u64,
    pub processed: usize,
    pub already_passing: usize,
    pub repaired: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub errors: usize,
    pub running: bool,
}

/// Handle to the watcher thread; stopping signals the flag and joins.
pub struct WatchHandle {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl WatchHandle {
    fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Parse JSONL rows (`{"inputs":[...],"output":n}` per line). Returns the
/// parsed rows and the number of non-empty lines that failed to parse.
pub(crate) fn parse_jsonl_rows(text: &str) -> (Vec<Example>, usize) {
    let mut rows = Vec::new();
    let mut skipped = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = Json::parse(line).ok().and_then(|v| {
            let output = v.get("output").and_then(Json::as_f64)?;
            let inputs = v
                .get("inputs")
                .and_then(Json::as_array)?
                .iter()
                .map(|x| x.as_f64())
                .collect::<Option<Vec<_>>>()?;
            Some(Example { inputs, output })
        });
        match parsed {
            Some(r) => rows.push(r),
            None => skipped += 1,
        }
    }
    (rows, skipped)
}

impl Daemon {
    /// Start (or restart) the watcher on a workspace-relative path.
    /// Returns the current stats snapshot.
    pub fn stream_watch_start(
        &self,
        rel_path: &str,
        max_nodes: usize,
    ) -> Result<WatchStats, ApiError> {
        let path = workspace_path(&self.config.workspace, rel_path)?;
        self.stream_watch_stop();
        {
            let mut stats = lock(&self.inner.stream_stats);
            *stats = WatchStats {
                path: Some(path.clone()),
                ..Default::default()
            };
        }
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let app = self.clone();
        let thread_path = path.clone();
        let thread = std::thread::spawn(move || {
            watch_loop(app, thread_path, max_nodes, thread_stop);
        });
        self.inner.stream_watch.lock().unwrap_or_else(|e| e.into_inner()).replace(WatchHandle {
            stop,
            thread: Some(thread),
        });
        Ok(self.stream_watch_status())
    }

    /// Stop the watcher if running (signals and joins outside the lock).
    /// Stats are retained for status reporting.
    pub fn stream_watch_stop(&self) {
        let handle = lock(&self.inner.stream_watch).take();
        if let Some(mut h) = handle {
            h.stop_and_join();
        }
    }

    /// Current watcher snapshot; `running` reflects handle presence.
    pub fn stream_watch_status(&self) -> WatchStats {
        let mut stats = lock(&self.inner.stream_stats).clone();
        stats.running = lock(&self.inner.stream_watch).is_some();
        stats
    }
}

fn watch_loop(app: Daemon, path: PathBuf, max_nodes: usize, stop: Arc<AtomicBool>) {
    let mut offset: u64 = 0;
    while !stop.load(Ordering::SeqCst) {
        poll_once(&app, &path, max_nodes, &mut offset);
        // Sleep in slices so stop joins promptly.
        for _ in 0..10 {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(POLL_INTERVAL / 10);
        }
    }
}

fn bump_stats(app: &Daemon, f: impl FnOnce(&mut WatchStats)) {
    let mut stats = lock(&app.inner.stream_stats);
    f(&mut stats);
}

fn poll_once(app: &Daemon, path: &std::path::Path, max_nodes: usize, offset: &mut u64) {
    let len = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(_) => return, // file not created yet: keep waiting
    };
    if len < *offset {
        *offset = 0; // truncated or rotated
    }
    if len == *offset {
        return;
    }
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return,
    };
    if file.seek(SeekFrom::Start(*offset)).is_err() {
        return;
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return;
    }
    let Some(last_nl) = bytes.iter().rposition(|b| *b == b'\n') else {
        return; // partial line: wait for its newline
    };
    let consumed = (last_nl + 1) as u64;
    let text = String::from_utf8_lossy(&bytes[..=last_nl]);
    let (rows, skipped) = parse_jsonl_rows(&text);
    let new_offset = *offset + consumed;
    if rows.is_empty() {
        *offset = new_offset;
        if skipped > 0 {
            bump_stats(app, |s| {
                s.skipped += skipped;
                s.offset = new_offset;
            });
        }
        return;
    }
    match mutate(app, |image| {
        let report = experience::learn_stream(image, &rows, max_nodes);
        Ok(report)
    }) {
        Ok(report) => {
            *offset = new_offset;
            bump_stats(app, |s| {
                s.processed += report.processed;
                s.already_passing += report.already_passing;
                s.repaired += report.repaired;
                s.unchanged += report.unchanged;
                s.skipped += skipped;
                s.offset = new_offset;
            });
            app.emit(Event::new(
                "stream.batch",
                obj(vec![
                    (
                        "path",
                        Json::Str(path.display().to_string()),
                    ),
                    ("processed", Json::Num(report.processed as f64)),
                    ("repaired", Json::Num(report.repaired as f64)),
                    ("unchanged", Json::Num(report.unchanged as f64)),
                    ("skipped", Json::Num(skipped as f64)),
                ]),
            ));
        }
        Err(_) => {
            // Not applied (e.g. no image open): keep the offset so the
            // next poll retries the same rows.
            bump_stats(app, |s| s.errors += 1);
        }
    }
}

fn snapshot_json(s: &WatchStats) -> Json {
    obj(vec![
        ("running", Json::Bool(s.running)),
        (
            "path",
            s.path
                .as_ref()
                .map(|p| Json::Str(p.display().to_string()))
                .unwrap_or(Json::Null),
        ),
        ("offset", Json::Num(s.offset as f64)),
        ("processed", Json::Num(s.processed as f64)),
        ("alreadyPassing", Json::Num(s.already_passing as f64)),
        ("repaired", Json::Num(s.repaired as f64)),
        ("unchanged", Json::Num(s.unchanged as f64)),
        ("skipped", Json::Num(s.skipped as f64)),
        ("errors", Json::Num(s.errors as f64)),
    ])
}

/// `POST /api/method/stream-watch/start {path, maxNodes?}`
pub fn stream_watch_start_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let path = body_str(body, "path")?;
    let max_nodes = body_usize(body, "maxNodes")?.unwrap_or(7);
    let stats = app.stream_watch_start(path, max_nodes)?;
    Ok(snapshot_json(&stats))
}

/// `POST /api/method/stream-watch/stop {}`
pub fn stream_watch_stop_cmd(app: &Daemon, _body: &Json) -> Result<Json, ApiError> {
    app.stream_watch_stop();
    Ok(snapshot_json(&app.stream_watch_status()))
}

/// `POST /api/method/stream-watch/status {}`
pub fn stream_watch_status_cmd(app: &Daemon, _body: &Json) -> Result<Json, ApiError> {
    Ok(snapshot_json(&app.stream_watch_status()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::image::{create, mutate};
    use crate::engine::state::EngineConfig;
    use anax_core::assimilate;
    use anax_core::image::{Facet, FacetKind};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-stream-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn wait_for(app: &Daemon, pred: impl Fn(&WatchStats) -> bool) -> WatchStats {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let s = app.stream_watch_status();
            if pred(&s) {
                return s;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "watcher timeout; stats={s:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn watcher_consumes_appended_rows_incrementally() {
        let ws = temp_workspace("watch");
        let app = Daemon::new(EngineConfig::for_test(ws.clone()));
        create(&app, &obj(vec![("path", Json::Str("mind.mosaic".into()))])).unwrap();
        mutate(&app, |image| {
            assimilate::chamber_add(
                image,
                &[
                    assimilate::Example {
                        inputs: vec![0.0],
                        output: 3.0,
                    },
                    assimilate::Example {
                        inputs: vec![1.0],
                        output: 4.0,
                    },
                ],
            );
            image.add_facet(
                "methods/arity1",
                Facet {
                    id: 95,
                    kind: FacetKind::Procedure,
                    name: "seed".into(),
                    content: "(add v0 c5)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();

        let file = ws.join("stream.jsonl");
        let started = app.stream_watch_start("stream.jsonl", 7).unwrap();
        assert!(started.running);

        // Row 1 arrives: repaired (c5 -> c3) exactly once.
        std::fs::write(&file, "{\"inputs\":[10],\"output\":13}\n").unwrap();
        let s = wait_for(&app, |s| s.processed >= 1);
        assert_eq!(s.repaired, 1);

        // Row 2 already passes the repaired method.
        std::fs::write(
            &file,
            "{\"inputs\":[10],\"output\":13}\n{\"inputs\":[20],\"output\":23}\n",
        )
        .unwrap();
        let s = wait_for(&app, |s| s.processed >= 2);
        assert_eq!(s.already_passing, 1);

        // Junk line is skipped; a chamber-breaking row is unchanged.
        std::fs::write(
            &file,
            "{\"inputs\":[10],\"output\":13}\n{\"inputs\":[20],\"output\":23}\njunk\n{\"inputs\":[30],\"output\":99}\n",
        )
        .unwrap();
        let s = wait_for(&app, |s| s.processed >= 3);
        assert_eq!(s.skipped, 1);
        assert_eq!(s.unchanged, 1);

        // Partial line (no newline) is not consumed yet.
        let mut content = std::fs::read_to_string(&file).unwrap();
        content.push_str("{\"inputs\":[40],\"output\":43}");
        std::fs::write(&file, &content).unwrap();
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(app.stream_watch_status().processed, 3);
        std::fs::write(&file, format!("{content}\n")).unwrap();
        let s = wait_for(&app, |s| s.processed >= 4);
        assert_eq!(s.already_passing, 2);

        // After stop, further appends are not consumed.
        app.stream_watch_stop();
        assert!(!app.stream_watch_status().running);
        let mut content = std::fs::read_to_string(&file).unwrap();
        content.push_str("{\"inputs\":[50],\"output\":53}\n");
        std::fs::write(&file, &content).unwrap();
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(app.stream_watch_status().processed, 4);

        std::fs::remove_dir_all(&ws).unwrap();
    }
}
