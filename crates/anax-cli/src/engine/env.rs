//! Environment session endpoints: open a MiniGrid process, step it, close it,
//! and persist or resume the allocentric map through a Mind Image.

use crate::engine::image::{body_str, body_usize, obj, workspace_path};
use crate::engine::state::{ApiError, Daemon, Event};
use anax_core::image::{Facet, FacetKind, MindImage};
use anax_core::journal;
use anax_core::json::Json;
use anax_env::spatial::{self, SpatialMemory};
use anax_env::{MiniGrid, Observation};

/// One live environment plus the map built from its views.
pub struct EnvSession {
    pub env: MiniGrid,
    pub mem: SpatialMemory,
    pub env_id: String,
    pub seed: u64,
    pub steps: usize,
    pub obs: Observation,
    pub done: bool,
}

impl std::fmt::Debug for EnvSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvSession")
            .field("env_id", &self.env_id)
            .field("seed", &self.seed)
            .field("steps", &self.steps)
            .field("done", &self.done)
            .field("known", &self.mem.known())
            .finish_non_exhaustive()
    }
}

fn observe(mem: &mut SpatialMemory, obs: &Observation) {
    mem.observe(obs.direction, obs.pos, &obs.image, 7, 7, 3);
}

fn observation_json(
    obs: &Observation,
    mem: &SpatialMemory,
    reward: f32,
    done: bool,
    steps: usize,
) -> Json {
    obj(vec![
        ("direction", Json::Num(obs.direction as f64)),
        (
            "pos",
            Json::Arr(vec![
                Json::Num(obs.pos.0 as f64),
                Json::Num(obs.pos.1 as f64),
            ]),
        ),
        (
            "image",
            Json::Arr(obs.image.iter().map(|b| Json::Num(*b as f64)).collect()),
        ),
        ("mission", Json::Str(obs.mission.clone())),
        ("reward", Json::Num(reward as f64)),
        ("done", Json::Bool(done)),
        ("steps", Json::Num(steps as f64)),
        ("mapKnown", Json::Num(mem.known() as f64)),
        ("mapDropped", Json::Num(mem.dropped() as f64)),
    ])
}

/// `POST /api/env/open {envId,mapSize?,seed?}`
pub fn open(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let env_id = body
        .get("envId")
        .and_then(Json::as_str)
        .unwrap_or("MiniGrid-Empty-5x5-v0")
        .to_string();
    let size = body_usize(body, "mapSize")?.unwrap_or(32).max(1);
    let seed = body
        .get("seed")
        .and_then(Json::as_f64)
        .unwrap_or(0xC0FFEE as f64) as u64;
    let mut state = app.state();
    if state.env.is_some() {
        return Err(ApiError::conflict("an environment session is already open"));
    }
    let mut env = MiniGrid::launch(&env_id)
        .map_err(|e| ApiError::internal(format!("launch {env_id}: {e}")))?;
    let obs = env
        .reset(seed)
        .map_err(|e| ApiError::internal(format!("reset: {e}")))?;
    let mut mem = SpatialMemory::new(size, size);
    observe(&mut mem, &obs);
    let reply = observation_json(&obs, &mem, 0.0, false, 0);
    state.env = Some(EnvSession {
        env,
        mem,
        env_id,
        seed,
        steps: 0,
        obs,
        done: false,
    });
    drop(state);
    app.emit(Event::new("env.opened", reply.clone()));
    Ok(reply)
}

/// `POST /api/env/step {action}`
pub fn step(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let action = body
        .get("action")
        .and_then(Json::as_f64)
        .ok_or_else(|| ApiError::bad_request("action must be a number"))?;
    if !(0.0..=6.0).contains(&action) {
        return Err(ApiError::bad_request("action must be in 0..=6"));
    }
    let mut state = app.state();
    let session = state
        .env
        .as_mut()
        .ok_or_else(|| ApiError::conflict("no environment session is open"))?;
    let step = session
        .env
        .step(action as u8)
        .map_err(|e| ApiError::internal(format!("step: {e}")))?;
    session.steps += 1;
    session.done = step.done;
    session.obs = step.observation.clone();
    observe(&mut session.mem, &session.obs);
    let reply = observation_json(
        &session.obs,
        &session.mem,
        step.reward,
        step.done,
        session.steps,
    );
    drop(state);
    app.emit(Event::new("env.observation", reply.clone()));
    Ok(reply)
}

/// `POST /api/env/close`
pub fn close(app: &Daemon) -> Result<Json, ApiError> {
    let mut state = app.state();
    let session = state
        .env
        .take()
        .ok_or_else(|| ApiError::conflict("no environment session is open"))?;
    let steps = session.steps;
    drop(state);
    session.env.close().ok();
    app.emit(Event::new(
        "env.closed",
        obj(vec![("steps", Json::Num(steps as f64))]),
    ));
    Ok(obj(vec![("steps", Json::Num(steps as f64))]))
}

fn map_facet<'a>(image: &'a MindImage, compartment: &str) -> Option<&'a Facet> {
    image.compartments.get(compartment).and_then(|facets| {
        facets
            .iter()
            .filter(|f| f.name == "minigrid/map")
            .max_by_key(|f| f.id)
    })
}

fn signature(mem: &SpatialMemory) -> String {
    format!(
        "known={} views={} dropped={} pos={:?} dir={}",
        mem.known(),
        mem.views(),
        mem.dropped(),
        mem.pos(),
        mem.dir()
    )
}

/// `POST /api/env/map-image {op:"save"|"load"|"resume", image?, compartment?, maxSteps?}`
pub fn map_image(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let op = body_str(body, "op")?;
    if matches!(op, "load" | "resume") && app.state().env.is_none() {
        return Err(ApiError::conflict("no environment session is open"));
    }
    let compartment = body
        .get("compartment")
        .and_then(Json::as_str)
        .unwrap_or("spatial")
        .to_string();
    let explicit_image = body.get("image").and_then(Json::as_str);
    let image_path = match explicit_image {
        Some(raw) => workspace_path(&app.config.workspace, raw)?,
        None => app
            .state()
            .image_path
            .clone()
            .ok_or_else(|| ApiError::conflict("no active image and no image path given"))?,
    };
    match op {
        "save" => {
            let mut state = app.state();
            let (sig, env_id, seed, steps) = {
                let session = state
                    .env
                    .as_mut()
                    .ok_or_else(|| ApiError::conflict("no environment session is open"))?;
                (
                    signature(&session.mem),
                    session.env_id.clone(),
                    session.seed,
                    session.steps,
                )
            };
            let mem = state
                .env
                .as_ref()
                .map(|s| s.mem.clone())
                .ok_or_else(|| ApiError::conflict("no environment session is open"))?;
            let mut image = if image_path.exists() {
                journal::open_durable(&image_path).map_err(|e| {
                    ApiError::bad_request(format!("open {}: {e}", image_path.display()))
                })?
            } else {
                MindImage::new("compact-mosaic", 1)
            };
            let id = image.ledger.len() as u64 + 1;
            image.add_facet(
                compartment.clone(),
                Facet {
                    id,
                    kind: FacetKind::Belief,
                    name: "minigrid/map".into(),
                    content: mem.encode(),
                    verified: false,
                },
            );
            image.append_ledger(
                "spatial.save",
                format!("env={env_id} seed={seed} steps={steps} {sig}"),
            );
            journal::save_durable(&image, &image_path)
                .map_err(|e| ApiError::internal(format!("save {}: {e}", image_path.display())))?;
            if state.image_path.as_deref() == Some(image_path.as_path()) {
                if !matches!(state.active, crate::engine::state::Active::Base) {
                    return Err(ApiError::conflict(
                        "cannot save the map into the base image while a branch is active",
                    ));
                }
                if let Some(store) = state.store.as_mut() {
                    store.set_base(image);
                }
            }
            drop(state);
            app.emit(Event::new(
                "spatial.saved",
                obj(vec![
                    ("image", Json::Str(image_path.display().to_string())),
                    ("compartment", Json::Str(compartment.clone())),
                    ("signature", Json::Str(sig)),
                ]),
            ));
            Ok(obj(vec![
                ("op", Json::Str("save".into())),
                ("image", Json::Str(image_path.display().to_string())),
                ("compartment", Json::Str(compartment)),
            ]))
        }
        "load" => {
            let image = MindImage::load(&image_path).map_err(|e| {
                ApiError::bad_request(format!("load {}: {e}", image_path.display()))
            })?;
            let facet = map_facet(&image, &compartment).ok_or_else(|| {
                ApiError::not_found(format!("no minigrid/map facet in {compartment}"))
            })?;
            let mem = SpatialMemory::decode(&facet.content)
                .map_err(|e| ApiError::bad_request(format!("decode map: {e}")))?;
            let sig = signature(&mem);
            let mut state = app.state();
            let session = state
                .env
                .as_mut()
                .ok_or_else(|| ApiError::conflict("no environment session is open"))?;
            session.mem = mem;
            Ok(obj(vec![
                ("op", Json::Str("load".into())),
                ("signature", Json::Str(sig)),
            ]))
        }
        "resume" => {
            let max_steps = body_usize(body, "maxSteps")?.unwrap_or(200);
            let image = MindImage::load(&image_path).map_err(|e| {
                ApiError::bad_request(format!("load {}: {e}", image_path.display()))
            })?;
            let facet = map_facet(&image, &compartment).ok_or_else(|| {
                ApiError::not_found(format!("no minigrid/map facet in {compartment}"))
            })?;
            let mem = SpatialMemory::decode(&facet.content)
                .map_err(|e| ApiError::bad_request(format!("decode map: {e}")))?;
            let known_before = mem.known();
            let mut state = app.state();
            let session = state
                .env
                .as_mut()
                .ok_or_else(|| ApiError::conflict("no environment session is open"))?;
            session.mem = mem;
            let mut success = false;
            let mut ran = 0usize;
            while ran < max_steps && !session.done {
                let action = next_resume_action(&session.mem);
                let step = session
                    .env
                    .step(action)
                    .map_err(|e| ApiError::internal(format!("step: {e}")))?;
                session.steps += 1;
                session.done = step.done;
                session.obs = step.observation.clone();
                observe(&mut session.mem, &session.obs);
                if step.done && step.reward > 0.0 {
                    success = true;
                }
                ran += 1;
            }
            Ok(obj(vec![
                ("op", Json::Str("resume".into())),
                ("steps", Json::Num(ran as f64)),
                ("success", Json::Bool(success)),
                ("knownBefore", Json::Num(known_before as f64)),
                ("knownAfter", Json::Num(session.mem.known() as f64)),
                ("done", Json::Bool(session.done)),
            ]))
        }
        other => Err(ApiError::bad_request(format!("unknown op {other}"))),
    }
}

/// Frontier or goal following on the remembered map. A deliberately small
/// v1 policy: the full CLI `MapPolicy` is not in the runtime API yet.
fn next_resume_action(mem: &SpatialMemory) -> u8 {
    let target = mem
        .path_to_object(spatial::OBJ_GOAL)
        .or_else(|| mem.path_to_frontier());
    match target {
        Some(path) => mem.next_action(path.first().copied()),
        None => 1, // turn right until something is known
    }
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
            "gantry-e-{tag}-{}-{}",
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

    /// Skip when the Python bridge cannot start (uv or minigrid missing),
    /// the same pattern as the KV tests.
    fn open_or_skip(app: &Daemon, env_id: &str) -> Option<Json> {
        let uv = std::process::Command::new("uv")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !uv {
            eprintln!("skip: uv is not installed");
            return None;
        }
        match open(
            app,
            &body(vec![
                ("envId", Json::Str(env_id.into())),
                ("mapSize", Json::Num(16.0)),
            ]),
        ) {
            Ok(v) => Some(v),
            Err(e)
                if e.message.contains("uv")
                    || e.message.contains("python")
                    || e.message.contains("minigrid")
                    || e.message.contains("No such file") =>
            {
                eprintln!("skip: MiniGrid bridge unavailable: {}", e.message);
                None
            }
            Err(e) => panic!("open failed: {e:?}"),
        }
    }

    #[test]
    fn open_step_close_and_step_after_close() {
        let ws = temp_workspace("loop");
        let app = app_in(&ws);
        let Some(opened) = open_or_skip(&app, "MiniGrid-Empty-5x5-v0") else {
            std::fs::remove_dir_all(&ws).unwrap();
            return;
        };
        assert_eq!(opened.get("direction").and_then(Json::as_f64), Some(0.0));
        let stepped = step(&app, &body(vec![("action", Json::Num(2.0))])).unwrap();
        assert_eq!(stepped.get("steps").and_then(Json::as_f64), Some(1.0));
        assert!(stepped.get("mapKnown").and_then(Json::as_f64).unwrap() > 0.0);
        assert_eq!(
            step(&app, &body(vec![("action", Json::Num(9.0))]))
                .unwrap_err()
                .status,
            400
        );
        close(&app).unwrap();
        assert_eq!(
            step(&app, &body(vec![("action", Json::Num(2.0))]))
                .unwrap_err()
                .status,
            409
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn open_twice_is_a_conflict() {
        let ws = temp_workspace("twice");
        let app = app_in(&ws);
        if open_or_skip(&app, "MiniGrid-Empty-5x5-v0").is_some() {
            let second = open(
                &app,
                &body(vec![("envId", Json::Str("MiniGrid-Empty-5x5-v0".into()))]),
            );
            assert_eq!(second.unwrap_err().status, 409);
            close(&app).unwrap();
        }
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn map_saves_to_the_image_and_loads_back() {
        let ws = temp_workspace("mapsave");
        let app = app_in(&ws);
        let Some(_) = open_or_skip(&app, "MiniGrid-Empty-5x5-v0") else {
            std::fs::remove_dir_all(&ws).unwrap();
            return;
        };
        for _ in 0..5 {
            step(&app, &body(vec![("action", Json::Num(1.0))])).unwrap();
        }
        let saved = map_image(
            &app,
            &body(vec![
                ("op", Json::Str("save".into())),
                ("image", Json::Str("mind.mosaic".into())),
            ]),
        )
        .unwrap();
        assert_eq!(saved.get("op").and_then(Json::as_str), Some("save"));
        let loaded = map_image(
            &app,
            &body(vec![
                ("op", Json::Str("load".into())),
                ("image", Json::Str("mind.mosaic".into())),
            ]),
        )
        .unwrap();
        assert!(
            loaded
                .get("signature")
                .and_then(Json::as_str)
                .unwrap()
                .contains("known=")
        );
        let resumed = map_image(
            &app,
            &body(vec![
                ("op", Json::Str("resume".into())),
                ("image", Json::Str("mind.mosaic".into())),
                ("maxSteps", Json::Num(20.0)),
            ]),
        )
        .unwrap();
        assert!(resumed.get("steps").and_then(Json::as_f64).unwrap() > 0.0);
        assert_eq!(resumed.get("done").and_then(Json::as_bool), Some(true));
        close(&app).unwrap();
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn map_image_requires_an_environment() {
        let ws = temp_workspace("noenv");
        let app = app_in(&ws);
        let err = map_image(
            &app,
            &body(vec![
                ("op", Json::Str("load".into())),
                ("image", Json::Str("x.mosaic".into())),
            ]),
        )
        .unwrap_err();
        assert_eq!(err.status, 409);
        std::fs::remove_dir_all(&ws).unwrap();
    }
}
