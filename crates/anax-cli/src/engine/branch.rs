//! Branch and resource endpoints: memory branches over one identity, and
//! explicit VRAM admission.

use crate::engine::image::{body_str, body_usize, obj};
use crate::engine::state::{Active, ApiError, Daemon, Event, RuntimeState};
use anax_core::branch::BranchError;
use anax_core::json::Json;

fn active_json(active: &Active) -> Json {
    match active {
        Active::Base => Json::Str("base".into()),
        Active::Branch(id) => Json::Str(id.clone()),
    }
}

fn branch_error(e: BranchError) -> ApiError {
    match e {
        BranchError::Unknown(id) => ApiError::not_found(format!("unknown branch {id}")),
        BranchError::ReadOnly(id) => {
            ApiError::conflict(format!("branch {id} is a read-only snapshot"))
        }
        BranchError::AlreadyExists(id) => ApiError::conflict(format!("branch {id} already exists")),
    }
}

fn kv_open(state: &RuntimeState) -> bool {
    #[cfg(feature = "kv")]
    {
        state.kv.is_some()
    }
    #[cfg(not(feature = "kv"))]
    {
        let _ = state;
        false
    }
}

fn kv_has(state: &RuntimeState, id: &str) -> bool {
    #[cfg(feature = "kv")]
    {
        state
            .kv
            .as_ref()
            .map(|kv| kv.sequence(id).is_some())
            .unwrap_or(false)
    }
    #[cfg(not(feature = "kv"))]
    {
        let _ = (state, id);
        false
    }
}

/// One branch name covers both halves: the Mind Image overlay and, when a KV
/// context is open, the KV sequence of the same name. The mirroring is
/// best-effort across the two in-memory halves: a failure is reported, never
/// silently half-done.
#[cfg(feature = "kv")]
mod mirror {
    use super::*;

    pub fn fork(state: &mut RuntimeState, parent: &str, id: &str) -> Result<(), ApiError> {
        if let Some(kv) = state.kv.as_mut()
            && !kv.fork(parent, id)
        {
            return Err(ApiError::conflict(format!(
                "KV cannot fork {parent} into {id}"
            )));
        }
        Ok(())
    }

    pub fn snapshot(state: &mut RuntimeState, id: &str) -> Result<(), ApiError> {
        if let Some(kv) = state.kv.as_mut()
            && !kv.snapshot(id)
        {
            return Err(ApiError::conflict(format!("KV cannot snapshot {id}")));
        }
        Ok(())
    }

    pub fn rollback(state: &mut RuntimeState, id: &str) -> Result<(), ApiError> {
        if let Some(kv) = state.kv.as_mut()
            && kv.snapshot_size_bytes(id).is_some()
            && !kv.rollback(id)
        {
            return Err(ApiError::conflict(format!("KV cannot roll back {id}")));
        }
        Ok(())
    }

    pub fn evict(state: &mut RuntimeState, id: &str) {
        if let Some(kv) = state.kv.as_mut() {
            kv.evict(id);
        }
    }
}

#[cfg(not(feature = "kv"))]
mod mirror {
    use super::*;

    pub fn fork(_: &mut RuntimeState, _: &str, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    pub fn snapshot(_: &mut RuntimeState, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    pub fn rollback(_: &mut RuntimeState, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    pub fn evict(_: &mut RuntimeState, _: &str) {}
}

/// `GET /api/branch`
pub fn branch_json(app: &Daemon) -> Result<Json, ApiError> {
    let state = app.state();
    let store = state
        .store
        .as_ref()
        .ok_or_else(|| ApiError::conflict("no image is open"))?;
    let branches: Vec<Json> = store
        .ids()
        .iter()
        .filter_map(|id| {
            store.get(id).map(|b| {
                obj(vec![
                    ("id", Json::Str(id.clone())),
                    (
                        "parent",
                        b.parent.clone().map(Json::Str).unwrap_or(Json::Null),
                    ),
                    ("readOnly", Json::Bool(b.read_only)),
                    (
                        "facets",
                        Json::Num(b.overlay.values().map(|v| v.len()).sum::<usize>() as f64),
                    ),
                    ("kv", Json::Bool(kv_has(&state, id))),
                ])
            })
        })
        .collect();
    let overlay_seq = match &state.active {
        Active::Base => 0,
        Active::Branch(id) => *state.branch_seq.get(id).unwrap_or(&0),
    };
    Ok(obj(vec![
        ("active", active_json(&state.active)),
        ("overlaySeq", Json::Num(overlay_seq as f64)),
        ("kvOpen", Json::Bool(kv_open(&state))),
        ("branches", Json::Arr(branches)),
    ]))
}

/// `POST /api/branch {op:"fork"|"snapshot"|"rollback"|"evict"|"switch", id?, parent?}`
///
/// One branch name covers both memory halves: fork, snapshot, rollback and
/// evict are mirrored into the KV context when one is open (see `mirror`).
pub fn branch_op(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let op = body_str(body, "op")?;
    let id = body.get("id").and_then(Json::as_str);
    let parent = body.get("parent").and_then(Json::as_str);
    let mut state = app.state();
    match op {
        "fork" => {
            let id = id.ok_or_else(|| ApiError::bad_request("fork needs an id"))?;
            {
                let store = state
                    .store
                    .as_mut()
                    .ok_or_else(|| ApiError::conflict("no image is open"))?;
                store
                    .fork(id, parent.map(str::to_string))
                    .map_err(branch_error)?;
            }
            if let Err(e) = mirror::fork(&mut state, parent.unwrap_or("main"), id) {
                if let Some(store) = state.store.as_mut() {
                    store.evict(id);
                }
                return Err(e);
            }
        }
        "snapshot" => {
            let id = id.ok_or_else(|| ApiError::bad_request("snapshot needs an id"))?;
            state
                .store
                .as_mut()
                .ok_or_else(|| ApiError::conflict("no image is open"))?
                .snapshot(id)
                .map_err(branch_error)?;
            mirror::snapshot(&mut state, id)?;
        }
        "rollback" => {
            let id = id.ok_or_else(|| ApiError::bad_request("rollback needs an id"))?;
            mirror::rollback(&mut state, id)?;
            state
                .store
                .as_mut()
                .ok_or_else(|| ApiError::conflict("no image is open"))?
                .rollback(id)
                .map_err(branch_error)?;
        }
        "evict" => {
            let id = id.ok_or_else(|| ApiError::bad_request("evict needs an id"))?;
            {
                let store = state
                    .store
                    .as_ref()
                    .ok_or_else(|| ApiError::conflict("no image is open"))?;
                let has_child = store.ids().iter().any(|b| {
                    store
                        .get(b)
                        .map(|branch| branch.parent.as_deref() == Some(id))
                        .unwrap_or(false)
                });
                if store.get(id).is_none() || has_child {
                    return Err(ApiError::conflict("branch is unknown or still has a child"));
                }
            }
            mirror::evict(&mut state, id);
            state.store.as_mut().unwrap().evict(id);
            if matches!(&state.active, Active::Branch(a) if a == id) {
                state.active = Active::Base;
            }
        }
        "switch" => {
            let id = id.ok_or_else(|| ApiError::bad_request("switch needs an id"))?;
            let store = state
                .store
                .as_ref()
                .ok_or_else(|| ApiError::conflict("no image is open"))?;
            if id != "base" && store.get(id).is_none() {
                return Err(ApiError::not_found(format!("unknown branch {id}")));
            }
            state.active = match id {
                "base" => Active::Base,
                other => Active::Branch(other.to_string()),
            };
        }
        other => return Err(ApiError::bad_request(format!("unknown op {other}"))),
    }
    let active = state.active.clone();
    drop(state);
    app.emit(Event::new(
        "branch.changed",
        obj(vec![
            ("op", Json::Str(op.into())),
            ("active", active_json(&active)),
        ]),
    ));
    branch_json(app)
}

fn resource_json_of(state: &crate::engine::state::RuntimeState) -> Json {
    let objects: Vec<Json> = state
        .residency
        .objects()
        .into_iter()
        .map(|(name, r)| {
            obj(vec![
                ("name", Json::Str(name)),
                ("state", Json::Str(format!("{:?}", r.replica))),
                ("mib", Json::Num(r.mib as f64)),
                ("generation", Json::Num(r.generation as f64)),
            ])
        })
        .collect();
    let peaks: Vec<Json> = state
        .organ_peaks
        .iter()
        .map(|(name, (vram, rss))| {
            obj(vec![
                ("name", Json::Str(name.clone())),
                ("peakVramMib", Json::Num(*vram as f64)),
                ("peakRssKib", Json::Num(*rss as f64)),
            ])
        })
        .collect();
    let mut pairs = vec![
        ("usedMib", Json::Num(state.residency.used_vram_mib() as f64)),
        (
            "availableMib",
            Json::Num(state.residency.available_vram_mib() as f64),
        ),
        ("objects", Json::Arr(objects)),
        ("organPeaks", Json::Arr(peaks)),
        (
            "engineRssMib",
            Json::Num(crate::procstat::self_rss_kib() as f64 / 1024.0),
        ),
    ];
    if let Some(free) = state
        .device_free_override
        .or_else(crate::engine::state::probe_device_free_mib)
    {
        pairs.push(("deviceFreeMib", Json::Num(free as f64)));
    }
    obj(pairs)
}

/// `GET /api/resource`
pub fn resource_json(app: &Daemon) -> Result<Json, ApiError> {
    let state = app.state();
    Ok(resource_json_of(&state))
}

/// `POST /api/resource/admit {name,mib}`: register and place on the device,
/// or refuse with the numbers and change nothing.
pub fn admit(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?.to_string();
    let mib = body_usize(body, "mib")?.unwrap_or(0);
    if mib == 0 {
        return Err(ApiError::bad_request("mib must be positive"));
    }
    let device_free = app
        .state()
        .device_free_override
        .or_else(crate::engine::state::probe_device_free_mib);
    let mut state = app.state();
    let handle = state
        .residency
        .admit(name.clone(), mib as u32)
        .map_err(|e| ApiError::conflict(format!("{e:?}")))?;
    state
        .residency
        .load_to_host(&handle)
        .map_err(|e| ApiError::conflict(format!("{e:?}")))?;
    let transfer = match device_free {
        Some(free) => state
            .residency
            .begin_transfer_to_device_with_free(&handle, free),
        None => state.residency.begin_transfer_to_device(&handle),
    };
    if let Err(e) = transfer {
        state.residency.evict(&name);
        let available = state.residency.available_vram_mib();
        drop(state);
        app.emit(Event::new(
            "budget.refused",
            obj(vec![
                ("name", Json::Str(name.clone())),
                ("mib", Json::Num(mib as f64)),
                ("availableMib", Json::Num(available as f64)),
            ]),
        ));
        return Err(ApiError::conflict(format!(
            "cannot admit {mib} MiB for {name}: {e:?}"
        )));
    }
    state
        .residency
        .complete_transfer(&handle)
        .map_err(|e| ApiError::conflict(format!("{e:?}")))?;
    let reply = resource_json_of(&state);
    let used = state.residency.used_vram_mib();
    let available = state.residency.available_vram_mib();
    drop(state);
    app.emit(Event::new(
        "budget.admitted",
        obj(vec![
            ("name", Json::Str(name)),
            ("mib", Json::Num(mib as f64)),
            ("usedMib", Json::Num(used as f64)),
        ]),
    ));
    let mut map = match reply {
        Json::Obj(map) => map,
        _ => Default::default(),
    };
    map.insert("admitted".into(), Json::Bool(true));
    map.insert("availableAfter".into(), Json::Num(available as f64));
    if let Some(free) = device_free {
        map.insert("deviceFreeMib".into(), Json::Num(free as f64));
    }
    Ok(Json::Obj(map))
}

/// `POST /api/resource/release {name}`
pub fn release(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let name = body_str(body, "name")?;
    let mut state = app.state();
    let freed = state
        .residency
        .evict(name)
        .ok_or_else(|| ApiError::not_found(format!("unknown object {name}")))?;
    let reply = resource_json_of(&state);
    drop(state);
    app.emit(Event::new(
        "budget.released",
        obj(vec![
            ("name", Json::Str(name.into())),
            ("mib", Json::Num(freed.mib as f64)),
        ]),
    ));
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::EngineConfig;
    use anax_core::image::Facet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-b-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(workspace: &std::path::Path) -> Daemon {
        let app = Daemon::new(EngineConfig::for_test(workspace.to_path_buf()));
        app.state().device_free_override = Some(2048);
        app
    }

    fn open_new(app: &Daemon) {
        crate::engine::image::create(app, &obj(vec![("path", Json::Str("mind.mosaic".into()))]))
            .unwrap();
    }

    fn body(pairs: Vec<(&str, Json)>) -> Json {
        obj(pairs)
    }

    fn add_note(app: &Daemon, text: &str) -> Result<u64, ApiError> {
        crate::engine::image::mutate(app, |image| {
            let id = image.ledger.len() as u64 + 1;
            image.add_facet(
                "scratch/notes",
                Facet {
                    id,
                    kind: anax_core::image::FacetKind::Belief,
                    name: format!("note{id}"),
                    content: text.into(),
                    verified: false,
                },
            );
            image.append_ledger("scratch.note", text);
            Ok(image.ledger.len() as u64)
        })
    }

    #[test]
    fn fork_isolates_writes_and_leaves_the_base_file_alone() {
        let ws = temp_workspace("fork");
        let app = app_in(&ws);
        open_new(&app);
        let before = std::fs::read(ws.join("mind.mosaic")).unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("fork".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("switch".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        add_note(&app, "inside").unwrap();
        assert_eq!(std::fs::read(ws.join("mind.mosaic")).unwrap(), before);
        let state = app.state();
        let store = state.store.as_ref().unwrap();
        assert!(store.view("a").unwrap().contains_key("scratch/notes"));
        assert!(!store.base().compartments.contains_key("scratch/notes"));
        drop(state);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn snapshot_refuses_writes_and_rollback() {
        let ws = temp_workspace("snap");
        let app = app_in(&ws);
        open_new(&app);
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("fork".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("snapshot".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("switch".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        assert_eq!(add_note(&app, "x").unwrap_err().status, 409);
        assert_eq!(
            branch_op(
                &app,
                &body(vec![
                    ("op", Json::Str("rollback".into())),
                    ("id", Json::Str("a".into()))
                ])
            )
            .unwrap_err()
            .status,
            409
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn rollback_restores_the_fork_time_overlay() {
        let ws = temp_workspace("roll");
        let app = app_in(&ws);
        open_new(&app);
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("fork".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("switch".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        add_note(&app, "x").unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("rollback".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        let list = branch_json(&app).unwrap();
        let branches = list.get("branches").and_then(Json::as_array).unwrap();
        assert_eq!(branches[0].get("facets").and_then(Json::as_f64), Some(0.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn evict_refuses_while_a_child_exists() {
        let ws = temp_workspace("evict");
        let app = app_in(&ws);
        open_new(&app);
        for (id, parent) in [("a", None), ("b", Some("a"))] {
            let mut fields = vec![
                ("op", Json::Str("fork".into())),
                ("id", Json::Str(id.into())),
            ];
            if let Some(p) = parent {
                fields.push(("parent", Json::Str(p.into())));
            }
            branch_op(&app, &body(fields)).unwrap();
        }
        let refuse = branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("evict".into())),
                ("id", Json::Str("a".into())),
            ]),
        );
        assert_eq!(refuse.unwrap_err().status, 409);
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("evict".into())),
                ("id", Json::Str("b".into())),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("evict".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn switch_to_unknown_branch_is_404_and_save_on_branch_is_refused() {
        let ws = temp_workspace("switch");
        let app = app_in(&ws);
        open_new(&app);
        assert_eq!(
            branch_op(
                &app,
                &body(vec![
                    ("op", Json::Str("switch".into())),
                    ("id", Json::Str("nope".into()))
                ])
            )
            .unwrap_err()
            .status,
            404
        );
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("fork".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &body(vec![
                ("op", Json::Str("switch".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        assert_eq!(crate::engine::image::save(&app).unwrap_err().status, 409);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn budget_refuses_oversubscription_and_emits_an_event() {
        let ws = temp_workspace("budget");
        let app = app_in(&ws);
        admit(
            &app,
            &body(vec![
                ("name", Json::Str("big".into())),
                ("mib", Json::Num(1400.0)),
            ]),
        )
        .unwrap();
        let rx = app.subscribe();
        let refused = admit(
            &app,
            &body(vec![
                ("name", Json::Str("more".into())),
                ("mib", Json::Num(700.0)),
            ]),
        );
        assert_eq!(refused.unwrap_err().status, 409);
        let event = rx.try_recv().unwrap();
        assert_eq!(event.name, "budget.refused");
        // The refused object left no state behind.
        let resource = resource_json(&app).unwrap();
        assert_eq!(resource.get("usedMib").and_then(Json::as_f64), Some(1400.0));
        assert_eq!(
            resource
                .get("objects")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(1)
        );
        release(&app, &body(vec![("name", Json::Str("big".into()))])).unwrap();
        admit(
            &app,
            &body(vec![
                ("name", Json::Str("more".into())),
                ("mib", Json::Num(700.0)),
            ]),
        )
        .unwrap();
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn device_free_memory_refuses_admission() {
        let ws = temp_workspace("devmem");
        let app = app_in(&ws);
        app.state().device_free_override = Some(100);
        let refused = admit(
            &app,
            &body(vec![
                ("name", Json::Str("big".into())),
                ("mib", Json::Num(700.0)),
            ]),
        );
        assert_eq!(refused.unwrap_err().status, 409);
        let resource = resource_json(&app).unwrap();
        assert_eq!(resource.get("usedMib").and_then(Json::as_f64), Some(0.0));
        assert_eq!(
            resource
                .get("objects")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(0)
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn duplicate_admission_is_a_conflict() {
        let ws = temp_workspace("dup");
        let app = app_in(&ws);
        admit(
            &app,
            &body(vec![
                ("name", Json::Str("x".into())),
                ("mib", Json::Num(10.0)),
            ]),
        )
        .unwrap();
        assert_eq!(
            admit(
                &app,
                &body(vec![
                    ("name", Json::Str("x".into())),
                    ("mib", Json::Num(10.0))
                ])
            )
            .unwrap_err()
            .status,
            409
        );
        assert_eq!(
            release(&app, &body(vec![("name", Json::Str("nope".into()))]))
                .unwrap_err()
                .status,
            404
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }
}

#[cfg(test)]
mod accounting_tests {
    use super::*;

    #[test]
    fn resource_view_reports_peaks_and_engine_rss() {
        let dir = std::env::temp_dir().join(format!("anax-res-acc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = Daemon::new(crate::engine::state::EngineConfig::for_test(dir.clone()));
        app.state().device_free_override = Some(1500);
        app.state().organ_peaks.insert("vision".into(), (640, 2048));
        let reply = resource_json(&app).unwrap();
        assert_eq!(
            reply.get("deviceFreeMib").and_then(Json::as_f64),
            Some(1500.0)
        );
        assert!(reply.get("engineRssMib").is_some());
        let peaks = reply.get("organPeaks").and_then(Json::as_array).unwrap();
        assert_eq!(peaks.len(), 1);
        assert_eq!(
            peaks[0].get("peakVramMib").and_then(Json::as_f64),
            Some(640.0)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(all(test, feature = "kv"))]
mod unified_tests {
    use super::*;

    #[test]
    fn one_fork_spans_the_image_and_the_kv_state() {
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        if !repo.join("models/granite-4.0-h-1b-Q4_K_M.gguf").exists() {
            eprintln!("skip: model not found");
            return;
        }
        let app = Daemon::new(crate::engine::state::EngineConfig::for_test(repo.clone()));
        app.state().device_free_override = Some(2048);
        let dir = repo.join("target/unified-branch-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        crate::engine::image::create(
            &app,
            &obj(vec![(
                "path",
                Json::Str("target/unified-branch-test/mind.anax".into()),
            )]),
        )
        .unwrap();
        crate::engine::kv::open(
            &app,
            &obj(vec![
                (
                    "model",
                    Json::Str("models/granite-4.0-h-1b-Q4_K_M.gguf".into()),
                ),
                ("nCtx", Json::Num(512.0)),
                ("nSeqMax", Json::Num(4.0)),
            ]),
        )
        .unwrap();

        // One fork creates the branch in both halves.
        branch_op(
            &app,
            &obj(vec![
                ("op", Json::Str("fork".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        {
            let state = app.state();
            assert!(state.store.as_ref().unwrap().get("a").is_some());
            assert!(
                state.kv.as_ref().unwrap().sequence("a").is_some(),
                "the same fork exists in the KV half"
            );
        }

        // Give the KV branch some state, then one snapshot marks both.
        crate::engine::kv::decode(
            &app,
            &obj(vec![
                ("name", Json::Str("a".into())),
                ("token", Json::Num(1.0)),
                ("pos", Json::Num(0.0)),
            ]),
        )
        .unwrap();
        branch_op(
            &app,
            &obj(vec![
                ("op", Json::Str("snapshot".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        {
            let state = app.state();
            assert!(state.store.as_ref().unwrap().get("a").unwrap().read_only);
            assert!(state.kv.as_ref().unwrap().snapshot_size_bytes("a").unwrap() > 0);
        }

        // One eviction removes both.
        branch_op(
            &app,
            &obj(vec![
                ("op", Json::Str("evict".into())),
                ("id", Json::Str("a".into())),
            ]),
        )
        .unwrap();
        {
            let state = app.state();
            assert!(state.store.as_ref().unwrap().get("a").is_none());
            assert!(state.kv.as_ref().unwrap().sequence("a").is_none());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
