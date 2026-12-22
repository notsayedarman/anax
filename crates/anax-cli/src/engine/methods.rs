//! Method endpoints of the runtime API: assimilation (numeric and text),
//! answering, ablation and drawing. Mutations go through `engine::image::mutate`.

use crate::commands::image::parse_rows;
use crate::engine::image::{body_f64, body_str, body_usize, mutate, obj, view};
use crate::engine::state::{ApiError, Daemon};
use anax_core::assimilate::{self, AdoptionOutcome};
use anax_core::image::FacetKind;
use anax_core::json::Json;
use anax_core::retrieval::{self, MethodSet};
use anax_core::text::{TextMethod, assimilate_text};
use std::path::Path;

fn inputs_from(body: &Json) -> Result<Vec<f64>, ApiError> {
    let values = body
        .get("inputs")
        .and_then(Json::as_array)
        .ok_or_else(|| ApiError::bad_request("inputs must be an array of numbers"))?;
    values
        .iter()
        .map(|v| {
            v.as_f64()
                .ok_or_else(|| ApiError::bad_request("every input must be a number"))
        })
        .collect()
}

fn dataset_text(path: &Path) -> Result<String, ApiError> {
    std::fs::read_to_string(path)
        .map_err(|e| ApiError::bad_request(format!("read {}: {e}", path.display())))
}

/// `POST /api/assimilate {dataset,maxNodes?,minHeldOut?}`
pub fn assimilate(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let path =
        crate::engine::image::workspace_path(&app.config.workspace, body_str(body, "dataset")?)?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dataset")
        .to_string();
    let dataset = assimilate::clean(&name, parse_rows(&path.display().to_string()));
    if dataset.rows.is_empty() {
        return Err(ApiError::bad_request(format!(
            "no usable rows in {}",
            path.display()
        )));
    }
    let max_nodes = body_usize(body, "maxNodes")?.unwrap_or(5);
    let min_held_out = body_f64(body, "minHeldOut")?.unwrap_or(assimilate::DEFAULT_MIN_HELD_OUT);
    let outcomes = assimilate::assimilate_with(&dataset, max_nodes, min_held_out);
    let methods: Vec<Json> = outcomes
        .iter()
        .filter_map(|o| match o {
            AdoptionOutcome::Committed(m) => Some(obj(vec![
                ("arity", Json::Num(m.arity as f64)),
                ("method", Json::Str(m.expr.to_text())),
                ("fit", Json::Num(m.fit_pass)),
                ("heldOut", Json::Num(m.held_out_pass)),
                ("support", Json::Num(m.support as f64)),
            ])),
            _ => None,
        })
        .collect();
    let quarantined: usize = outcomes
        .iter()
        .filter(|o| matches!(o, AdoptionOutcome::Quarantined { .. }))
        .count();
    let committed = methods.len();
    let seq = mutate(app, |image| {
        let (c, q) = assimilate::adopt(image, &name, &outcomes);
        image.identity.version += 1;
        image.append_ledger(
            "image.save",
            format!(
                "version={} rows={} committed={c} quarantined={q}",
                image.identity.version,
                dataset.rows.len()
            ),
        );
        Ok(image.ledger.len() as u64)
    })?;
    Ok(obj(vec![
        ("dataset", Json::Str(name)),
        ("rows", Json::Num(dataset.rows.len() as f64)),
        ("committed", Json::Num(committed as f64)),
        ("quarantined", Json::Num(quarantined as f64)),
        ("methods", Json::Arr(methods)),
        ("ledgerSeq", Json::Num(seq as f64)),
    ]))
}

/// `POST /api/assimilate-text {dataset,maxOps?}`
pub fn assimilate_text_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let path =
        crate::engine::image::workspace_path(&app.config.workspace, body_str(body, "dataset")?)?;
    let text = dataset_text(&path)?;
    let rows: Vec<(String, String)> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            l.split_once('\t')
                .map(|(a, b)| (a.to_string(), b.to_string()))
        })
        .collect();
    if rows.is_empty() {
        return Err(ApiError::bad_request(format!(
            "no tab-separated rows in {}",
            path.display()
        )));
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("text")
        .to_string();
    let max_ops = body_usize(body, "maxOps")?.unwrap_or(3);
    let mut result = (false, 0.0);
    let seq = mutate(app, |image| {
        result = assimilate_text(image, &name, &rows, max_ops);
        image.identity.version += 1;
        image.append_ledger(
            "image.save",
            format!("version={} text_dataset={name}", image.identity.version),
        );
        Ok(image.ledger.len() as u64)
    })?;
    Ok(obj(vec![
        ("dataset", Json::Str(name)),
        ("rows", Json::Num(rows.len() as f64)),
        ("committed", Json::Bool(result.0)),
        ("heldOutPass", Json::Num(result.1)),
        ("ledgerSeq", Json::Num(seq as f64)),
    ]))
}

/// `POST /api/ask {inputs}`
pub fn ask(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let inputs = inputs_from(body)?;
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    match assimilate::answer_from_image(&image, &inputs) {
        Some(value) => Ok(obj(vec![
            ("value", Json::Num(value)),
            ("inputs", Json::Num(inputs.len() as f64)),
        ])),
        None => Err(ApiError::conflict(format!(
            "no verified method answers arity {}",
            inputs.len()
        ))),
    }
}

/// `POST /api/apply-text {input}`
pub fn apply_text(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let input = body_str(body, "input")?;
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let method = image
        .compartments
        .get("methods/text")
        .and_then(|facets| {
            facets
                .iter()
                .find(|f| f.verified && f.kind == FacetKind::Skill)
                .and_then(|f| TextMethod::parse(&f.content))
        })
        .ok_or_else(|| ApiError::conflict("no verified text method"))?;
    Ok(obj(vec![
        ("input", Json::Str(input.into())),
        ("output", Json::Str(method.apply(input))),
    ]))
}

/// `POST /api/ablate {mode?,methods?,queries,repeats,arities?}`
pub fn ablate(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let mode = body.get("mode").and_then(Json::as_str).unwrap_or("image");
    let arities = body_usize(body, "arities")?.unwrap_or(4).max(1);
    let set = match mode {
        "image" => {
            let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
            MethodSet::from_image(&image)
        }
        "synthetic" => {
            let methods = body_usize(body, "methods")?.unwrap_or(60);
            MethodSet::synthetic_with_arities(methods, arities)
        }
        other => return Err(ApiError::bad_request(format!("unknown mode {other}"))),
    };
    if set.methods.is_empty() {
        return Err(ApiError::conflict("no verified methods to ablate"));
    }
    let queries = body_usize(body, "queries")?.unwrap_or(100);
    let repeats = body_usize(body, "repeats")?.unwrap_or(20);
    // Same deterministic query stream as the CLI's `ablate` (LCG, fixed seed).
    let available_arities: Vec<usize> = set
        .methods
        .iter()
        .map(|(a, _)| *a)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let next = |s: &mut u64| {
        *s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *s
    };
    let query_list: Vec<Vec<f64>> = (0..queries)
        .map(|i| {
            let arity = available_arities[i % available_arities.len()];
            (0..arity)
                .map(|j| ((next(&mut seed) >> 40) % 1000) as f64 / 100.0 + j as f64)
                .collect()
        })
        .collect();
    let c = retrieval::compare(&set, &query_list, repeats);
    Ok(obj(vec![
        ("mode", Json::Str(mode.into())),
        ("methods", Json::Num(c.methods as f64)),
        ("queries", Json::Num(c.queries as f64)),
        ("agree", Json::Bool(c.agree)),
        ("methodBytes", Json::Num(c.method_bytes as f64)),
        ("indexBytes", Json::Num(c.index_bytes as f64)),
        ("flatEvals", Json::Num(c.flat_evals as f64)),
        ("hierarchicalEvals", Json::Num(c.hierarchical_evals as f64)),
        ("indexedEvals", Json::Num(c.indexed_evals as f64)),
        ("flatMedianNs", Json::Num(c.flat_median_ns as f64)),
        (
            "hierarchicalMedianNs",
            Json::Num(c.hierarchical_median_ns as f64),
        ),
        ("indexedMedianNs", Json::Num(c.indexed_median_ns as f64)),
        (
            "evalRatio",
            Json::Num(c.flat_evals as f64 / c.hierarchical_evals.max(1) as f64),
        ),
        (
            "timeRatio",
            Json::Num(c.flat_median_ns as f64 / c.hierarchical_median_ns.max(1) as f64),
        ),
    ]))
}

/// `POST /api/draw {out}`
pub fn draw(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let out = crate::engine::image::workspace_path(&app.config.workspace, body_str(body, "out")?)?;
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let drawn = anax_core::draw::methods(&image);
    let svg = anax_core::draw::render_svg(&drawn, 240, 140);
    std::fs::write(&out, svg)
        .map_err(|e| ApiError::internal(format!("write {}: {e}", out.display())))?;
    Ok(obj(vec![
        ("out", Json::Str(out.display().to_string())),
        ("methods", Json::Num(drawn.len() as f64)),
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
            "gantry-m-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(workspace: &Path) -> Daemon {
        Daemon::new(EngineConfig::for_test(workspace.to_path_buf()))
    }

    fn open_new(app: &Daemon) {
        crate::engine::image::create(app, &obj(vec![("path", Json::Str("mind.mosaic".into()))]))
            .unwrap();
    }

    fn write_arith(ws: &Path) -> &'static str {
        let rows: Vec<String> = (0..30).map(|i| format!("{i},{}", (i * 7) % 5)).collect();
        let text = rows
            .iter()
            .enumerate()
            .map(|(i, r)| format!("{r},{}", i as f64 + ((i * 7) % 5) as f64))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(ws.join("arith.csv"), format!("{text}\n")).unwrap();
        "arith.csv"
    }

    #[test]
    fn assimilate_then_answer_after_source_removal() {
        let ws = temp_workspace("assim");
        let app = app_in(&ws);
        open_new(&app);
        let dataset = write_arith(&ws);
        let result = assimilate(&app, &obj(vec![("dataset", Json::Str(dataset.into()))])).unwrap();
        assert_eq!(result.get("committed").and_then(Json::as_f64), Some(1.0));
        let answer = ask(
            &app,
            &obj(vec![(
                "inputs",
                Json::Arr(vec![Json::Num(3.0), Json::Num(9.0)]),
            )]),
        )
        .unwrap();
        assert_eq!(answer.get("value").and_then(Json::as_f64), Some(12.0));
        std::fs::remove_file(ws.join("arith.csv")).unwrap();
        let again = ask(
            &app,
            &obj(vec![(
                "inputs",
                Json::Arr(vec![Json::Num(3.0), Json::Num(9.0)]),
            )]),
        )
        .unwrap();
        assert_eq!(again.get("value").and_then(Json::as_f64), Some(12.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn text_method_roundtrip() {
        let ws = temp_workspace("text");
        let app = app_in(&ws);
        open_new(&app);
        let rows: Vec<String> = (0..12).map(|i| format!("item-{i}\t{i}!")).collect();
        std::fs::write(ws.join("text.tsv"), rows.join("\n") + "\n").unwrap();
        let result =
            assimilate_text_cmd(&app, &obj(vec![("dataset", Json::Str("text.tsv".into()))]))
                .unwrap();
        assert_eq!(result.get("committed").and_then(Json::as_bool), Some(true));
        let applied = apply_text(&app, &obj(vec![("input", Json::Str("item-42".into()))])).unwrap();
        assert_eq!(applied.get("output").and_then(Json::as_str), Some("42!"));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn ask_without_a_method_is_a_conflict() {
        let ws = temp_workspace("noask");
        let app = app_in(&ws);
        open_new(&app);
        let err = ask(
            &app,
            &obj(vec![("inputs", Json::Arr(vec![Json::Num(1.0)]))]),
        )
        .unwrap_err();
        assert_eq!(err.status, 409);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn bad_inputs_are_rejected() {
        let ws = temp_workspace("badask");
        let app = app_in(&ws);
        open_new(&app);
        assert_eq!(
            ask(&app, &obj(vec![("inputs", Json::Str("3,9".into()))]))
                .unwrap_err()
                .status,
            400
        );
        assert_eq!(
            ask(
                &app,
                &obj(vec![("inputs", Json::Arr(vec![Json::Str("x".into())]))])
            )
            .unwrap_err()
            .status,
            400
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn ablate_image_and_synthetic_modes_agree() {
        let ws = temp_workspace("ablate");
        let app = app_in(&ws);
        open_new(&app);
        let dataset = write_arith(&ws);
        assimilate(&app, &obj(vec![("dataset", Json::Str(dataset.into()))])).unwrap();
        let image_arm = ablate(
            &app,
            &obj(vec![
                ("queries", Json::Num(50.0)),
                ("repeats", Json::Num(3.0)),
            ]),
        )
        .unwrap();
        assert_eq!(image_arm.get("agree").and_then(Json::as_bool), Some(true));
        let synthetic = ablate(
            &app,
            &obj(vec![
                ("mode", Json::Str("synthetic".into())),
                ("methods", Json::Num(200.0)),
                ("queries", Json::Num(50.0)),
                ("repeats", Json::Num(3.0)),
            ]),
        )
        .unwrap();
        assert_eq!(synthetic.get("agree").and_then(Json::as_bool), Some(true));
        assert!(
            synthetic.get("evalRatio").and_then(Json::as_f64).unwrap()
                > image_arm.get("evalRatio").and_then(Json::as_f64).unwrap()
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn draw_writes_only_inside_the_workspace() {
        let ws = temp_workspace("draw");
        let app = app_in(&ws);
        open_new(&app);
        let out = draw(&app, &obj(vec![("out", Json::Str("drawing.svg".into()))])).unwrap();
        assert!(std::path::Path::new(out.get("out").and_then(Json::as_str).unwrap()).exists());
        assert_eq!(
            draw(
                &app,
                &obj(vec![("out", Json::Str("/tmp/escape.svg".into()))])
            )
            .unwrap_err()
            .status,
            400
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }
}
