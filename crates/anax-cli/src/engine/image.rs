//! Image lifecycle endpoints of the runtime API: open, create, save, verify,
//! inspect. Every mutation is durable (journal + atomic save) and ledgered.

use crate::engine::state::{ApiError, Daemon, Event, RuntimeState};
use anax_core::image::{Facet, FacetKind, MindImage};
use anax_core::journal;
use anax_core::json::Json;
use anax_core::routing;
use std::path::{Component, Path, PathBuf};

/// Build an object from ordered pairs.
pub fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// A required string field of a JSON body.
pub fn body_str<'a>(body: &'a Json, key: &str) -> Result<&'a str, ApiError> {
    body.get(key)
        .and_then(Json::as_str)
        .ok_or_else(|| ApiError::bad_request(format!("{key} must be a string")))
}

/// An optional number field of a JSON body.
pub fn body_f64(body: &Json, key: &str) -> Result<Option<f64>, ApiError> {
    match body.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| ApiError::bad_request(format!("{key} must be a number"))),
    }
}

/// An optional non-negative integer field.
pub fn body_usize(body: &Json, key: &str) -> Result<Option<usize>, ApiError> {
    Ok(body_f64(body, key)?.map(|v| if v < 0.0 { 0 } else { v as usize }))
}

/// Resolve a user-supplied path under the workspace. Refuses absolute paths,
/// `..`, and existing symlinks that escape the workspace.
pub fn workspace_path(workspace: &Path, raw: &str) -> Result<PathBuf, ApiError> {
    if raw.trim().is_empty() {
        return Err(ApiError::bad_request("path is empty"));
    }
    let relative = Path::new(raw);
    if relative.is_absolute() {
        return Err(ApiError::bad_request(
            "path must be relative to the workspace",
        ));
    }
    if relative.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(ApiError::bad_request(
            "path must not contain '..' or a root",
        ));
    }
    let root = workspace
        .canonicalize()
        .map_err(|e| ApiError::bad_request(format!("workspace {}: {e}", workspace.display())))?;
    let joined = root.join(relative);
    // Walk up to the deepest existing ancestor: a path that does not exist
    // yet is allowed, but the existing part must still be inside the root.
    let mut existing = joined.as_path();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let name = existing
            .file_name()
            .ok_or_else(|| ApiError::bad_request("path names no file"))?;
        rest.push(name.to_os_string());
        existing = existing
            .parent()
            .ok_or_else(|| ApiError::bad_request("path has no ancestor"))?;
    }
    let mut resolved = existing
        .canonicalize()
        .map_err(|e| ApiError::bad_request(format!("{}: {e}", existing.display())))?;
    if !resolved.starts_with(&root) {
        return Err(ApiError::new(
            403,
            "forbidden",
            "path escapes the workspace",
        ));
    }
    for name in rest.iter().rev() {
        resolved.push(name);
    }
    Ok(resolved)
}

/// The effective image of the active view: the base, or the base with the
/// branch's overlay applied. Branch writes are not in the base ledger.
pub fn view(state: &RuntimeState) -> Option<MindImage> {
    let store = state.store.as_ref()?;
    match &state.active {
        crate::engine::state::Active::Base => Some(store.base().clone()),
        crate::engine::state::Active::Branch(id) => {
            let compartments = store.view(id).ok()?;
            let mut image = store.base().clone();
            image.compartments = compartments;
            Some(image)
        }
    }
}

/// Apply one mutation to the active view, persist it, publish it, emit an event.
///
/// On the base, the mutation is saved durably and replaces the base image.
/// On a branch, only facets the mutation added are written to the overlay;
/// the base file is never touched. A failure leaves everything untouched.
pub fn mutate<T>(
    app: &Daemon,
    f: impl FnOnce(&mut MindImage) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    use crate::engine::state::Active;
    let mut state = app.state();
    let path = state
        .image_path
        .clone()
        .ok_or_else(|| ApiError::conflict("no image is open"))?;
    let active = state.active.clone();
    match active.clone() {
        Active::Base => {
            let mut image = state
                .store
                .as_ref()
                .ok_or_else(|| ApiError::conflict("no image is open"))?
                .base()
                .clone();
            let result = f(&mut image)?;
            journal::save_durable(&image, &path)
                .map_err(|e| ApiError::internal(format!("saving {}: {e}", path.display())))?;
            state
                .store
                .as_mut()
                .expect("checked above")
                .set_base(image.clone());
            app.emit(Event::new(
                "image.changed",
                obj(vec![
                    ("path", Json::Str(path.display().to_string())),
                    ("version", Json::Num(image.identity.version as f64)),
                    ("ledgerSeq", Json::Num(image.ledger.len() as f64)),
                    ("scope", Json::Str("base".into())),
                ]),
            ));
            Ok(result)
        }
        Active::Branch(id) => {
            let before = state
                .store
                .as_ref()
                .ok_or_else(|| ApiError::conflict("no image is open"))?
                .view(&id)
                .map_err(|e| ApiError::conflict(format!("branch {id}: {e:?}")))?;
            let mut image = state.store.as_ref().expect("checked above").base().clone();
            image.compartments = before.clone();
            let result = f(&mut image)?;
            let store = state.store.as_mut().expect("checked above");
            for (compartment, facets) in &image.compartments {
                for facet in facets {
                    let existed = before
                        .get(compartment)
                        .is_some_and(|known| known.iter().any(|k| k == facet));
                    if !existed {
                        store
                            .write(&id, compartment, facet.clone())
                            .map_err(|e| ApiError::conflict(format!("branch {id}: {e:?}")))?;
                    }
                }
            }
            let seq = state.branch_seq.entry(id.clone()).or_insert(0);
            *seq += 1;
            let seq = *seq;
            app.emit(Event::new(
                "image.changed",
                obj(vec![
                    ("path", Json::Str(path.display().to_string())),
                    ("branch", Json::Str(id)),
                    ("overlaySeq", Json::Num(seq as f64)),
                    ("scope", Json::Str("branch".into())),
                ]),
            ));
            Ok(result)
        }
    }
}

fn facet_json(f: &Facet) -> Json {
    obj(vec![
        ("id", Json::Num(f.id as f64)),
        ("kind", Json::Str(format!("{:?}", f.kind))),
        ("name", Json::Str(f.name.clone())),
        ("content", Json::Str(f.content.clone())),
        ("verified", Json::Bool(f.verified)),
    ])
}

fn compartment_json(image: &MindImage) -> Json {
    Json::Obj(
        image
            .compartments
            .iter()
            .map(|(name, facets)| {
                (
                    name.clone(),
                    Json::Arr(facets.iter().map(facet_json).collect()),
                )
            })
            .collect(),
    )
}

fn ledger_json(image: &MindImage) -> Json {
    Json::Arr(
        image
            .ledger
            .iter()
            .map(|r| {
                obj(vec![
                    ("seq", Json::Num(r.seq as f64)),
                    ("op", Json::Str(r.op.clone())),
                    ("detail", Json::Str(r.detail.clone())),
                    ("prevHash", Json::Str(anax_core::image::hex(&r.prev_hash))),
                    ("hash", Json::Str(anax_core::image::hex(&r.hash))),
                ])
            })
            .collect(),
    )
}

fn claims_json(image: &MindImage) -> Json {
    Json::Arr(
        image
            .claims()
            .iter()
            .map(|c| {
                obj(vec![
                    ("statement", Json::Str(c.statement.clone())),
                    (
                        "status",
                        Json::Str(format!("{:?}", c.status).to_lowercase()),
                    ),
                    (
                        "evidence",
                        Json::Arr(
                            c.evidence
                                .iter()
                                .map(|e| {
                                    obj(vec![
                                        ("kind", Json::Str(format!("{:?}", e.kind).to_lowercase())),
                                        ("reference", Json::Str(e.reference.clone())),
                                        ("supports", Json::Bool(e.supports)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect(),
    )
}

fn identity_json(image: &MindImage) -> Json {
    obj(vec![
        ("mindId", Json::Str(image.identity.mind_id.clone())),
        ("version", Json::Num(image.identity.version as f64)),
    ])
}

/// Signature state, checked against the trusted key when one is configured.
fn signature_json(image: &MindImage, trusted: Option<&[u8; 32]>) -> Json {
    use anax_core::image::{SignatureStatus, hex};
    match image.verify_signature(trusted) {
        SignatureStatus::Unsigned => obj(vec![("state", Json::Str("unsigned".into()))]),
        SignatureStatus::Signed { public_key } => obj(vec![
            ("state", Json::Str("signed".into())),
            ("publicKey", Json::Str(hex(&public_key))),
        ]),
        SignatureStatus::Trusted { public_key } => obj(vec![
            ("state", Json::Str("trusted".into())),
            ("publicKey", Json::Str(hex(&public_key))),
        ]),
        SignatureStatus::Untrusted {
            public_key,
            trusted,
        } => obj(vec![
            ("state", Json::Str("untrusted".into())),
            ("publicKey", Json::Str(hex(&public_key))),
            ("trusted", Json::Str(hex(&trusted))),
        ]),
        SignatureStatus::Invalid { public_key } => obj(vec![
            ("state", Json::Str("invalid".into())),
            ("publicKey", Json::Str(hex(&public_key))),
        ]),
    }
}

/// `POST /api/image/open {path}`
pub fn open(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let raw = body_str(body, "path")?;
    let path = workspace_path(&app.config.workspace, raw)?;
    let image = journal::open_durable(&path)
        .map_err(|e| ApiError::bad_request(format!("open {}: {e}", path.display())))?;
    if let Some(trusted) = app.config.trusted_pubkey {
        image
            .require_trusted(&trusted)
            .map_err(|e| ApiError::bad_request(format!("open {}: {e}", path.display())))?;
    }
    {
        let mut state = app.state();
        state.image_path = Some(path.clone());
        state.store = Some(anax_core::branch::BranchStore::new(image.clone()));
        state.active = crate::engine::state::Active::Base;
        state.branch_seq.clear();
    }
    app.emit(Event::new(
        "image.opened",
        obj(vec![
            ("path", Json::Str(path.display().to_string())),
            ("version", Json::Num(image.identity.version as f64)),
        ]),
    ));
    Ok(obj(vec![
        ("path", Json::Str(path.display().to_string())),
        ("identity", identity_json(&image)),
        ("methods", Json::Num(count_methods(&image) as f64)),
        ("ledgerRecords", Json::Num(image.ledger.len() as f64)),
    ]))
}

/// `POST /api/image/create {path}`
pub fn create(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let raw = body_str(body, "path")?;
    let path = workspace_path(&app.config.workspace, raw)?;
    if path.exists() {
        return Err(ApiError::conflict(format!(
            "{} already exists",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| ApiError::internal(format!("create {}: {e}", parent.display())))?;
    }
    let mut image = MindImage::new("compact-mosaic", 1);
    image.append_ledger("init", format!("path: {}", path.display()));
    journal::save_durable(&image, &path)
        .map_err(|e| ApiError::internal(format!("create {}: {e}", path.display())))?;
    {
        let mut state = app.state();
        state.image_path = Some(path.clone());
        state.store = Some(anax_core::branch::BranchStore::new(image.clone()));
        state.active = crate::engine::state::Active::Base;
        state.branch_seq.clear();
    }
    app.emit(Event::new(
        "image.created",
        obj(vec![("path", Json::Str(path.display().to_string()))]),
    ));
    Ok(obj(vec![
        ("path", Json::Str(path.display().to_string())),
        ("identity", identity_json(&image)),
    ]))
}

/// `POST /api/image/save`
pub fn save(app: &Daemon) -> Result<Json, ApiError> {
    let (path, image) = {
        let state = app.state();
        if !matches!(state.active, crate::engine::state::Active::Base) {
            return Err(ApiError::conflict(
                "cannot save while a memory branch is active",
            ));
        }
        (
            state
                .image_path
                .clone()
                .ok_or_else(|| ApiError::conflict("no image is open"))?,
            state
                .store
                .as_ref()
                .ok_or_else(|| ApiError::conflict("no image is open"))?
                .base()
                .clone(),
        )
    };
    journal::save_durable(&image, &path)
        .map_err(|e| ApiError::internal(format!("save {}: {e}", path.display())))?;
    app.emit(Event::new(
        "image.saved",
        obj(vec![
            ("path", Json::Str(path.display().to_string())),
            ("version", Json::Num(image.identity.version as f64)),
        ]),
    ));
    Ok(obj(vec![
        ("path", Json::Str(path.display().to_string())),
        ("version", Json::Num(image.identity.version as f64)),
    ]))
}

/// `POST /api/image/verify`
pub fn verify(app: &Daemon) -> Result<Json, ApiError> {
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let reloaded = MindImage::decode(
        &image
            .encode()
            .map_err(|e| ApiError::internal(e.to_string()))?,
    )
    .map_err(|e| ApiError::internal(e.to_string()))?;
    let probes = routing::default_probes();
    let before = routing::routing_fingerprint(&image, &probes);
    let after = routing::routing_fingerprint(&reloaded, &probes);
    let pass = image.identity == reloaded.identity
        && image.compartments == reloaded.compartments
        && image.ledger == reloaded.ledger
        && before == after;
    Ok(obj(vec![
        ("pass", Json::Bool(pass)),
        ("identity", identity_json(&reloaded)),
        (
            "routing",
            Json::Arr(before.into_iter().map(Json::Str).collect()),
        ),
    ]))
}

fn count_methods(image: &MindImage) -> usize {
    image
        .compartments
        .values()
        .flatten()
        .filter(|f| f.verified && f.kind == FacetKind::Procedure)
        .count()
}

/// `GET /api/image`
pub fn image_json(app: &Daemon) -> Result<Json, ApiError> {
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    Ok(obj(vec![
        ("identity", identity_json(&image)),
        (
            "policy",
            obj(vec![(
                "keepPreviousImages",
                Json::Num(image.policy.keep_previous_images as f64),
            )]),
        ),
        ("compartments", compartment_json(&image)),
        ("ledger", ledger_json(&image)),
        ("claims", claims_json(&image)),
        (
            "signature",
            signature_json(&image, app.config.trusted_pubkey.as_ref()),
        ),
        (
            "path",
            Json::Str(
                app.state()
                    .image_path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            ),
        ),
    ]))
}

/// `GET /api/methods`
pub fn methods_json(app: &Daemon) -> Result<Json, ApiError> {
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let mut methods = Vec::new();
    for (compartment, facets) in &image.compartments {
        for f in facets {
            if f.verified && f.kind == FacetKind::Procedure {
                let parsed = anax_core::assimilate::Expr::parse(&f.content).ok();
                methods.push(obj(vec![
                    ("compartment", Json::Str(compartment.clone())),
                    ("name", Json::Str(f.name.clone())),
                    ("content", Json::Str(f.content.clone())),
                    (
                        "arity",
                        parsed
                            .as_ref()
                            .map(|e| Json::Num(e.arity() as f64))
                            .unwrap_or(Json::Null),
                    ),
                ]));
            }
        }
    }
    Ok(obj(vec![
        ("count", Json::Num(methods.len() as f64)),
        ("methods", Json::Arr(methods)),
    ]))
}

/// `GET /api/ledger`
pub fn ledger(app: &Daemon) -> Result<Json, ApiError> {
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    Ok(obj(vec![
        ("count", Json::Num(image.ledger.len() as f64)),
        ("records", ledger_json(&image)),
    ]))
}

/// `GET /api/state`
pub fn state_json(app: &Daemon) -> Json {
    let state = app.state();
    let image = state.store.as_ref().map(|s| s.base());
    let budget = state.budget;
    obj(vec![
        (
            "workspace",
            Json::Str(app.config.workspace.display().to_string()),
        ),
        (
            "imagePath",
            state
                .image_path
                .as_ref()
                .map(|p| Json::Str(p.display().to_string()))
                .unwrap_or(Json::Null),
        ),
        ("imageLoaded", Json::Bool(image.is_some())),
        (
            "active",
            match &state.active {
                crate::engine::state::Active::Base => Json::Str("base".into()),
                crate::engine::state::Active::Branch(id) => Json::Str(id.clone()),
            },
        ),
        (
            "branches",
            Json::Num(state.store.as_ref().map(|s| s.ids().len()).unwrap_or(0) as f64),
        ),
        ("identity", image.map(identity_json).unwrap_or(Json::Null)),
        (
            "methods",
            Json::Num(image.map(count_methods).unwrap_or(0) as f64),
        ),
        (
            "ledgerRecords",
            Json::Num(image.map(|i| i.ledger.len()).unwrap_or(0) as f64),
        ),
        (
            "budget",
            obj(vec![
                ("totalMib", Json::Num(budget.total_mib as f64)),
                ("reserveMib", Json::Num(budget.reserve_mib as f64)),
                ("availableMib", Json::Num(budget.available_mib() as f64)),
                ("usedMib", Json::Num(state.residency.used_vram_mib() as f64)),
            ]),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::EngineConfig;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(workspace: &Path) -> Daemon {
        Daemon::new(EngineConfig::for_test(workspace.to_path_buf()))
    }

    fn path_body(path: &str) -> Json {
        obj(vec![("path", Json::Str(path.into()))])
    }

    #[test]
    fn path_must_stay_in_the_workspace() {
        let ws = temp_workspace("paths");
        std::fs::create_dir_all(ws.join("a")).unwrap();
        assert!(workspace_path(&ws, "a/b.mosaic").is_ok());
        assert!(
            workspace_path(&ws, "not/yet/created.mosaic").is_ok(),
            "a path under directories that do not exist yet must resolve"
        );
        for bad in ["/etc/passwd", "../x", "a/../../x", ""] {
            assert_eq!(
                workspace_path(&ws, bad).unwrap_err().status,
                400,
                "{bad} must be refused"
            );
        }
        std::fs::remove_dir_all(&ws).unwrap();
    }

    // Creating symlinks on Windows needs a privilege the test runner may not
    // have; the same rule is covered by the path tests on every platform.
    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_refused() {
        let ws = temp_workspace("symws");
        let outside = temp_workspace("outside");
        std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
        let err = workspace_path(&ws, "link/mind.mosaic").unwrap_err();
        assert_eq!(err.status, 403, "{err:?}");
        std::fs::remove_dir_all(&ws).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }

    #[test]
    fn create_open_and_inspect_roundtrip() {
        let ws = temp_workspace("round");
        let app = app_in(&ws);
        let created = create(&app, &path_body("mind.mosaic")).unwrap();
        assert_eq!(
            created
                .get("identity")
                .and_then(|i| i.get("version"))
                .and_then(Json::as_f64),
            Some(1.0)
        );
        let reopened = open(&app, &path_body("mind.mosaic")).unwrap();
        assert_eq!(
            reopened.get("ledgerRecords").and_then(Json::as_f64),
            Some(1.0)
        );
        let full = image_json(&app).unwrap();
        assert!(full.get("compartments").is_some());
        assert_eq!(
            full.get("ledger")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(1)
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn create_in_a_new_nested_directory_works() {
        let ws = temp_workspace("nested");
        let app = app_in(&ws);
        create(&app, &path_body("a/b/mind.mosaic")).unwrap();
        assert!(ws.join("a/b/mind.mosaic").exists());
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn create_refuses_an_existing_file() {
        let ws = temp_workspace("exists");
        let app = app_in(&ws);
        create(&app, &path_body("m.mosaic")).unwrap();
        assert_eq!(
            create(&app, &path_body("m.mosaic")).unwrap_err().status,
            409
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn corrupt_open_keeps_the_previous_image() {
        let ws = temp_workspace("corrupt");
        let app = app_in(&ws);
        create(&app, &path_body("good.mosaic")).unwrap();
        std::fs::write(ws.join("bad.mosaic"), b"not an image").unwrap();
        assert!(open(&app, &path_body("bad.mosaic")).is_err());
        let state = app.state();
        let expected = std::fs::canonicalize(&ws).unwrap().join("good.mosaic");
        assert_eq!(state.image_path.as_deref(), Some(expected.as_path()));
        assert!(state.store.is_some());
        drop(state);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn mutation_is_durable_and_ledgered() {
        let ws = temp_workspace("mutate");
        let app = app_in(&ws);
        create(&app, &path_body("m.mosaic")).unwrap();
        let seq = mutate(&app, |image| {
            image.add_facet(
                "skills/demo",
                Facet {
                    id: 1,
                    kind: FacetKind::Skill,
                    name: "demo".into(),
                    content: "x".into(),
                    verified: true,
                },
            );
            image.append_ledger("test.mutation", "added demo");
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        assert_eq!(seq, 2);
        let on_disk = MindImage::load(&ws.join("m.mosaic")).unwrap();
        assert_eq!(on_disk.ledger.len(), 2);
        assert_eq!(on_disk.compartments["skills/demo"].len(), 1);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn verify_reports_identical_routing() {
        let ws = temp_workspace("verify");
        let app = app_in(&ws);
        create(&app, &path_body("m.mosaic")).unwrap();
        let result = verify(&app).unwrap();
        assert_eq!(result.get("pass").and_then(Json::as_bool), Some(true));
        assert_eq!(
            result
                .get("routing")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(4)
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn save_without_an_open_image_is_a_conflict() {
        let ws = temp_workspace("nosave");
        let app = app_in(&ws);
        assert_eq!(save(&app).unwrap_err().status, 409);
        assert_eq!(methods_json(&app).unwrap_err().status, 409);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn methods_list_only_verified_procedures() {
        let ws = temp_workspace("methods");
        let app = app_in(&ws);
        create(&app, &path_body("m.mosaic")).unwrap();
        mutate(&app, |image| {
            for (name, content, kind, verified) in [
                ("add", "(add v0 v1)", FacetKind::Procedure, true),
                ("draft", "(mul v0 v0)", FacetKind::Procedure, false),
                ("note", "hello", FacetKind::Skill, true),
            ] {
                image.add_facet(
                    "methods/arity2",
                    Facet {
                        id: 1,
                        kind,
                        name: name.into(),
                        content: content.into(),
                        verified,
                    },
                );
            }
            image.append_ledger("test.methods", "seeded");
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let list = methods_json(&app).unwrap();
        assert_eq!(list.get("count").and_then(Json::as_f64), Some(1.0));
        let methods = list.get("methods").and_then(Json::as_array).unwrap();
        assert_eq!(methods[0].get("arity").and_then(Json::as_f64), Some(2.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn state_summary_has_budget_and_identity() {
        let ws = temp_workspace("state");
        let app = app_in(&ws);
        assert_eq!(
            state_json(&app).get("imageLoaded").and_then(Json::as_bool),
            Some(false)
        );
        create(&app, &path_body("m.mosaic")).unwrap();
        let state = state_json(&app);
        assert_eq!(state.get("imageLoaded").and_then(Json::as_bool), Some(true));
        assert_eq!(
            state
                .get("budget")
                .and_then(|b| b.get("availableMib"))
                .and_then(Json::as_f64),
            Some(1984.0)
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }
}
