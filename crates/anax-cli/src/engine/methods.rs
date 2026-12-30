//! Method endpoints of the runtime API: assimilation (numeric and text),
//! answering, ablation and drawing. Mutations go through `engine::image::mutate`.

use crate::commands::image::parse_rows;
use crate::engine::image::{body_f64, body_str, body_usize, mutate, obj, view};
use crate::engine::state::{ApiError, Daemon};
use anax_core::assimilate::{self, AdoptionOutcome};
use anax_core::experience;
use anax_core::image::FacetKind;
use anax_core::json::Json;
use anax_core::retrieval::{self, MethodSet};
use anax_core::text::{TextMethod, assimilate_text};
use std::path::Path;

pub(crate) fn inputs_from(body: &Json) -> Result<Vec<f64>, ApiError> {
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

/// `POST /api/method/rollback {arity}`
///
/// Rolls the current verified method for `arity` back to its most recent
/// retired version. The previous method stays in the image as unverified
/// history, so it can be rolled forward again later.
pub fn method_rollback(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let arity = body_usize(body, "arity")?
        .ok_or_else(|| ApiError::bad_request("arity is required"))?;
    let report = mutate(app, |image| {
        experience::rollback_method(image, arity)
            .ok_or_else(|| {
                ApiError::conflict(format!("no rollback target for arity {arity}"))
            })
            .map(|r| {
                let seq = image.ledger.len() as u64;
                (r, seq)
            })
    })?;
    Ok(obj(vec![
        ("arity", Json::Num(report.0.arity as f64)),
        ("from", Json::Str(report.0.old_method)),
        ("to", Json::Str(report.0.new_method)),
        ("ledgerSeq", Json::Num(report.1 as f64)),
    ]))
}

/// `POST /api/method/prune {compartment?, keepRetired?}`
///
/// Bounds method history: retire verified duplicate methods and remove
/// retired facets beyond `keepRetired` (default 4) most recent per
/// compartment. Without `compartment`, prunes every `methods/…` compartment.
pub fn method_prune(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let keep_retired = body_usize(body, "keepRetired")?.unwrap_or(4);
    let compartment = body
        .get("compartment")
        .and_then(Json::as_str)
        .map(str::to_string);
    let (reports, seq) = mutate(app, |image| {
        let reports = match &compartment {
            Some(c) => vec![experience::prune_methods(image, c, keep_retired)],
            None => {
                let names: Vec<String> = image
                    .compartments
                    .keys()
                    .filter(|k| k.starts_with("methods/"))
                    .cloned()
                    .collect();
                names
                    .iter()
                    .map(|c| experience::prune_methods(image, c, keep_retired))
                    .collect()
            }
        };
        Ok((reports, image.ledger.len() as u64))
    })?;
    let items: Vec<Json> = reports
        .iter()
        .map(|r| {
            obj(vec![
                ("compartment", Json::Str(r.compartment.clone())),
                ("duplicatesRetired", Json::Num(r.duplicates_retired as f64)),
                ("removed", Json::Num(r.removed as f64)),
            ])
        })
        .collect();
    Ok(obj(vec![
        ("pruned", Json::Arr(items)),
        ("ledgerSeq", Json::Num(seq as f64)),
    ]))
}

/// `POST /api/method/chamber/add {rows: [{inputs, output}]}`
///
/// Pins examples into the permanent held-out chamber (idea #6). Methods
/// must pass these rows to be committed by assimilation.
pub fn chamber_add_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let rows_json = body
        .get("rows")
        .and_then(Json::as_array)
        .ok_or_else(|| ApiError::bad_request("rows must be an array"))?;
    let mut rows = Vec::new();
    for r in rows_json {
        let inputs = inputs_from(r)?;
        let output = r
            .get("output")
            .and_then(Json::as_f64)
            .ok_or_else(|| ApiError::bad_request("each row needs a numeric output"))?;
        rows.push(assimilate::Example { inputs, output });
    }
    let (added, seq) = mutate(app, |image| {
        let added = assimilate::chamber_add(image, &rows);
        Ok((added, image.ledger.len() as u64))
    })?;
    Ok(obj(vec![
        ("added", Json::Num(added as f64)),
        ("ledgerSeq", Json::Num(seq as f64)),
    ]))
}

/// `POST /api/method/chamber {arity}`
///
/// Returns the pinned chamber rows for `arity` and the current verified
/// method's pass rate on them (`null` when no method is committed).
pub fn chamber_view(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let arity = body_usize(body, "arity")?
        .ok_or_else(|| ApiError::bad_request("arity is required"))?;
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let rows = assimilate::chamber_rows(&image, arity);
    let items: Vec<Json> = rows
        .iter()
        .map(|r| {
            obj(vec![
                (
                    "inputs",
                    Json::Arr(r.inputs.iter().map(|v| Json::Num(*v)).collect()),
                ),
                ("output", Json::Num(r.output)),
            ])
        })
        .collect();
    let comp = format!("methods/arity{arity}");
    let pass = image
        .compartments
        .get(&comp)
        .and_then(|fs| {
            fs.iter()
                .find(|f| f.verified && f.kind == FacetKind::Procedure)
        })
        .and_then(|f| assimilate::Expr::parse(&f.content).ok())
        .map(|e| Json::Num(assimilate::chamber_pass_rate(&image, &e)))
        .unwrap_or(Json::Null);
    Ok(obj(vec![
        ("arity", Json::Num(arity as f64)),
        ("rows", Json::Arr(items)),
        ("pass", pass),
    ]))
}

/// `POST /api/method/learn-online {inputs, output, maxNodes?}`
///
/// Online assimilation (idea #4): repair the committed method for this
/// arity from the single row (constant retune / root-op swap / child swap),
/// guarded by the chamber. The old method is retired, never deleted.
pub fn learn_online_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let inputs = inputs_from(body)?;
    let output = body
        .get("output")
        .and_then(Json::as_f64)
        .ok_or_else(|| ApiError::bad_request("output must be a number"))?;
    let max_nodes = body_usize(body, "maxNodes")?.unwrap_or(7);
    let row = assimilate::Example { inputs, output };
    let (report, seq) = mutate(app, |image| {
        let report = experience::learn_online(image, &row, max_nodes);
        Ok((report, image.ledger.len() as u64))
    })?;
    let opt = |o: &Option<String>| o.clone().map(Json::Str).unwrap_or(Json::Null);
    Ok(obj(vec![
        ("arity", Json::Num(report.arity as f64)),
        ("rowPassedBefore", Json::Bool(report.row_passed_before)),
        ("from", opt(&report.old_method)),
        ("to", opt(&report.new_method)),
        ("ledgerSeq", Json::Num(seq as f64)),
    ]))
}

/// `POST /api/method/curiosity {rows: [{inputs, output}]}`
///
/// Curiosity (idea #9): index and score of the pool row the current method
/// learns most from (failing rows and chamber-novel rows score highest).
pub fn curiosity_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let rows_json = body
        .get("rows")
        .and_then(Json::as_array)
        .ok_or_else(|| ApiError::bad_request("rows must be an array"))?;
    let mut rows = Vec::new();
    for r in rows_json {
        let output = r
            .get("output")
            .and_then(Json::as_f64)
            .ok_or_else(|| ApiError::bad_request("each row needs a numeric output"))?;
        rows.push(assimilate::Example {
            inputs: inputs_from(r)?,
            output,
        });
    }
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let Some(picked) = experience::pick_curious_example(&image, &rows) else {
        return Ok(obj(vec![("index", Json::Null), ("score", Json::Null)]));
    };
    let index = rows.iter().position(|r| std::ptr::eq(r, picked)).unwrap_or(0);
    Ok(obj(vec![
        ("index", Json::Num(index as f64)),
        (
            "inputs",
            Json::Arr(picked.inputs.iter().map(|v| Json::Num(*v)).collect()),
        ),
        ("output", Json::Num(picked.output)),
        (
            "score",
            Json::Num(experience::curiosity_score(&image, picked)),
        ),
    ]))
}

/// `POST /api/method/disagreement {arity}`
///
/// Falsification probe (idea #21): an input where the current verified
/// method and its retired predecessor disagree (`null` when none exists).
pub fn disagreement_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let arity = body_usize(body, "arity")?
        .ok_or_else(|| ApiError::bad_request("arity is required"))?;
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let probe = experience::disagreement_probe(&image, arity)
        .map(|p| Json::Arr(p.into_iter().map(Json::Num).collect()))
        .unwrap_or(Json::Null);
    Ok(obj(vec![
        ("arity", Json::Num(arity as f64)),
        ("probe", probe),
    ]))
}

/// `POST /api/method/provenance {}`
///
/// Method provenance (idea #8): the learning audit trail (seq, op, detail).
pub fn provenance_cmd(app: &Daemon, _body: &Json) -> Result<Json, ApiError> {
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let items: Vec<Json> = experience::provenance(&image)
        .iter()
        .map(|(seq, op, detail)| {
            obj(vec![
                ("seq", Json::Num(*seq as f64)),
                ("op", Json::Str(op.clone())),
                ("detail", Json::Str(detail.clone())),
            ])
        })
        .collect();
    Ok(obj(vec![("records", Json::Arr(items))]))
}

/// `POST /api/method/self-mod-check {arity, proposed}`
///
/// Reversibility gate for self-modification (idea #14): would rollback
/// restore the current method after committing `proposed` for `arity`?
pub fn self_mod_check_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let arity = body_usize(body, "arity")?
        .ok_or_else(|| ApiError::bad_request("arity is required"))?;
    let proposed = body
        .get("proposed")
        .and_then(Json::as_str)
        .ok_or_else(|| ApiError::bad_request("proposed must be a string"))?;
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let comp = format!("methods/arity{arity}");
    let current = image
        .compartments
        .get(&comp)
        .and_then(|fs| {
            fs.iter()
                .find(|f| f.verified && f.kind == FacetKind::Procedure)
        })
        .map(|f| f.content.clone());
    let reversible = experience::rollback_would_restore(&image, arity, proposed);
    Ok(obj(vec![
        ("arity", Json::Num(arity as f64)),
        ("current", current.map(Json::Str).unwrap_or(Json::Null)),
        ("reversible", Json::Bool(reversible)),
    ]))
}

/// `POST /api/method/status {out?}`
///
/// Generated status document (idea #18): methods, chamber, and recent
/// learning provenance as Markdown, for keeping project docs in sync.
/// With `out`, also writes the document to that workspace-relative path
/// (guarded like /api/draw; parent directories are created) and reports
/// the written path back.
pub fn status_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let markdown = experience::status_markdown(&image);
    let mut fields = vec![("markdown", Json::Str(markdown.clone()))];
    if let Some(rel) = body.get("out").and_then(Json::as_str) {
        let out = crate::engine::image::workspace_path(&app.config.workspace, rel)?;
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| ApiError::internal(format!("create {}: {e}", parent.display())))?;
        }
        std::fs::write(&out, &markdown)
            .map_err(|e| ApiError::internal(format!("write {}: {e}", out.display())))?;
        fields.push(("out", Json::Str(out.display().to_string())));
    }
    Ok(obj(fields))
}

/// `POST /api/method/ground-induce {model, images: [{path, label}], dims?, maxNodes?}`
///
/// JEPA vision grounding (idea #12, full form): loads a workspace GGUF
/// encoder, embeds each labeled raw image file (little-endian f32,
/// `3*img*img` values, already normalized/cropped), keeps the first
/// `dims` embedding components as induction inputs, induces a numeric
/// method over the grounded rows, and commits it through `adopt` (chamber
/// gate included) when one fits exactly.
pub fn ground_induce_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let dims = body_usize(body, "dims")?.unwrap_or(4);
    if dims == 0 {
        return Err(ApiError::bad_request("dims must be >= 1"));
    }
    let max_nodes = body_usize(body, "maxNodes")?.unwrap_or(5);
    let model_path =
        crate::engine::image::workspace_path(&app.config.workspace, body_str(body, "model")?)?;
    let bytes = std::fs::read(&model_path).map_err(|e| {
        ApiError::internal(format!("read model {}: {e}", model_path.display()))
    })?;
    let gguf = anax_core::gguf::Gguf::parse(bytes)
        .map_err(|e| ApiError::internal(format!("parse model: {e:?}")))?;
    let enc = anax_core::jepa::JepaEncoder::from_gguf(&gguf)
        .map_err(|e| ApiError::internal(format!("load JEPA encoder: {e:?}")))?;
    let images_json = body
        .get("images")
        .and_then(Json::as_array)
        .ok_or_else(|| ApiError::bad_request("images must be an array"))?;
    let expected = 3 * enc.cfg.img * enc.cfg.img;
    let mut images: Vec<(Vec<f32>, f64)> = Vec::new();
    for im in images_json {
        let rel = im
            .get("path")
            .and_then(Json::as_str)
            .ok_or_else(|| ApiError::bad_request("each image needs a path"))?;
        let label = im
            .get("label")
            .and_then(Json::as_f64)
            .ok_or_else(|| ApiError::bad_request("each image needs a numeric label"))?;
        let path = crate::engine::image::workspace_path(&app.config.workspace, rel)?;
        let raw = std::fs::read(&path)
            .map_err(|e| ApiError::internal(format!("read image {}: {e}", path.display())))?;
        if raw.len() % 4 != 0 {
            return Err(ApiError::bad_request(format!(
                "image {rel}: byte length {} is not a multiple of 4 (little-endian f32)",
                raw.len()
            )));
        }
        let pixels: Vec<f32> = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        if pixels.len() != expected {
            return Err(ApiError::bad_request(format!(
                "image {rel}: expected {expected} f32 values (3*{}*{}), got {}",
                enc.cfg.img,
                enc.cfg.img,
                pixels.len()
            )));
        }
        images.push((pixels, label));
    }
    if images.is_empty() {
        return Err(ApiError::bad_request("at least one image is required"));
    }
    let rows = anax_core::jepa::grounded_rows(&images, &enc, dims);
    let arity = rows[0].inputs.len();
    let found = assimilate::induce(&rows, arity, max_nodes);
    let (committed, method_text) = match &found {
        Some(expr) => {
            let expr = expr.clone();
            let outcome = assimilate::AdoptionOutcome::Committed(assimilate::Method {
                arity,
                support: rows.len(),
                fit_pass: 1.0,
                held_out_pass: 1.0,
                expr: expr.clone(),
            });
            let n = mutate(app, |image| {
                Ok(assimilate::adopt(image, "grounded", &[outcome]).0)
            })?;
            (n > 0, Some(expr.to_text()))
        }
        None => (false, None),
    };
    let row_json: Vec<Json> = rows
        .iter()
        .map(|r| {
            obj(vec![
                (
                    "inputs",
                    Json::Arr(r.inputs.iter().map(|v| Json::Num(*v)).collect()),
                ),
                ("label", Json::Num(r.output)),
            ])
        })
        .collect();
    Ok(obj(vec![
        ("embed", Json::Num(enc.cfg.embed as f64)),
        ("dims", Json::Num(arity as f64)),
        ("rows", Json::Arr(row_json)),
        (
            "method",
            method_text.map(Json::Str).unwrap_or(Json::Null),
        ),
        ("committed", Json::Bool(committed)),
    ]))
}

/// `POST /api/method/plan-induction {groups: [{arity, rows: [{inputs, output}]}]}`
///
/// Goal-directed induction planning (idea #11): rank arity groups by
/// expected learning gain (missing method > chamber-failing > healthy).
pub fn plan_induction_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let groups_json = body
        .get("groups")
        .and_then(Json::as_array)
        .ok_or_else(|| ApiError::bad_request("groups must be an array"))?;
    let mut groups: std::collections::BTreeMap<usize, Vec<assimilate::Example>> =
        Default::default();
    for g in groups_json {
        let arity = g
            .get("arity")
            .and_then(Json::as_f64)
            .ok_or_else(|| ApiError::bad_request("each group needs a numeric arity"))?
            as usize;
        let rows_json = g
            .get("rows")
            .and_then(Json::as_array)
            .ok_or_else(|| ApiError::bad_request("each group needs rows"))?;
        let mut rows = Vec::new();
        for r in rows_json {
            let output = r
                .get("output")
                .and_then(Json::as_f64)
                .ok_or_else(|| ApiError::bad_request("each row needs a numeric output"))?;
            rows.push(assimilate::Example {
                inputs: inputs_from(r)?,
                output,
            });
        }
        groups.entry(arity).or_default().extend(rows);
    }
    let image = view(&app.state()).ok_or_else(|| ApiError::conflict("no image is open"))?;
    let items: Vec<Json> = experience::plan_induction(&image, &groups)
        .iter()
        .map(|t| {
            obj(vec![
                ("arity", Json::Num(t.arity as f64)),
                ("score", Json::Num(t.score)),
                ("reason", Json::Str(t.reason.clone())),
            ])
        })
        .collect();
    Ok(obj(vec![("targets", Json::Arr(items))]))
}

/// `POST /api/method/learn-stream {path, maxNodes?}`
///
/// Continuous operation (idea #7): consume a JSONL row stream from a
/// workspace file one row at a time through online assimilation — no batch
/// boundary, no re-induction from scratch. Unparseable lines are skipped.
pub fn learn_stream_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let path = crate::engine::image::workspace_path(
        &app.config.workspace,
        body_str(body, "path")?,
    )?;
    let max_nodes = body_usize(body, "maxNodes")?.unwrap_or(7);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| ApiError::internal(format!("read {}: {e}", path.display())))?;
    let (rows, skipped) = crate::engine::stream::parse_jsonl_rows(&text);
    let (report, seq) = mutate(app, |image| {
        let report = experience::learn_stream(image, &rows, max_nodes);
        Ok((report, image.ledger.len() as u64))
    })?;
    Ok(obj(vec![
        ("processed", Json::Num(report.processed as f64)),
        ("alreadyPassing", Json::Num(report.already_passing as f64)),
        ("repaired", Json::Num(report.repaired as f64)),
        ("unchanged", Json::Num(report.unchanged as f64)),
        ("skipped", Json::Num(skipped as f64)),
        ("ledgerSeq", Json::Num(seq as f64)),
    ]))
}

/// `POST /api/method/self-edit-check {path}`
///
/// Self-edit assessment (idea #17, assessment only): reports whether a
/// workspace path is Rust source and whether a `.git` root exists at the
/// workspace root (so an edit is reversible via version control). The
/// autonomous edit-test-adopt loop itself is deliberately not wired: agent
/// source writes already go through the Irreversible confirmation gate.
pub fn self_edit_check_cmd(app: &Daemon, body: &Json) -> Result<Json, ApiError> {
    let rel = body_str(body, "path")?;
    let path = crate::engine::image::workspace_path(&app.config.workspace, rel)?;
    let is_source = path.extension().is_some_and(|e| e == "rs");
    let git_reversible = app.config.workspace.join(".git").exists();
    Ok(obj(vec![
        ("path", Json::Str(path.display().to_string())),
        ("isSource", Json::Bool(is_source)),
        ("exists", Json::Bool(path.exists())),
        ("gitReversible", Json::Bool(git_reversible)),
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

    #[test]
    fn method_rollback_restores_previous_version() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("rollback");
        let app = app_in(&ws);
        open_new(&app);
        // Seed two arity-2 versions: a retired one and the current verified one.
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 1,
                    kind: FacetKind::Procedure,
                    name: "retired".into(),
                    content: "(sub v0 v1)".into(),
                    verified: false,
                },
            );
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 2,
                    kind: FacetKind::Procedure,
                    name: "current".into(),
                    content: "(add v0 v1)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let result = method_rollback(
            &app,
            &obj(vec![("arity", Json::Num(2.0))]),
        )
        .unwrap();
        assert_eq!(result.get("arity").and_then(Json::as_f64), Some(2.0));
        assert_eq!(
            result.get("from").and_then(Json::as_str),
            Some("(add v0 v1)")
        );
        assert_eq!(
            result.get("to").and_then(Json::as_str),
            Some("(sub v0 v1)")
        );
        // Rolling back again toggles forward: rollback is reversible.
        let again = method_rollback(
            &app,
            &obj(vec![("arity", Json::Num(2.0))]),
        )
        .unwrap();
        assert_eq!(
            again.get("from").and_then(Json::as_str),
            Some("(sub v0 v1)")
        );
        assert_eq!(
            again.get("to").and_then(Json::as_str),
            Some("(add v0 v1)")
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn method_prune_bounds_method_history() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("prune");
        let app = app_in(&ws);
        open_new(&app);
        let facet = |id: u64, content: &str, verified: bool| Facet {
            id,
            kind: FacetKind::Procedure,
            name: format!("f{id}"),
            content: content.into(),
            verified,
        };
        mutate(&app, |image| {
            image.add_facet("methods/arity2", facet(1, "(add v0 v1)", true));
            image.add_facet("methods/arity2", facet(2, "(add v0 v1)", true));
            image.add_facet("methods/arity2", facet(3, "(sub v0 v1)", false));
            image.add_facet("methods/arity2", facet(4, "(mul v0 v1)", false));
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let body = obj(vec![
            ("compartment", Json::Str("methods/arity2".into())),
            ("keepRetired", Json::Num(1.0)),
        ]);
        let result = method_prune(&app, &body).unwrap();
        let pruned = result
            .get("pruned")
            .and_then(Json::as_array)
            .expect("one prune report");
        assert_eq!(pruned.len(), 1);
        assert_eq!(
            pruned[0].get("duplicatesRetired").and_then(Json::as_f64),
            Some(1.0)
        );
        // Duplicate retires (3 retired now), then history trims to the
        // newest 1 retired: removed = 2.
        assert_eq!(pruned[0].get("removed").and_then(Json::as_f64), Some(2.0));
        // Second prune is a no-op.
        let again = method_prune(&app, &body).unwrap();
        let again = again
            .get("pruned")
            .and_then(Json::as_array)
            .expect("one prune report");
        assert_eq!(
            again[0].get("duplicatesRetired").and_then(Json::as_f64),
            Some(0.0)
        );
        assert_eq!(again[0].get("removed").and_then(Json::as_f64), Some(0.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn chamber_endpoints_pin_rows_and_report_pass() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("chamber");
        let app = app_in(&ws);
        open_new(&app);
        // No method committed yet: pass is null, rows empty.
        let empty = chamber_view(&app, &obj(vec![("arity", Json::Num(2.0))])).unwrap();
        assert_eq!(
            empty.get("rows").and_then(Json::as_array).map(<[Json]>::len),
            Some(0)
        );
        assert_eq!(empty.get("pass"), Some(&Json::Null));
        // Pin two subtraction rows.
        let row = |a: f64, b: f64, out: f64| {
            obj(vec![
                (
                    "inputs",
                    Json::Arr(vec![Json::Num(a), Json::Num(b)]),
                ),
                ("output", Json::Num(out)),
            ])
        };
        let added = chamber_add_cmd(
            &app,
            &obj(vec![(
                "rows",
                Json::Arr(vec![row(5.0, 3.0, 2.0), row(10.0, 4.0, 6.0)]),
            )]),
        )
        .unwrap();
        assert_eq!(added.get("added").and_then(Json::as_f64), Some(2.0));
        // Commit a subtraction method directly; chamber pass must be 1.0.
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 90,
                    kind: FacetKind::Procedure,
                    name: "sub".into(),
                    content: "(sub v0 v1)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let view = chamber_view(&app, &obj(vec![("arity", Json::Num(2.0))])).unwrap();
        assert_eq!(
            view.get("rows").and_then(Json::as_array).map(<[Json]>::len),
            Some(2)
        );
        assert_eq!(view.get("pass").and_then(Json::as_f64), Some(1.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn learn_online_repairs_committed_method() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("online");
        let app = app_in(&ws);
        open_new(&app);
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
                    id: 90,
                    kind: FacetKind::Procedure,
                    name: "seed".into(),
                    content: "(add v0 c5)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let body = obj(vec![
            ("inputs", Json::Arr(vec![Json::Num(10.0)])),
            ("output", Json::Num(13.0)),
        ]);
        let result = learn_online_cmd(&app, &body).unwrap();
        assert_eq!(result.get("rowPassedBefore"), Some(&Json::Bool(false)));
        assert_eq!(
            result.get("from").and_then(Json::as_str),
            Some("(add v0 c5)")
        );
        assert_eq!(
            result.get("to").and_then(Json::as_str),
            Some("(add v0 c3)")
        );
        // Same row again: now passes before any repair.
        let again = learn_online_cmd(&app, &body).unwrap();
        assert_eq!(again.get("rowPassedBefore"), Some(&Json::Bool(true)));
        assert_eq!(again.get("to"), Some(&Json::Null));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn curiosity_disagreement_provenance_endpoints() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("curiosity");
        let app = app_in(&ws);
        open_new(&app);
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 91,
                    kind: FacetKind::Procedure,
                    name: "old-add".into(),
                    content: "(add v0 v1)".into(),
                    verified: false,
                },
            );
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 92,
                    kind: FacetKind::Procedure,
                    name: "new-sub".into(),
                    content: "(sub v0 v1)".into(),
                    verified: true,
                },
            );
            image.append_ledger("experience.refine", "arity=2 seed");
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        // Disagreement probe distinguishes add from sub.
        let probe = disagreement_cmd(&app, &obj(vec![("arity", Json::Num(2.0))])).unwrap();
        let probe = probe
            .get("probe")
            .and_then(Json::as_array)
            .expect("a distinguishing probe exists");
        assert_eq!(probe.len(), 2);
        // Curiosity picks the row sub gets wrong: (5,3)->8.
        let row = |a: f64, b: f64, out: f64| {
            obj(vec![
                ("inputs", Json::Arr(vec![Json::Num(a), Json::Num(b)])),
                ("output", Json::Num(out)),
            ])
        };
        let picked = curiosity_cmd(
            &app,
            &obj(vec![(
                "rows",
                Json::Arr(vec![row(5.0, 3.0, 2.0), row(5.0, 3.0, 8.0)]),
            )]),
        )
        .unwrap();
        assert_eq!(picked.get("index").and_then(Json::as_f64), Some(1.0));
        assert_eq!(picked.get("output").and_then(Json::as_f64), Some(8.0));
        // Provenance lists the learning record seeded above.
        let prov = provenance_cmd(&app, &obj(vec![])).unwrap();
        let records = prov
            .get("records")
            .and_then(Json::as_array)
            .expect("provenance records");
        assert!(
            records
                .iter()
                .any(|r| r.get("op").and_then(Json::as_str) == Some("experience.refine"))
        );
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn self_mod_check_and_status_endpoints() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("selfmod");
        let app = app_in(&ws);
        open_new(&app);
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 93,
                    kind: FacetKind::Procedure,
                    name: "current".into(),
                    content: "(add v0 v1)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        let check = |proposed: &str| {
            self_mod_check_cmd(
                &app,
                &obj(vec![
                    ("arity", Json::Num(2.0)),
                    ("proposed", Json::Str(proposed.into())),
                ]),
            )
            .unwrap()
        };
        let replace = check("(sub v0 v1)");
        assert_eq!(
            replace.get("current").and_then(Json::as_str),
            Some("(add v0 v1)")
        );
        assert_eq!(replace.get("reversible"), Some(&Json::Bool(true)));
        let same = check("(add v0 v1)");
        assert_eq!(same.get("reversible"), Some(&Json::Bool(false)));
        let status = status_cmd(&app, &obj(vec![])).unwrap();
        let md = status.get("markdown").and_then(Json::as_str).unwrap();
        assert!(md.contains("`(add v0 v1)`"), "{md}");
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn plan_induction_and_learn_stream_endpoints() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("stream");
        let app = app_in(&ws);
        open_new(&app);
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
                    id: 94,
                    kind: FacetKind::Procedure,
                    name: "seed".into(),
                    content: "(add v0 c5)".into(),
                    verified: true,
                },
            );
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        // Planning: arity 2 (missing) outranks arity 1 (chamber-failing).
        let row1 = obj(vec![
            ("inputs", Json::Arr(vec![Json::Num(1.0)])),
            ("output", Json::Num(4.0)),
        ]);
        let row2 = obj(vec![
            (
                "inputs",
                Json::Arr(vec![Json::Num(1.0), Json::Num(2.0)]),
            ),
            ("output", Json::Num(3.0)),
        ]);
        let group = |arity: f64, rows: Vec<Json>| {
            obj(vec![
                ("arity", Json::Num(arity)),
                ("rows", Json::Arr(rows)),
            ])
        };
        let plan = plan_induction_cmd(
            &app,
            &obj(vec![(
                "groups",
                Json::Arr(vec![group(1.0, vec![row1]), group(2.0, vec![row2])]),
            )]),
        )
        .unwrap();
        let targets = plan
            .get("targets")
            .and_then(Json::as_array)
            .expect("targets");
        assert_eq!(targets[0].get("arity").and_then(Json::as_f64), Some(2.0));
        assert_eq!(targets[1].get("arity").and_then(Json::as_f64), Some(1.0));
        // Stream: repair on row 1, pass on row 2, skip junk, reject row 4.
        std::fs::write(
            ws.join("stream.jsonl"),
            "{\"inputs\":[10],\"output\":13}\n{\"inputs\":[20],\"output\":23}\nnot json\n{\"inputs\":[30],\"output\":99}\n",
        )
        .unwrap();
        let report = learn_stream_cmd(
            &app,
            &obj(vec![("path", Json::Str("stream.jsonl".into()))]),
        )
        .unwrap();
        assert_eq!(report.get("processed").and_then(Json::as_f64), Some(3.0));
        assert_eq!(report.get("repaired").and_then(Json::as_f64), Some(1.0));
        assert_eq!(
            report.get("alreadyPassing").and_then(Json::as_f64),
            Some(1.0)
        );
        assert_eq!(report.get("unchanged").and_then(Json::as_f64), Some(1.0));
        assert_eq!(report.get("skipped").and_then(Json::as_f64), Some(1.0));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn self_edit_check_reports_source_and_git() {
        let ws = temp_workspace("selfedit");
        let app = app_in(&ws);
        open_new(&app);
        let body = obj(vec![("path", Json::Str("src/main.rs".into()))]);
        let before = self_edit_check_cmd(&app, &body).unwrap();
        assert_eq!(before.get("isSource"), Some(&Json::Bool(true)));
        assert_eq!(before.get("gitReversible"), Some(&Json::Bool(false)));
        std::fs::create_dir(ws.join(".git")).unwrap();
        let after = self_edit_check_cmd(&app, &body).unwrap();
        assert_eq!(after.get("gitReversible"), Some(&Json::Bool(true)));
        let notes = self_edit_check_cmd(
            &app,
            &obj(vec![("path", Json::Str("notes.txt".into()))]),
        )
        .unwrap();
        assert_eq!(notes.get("isSource"), Some(&Json::Bool(false)));
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn status_endpoint_writes_markdown_into_workspace() {
        use anax_core::image::{Facet, FacetKind};
        let ws = temp_workspace("statuswrite");
        let app = app_in(&ws);
        open_new(&app);
        mutate(&app, |image| {
            image.add_facet(
                "methods/arity2",
                Facet {
                    id: 98,
                    kind: FacetKind::Procedure,
                    name: "current".into(),
                    content: "(add v0 v1)".into(),
                    verified: true,
                },
            );
            image.append_ledger("assimilate.commit", "seeded for status test");
            Ok(image.ledger.len() as u64)
        })
        .unwrap();
        // Auto-write into a nested workspace path; parents are created.
        let result = status_cmd(
            &app,
            &obj(vec![("out", Json::Str("docs/STATUS.md".into()))]),
        )
        .unwrap();
        let written = ws.join("docs").join("STATUS.md");
        assert!(written.exists(), "status file must be written");
        let on_disk = std::fs::read_to_string(&written).unwrap();
        assert_eq!(
            result.get("markdown").and_then(Json::as_str),
            Some(on_disk.as_str())
        );
        assert!(on_disk.contains("# Anax runtime status (generated)"), "{on_disk}");
        assert!(on_disk.contains("`(add v0 v1)`"), "method listed: {on_disk}");
        assert!(on_disk.contains("assimilate.commit"), "provenance listed: {on_disk}");
        assert_eq!(
            result.get("out").and_then(Json::as_str),
            Some(written.display().to_string().as_str())
        );
        // Workspace escape is rejected by the same guard as /api/draw.
        let err = status_cmd(
            &app,
            &obj(vec![("out", Json::Str("../escape.md".into()))]),
        )
        .unwrap_err();
        assert_eq!(err.status, 400);
        // Without `out`, nothing is written and no path is reported.
        let plain = status_cmd(&app, &obj(vec![])).unwrap();
        assert_eq!(plain.get("out"), None);
        std::fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn ground_induce_embeds_and_commits_with_real_jepa() {
        // Real-encoder path is slow (~1 min/forward): only with MOSAIC_JEPA set.
        let Ok(model) = std::env::var("MOSAIC_JEPA") else {
            eprintln!("skip: MOSAIC_JEPA unset");
            return;
        };
        let model_path = PathBuf::from(&model);
        if !model_path.exists() {
            eprintln!("skip: JEPA GGUF not found at {model}");
            return;
        }
        let ws = temp_workspace("ground");
        let app = app_in(&ws);
        open_new(&app);
        // The model must live inside the workspace (guarded path).
        std::fs::hard_link(&model_path, ws.join("lejepa.gguf"))
            .or_else(|_| std::fs::copy(&model_path, ws.join("lejepa.gguf")).map(|_| ()))
            .unwrap();
        let pixels: Vec<f32> = (0..3 * 224 * 224)
            .map(|i| (i as f32 * 0.001).sin() * 0.5)
            .collect();
        let bytes: Vec<u8> = pixels.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(ws.join("img0.f32"), &bytes).unwrap();
        let body = obj(vec![
            ("model", Json::Str("lejepa.gguf".into())),
            ("dims", Json::Num(2.0)),
            (
                "images",
                Json::Arr(vec![obj(vec![
                    ("path", Json::Str("img0.f32".into())),
                    ("label", Json::Num(3.5)),
                ])]),
            ),
        ]);
        let result = ground_induce_cmd(&app, &body).unwrap();
        assert_eq!(result.get("embed").and_then(Json::as_f64), Some(384.0));
        let rows = result.get("rows").and_then(Json::as_array).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].get("inputs").and_then(Json::as_array).map(<[Json]>::len),
            Some(2)
        );
        // Single row: some exact fit exists (strict-arity eval excludes a
        // bare constant, so e.g. `(max v1 c3.5)`) and it commits.
        assert!(
            result.get("method").and_then(Json::as_str).is_some(),
            "an exact-fit method should be induced: {result}"
        );
        assert_eq!(result.get("committed"), Some(&Json::Bool(true)));
        std::fs::remove_dir_all(&ws).unwrap();
    }
}
