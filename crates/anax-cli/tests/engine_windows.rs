//! Windows daemon lifecycle over the TCP loopback transport.
//!
//! Unix hosts have `socket_line_protocol_answers_one_request` for the Unix
//! socket path; this is the equivalent end-to-end check for the fallback:
//! start the real daemon, talk to it, stop it. It only runs on Windows.
#![cfg(windows)]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn anax() -> Command {
    Command::new(env!("CARGO_BIN_EXE_anax"))
}

#[test]
fn engine_starts_serves_and_stops_over_tcp() {
    let dir = std::env::temp_dir().join(format!("anax-win-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("engine.sock");

    let mut child = anax()
        .args(["engine", "run", "--socket"])
        .arg(&socket)
        .arg("--workspace")
        .arg(&dir)
        .args(["--vram-mib", "1024", "--reserve-mib", "64"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn the engine");

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut ready = false;
    while Instant::now() < deadline {
        let out = anax()
            .args(["engine", "status", "--socket"])
            .arg(&socket)
            .output()
            .expect("engine status");
        if String::from_utf8_lossy(&out.stdout).contains("running") {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(
        ready,
        "the engine did not become ready on the TCP transport"
    );

    let health = anax()
        .args(["engine", "health", "--socket"])
        .arg(&socket)
        .output()
        .expect("engine health");
    assert!(
        health.status.success(),
        "{}",
        String::from_utf8_lossy(&health.stderr)
    );
    assert!(String::from_utf8_lossy(&health.stdout).contains("version"));

    let stop = anax()
        .args(["engine", "stop", "--socket"])
        .arg(&socket)
        .output()
        .expect("engine stop");
    assert!(
        stop.status.success(),
        "{}",
        String::from_utf8_lossy(&stop.stderr)
    );
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
