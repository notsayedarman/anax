//! Sense endpoint: run one pooled sense process and return its bounded output.

use crate::engine::image::{body_str, obj, workspace_path};
use crate::engine::state::{ApiError, Daemon};
use anax_core::json::Json;
use anax_core::senses::{SenseKind, SensePool, SenseSpec};
use std::process::Command;

const MAX_CAPTURE: usize = 64 * 1024;

/// Resolve a repository-relative asset against the current directory first,
/// then against the repository root derived from this crate's manifest. The
/// server may be started from anywhere; the assets live in the repo.
fn asset(rel: &str) -> std::path::PathBuf {
    let direct = std::path::PathBuf::from(rel);
    if direct.exists() {
        return direct;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let resolved = root.join(rel);
    if resolved.exists() { resolved } else { direct }
}

fn clip(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.chars().take(MAX_CAPTURE).collect()
}

fn spec_for(kind: SenseKind) -> (SenseSpec, Option<&'static str>) {
    match kind {
        SenseKind::Text => (
            SenseSpec {
                runner: asset("tools/llama.cpp/build/bin/llama-cli"),
                model: asset("models/granite-4.0-h-1b-Q4_K_M.gguf"),
                aux: vec![],
            },
            None,
        ),
        SenseKind::Vision => (
            SenseSpec {
                runner: asset("tools/llama.cpp/build/bin/llama-mtmd-cli"),
                model: asset("models/SmolVLM-256M-Instruct-Q8_0.gguf"),
                aux: vec![asset("models/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf")],
            },
            None,
        ),
        SenseKind::Hearing => (
            SenseSpec {
                runner: asset("tools/whisper.cpp/build/bin/whisper-cli"),
                model: asset("tools/whisper.cpp/models/ggml-base.bin"),
                aux: vec![],
            },
            None,
        ),
        SenseKind::Speech => (
            SenseSpec {
                runner: asset("tools/llama.cpp/build/bin/llama-tts"),
                model: asset("models/Kokoro-82M-F32.gguf"),
                aux: vec![asset("models/mmproj-Kokoro-82M-F16.gguf")],
            },
            Some("wav"),
        ),
    }
}

/// `POST /api/sense {kind,input,output?}`
pub fn sense(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let kind = match body_str(body, "kind")? {
        "text" => SenseKind::Text,
        "vision" => SenseKind::Vision,
        "hearing" => SenseKind::Hearing,
        "speech" => SenseKind::Speech,
        other => return Err(ApiError::bad_request(format!("unknown sense kind {other}"))),
    };
    let input = body_str(body, "input")?;
    let output = body.get("output").and_then(Json::as_str);
    let output_path = match output {
        Some(path) => Some(workspace_path(&app.config.workspace, path)?),
        None => None,
    };
    let (spec, extension) = spec_for(kind);
    let mut pool = SensePool::new();
    pool.configure(kind, spec);
    pool.engage(kind)
        .map_err(|e| ApiError::internal(format!("engage: {e:?}")))?;
    if let Some(ext) = extension
        && !output_path
            .as_ref()
            .is_some_and(|p| p.extension().is_some_and(|e| e == ext))
    {
        return Err(ApiError::bad_request(format!(
            "speech output must be a .{ext} file"
        )));
    }
    let output_text = output_path.as_ref().and_then(|p| p.to_str());
    let cmd = pool
        .command(kind, input, output_text)
        .map_err(|e| ApiError::bad_request(format!("command: {e:?}")))?;

    // Admit the organ against its measured high-water mark before running it.
    // The first run of an organ has no mark yet and is admitted by the device
    // check alone; later runs cannot oversubscribe by a known peak.
    let organ = format!("{kind:?}").to_lowercase();
    let admitted_mib = app
        .state()
        .organ_peaks
        .get(&organ)
        .map(|(vram, _)| *vram)
        .unwrap_or(0);
    let mut admitted: Option<String> = None;
    if admitted_mib > 0 {
        let object = format!("sense:{organ}");
        let device_free = app
            .state()
            .device_free_override
            .or_else(crate::engine::state::probe_device_free_mib);
        let mut state = app.state();
        let handle = state
            .residency
            .admit(object.clone(), admitted_mib)
            .map_err(|e| {
                ApiError::conflict(format!("cannot admit {object} ({admitted_mib} MiB): {e:?}"))
            })?;
        state
            .residency
            .load_to_host(&handle)
            .map_err(|e| ApiError::conflict(format!("cannot place {object}: {e:?}")))?;
        let transfer = match device_free {
            Some(free) => state
                .residency
                .begin_transfer_to_device_with_free(&handle, free),
            None => state.residency.begin_transfer_to_device(&handle),
        };
        if let Err(e) = transfer {
            state.residency.evict(&object);
            return Err(ApiError::conflict(format!(
                "cannot admit {object} ({admitted_mib} MiB): {e:?}"
            )));
        }
        state
            .residency
            .complete_transfer(&handle)
            .map_err(|e| ApiError::conflict(format!("cannot place {object}: {e:?}")))?;
        admitted = Some(object);
    }

    let mut command = Command::new(&cmd[0]);
    command.args(&cmd[1..]);
    let measured = crate::procstat::run_measured(command, true)
        .map_err(|e| ApiError::internal(format!("spawn {}: {e}", cmd[0])))?;
    pool.release();
    if let Some(object) = &admitted {
        app.state().residency.evict(object);
    }
    {
        let mut state = app.state();
        let peak = state.organ_peaks.entry(organ).or_insert((0, 0));
        peak.0 = peak.0.max(measured.peak_vram_mib);
        peak.1 = peak.1.max(measured.peak_rss_kib);
    }
    Ok(obj(vec![
        ("kind", Json::Str(format!("{kind:?}"))),
        (
            "exitCode",
            Json::Num(measured.status.code().unwrap_or(-1) as f64),
        ),
        ("stdout", Json::Str(clip(&measured.stdout))),
        ("stderr", Json::Str(clip(&measured.stderr))),
        ("wallMs", Json::Num(measured.wall.as_millis() as f64)),
        ("peakRssKib", Json::Num(measured.peak_rss_kib as f64)),
        ("peakVramMib", Json::Num(measured.peak_vram_mib as f64)),
        ("admittedMib", Json::Num(admitted_mib as f64)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::EngineConfig;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-s-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(workspace: &std::path::Path) -> Daemon {
        Daemon::new(EngineConfig::for_test(workspace.to_path_buf()))
    }

    fn body(pairs: Vec<(&str, Json)>) -> Json {
        obj(pairs)
    }

    #[test]
    fn rejects_unknown_kind_and_missing_input() {
        let ws = temp_workspace("bad");
        let app = app_in(&ws);
        assert_eq!(
            sense(
                &app,
                &body(vec![
                    ("kind", Json::Str("smell".into())),
                    ("input", Json::Str("x".into()))
                ])
            )
            .unwrap_err()
            .status,
            400
        );
        assert_eq!(
            sense(&app, &body(vec![("kind", Json::Str("text".into()))]))
                .unwrap_err()
                .status,
            400
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn speech_output_is_confined_and_typed() {
        let ws = temp_workspace("speech");
        let app = app_in(&ws);
        let escape = sense(
            &app,
            &body(vec![
                ("kind", Json::Str("speech".into())),
                ("input", Json::Str("hello".into())),
                ("output", Json::Str("/tmp/escape.wav".into())),
            ]),
        );
        assert_eq!(escape.unwrap_err().status, 400);
        let wrong_type = sense(
            &app,
            &body(vec![
                ("kind", Json::Str("speech".into())),
                ("input", Json::Str("hello".into())),
                ("output", Json::Str("out.mp3".into())),
            ]),
        );
        assert_eq!(wrong_type.unwrap_err().status, 400);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn text_sense_runs_the_generator_when_present() {
        let ws = temp_workspace("text");
        let app = app_in(&ws);
        let runner = asset("tools/llama.cpp/build/bin/llama-cli");
        let model = asset("models/granite-4.0-h-1b-Q4_K_M.gguf");
        if !runner.exists() || !model.exists() {
            eprintln!("skip: generator not present");
            std::fs::remove_dir_all(&ws).unwrap();
            return;
        }
        let reply = sense(
            &app,
            &body(vec![
                ("kind", Json::Str("text".into())),
                ("input", Json::Str("Say: hello".into())),
            ]),
        )
        .unwrap();
        assert_eq!(reply.get("exitCode").and_then(Json::as_f64), Some(0.0));
        assert!(
            !reply
                .get("stdout")
                .and_then(Json::as_str)
                .unwrap()
                .is_empty()
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }
}

#[cfg(test)]
mod accounting_tests {
    use super::*;

    #[test]
    fn known_organ_peak_over_budget_refuses_before_running() {
        let dir = std::env::temp_dir().join(format!("anax-sense-acc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = Daemon::new(crate::engine::state::EngineConfig::for_test(dir.clone()));
        app.state().device_free_override = Some(2048);
        app.state().organ_peaks.insert("text".into(), (5000, 0));
        let err = sense(
            &app,
            &obj(vec![
                ("kind", Json::Str("text".into())),
                ("input", Json::Str("hi".into())),
            ]),
        )
        .unwrap_err();
        assert_eq!(err.status, 409);
        assert!(
            err.message.contains("cannot admit sense:text"),
            "{}",
            err.message
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
