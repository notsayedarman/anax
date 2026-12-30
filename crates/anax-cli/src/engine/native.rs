//! Native execution harness (idea #15): compile the emitted Rust source of
//! an induced method with `rustc` inside the workspace and run it, so
//! induced programs execute at native speed through the daemon. Builds are
//! cached per source hash under `.anax-native/` in the workspace.
//!
//! The emitted language is arithmetic only (the fixed template around the
//! induced expression has no IO), and the endpoint refuses methods whose
//! arity does not match the inputs or that contain a `Call` meta-method
//! (which has no pure native value). Non-finite results report as `null`,
//! matching interpreter semantics.

use crate::engine::image::{body_usize, view, workspace_path};
use crate::engine::methods::inputs_from;
use crate::engine::state::{ApiError, Daemon};
use anax_core::assimilate::{Expr, emit_rust};
use anax_core::image::FacetKind;
use anax_core::json::Json;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::Command;

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn contains_call(expr: &Expr) -> bool {
    match expr {
        Expr::Call { .. } => true,
        Expr::Var(_) | Expr::Const(_) => false,
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
        | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => {
            contains_call(a) || contains_call(b)
        }
        Expr::Neg(a) | Expr::Abs(a) | Expr::Floor(a) | Expr::Index(a) => contains_call(a),
        Expr::Select(c, a, b) => contains_call(c) || contains_call(a) || contains_call(b),
        Expr::Fold { init, step, .. } | Expr::FoldDyn { init, step, .. } => {
            contains_call(init) || contains_call(step)
        }
        Expr::FoldN { init, step, .. } => contains_call(init) || contains_call(step),
    }
}

struct RunOutcome {
    value: Option<f64>,
    raw: String,
    cached: bool,
    source: String,
}

fn compile_and_run(workspace: &Path, expr: &Expr, inputs: &[f64]) -> Result<RunOutcome, ApiError> {
    let source = emit_rust(expr);
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    let dir = workspace_path(
        workspace,
        &format!(".anax-native/{:016x}", hasher.finish()),
    )?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| ApiError::internal(format!("create {}: {e}", dir.display())))?;
    let prog = dir.join("induced");
    let cached = prog.exists();
    if !cached {
        let main_src = format!(
            "{source}\nfn main() {{\n    let args: Vec<f64> = std::env::args().skip(1).map(|a| a.parse().unwrap_or(f64::NAN)).collect();\n    match induced(&args) {{\n        Some(v) => println!(\"{{v:?}}\"),\n        None => println!(\"None\"),\n    }}\n}}\n"
        );
        let src_path = dir.join("main.rs");
        std::fs::write(&src_path, main_src)
            .map_err(|e| ApiError::internal(format!("write {}: {e}", src_path.display())))?;
        let out = Command::new("rustc")
            .arg("-O")
            .arg(&src_path)
            .arg("-o")
            .arg(&prog)
            .output()
            .map_err(|e| ApiError::internal(format!("spawn rustc: {e}")))?;
        if !out.status.success() {
            return Err(ApiError::internal(format!(
                "rustc failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
    }
    let mut cmd = Command::new(&prog);
    for v in inputs {
        cmd.arg(format!("{v}"));
    }
    let out = cmd
        .output()
        .map_err(|e| ApiError::internal(format!("run induced program: {e}")))?;
    if !out.status.success() {
        return Err(ApiError::internal(format!(
            "induced program exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let value = if raw == "None" {
        None
    } else {
        raw.parse::<f64>().ok().filter(|v| v.is_finite())
    };
    Ok(RunOutcome {
        value,
        raw,
        cached,
        source,
    })
}

/// `POST /api/method/run-native {arity?, method?, inputs}`
///
/// Run an induced method natively: compiles its emitted Rust source with
/// rustc (cached under `.anax-native/` in the workspace) and executes it.
/// `method` (method text) wins over the committed method for `arity`.
pub fn run_native_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let inputs = inputs_from(body)?;
    let (text, expr) = match body.get("method").and_then(Json::as_str) {
        Some(t) => (
            t.to_string(),
            Expr::parse(t).map_err(|e| ApiError::bad_request(format!("{e}")))?,
        ),
        None => {
            let arity = body_usize(body, "arity")?.ok_or_else(|| {
                ApiError::bad_request("arity or method is required")
            })?;
            let image =
                view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
            let comp = format!("methods/arity{arity}");
            let facet = image
                .compartments
                .get(&comp)
                .and_then(|fs| {
                    fs.iter()
                        .find(|f| f.verified && f.kind == FacetKind::Procedure)
                })
                .ok_or_else(|| {
                    ApiError::conflict(format!("no verified method for arity {arity}"))
                })?;
            let text = facet.content.clone();
            let expr = Expr::parse(&text).map_err(|e| {
                ApiError::internal(format!("stored method does not parse: {e}"))
            })?;
            (text, expr)
        }
    };
    if expr.arity() != inputs.len() {
        return Err(ApiError::bad_request(format!(
            "method arity {} != inputs {}",
            expr.arity(),
            inputs.len()
        )));
    }
    if contains_call(&expr) {
        return Err(ApiError::bad_request(
            "call meta-methods have no native form; resolve via the router",
        ));
    }
    let outcome = compile_and_run(&app.config.workspace, &expr, &inputs)?;
    Ok(obj(vec![
        ("method", Json::Str(text)),
        ("source", Json::Str(outcome.source)),
        ("cached", Json::Bool(outcome.cached)),
        (
            "result",
            outcome.value.map(Json::Num).unwrap_or(Json::Null),
        ),
        ("raw", Json::Str(outcome.raw)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::image::{create, mutate};
    use crate::engine::state::EngineConfig;
    use anax_core::image::{Facet, FacetKind};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gantry-native-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn rustc_available() -> bool {
        Command::new("rustc")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    }

    fn body(method: &str, inputs: Vec<f64>) -> Json {
        obj(vec![
            ("method", Json::Str(method.into())),
            (
                "inputs",
                Json::Arr(inputs.into_iter().map(Json::Num).collect()),
            ),
        ])
    }

    #[test]
    fn div_by_zero_guarded_method_runs_natively() {
        if !rustc_available() {
            eprintln!("skip: rustc not found");
            return;
        }
        let ws = temp_workspace("divzero");
        let app = Daemon::new(EngineConfig::for_test(ws.clone()));
        // 10 / 2 = 5 through the compiled program (first call compiles).
        let ok = run_native_cmd(&app, &body("(div v0 v1)", vec![10.0, 2.0])).unwrap();
        assert_eq!(ok.get("result").and_then(Json::as_f64), Some(5.0));
        assert_eq!(ok.get("cached"), Some(&Json::Bool(false)));
        // 10 / 0: the emitted zero guard yields None instead of inf/panic,
        // and the cached binary is reused.
        let zero = run_native_cmd(&app, &body("(div v0 v1)", vec![10.0, 0.0])).unwrap();
        assert_eq!(zero.get("result"), Some(&Json::Null));
        assert_eq!(zero.get("raw").and_then(Json::as_str), Some("None"));
        assert_eq!(zero.get("cached"), Some(&Json::Bool(true)));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn folddyn_method_compiles_and_runs_natively() {
        if !rustc_available() {
            eprintln!("skip: rustc not found");
            return;
        }
        let ws = temp_workspace("folddyn");
        let app = Daemon::new(EngineConfig::for_test(ws.clone()));
        // Runtime count in slot 3: sums first 2 elements of [1,2,3].
        let result = run_native_cmd(
            &app,
            &body("(folddyn 3 c0 (add v0 v1))", vec![1.0, 2.0, 3.0, 2.0]),
        )
        .unwrap();
        assert_eq!(result.get("result").and_then(Json::as_f64), Some(3.0));
        let source = result.get("source").and_then(Json::as_str).unwrap();
        assert!(source.contains("as usize"), "fold loop emitted: {source}");
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn arity_mismatch_and_call_methods_are_rejected() {
        if !rustc_available() {
            eprintln!("skip: rustc not found");
            return;
        }
        let ws = temp_workspace("reject");
        let app = Daemon::new(EngineConfig::for_test(ws.clone()));
        let err = run_native_cmd(&app, &body("(add v0 v1)", vec![1.0])).unwrap_err();
        assert_eq!(err.status, 400);
        let err = run_native_cmd(
            &app,
            &body("(call 1 methods/arity1 base)", vec![1.0]),
        )
        .unwrap_err();
        assert_eq!(err.status, 400);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn stored_method_runs_by_arity() {
        if !rustc_available() {
            eprintln!("skip: rustc not found");
            return;
        }
        let ws = temp_workspace("stored");
        let app = Daemon::new(EngineConfig::for_test(ws.clone()));
        create(&app, &obj(vec![("path", Json::Str("mind.mosaic".into()))])).unwrap();
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 96,
                    kind: FacetKind::Procedure,
                    name: "div".into(),
                    content: "(div v0 v1)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let body = obj(vec![
            ("arity", Json::Num(2.0)),
            (
                "inputs",
                Json::Arr(vec![Json::Num(9.0), Json::Num(3.0)]),
            ),
        ]);
        let result = run_native_cmd(&app, &body).unwrap();
        assert_eq!(result.get("method").and_then(Json::as_str), Some("(div v0 v1)"));
        assert_eq!(result.get("result").and_then(Json::as_f64), Some(3.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }
}
