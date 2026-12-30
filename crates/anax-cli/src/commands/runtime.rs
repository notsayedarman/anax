//! Stateful runtime operations, executed by the engine daemon.
//!
//! These commands need state that outlives one CLI invocation (branch
//! overlays, a live environment session, VRAM residency), so they go through
//! the engine's local socket instead of opening the image in-process.

use crate::engine;
use crate::engine::state::EngineConfig;
use anax_core::json::Json;
use anyhow::Result;
use std::collections::BTreeMap;

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn num(n: u32) -> Json {
    Json::Num(n as f64)
}

fn opt_str(v: &Option<String>) -> Option<Json> {
    v.as_ref().map(|s| Json::Str(s.clone()))
}

/// Send one request to the running engine and return its body.
pub fn request(engine: &EngineConfig, method: &str, path: &str, body: &Json) -> Result<Json> {
    engine::request(&engine.socket, method, path, body).map_err(anyhow::Error::msg)
}

/// Raw escape hatch: `runtime call --method GET --path /api/health`.
pub fn call(engine: &EngineConfig, method: &str, path: &str, body: Option<&str>) -> Result<()> {
    let body = match body {
        Some(text) => Json::parse(text).map_err(|e| anyhow::anyhow!("bad JSON body: {e}"))?,
        None => Json::Null,
    };
    println!("{}", request(engine, method, path, &body)?);
    Ok(())
}

/// One GET against the engine, printed.
pub fn get(engine: &EngineConfig, path: &str) -> Result<()> {
    println!("{}", request(engine, "GET", path, &Json::Null)?);
    Ok(())
}

/// One POST against the engine, printed.
pub fn post(engine: &EngineConfig, path: &str, body: Json) -> Result<()> {
    println!("{}", request(engine, "POST", path, &body)?);
    Ok(())
}

/// Multi-daemon debate (idea #16): ask every socket via /api/ask and
/// majority-vote the answers; unreachable daemons abstain.
pub fn debate(sockets: &[std::path::PathBuf], inputs: &[f64]) -> Result<()> {
    let outcome = engine::debate::debate_over_sockets(sockets, inputs);
    let votes: Vec<String> = outcome
        .votes
        .iter()
        .map(|v| v.map(|x| x.to_string()).unwrap_or_else(|| "abstain".into()))
        .collect();
    match outcome.winner {
        Some((value, n)) => println!("winner {value} ({n} votes) from [{}]", votes.join(", ")),
        None => println!("no majority from [{}]", votes.join(", ")),
    }
    Ok(())
}

pub fn branch(
    engine: &EngineConfig,
    op: &str,
    id: Option<String>,
    parent: Option<String>,
) -> Result<()> {
    let reply = if op == "list" {
        request(engine, "GET", "/api/branch", &Json::Null)?
    } else {
        let mut pairs = vec![("op", Json::Str(op.into()))];
        if let Some(id) = opt_str(&id) {
            pairs.push(("id", id));
        }
        if let Some(parent) = opt_str(&parent) {
            pairs.push(("parent", parent));
        }
        request(engine, "POST", "/api/branch", &obj(pairs))?
    };
    println!("{reply}");
    Ok(())
}

pub fn resource(
    engine: &EngineConfig,
    op: &str,
    name: Option<String>,
    mib: Option<u32>,
) -> Result<()> {
    let reply = match op {
        "show" => request(engine, "GET", "/api/resource", &Json::Null)?,
        "admit" => request(
            engine,
            "POST",
            "/api/resource/admit",
            &obj(vec![
                ("name", Json::Str(name.unwrap_or_default())),
                ("mib", num(mib.unwrap_or(0))),
            ]),
        )?,
        "release" => request(
            engine,
            "POST",
            "/api/resource/release",
            &obj(vec![("name", Json::Str(name.unwrap_or_default()))]),
        )?,
        other => anyhow::bail!("unknown resource op {other} (show|admit|release)"),
    };
    println!("{reply}");
    Ok(())
}

pub fn env(
    engine: &EngineConfig,
    op: &str,
    env_id: Option<String>,
    map_size: Option<u32>,
    seed: Option<u64>,
    action: Option<u32>,
) -> Result<()> {
    let (path, body) = match op {
        "open" => (
            "/api/env/open",
            obj(vec![
                (
                    "envId",
                    Json::Str(env_id.unwrap_or_else(|| "MiniGrid-Empty-5x5-v0".into())),
                ),
                ("mapSize", num(map_size.unwrap_or(32))),
                ("seed", Json::Num(seed.unwrap_or(0xC0FFEE) as f64)),
            ]),
        ),
        "step" => (
            "/api/env/step",
            obj(vec![("action", num(action.unwrap_or(2)))]),
        ),
        "close" => ("/api/env/close", Json::Null),
        other => anyhow::bail!("unknown env op {other} (open|step|close)"),
    };
    let reply = request(engine, "POST", path, &body)?;
    println!("{reply}");
    Ok(())
}

/// Session map-image with an explicit op.
pub fn map_image(
    engine: &EngineConfig,
    op: &str,
    image: Option<String>,
    compartment: Option<String>,
    max_steps: Option<u32>,
) -> Result<()> {
    let mut map = BTreeMap::new();
    map.insert("op".to_string(), Json::Str(op.into()));
    if let Some(v) = image {
        map.insert("image".to_string(), Json::Str(v));
    }
    if let Some(v) = compartment {
        map.insert("compartment".to_string(), Json::Str(v));
    }
    if let Some(v) = max_steps {
        map.insert("maxSteps".to_string(), Json::Num(v as f64));
    }
    let reply = request(engine, "POST", "/api/env/map-image", &Json::Obj(map))?;
    println!("{reply}");
    Ok(())
}
