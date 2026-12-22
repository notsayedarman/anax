//! In-process KV context and branch metadata, with real allocation accounting.
//!
//! Enabled by the `kv` feature because it links llama.cpp. The model and the
//! context allocation are admitted into the residency table with the sizes
//! llama.cpp reports, checked against both the policy budget and the device's
//! free memory. Branch operations are metadata over that one fixed context
//! allocation (llama.cpp allocates the KV cache at load, not per branch).

use crate::engine::image::{body_str, body_usize, obj, workspace_path};
use crate::engine::state::{ApiError, Daemon};
use anax_core::json::Json;

fn mib(bytes: u64) -> u32 {
    (bytes / (1024 * 1024)) as u32
}

fn no_context() -> ApiError {
    ApiError::conflict("no KV context is open")
}

/// Admit an object of `mib` into VRAM, refusing with the budget numbers.
fn place(app: &Daemon, name: &str, mib: u32) -> Result<(), ApiError> {
    let device_free = app
        .state()
        .device_free_override
        .or_else(crate::engine::state::probe_device_free_mib);
    let mut state = app.state();
    let handle = state
        .residency
        .admit(name.to_string(), mib)
        .map_err(|e| ApiError::conflict(format!("cannot admit {name} ({mib} MiB): {e:?}")))?;
    state
        .residency
        .load_to_host(&handle)
        .map_err(|e| ApiError::conflict(format!("cannot place {name}: {e:?}")))?;
    let transfer = match device_free {
        Some(free) => state
            .residency
            .begin_transfer_to_device_with_free(&handle, free),
        None => state.residency.begin_transfer_to_device(&handle),
    };
    if let Err(e) = transfer {
        state.residency.evict(name);
        return Err(ApiError::conflict(format!(
            "cannot admit {name} ({mib} MiB): {e:?}"
        )));
    }
    state
        .residency
        .complete_transfer(&handle)
        .map_err(|e| ApiError::conflict(format!("cannot place {name}: {e:?}")))?;
    Ok(())
}

/// `POST /api/kv/open {model,nCtx?,nBatch?,nSeqMax?,threads?}`
pub fn open(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let model = workspace_path(&app.config.workspace, body_str(body, "model")?)?;
    let n_ctx = body_usize(body, "nCtx")?.unwrap_or(4096) as i32;
    let n_batch = body_usize(body, "nBatch")?.unwrap_or(512) as i32;
    let n_seq = body_usize(body, "nSeqMax")?.unwrap_or(8) as i32;
    let threads = body_usize(body, "threads")?.unwrap_or(4) as i32;
    if app.state().kv.is_some() {
        return Err(ApiError::conflict("a KV context is already open"));
    }
    let path = model
        .to_str()
        .ok_or_else(|| ApiError::bad_request("model path is not UTF-8"))?;
    let kv = anax_kv::BranchingKv::load(path, n_ctx, n_batch, n_seq, threads)
        .ok_or_else(|| ApiError::bad_request(format!("cannot load model {}", model.display())))?;
    let model_mib = mib(kv.model_size_bytes());
    let context_mib = mib(kv.context_size_bytes());
    place(app, "kv:model", model_mib)?;
    if let Err(e) = place(app, "kv:context", context_mib) {
        app.state().residency.evict("kv:model");
        return Err(e);
    }
    let used = {
        let mut state = app.state();
        state.kv = Some(kv);
        state.residency.used_vram_mib()
    };
    app.emit(crate::engine::state::Event::new(
        "kv.opened",
        obj(vec![
            ("modelMib", Json::Num(model_mib as f64)),
            ("contextMib", Json::Num(context_mib as f64)),
        ]),
    ));
    Ok(obj(vec![
        ("model", Json::Str(model.display().to_string())),
        ("modelMib", Json::Num(model_mib as f64)),
        ("contextMib", Json::Num(context_mib as f64)),
        ("residentMib", Json::Num((model_mib + context_mib) as f64)),
        ("residencyUsedMib", Json::Num(used as f64)),
        ("branches", Json::Arr(vec![Json::Str("main".into())])),
    ]))
}

/// `POST /api/kv/fork {name,parent?}`
pub fn fork(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?;
    let parent = body.get("parent").and_then(Json::as_str).unwrap_or("main");
    let mut state = app.state();
    let kv = state.kv.as_mut().ok_or_else(no_context)?;
    if !kv.fork(parent, name) {
        return Err(ApiError::conflict(format!(
            "cannot fork {parent} into {name} (duplicate or no free sequence)"
        )));
    }
    Ok(obj(vec![
        ("name", Json::Str(name.into())),
        ("parent", Json::Str(parent.into())),
        ("seq", Json::Num(kv.sequence(name).unwrap_or(-1) as f64)),
        ("version", Json::Num(kv.version(name).unwrap_or(0) as f64)),
        (
            "stateMib",
            Json::Num(mib(kv.state_size_bytes(name).unwrap_or(0)) as f64),
        ),
    ]))
}

/// `POST /api/kv/decode {name,token,pos}`
pub fn decode(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?;
    let token =
        body_usize(body, "token")?.ok_or_else(|| ApiError::bad_request("token required"))? as i32;
    let pos = body_usize(body, "pos")?.ok_or_else(|| ApiError::bad_request("pos required"))? as i32;
    let mut state = app.state();
    let kv = state.kv.as_mut().ok_or_else(no_context)?;
    let logits = kv
        .decode(name, token, pos)
        .ok_or_else(|| ApiError::conflict(format!("decode failed on {name}")))?;
    let (argmax, value) = logits.iter().enumerate().fold(
        (0usize, f32::MIN),
        |(bi, bv), (i, &v)| {
            if v > bv { (i, v) } else { (bi, bv) }
        },
    );
    Ok(obj(vec![
        ("branch", Json::Str(name.into())),
        ("argmax", Json::Num(argmax as f64)),
        ("value", Json::Num(value as f64)),
        ("nVocab", Json::Num(logits.len() as f64)),
        ("version", Json::Num(kv.version(name).unwrap_or(0) as f64)),
        (
            "stateMib",
            Json::Num(mib(kv.state_size_bytes(name).unwrap_or(0)) as f64),
        ),
    ]))
}

/// `POST /api/kv/snapshot {name}`
pub fn snapshot(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?;
    let mut state = app.state();
    let kv = state.kv.as_mut().ok_or_else(no_context)?;
    if !kv.snapshot(name) {
        return Err(ApiError::conflict(format!("cannot snapshot {name}")));
    }
    Ok(obj(vec![
        ("name", Json::Str(name.into())),
        ("version", Json::Num(kv.version(name).unwrap_or(0) as f64)),
        (
            "snapshotMib",
            Json::Num(mib(kv.snapshot_size_bytes(name).unwrap_or(0)) as f64),
        ),
    ]))
}

/// `POST /api/kv/rollback {name}`
pub fn rollback(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?;
    let mut state = app.state();
    let kv = state.kv.as_mut().ok_or_else(no_context)?;
    if !kv.rollback(name) {
        return Err(ApiError::conflict(format!(
            "cannot roll back {name} (no snapshot)"
        )));
    }
    Ok(obj(vec![
        ("name", Json::Str(name.into())),
        ("version", Json::Num(kv.version(name).unwrap_or(0) as f64)),
        (
            "stateMib",
            Json::Num(mib(kv.state_size_bytes(name).unwrap_or(0)) as f64),
        ),
    ]))
}

/// `POST /api/kv/evict {name}`
pub fn evict(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?;
    let mut state = app.state();
    let kv = state.kv.as_mut().ok_or_else(no_context)?;
    if !kv.evict(name) {
        return Err(ApiError::conflict(format!(
            "cannot evict {name} (unknown or the root branch)"
        )));
    }
    Ok(obj(vec![
        ("name", Json::Str(name.into())),
        ("evicted", Json::Bool(true)),
        (
            "branches",
            Json::Arr(kv.names().into_iter().map(Json::Str).collect()),
        ),
    ]))
}

/// `POST /api/kv/close`
pub fn close(app: &Daemon) -> Result<Json, ApiError> {
    let mut state = app.state();
    if state.kv.take().is_none() {
        return Err(no_context());
    }
    state.residency.evict("kv:context");
    state.residency.evict("kv:model");
    let used = state.residency.used_vram_mib();
    Ok(obj(vec![
        ("closed", Json::Bool(true)),
        ("residencyUsedMib", Json::Num(used as f64)),
    ]))
}

/// `GET /api/kv`
pub fn show(app: &Daemon) -> Result<Json, ApiError> {
    let state = app.state();
    let kv = state.kv.as_ref().ok_or_else(no_context)?;
    let branches: Vec<Json> = kv
        .names()
        .into_iter()
        .map(|name| {
            obj(vec![
                ("name", Json::Str(name.clone())),
                ("seq", Json::Num(kv.sequence(&name).unwrap_or(-1) as f64)),
                ("version", Json::Num(kv.version(&name).unwrap_or(0) as f64)),
                (
                    "stateMib",
                    Json::Num(mib(kv.state_size_bytes(&name).unwrap_or(0)) as f64),
                ),
                (
                    "snapshotMib",
                    Json::Num(mib(kv.snapshot_size_bytes(&name).unwrap_or(0)) as f64),
                ),
            ])
        })
        .collect();
    Ok(obj(vec![
        ("modelMib", Json::Num(mib(kv.model_size_bytes()) as f64)),
        ("contextMib", Json::Num(mib(kv.context_size_bytes()) as f64)),
        ("residentMib", Json::Num(mib(kv.resident_bytes()) as f64)),
        (
            "residencyUsedMib",
            Json::Num(state.residency.used_vram_mib() as f64),
        ),
        ("branches", Json::Arr(branches)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::EngineConfig;

    fn model_path() -> Option<String> {
        let path = std::env::var("MOSAIC_MODEL")
            .unwrap_or_else(|_| "models/granite-4.0-h-1b-Q4_K_M.gguf".to_string());
        if std::path::Path::new(&path).exists() {
            Some(path)
        } else {
            None
        }
    }

    #[test]
    fn daemon_hosts_a_kv_context_and_accounts_for_it() {
        let Some(model) = model_path() else {
            eprintln!("skip: model not found");
            return;
        };
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let app = Daemon::new(EngineConfig::for_test(repo));
        app.state().device_free_override = Some(2048);

        let opened = open(
            &app,
            &obj(vec![
                ("model", Json::Str(model)),
                ("nCtx", Json::Num(512.0)),
                ("nSeqMax", Json::Num(4.0)),
            ]),
        )
        .expect("open KV context");
        let model_mib = opened.get("modelMib").and_then(Json::as_f64).unwrap();
        let context_mib = opened.get("contextMib").and_then(Json::as_f64).unwrap();
        assert!(model_mib > 100.0, "real model bytes");
        assert!(context_mib > 0.0, "real context bytes");
        assert!(app.state().residency.used_vram_mib() >= (model_mib + context_mib) as u32);

        let forked = fork(&app, &obj(vec![("name", Json::Str("a".into()))])).expect("fork");
        assert_ne!(forked.get("seq").and_then(Json::as_f64), Some(0.0));

        let decoded = decode(
            &app,
            &obj(vec![
                ("name", Json::Str("a".into())),
                ("token", Json::Num(1.0)),
                ("pos", Json::Num(0.0)),
            ]),
        )
        .expect("decode");
        assert!(decoded.get("argmax").and_then(Json::as_f64).is_some());

        let shown = show(&app).expect("show");
        assert_eq!(
            shown
                .get("branches")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(2)
        );

        evict(&app, &obj(vec![("name", Json::Str("a".into()))])).expect("evict");
        let closed = close(&app).expect("close");
        assert_eq!(
            closed.get("residencyUsedMib").and_then(Json::as_f64),
            Some(0.0)
        );
    }

    #[test]
    fn without_a_context_every_operation_is_a_conflict() {
        let app = Daemon::new(EngineConfig::for_test(std::env::temp_dir()));
        for result in [
            fork(&app, &obj(vec![("name", Json::Str("a".into()))])),
            decode(
                &app,
                &obj(vec![
                    ("name", Json::Str("a".into())),
                    ("token", Json::Num(1.0)),
                    ("pos", Json::Num(0.0)),
                ]),
            ),
            snapshot(&app, &obj(vec![("name", Json::Str("a".into()))])),
            rollback(&app, &obj(vec![("name", Json::Str("a".into()))])),
            evict(&app, &obj(vec![("name", Json::Str("a".into()))])),
            show(&app),
            close(&app),
        ] {
            assert_eq!(result.unwrap_err().status, 409);
        }
    }
}
