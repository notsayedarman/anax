//! Experience learning v0 (GOAL.md 6.5, 6.6, A18): contradictory feedback
//! re-opens a committed method. The old facet is kept as unverified history,
//! a re-induced method is verified on held-out feedback and committed only if
//! it passes. Before and after pass rates are measured, not assumed.

use crate::assimilate::{self, Example, Expr};
use crate::image::{Facet, FacetKind, MindImage};

/// Measured before/after for one arity group.
#[derive(Debug, Clone, PartialEq)]
pub struct LearningReport {
    pub arity: usize,
    pub feedback_rows: usize,
    pub before: f64,
    pub after: f64,
    pub old_method: Option<String>,
    pub new_method: Option<String>,
}

fn current_method(image: &MindImage, arity: usize) -> Option<(String, String)> {
    for (comp, facets) in &image.compartments {
        for f in facets {
            if f.verified
                && f.kind == FacetKind::Procedure
                && let Ok(e) = Expr::parse(&f.content)
                && e.arity() == arity
            {
                return Some((comp.clone(), f.content.clone()));
            }
        }
    }
    None
}

/// Mark the verified Procedure facet with `content` under `compartment` as
/// retired (unverified history). The facet is kept so a rollback can restore it.
/// Returns true when a facet was changed. No ledger record is written here;
/// the caller appends one describing the operation.
pub fn retire_method(image: &mut MindImage, compartment: &str, content: &str) -> bool {
    let mut changed = false;
    if let Some(facets) = image.compartments.get_mut(compartment) {
        for f in facets.iter_mut() {
            if f.kind == FacetKind::Procedure && f.content == content && f.verified {
                f.verified = false;
                changed = true;
            }
        }
    }
    changed
}

/// Reactivate a retired Procedure facet with `content` under `compartment`,
/// making it the verified method again. Returns true when a facet was changed.
/// No ledger record is written here; the caller appends one.
pub fn reactivate_method(image: &mut MindImage, compartment: &str, content: &str) -> bool {
    let mut changed = false;
    if let Some(facets) = image.compartments.get_mut(compartment) {
        for f in facets.iter_mut() {
            if f.kind == FacetKind::Procedure && f.content == content && !f.verified {
                f.verified = true;
                changed = true;
            }
        }
    }
    changed
}

/// The result of rolling back one arity to its previous verified version.
pub struct RollbackReport {
    pub arity: usize,
    pub compartment: String,
    /// The method that was active and is now retired.
    pub old_method: String,
    /// The retired method that is now active again.
    pub new_method: String,
}

/// Roll back the current verified method for `arity` to the most recent
/// retired version. Retires the current method and reactivates the previous
/// one. Returns `None` when there is no current method or no previous version.
pub fn rollback_method(image: &mut MindImage, arity: usize) -> Option<RollbackReport> {
    let compartment = format!("methods/arity{arity}");
    let old = image
        .compartments
        .get(&compartment)?
        .iter()
        .find(|f| f.verified && f.kind == FacetKind::Procedure)
        .map(|f| f.content.clone())?;
    let previous = image
        .compartments
        .get(&compartment)?
        .iter()
        .rev()
        .find(|f| {
            !f.verified
                && f.kind == FacetKind::Procedure
                && f.content != old
        })
        .map(|f| f.content.clone())?;
    retire_method(image, &compartment, &old);
    reactivate_method(image, &compartment, &previous);
    image.append_ledger(
        "experience.rollback",
        format!("arity={arity} from={old} to={previous}"),
    );
    Some(RollbackReport {
        arity,
        compartment,
        old_method: old,
        new_method: previous,
    })
}

/// The result of pruning method history in one compartment.
pub struct PruneReport {
    pub compartment: String,
    /// Verified duplicates retired (same content as an earlier verified facet).
    pub duplicates_retired: usize,
    /// Retired facets removed beyond the keep limit.
    pub removed: usize,
}

/// Prune redundant method facets in `compartment` (bounded memory): retire
/// verified Procedure facets duplicating an earlier verified facet, then
/// remove all but the `keep_retired` most recent retired Procedure facets.
/// Non-Procedure facets are never touched. A ledger record is appended only
/// when something changed.
pub fn prune_methods(
    image: &mut MindImage,
    compartment: &str,
    keep_retired: usize,
) -> PruneReport {
    let mut report = PruneReport {
        compartment: compartment.to_string(),
        duplicates_retired: 0,
        removed: 0,
    };
    let Some(facets) = image.compartments.get_mut(compartment) else {
        return report;
    };
    let mut seen: std::collections::BTreeSet<String> = Default::default();
    for f in facets.iter_mut() {
        if f.kind == FacetKind::Procedure && f.verified && !seen.insert(f.content.clone()) {
            f.verified = false;
            report.duplicates_retired += 1;
        }
    }
    let retired_total = facets
        .iter()
        .filter(|f| f.kind == FacetKind::Procedure && !f.verified)
        .count();
    let excess = retired_total.saturating_sub(keep_retired);
    if excess > 0 {
        let mut retired_seen = 0usize;
        facets.retain(|f| {
            if f.kind == FacetKind::Procedure && !f.verified {
                retired_seen += 1;
                retired_seen > excess
            } else {
                true
            }
        });
        report.removed = excess;
    }
    if report.duplicates_retired > 0 || report.removed > 0 {
        image.append_ledger(
            "experience.prune",
            format!(
                "compartment={compartment} duplicates_retired={} removed={} keep_retired={keep_retired}",
                report.duplicates_retired, report.removed
            ),
        );
    }
    report
}

/// The result of one online (single-row) learning step (idea #4).
pub struct OnlineReport {
    pub arity: usize,
    /// Whether the committed method already passed the row.
    pub row_passed_before: bool,
    pub old_method: Option<String>,
    /// The repaired method committed by this step, if any.
    pub new_method: Option<String>,
}

fn count_consts(expr: &Expr) -> usize {
    match expr {
        Expr::Const(_) => 1,
        Expr::Var(_) | Expr::Call { .. } => 0,
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
        | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => {
            count_consts(a) + count_consts(b)
        }
        Expr::Neg(a) | Expr::Abs(a) | Expr::Floor(a) | Expr::Index(a) => count_consts(a),
        Expr::Select(c, a, b) => count_consts(c) + count_consts(a) + count_consts(b),
        Expr::Fold { init, step, .. } | Expr::FoldDyn { init, step, .. } => {
            count_consts(init) + count_consts(step)
        }
        Expr::FoldN { count, init, step, .. } => {
            count_consts(count) + count_consts(init) + count_consts(step)
        }
    }
}

fn replace_const(expr: &Expr, target: usize, value: f64, seen: &mut usize) -> Expr {
    match expr {
        Expr::Const(_) => {
            let hit = *seen == target;
            *seen += 1;
            if hit { Expr::Const(value) } else { expr.clone() }
        }
        Expr::Var(_) | Expr::Call { .. } => expr.clone(),
        Expr::Neg(a) => Expr::Neg(Box::new(replace_const(a, target, value, seen))),
        Expr::Abs(a) => Expr::Abs(Box::new(replace_const(a, target, value, seen))),
        Expr::Add(a, b) => Expr::Add(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Sub(a, b) => Expr::Sub(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Mul(a, b) => Expr::Mul(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Div(a, b) => Expr::Div(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Pow(a, b) => Expr::Pow(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Min(a, b) => Expr::Min(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Max(a, b) => Expr::Max(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Mod(a, b) => Expr::Mod(
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Floor(a) => Expr::Floor(Box::new(replace_const(a, target, value, seen))),
        Expr::Index(a) => Expr::Index(Box::new(replace_const(a, target, value, seen))),
        Expr::Select(c, a, b) => Expr::Select(
            Box::new(replace_const(c, target, value, seen)),
            Box::new(replace_const(a, target, value, seen)),
            Box::new(replace_const(b, target, value, seen)),
        ),
        Expr::Fold { count, init, step } => Expr::Fold {
            count: *count,
            init: Box::new(replace_const(init, target, value, seen)),
            step: Box::new(replace_const(step, target, value, seen)),
        },
        Expr::FoldDyn {
            count_var,
            init,
            step,
        } => Expr::FoldDyn {
            count_var: *count_var,
            init: Box::new(replace_const(init, target, value, seen)),
            step: Box::new(replace_const(step, target, value, seen)),
        },
        Expr::FoldN { count, init, step } => Expr::FoldN {
            count: Box::new(replace_const(count, target, value, seen)),
            init: Box::new(replace_const(init, target, value, seen)),
            step: Box::new(replace_const(step, target, value, seen)),
        },
    }
}

fn with_root_op(expr: &Expr, op: usize) -> Option<Expr> {
    let (a, b) = match expr {
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
        | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => (a, b),
        _ => return None,
    };
    Some(match op {
        0 => Expr::Add(a.clone(), b.clone()),
        1 => Expr::Sub(a.clone(), b.clone()),
        2 => Expr::Mul(a.clone(), b.clone()),
        3 => Expr::Div(a.clone(), b.clone()),
        4 => Expr::Pow(a.clone(), b.clone()),
        5 => Expr::Mod(a.clone(), b.clone()),
        6 => Expr::Min(a.clone(), b.clone()),
        _ => Expr::Max(a.clone(), b.clone()),
    })
}

fn swapped_children(expr: &Expr) -> Option<Expr> {
    match expr {
        Expr::Add(a, b) => Some(Expr::Add(b.clone(), a.clone())),
        Expr::Sub(a, b) => Some(Expr::Sub(b.clone(), a.clone())),
        Expr::Mul(a, b) => Some(Expr::Mul(b.clone(), a.clone())),
        Expr::Div(a, b) => Some(Expr::Div(b.clone(), a.clone())),
        Expr::Pow(a, b) => Some(Expr::Pow(b.clone(), a.clone())),
        Expr::Min(a, b) => Some(Expr::Min(b.clone(), a.clone())),
        Expr::Max(a, b) => Some(Expr::Max(b.clone(), a.clone())),
        Expr::Mod(a, b) => Some(Expr::Mod(b.clone(), a.clone())),
        _ => None,
    }
}

fn row_candidate_values(row: &Example) -> Vec<f64> {
    let mut vals = vec![0.0, 1.0, 2.0, -1.0, row.output];
    for v in &row.inputs {
        vals.push(*v);
        vals.push(-*v);
        vals.push(row.output - *v);
        vals.push(row.output + *v);
    }
    vals.retain(|v| v.is_finite());
    vals.sort_by(|a, b| a.total_cmp(b));
    vals.dedup();
    vals
}

/// Online assimilation (idea #4): repair the committed method for the row's
/// arity from this single row — constant retune, root-op swap, or child swap
/// — instead of re-inducing from scratch. A repair is committed only if it
/// passes the row exactly and keeps the chamber pass rate at/above the
/// held-out threshold. The old method is retired (rollback stays possible);
/// when no repair qualifies the image is unchanged apart from the ledger.
pub fn learn_online(image: &mut MindImage, row: &Example, max_nodes: usize) -> OnlineReport {
    let arity = row.inputs.len();
    let passes = |e: &Expr| {
        e.eval(&row.inputs)
            .is_some_and(|v| (v - row.output).abs() < 1e-9)
    };
    let Some((comp, old_text)) = current_method(image, arity) else {
        image.append_ledger(
            "experience.online_no_change",
            format!("arity={arity} reason=no-current-method"),
        );
        return OnlineReport {
            arity,
            row_passed_before: false,
            old_method: None,
            new_method: None,
        };
    };
    let Some(old_expr) = Expr::parse(&old_text).ok() else {
        image.append_ledger(
            "experience.online_no_change",
            format!("arity={arity} reason=unparseable-current"),
        );
        return OnlineReport {
            arity,
            row_passed_before: false,
            old_method: Some(old_text),
            new_method: None,
        };
    };
    if passes(&old_expr) {
        image.append_ledger(
            "experience.online_no_change",
            format!("arity={arity} method={old_text}"),
        );
        return OnlineReport {
            arity,
            row_passed_before: true,
            old_method: Some(old_text),
            new_method: None,
        };
    }
    let mut candidates: Vec<Expr> = Vec::new();
    let values = row_candidate_values(row);
    for idx in 0..count_consts(&old_expr) {
        for &v in &values {
            let mut seen = 0usize;
            candidates.push(replace_const(&old_expr, idx, v, &mut seen));
        }
    }
    for op in 0..8 {
        if let Some(e) = with_root_op(&old_expr, op) {
            candidates.push(e);
        }
    }
    if let Some(e) = swapped_children(&old_expr) {
        candidates.push(e);
    }
    let mut tried: std::collections::BTreeSet<String> = Default::default();
    for cand in candidates {
        let text = cand.to_text();
        if text == old_text || !tried.insert(text.clone()) || cand.size() > max_nodes {
            continue;
        }
        if passes(&cand)
            && assimilate::chamber_pass_rate(image, &cand)
                >= assimilate::DEFAULT_MIN_HELD_OUT
        {
            retire_method(image, &comp, &old_text);
            let id = image.ledger.len() as u64 + 1;
            image.add_facet(
                format!("methods/arity{arity}"),
                Facet {
                    id,
                    kind: FacetKind::Procedure,
                    name: format!("experience/online{id}"),
                    content: text.clone(),
                    verified: true,
                },
            );
            image.append_ledger(
                "experience.online",
                format!("arity={arity} old={old_text} new={text}"),
            );
            return OnlineReport {
                arity,
                row_passed_before: false,
                old_method: Some(old_text),
                new_method: Some(text),
            };
        }
    }
    image.append_ledger(
        "experience.online_no_change",
        format!("arity={arity} row_failed=1 method={old_text}"),
    );
    OnlineReport {
        arity,
        row_passed_before: false,
        old_method: Some(old_text),
        new_method: None,
    }
}

/// Curiosity score (idea #9): how informative is this row for the current
/// method? Failing rows score 1.0 (learning progress), passing rows 0.0;
/// plus a novelty term in (0,1): min distance to chamber rows mapped by
/// d/(1+d) (0.5 when the chamber is empty). Range [0, 2].
pub fn curiosity_score(image: &MindImage, row: &Example) -> f64 {
    let arity = row.inputs.len();
    let fails = current_method(image, arity)
        .and_then(|(_, text)| Expr::parse(&text).ok())
        .and_then(|e| e.eval(&row.inputs))
        .map(|v| (v - row.output).abs() >= 1e-9)
        .unwrap_or(true);
    let mut score = if fails { 1.0 } else { 0.0 };
    let chamber = assimilate::chamber_rows(image, arity);
    if chamber.is_empty() {
        score += 0.5;
    } else {
        let dist = chamber
            .iter()
            .map(|c| {
                row.inputs
                    .iter()
                    .zip(&c.inputs)
                    .map(|(a, b)| (a - b) * (a - b))
                    .sum::<f64>()
                    .sqrt()
            })
            .fold(f64::INFINITY, f64::min);
        score += dist / (1.0 + dist);
    }
    score
}

/// Pick the pool row with maximal curiosity score (ties keep the last max).
pub fn pick_curious_example<'a>(image: &MindImage, pool: &'a [Example]) -> Option<&'a Example> {
    pool.iter()
        .max_by(|a, b| curiosity_score(image, a).total_cmp(&curiosity_score(image, b)))
}

/// Falsification probe (idea #21): a deterministic input where the current
/// verified method for `arity` and its most recent retired predecessor
/// disagree (different values, or only one applies). Asking for feedback on
/// such an input can falsify one of the two. Probe grid: small values,
/// full product up to arity 3, diagonal probes above that.
pub fn disagreement_probe(image: &MindImage, arity: usize) -> Option<Vec<f64>> {
    let comp = format!("methods/arity{arity}");
    let facets = image.compartments.get(&comp)?;
    let current_text = facets
        .iter()
        .find(|f| f.verified && f.kind == FacetKind::Procedure)
        .map(|f| f.content.clone())?;
    let previous_text = facets
        .iter()
        .rev()
        .find(|f| {
            !f.verified && f.kind == FacetKind::Procedure && f.content != current_text
        })
        .map(|f| f.content.clone())?;
    let current = Expr::parse(&current_text).ok()?;
    let previous = Expr::parse(&previous_text).ok()?;
    const GRID: [f64; 9] = [-2.0, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.0, 5.0];
    let differs = |probe: &[f64]| match (current.eval(probe), previous.eval(probe)) {
        (Some(a), Some(b)) => (a - b).abs() > 1e-9,
        (x, y) => x.is_some() != y.is_some(),
    };
    if arity <= 3 {
        let total = GRID.len().pow(arity as u32);
        for code in 0..total {
            let mut probe = vec![0.0; arity];
            let mut n = code;
            for slot in probe.iter_mut() {
                *slot = GRID[n % GRID.len()];
                n /= GRID.len();
            }
            if differs(&probe) {
                return Some(probe);
            }
        }
        None
    } else {
        for &v in &GRID {
            let probe = vec![v; arity];
            if differs(&probe) {
                return Some(probe);
            }
        }
        None
    }
}

/// Method provenance (idea #8): every learning ledger record as
/// `(seq, op, detail)` — assimilation commits/quarantines, experience
/// refinements, online repairs, prunes, and chamber pins. Audit trail for
/// "which data and pass rates produced this method".
pub fn provenance(image: &MindImage) -> Vec<(u64, String, String)> {
    image
        .ledger
        .iter()
        .filter(|r| {
            r.op.starts_with("assimilate.")
                || r.op.starts_with("experience.")
                || r.op == "chamber.add"
        })
        .map(|r| (r.seq, r.op.clone(), r.detail.clone()))
        .collect()
}

/// Reversibility assessment for self-modification (idea #14): would a
/// rollback restore the current method after committing `proposed` for
/// `arity`? True exactly when a different method is currently verified —
/// committing retires it as history, so rollback reactivates it. False when
/// there is nothing to restore, or the proposal is the current method.
pub fn rollback_would_restore(image: &MindImage, arity: usize, proposed: &str) -> bool {
    match current_method(image, arity) {
        Some((_, current)) => current != proposed,
        None => false,
    }
}

/// Generated status document (idea #18): Markdown summary of committed
/// methods, chamber pins, and recent learning provenance — the runtime
/// describing its own current state, suitable for keeping project docs in
/// sync with learned reality.
pub fn status_markdown(image: &MindImage) -> String {
    let mut out = format!(
        "# Anax runtime status (generated)\n\nidentity: {} v{}\n\n## Methods\n\n",
        image.identity.mind_id, image.identity.version
    );
    let arities = |prefix: &str| -> Vec<usize> {
        let mut v: Vec<usize> = image
            .compartments
            .keys()
            .filter_map(|c| c.strip_prefix(prefix).and_then(|s| s.parse().ok()))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let method_arities = arities("methods/arity");
    if method_arities.is_empty() {
        out.push_str("- none committed\n");
    }
    for arity in method_arities {
        let comp = format!("methods/arity{arity}");
        let facets = &image.compartments[&comp];
        let current = facets
            .iter()
            .find(|f| f.verified && f.kind == FacetKind::Procedure)
            .map(|f| f.content.as_str())
            .unwrap_or("(none)");
        let retired = facets
            .iter()
            .filter(|f| !f.verified && f.kind == FacetKind::Procedure)
            .count();
        out.push_str(&format!(
            "- arity {arity}: `{current}` (retired history: {retired})\n"
        ));
    }
    out.push_str("\n## Chamber\n\n");
    let chamber_arities = arities("chamber/arity");
    if chamber_arities.is_empty() {
        out.push_str("- none pinned\n");
    }
    for arity in chamber_arities {
        let n = assimilate::chamber_rows(image, arity).len();
        out.push_str(&format!("- arity {arity}: {n} pinned rows\n"));
    }
    out.push_str("\n## Recent learning (provenance)\n\n");
    let records = provenance(image);
    if records.is_empty() {
        out.push_str("- none recorded\n");
    }
    for (seq, op, detail) in records.iter().rev().take(10).rev() {
        out.push_str(&format!("- #{seq} `{op}` {detail}\n"));
    }
    out
}

/// One induction target with a priority score (idea #11).
#[derive(Debug)]
pub struct InductionTarget {
    pub arity: usize,
    pub score: f64,
    pub reason: String,
}

/// Goal-directed induction planning (idea #11): rank candidate arity groups
/// by expected learning gain — a missing verified method scores highest,
/// then a method failing its chamber, then support size. Deterministic:
/// score descending, arity ascending on ties.
pub fn plan_induction(
    image: &MindImage,
    groups: &std::collections::BTreeMap<usize, Vec<Example>>,
) -> Vec<InductionTarget> {
    let mut targets: Vec<InductionTarget> = groups
        .iter()
        .map(|(&arity, rows)| {
            let support = (rows.len() as f64 / 50.0).min(1.0);
            match current_method(image, arity) {
                None => InductionTarget {
                    arity,
                    score: 2.0 + support,
                    reason: "no verified method".into(),
                },
                Some((_, text)) => {
                    let chamber = Expr::parse(&text)
                        .map(|e| assimilate::chamber_pass_rate(image, &e))
                        .unwrap_or(0.0);
                    if chamber < assimilate::DEFAULT_MIN_HELD_OUT {
                        InductionTarget {
                            arity,
                            score: 1.5 + support,
                            reason: format!("chamber pass {chamber:.2} below threshold"),
                        }
                    } else {
                        InductionTarget {
                            arity,
                            score: support,
                            reason: "method healthy; more data".into(),
                        }
                    }
                }
            }
        })
        .collect();
    targets.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.arity.cmp(&b.arity))
    });
    targets
}

/// Counts from consuming a feedback stream online (idea #7).
#[derive(Debug, Default, PartialEq)]
pub struct StreamReport {
    pub processed: usize,
    pub already_passing: usize,
    pub repaired: usize,
    pub unchanged: usize,
}

/// Continuous operation (idea #7), stream form: consume rows one at a time
/// through online assimilation (idea #4), so a live interaction stream
/// updates methods incrementally with no batch boundary and no re-induction
/// from scratch. Rows whose arity has no committed method count as
/// unchanged (batch assimilation bootstraps new methods).
pub fn learn_stream(image: &mut MindImage, rows: &[Example], max_nodes: usize) -> StreamReport {
    let mut report = StreamReport::default();
    for row in rows {
        let r = learn_online(image, row, max_nodes);
        report.processed += 1;
        if r.row_passed_before {
            report.already_passing += 1;
        } else if r.new_method.is_some() {
            report.repaired += 1;
        } else {
            report.unchanged += 1;
        }
    }
    report
}

/// Learn from feedback: per arity, measure the current method, re-induce from
/// feedback, verify on held-out feedback, and commit or retire.
pub fn learn_from_feedback(
    image: &mut MindImage,
    feedback: &[Example],
    max_nodes: usize,
) -> Vec<LearningReport> {
    let mut by_arity: std::collections::BTreeMap<usize, Vec<Example>> = Default::default();
    for r in feedback {
        by_arity.entry(r.inputs.len()).or_default().push(r.clone());
    }
    // Cross-arity transfer library (idea #24): every verified method in the
    // image can seed induction for the next arity (new input combined in).
    let library: Vec<Expr> = image
        .compartments
        .values()
        .flatten()
        .filter(|f| f.verified && f.kind == FacetKind::Procedure)
        .filter_map(|f| Expr::parse(&f.content).ok())
        .collect();
    let mut reports = Vec::new();
    for (arity, rows) in by_arity {
        let (fit, held) = assimilate::split(&rows);
        let old = current_method(image, arity);
        let before = old
            .as_ref()
            .and_then(|(_, text)| Expr::parse(text).ok())
            .map(|e| assimilate::pass_rate(&e, &held))
            .unwrap_or(0.0);
        let new_expr = assimilate::induce_with_transfer(&fit, arity, max_nodes, &library)
            .filter(|e| assimilate::pass_rate(e, &held) >= 0.9);
        let after = new_expr
            .as_ref()
            .map(|e| assimilate::pass_rate(e, &held))
            .unwrap_or(before);
        let unchanged = match (&new_expr, &old) {
            (Some(e), Some((_, old_text))) => e.to_text() == *old_text,
            _ => false,
        };
        if unchanged {
            // The induced method is the committed one: retire nothing, add
            // nothing, just record the measurement.
            image.append_ledger(
                "experience.no_change",
                format!(
                    "arity={arity} before={before:.2} method={}",
                    new_expr.as_ref().unwrap().to_text()
                ),
            );
        } else if let Some(expr) = &new_expr {
            if let Some((comp, old_text)) = &old {
                retire_method(image, comp, old_text);
            }
            let id = image.ledger.len() as u64 + 1;
            image.add_facet(
                format!("methods/arity{arity}"),
                Facet {
                    id,
                    kind: FacetKind::Procedure,
                    name: format!("experience/refined{id}"),
                    content: expr.to_text(),
                    verified: true,
                },
            );
            image.append_ledger(
                "experience.refine",
                format!(
                    "arity={arity} before={before:.2} after={after:.2} old={} new={}",
                    old.as_ref().map(|o| o.1.as_str()).unwrap_or("none"),
                    expr.to_text()
                ),
            );
        } else {
            image.append_ledger(
                "experience.no_change",
                format!("arity={arity} before={before:.2} rows={}", rows.len()),
            );
        }
        reports.push(LearningReport {
            arity,
            feedback_rows: rows.len(),
            before,
            after,
            old_method: old.map(|o| o.1),
            new_method: new_expr.map(|e| e.to_text()),
        });
    }
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(inputs: &[f64], output: f64) -> Example {
        Example {
            inputs: inputs.to_vec(),
            output,
        }
    }

    /// An ambiguous image: rows (x, 0) -> x fit both x+y and x-y, and x-y was committed.
    fn ambiguous_image() -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity2",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "seed".into(),
                content: "(sub v0 v1)".into(),
                verified: true,
            },
        );
        img.append_ledger("assimilate.commit", "seed method");
        img
    }

    fn additive_feedback() -> Vec<Example> {
        (1..=20)
            .map(|i| row(&[i as f64, (i % 5 + 1) as f64], (i + i % 5 + 1) as f64))
            .collect()
    }

    #[test]
    fn feedback_refines_wrong_method_and_improves_metric() {
        let mut img = ambiguous_image();
        let reports = learn_from_feedback(&mut img, &additive_feedback(), 5);
        assert_eq!(reports.len(), 1);
        let r = &reports[0];
        assert_eq!(r.arity, 2);
        assert_eq!(r.before, 0.0);
        assert_eq!(r.after, 1.0);
        assert_eq!(r.new_method.as_deref(), Some("(add v0 v1)"));
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn old_method_retired_not_deleted() {
        let mut img = ambiguous_image();
        let reports = learn_from_feedback(&mut img, &additive_feedback(), 5);
        assert_eq!(reports[0].before, 0.0);
        assert_eq!(reports[0].after, 1.0);
        let all: Vec<&Facet> = img.compartments.values().flatten().collect();
        assert!(
            all.iter()
                .any(|f| f.content == "(sub v0 v1)" && !f.verified)
        );
        assert!(all.iter().any(|f| f.content == "(add v0 v1)" && f.verified));
    }

    #[test]
    fn no_improvement_when_method_already_right() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity2",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "seed".into(),
                content: "(add v0 v1)".into(),
                verified: true,
            },
        );
        let facets_before: usize = img.compartments.values().map(Vec::len).sum();
        let reports = learn_from_feedback(&mut img, &additive_feedback(), 5);
        assert_eq!(reports[0].before, 1.0);
        assert_eq!(reports[0].after, 1.0);
        let facets_after: usize = img.compartments.values().map(Vec::len).sum();
        assert_eq!(
            facets_after, facets_before,
            "a correct method must not be duplicated"
        );
        assert!(
            img.compartments["methods/arity2"][0].verified,
            "the correct method must stay verified"
        );
        assert!(img.ledger.iter().any(|r| r.op == "experience.no_change"));
    }

    #[test]
    fn rollback_restores_previous_version() {
        let mut img = ambiguous_image();
        // Seed method (sub v0 v1) is committed and verified.
        learn_from_feedback(&mut img, &additive_feedback(), 5);
        // (add v0 v1) is now verified; (sub v0 v1) is retired history.
        assert!(
            img.compartments["methods/arity2"]
                .iter()
                .any(|f| f.content == "(add v0 v1)" && f.verified)
        );
        assert!(
            img.compartments["methods/arity2"]
                .iter()
                .any(|f| f.content == "(sub v0 v1)" && !f.verified)
        );
        let report = rollback_method(&mut img, 2).expect("a previous version exists");
        assert_eq!(report.old_method, "(add v0 v1)");
        assert_eq!(report.new_method, "(sub v0 v1)");
        assert!(
            img.compartments["methods/arity2"]
                .iter()
                .any(|f| f.content == "(sub v0 v1)" && f.verified)
        );
        assert!(
            img.compartments["methods/arity2"]
                .iter()
                .any(|f| f.content == "(add v0 v1)" && !f.verified)
        );
        assert!(img
            .ledger
            .iter()
            .any(|r| r.op == "experience.rollback"));
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn rollback_without_a_previous_version_is_none() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "only".into(),
                content: "(neg v0)".into(),
                verified: true,
            },
        );
        assert!(rollback_method(&mut img, 1).is_none());
        // Nothing changed: the only method stays verified.
        assert!(
            img.compartments["methods/arity1"][0].verified,
            "no rollback target must not modify the image"
        );
        assert_eq!(img.ledger.len(), 0);
    }

    #[test]
    fn retire_and_reactivate_are_inverses() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "skills/math",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "m".into(),
                content: "(add v0 v1)".into(),
                verified: true,
            },
        );
        assert!(retire_method(&mut img, "skills/math", "(add v0 v1)"));
        assert!(!img.compartments["skills/math"][0].verified);
        assert!(!retire_method(&mut img, "skills/math", "(add v0 v1)"));
        assert!(reactivate_method(&mut img, "skills/math", "(add v0 v1)"));
        assert!(img.compartments["skills/math"][0].verified);
        assert!(!reactivate_method(&mut img, "skills/math", "(add v0 v1)"));
    }

    fn facet(id: u64, name: &str, content: &str, verified: bool) -> Facet {
        Facet {
            id,
            kind: FacetKind::Procedure,
            name: name.into(),
            content: content.into(),
            verified,
        }
    }

    #[test]
    fn prune_retires_duplicate_verified_methods() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet("methods/arity2", facet(1, "a", "(add v0 v1)", true));
        img.add_facet("methods/arity2", facet(2, "b", "(add v0 v1)", true));
        img.add_facet("methods/arity2", facet(3, "c", "(sub v0 v1)", false));
        let report = prune_methods(&mut img, "methods/arity2", 4);
        assert_eq!(report.duplicates_retired, 1);
        assert_eq!(report.removed, 0);
        let facets = &img.compartments["methods/arity2"];
        assert!(facets[0].verified, "first copy stays verified");
        assert!(!facets[1].verified, "duplicate is retired");
        assert!(img.ledger.iter().any(|r| r.op == "experience.prune"));
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn prune_trims_retired_history_to_keep_limit() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet("methods/arity2", facet(1, "v0", "(add v0 v1)", false));
        img.add_facet("methods/arity2", facet(2, "v1", "(sub v0 v1)", false));
        img.add_facet("methods/arity2", facet(3, "v2", "(mul v0 v1)", false));
        img.add_facet("methods/arity2", facet(4, "v3", "(div v0 v1)", true));
        let report = prune_methods(&mut img, "methods/arity2", 1);
        assert_eq!(report.removed, 2);
        let facets = &img.compartments["methods/arity2"];
        assert_eq!(facets.len(), 2, "newest retired + verified remain");
        assert_eq!(facets[0].content, "(mul v0 v1)");
        assert!(!facets[0].verified);
        assert!(facets[1].verified, "verified method is never pruned");
    }

    #[test]
    fn prune_noop_when_nothing_to_do() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet("methods/arity1", facet(1, "only", "(neg v0)", true));
        let report = prune_methods(&mut img, "methods/arity1", 4);
        assert_eq!(report.duplicates_retired, 0);
        assert_eq!(report.removed, 0);
        assert_eq!(img.compartments["methods/arity1"].len(), 1);
        assert_eq!(img.ledger.len(), 0, "no change, no ledger record");
    }

    #[test]
    fn online_retunes_constant_and_passes_chamber() {
        let mut img = MindImage::new("compact-mosaic", 1);
        // Chamber pins x+3; the committed method wrongly adds 5.
        assimilate::chamber_add(&mut img, &[row(&[0.0], 3.0), row(&[1.0], 4.0)]);
        img.add_facet(
            "methods/arity1",
            facet(1, "seed", "(add v0 c5)", true),
        );
        let report = learn_online(&mut img, &row(&[10.0], 13.0), 7);
        assert!(!report.row_passed_before);
        assert_eq!(report.new_method.as_deref(), Some("(add v0 c3)"));
        assert!(img.compartments["methods/arity1"]
            .iter()
            .any(|f| f.content == "(add v0 c3)" && f.verified));
        assert!(img.compartments["methods/arity1"]
            .iter()
            .any(|f| f.content == "(add v0 c5)" && !f.verified));
        assert!(img.ledger.iter().any(|r| r.op == "experience.online"));
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn online_no_change_when_row_already_passes() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            facet(1, "seed", "(add v0 c3)", true),
        );
        let report = learn_online(&mut img, &row(&[10.0], 13.0), 7);
        assert!(report.row_passed_before);
        assert_eq!(report.new_method, None);
        assert_eq!(img.compartments["methods/arity1"].len(), 1);
        assert!(img.ledger.iter().any(|r| r.op == "experience.online_no_change"));
    }

    #[test]
    fn online_rejects_repair_that_breaks_chamber() {
        let mut img = MindImage::new("compact-mosaic", 1);
        assimilate::chamber_add(&mut img, &[row(&[0.0], 3.0), row(&[1.0], 4.0)]);
        img.add_facet(
            "methods/arity1",
            facet(1, "seed", "(add v0 c5)", true),
        );
        // Retuning to c89 would pass this row but fail the chamber.
        let report = learn_online(&mut img, &row(&[10.0], 99.0), 7);
        assert_eq!(report.new_method, None);
        assert!(img.compartments["methods/arity1"][0].verified);
        assert!(!img.ledger.iter().any(|r| r.op == "experience.online"));
    }

    #[test]
    fn online_swaps_root_op() {
        let mut img = MindImage::new("compact-mosaic", 1);
        assimilate::chamber_add(
            &mut img,
            &[row(&[5.0, 3.0], 8.0), row(&[10.0, 4.0], 14.0)],
        );
        img.add_facet(
            "methods/arity2",
            facet(1, "seed", "(sub v0 v1)", true),
        );
        let report = learn_online(&mut img, &row(&[1.0, 2.0], 3.0), 7);
        assert_eq!(report.new_method.as_deref(), Some("(add v0 v1)"));
        assert!(img.compartments["methods/arity2"]
            .iter()
            .any(|f| f.content == "(add v0 v1)" && f.verified));
    }

    #[test]
    fn feedback_uses_cross_arity_transfer() {
        // Library: verified -(x) at arity 1. Arity-2 rows are -x+y:
        // transfer lifts it to (add (neg v0) v1).
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet("methods/arity1", facet(1, "neg", "(neg v0)", true));
        let feedback: Vec<Example> = (1..=20)
            .map(|i| row(&[i as f64, (i % 5 + 1) as f64], -(i as f64) + (i % 5 + 1) as f64))
            .collect();
        let reports = learn_from_feedback(&mut img, &feedback, 7);
        assert_eq!(reports[0].after, 1.0);
        assert_eq!(
            reports[0].new_method.as_deref(),
            Some("(add (neg v0) v1)")
        );
    }

    #[test]
    fn curiosity_prefers_failing_row() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            facet(1, "seed", "(add v0 c3)", true),
        );
        let passing = row(&[10.0], 13.0);
        let failing = row(&[10.0], 99.0);
        assert!(
            curiosity_score(&img, &failing) > curiosity_score(&img, &passing),
            "a row the method gets wrong is more informative"
        );
        assert_eq!(
            pick_curious_example(&img, &[passing, failing.clone()]),
            Some(&failing)
        );
        assert_eq!(pick_curious_example(&img, &[]), None);
    }

    #[test]
    fn disagreement_probe_finds_distinguishing_input() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet("methods/arity2", facet(1, "old", "(add v0 v1)", false));
        img.add_facet("methods/arity2", facet(2, "new", "(sub v0 v1)", true));
        let probe = disagreement_probe(&img, 2).expect("a probe distinguishes add/sub");
        assert_eq!(probe.len(), 2);
        let add = Expr::parse("(add v0 v1)").unwrap().eval(&probe).unwrap();
        let sub = Expr::parse("(sub v0 v1)").unwrap().eval(&probe).unwrap();
        assert!((add - sub).abs() > 1e-9, "probe must actually distinguish");
        assert_eq!(disagreement_probe(&img, 1), None, "no arity-1 methods");
    }

    #[test]
    fn disagreement_probe_none_without_predecessor() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet("methods/arity1", facet(1, "only", "(neg v0)", true));
        assert_eq!(disagreement_probe(&img, 1), None);
    }

    #[test]
    fn provenance_lists_learning_records_in_order() {
        let mut img = ambiguous_image();
        assimilate::chamber_add(&mut img, &[row(&[1.0, 2.0], 3.0)]);
        learn_from_feedback(&mut img, &additive_feedback(), 5);
        let records = provenance(&img);
        assert!(records.iter().any(|(_, op, _)| op == "chamber.add"));
        assert!(records.iter().any(|(_, op, _)| op == "experience.refine"));
        assert!(
            records.windows(2).all(|w| w[0].0 < w[1].0),
            "seqs strictly ascending"
        );
        assert!(
            records
                .iter()
                .all(|(_, op, _)| op.starts_with("assimilate.")
                    || op.starts_with("experience.")
                    || op == "chamber.add"),
            "only learning ops are listed"
        );
    }

    #[test]
    fn rollback_would_restore_cases() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity2",
            facet(1, "seed", "(add v0 v1)", true),
        );
        assert!(rollback_would_restore(&img, 2, "(sub v0 v1)"));
        assert!(!rollback_would_restore(&img, 2, "(add v0 v1)"));
        assert!(!rollback_would_restore(&img, 3, "(add v0 v1)"));
    }

    #[test]
    fn status_markdown_summarizes_image() {
        let mut img = ambiguous_image();
        assimilate::chamber_add(&mut img, &[row(&[1.0, 2.0], 3.0)]);
        learn_from_feedback(&mut img, &additive_feedback(), 5);
        let md = status_markdown(&img);
        assert!(md.contains("# Anax runtime status (generated)"), "{md}");
        assert!(md.contains("`(add v0 v1)`"), "current method listed: {md}");
        assert!(md.contains("retired history: 1"), "{md}");
        assert!(md.contains("## Chamber"), "{md}");
        assert!(md.contains("arity 2: 1 pinned rows"), "{md}");
        assert!(md.contains("`experience.refine`"), "{md}");
    }

    #[test]
    fn plan_induction_ranks_missing_then_failing() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            facet(1, "seed", "(add v0 c3)", true),
        );
        // Chamber pins x+99, so the committed x+3 fails it.
        assimilate::chamber_add(&mut img, &[row(&[0.0], 99.0)]);
        let groups: std::collections::BTreeMap<usize, Vec<Example>> = [
            (1, vec![row(&[1.0], 4.0); 10]),
            (2, vec![row(&[1.0, 2.0], 3.0); 10]),
            (3, vec![row(&[1.0, 2.0, 3.0], 6.0); 5]),
        ]
        .into_iter()
        .collect();
        let targets = plan_induction(&img, &groups);
        let order: Vec<usize> = targets.iter().map(|t| t.arity).collect();
        assert_eq!(order, vec![2, 3, 1]);
        assert!(targets[0].reason.contains("no verified method"));
        assert!(targets[2].reason.contains("chamber pass"), "{targets:?}");
    }

    #[test]
    fn learn_stream_repairs_then_passes() {
        let mut img = MindImage::new("compact-mosaic", 1);
        assimilate::chamber_add(&mut img, &[row(&[0.0], 3.0), row(&[1.0], 4.0)]);
        img.add_facet(
            "methods/arity1",
            facet(1, "seed", "(add v0 c5)", true),
        );
        let rows = vec![
            row(&[10.0], 13.0),
            row(&[20.0], 23.0),
            row(&[30.0], 99.0),
        ];
        let report = learn_stream(&mut img, &rows, 7);
        assert_eq!(
            report,
            StreamReport {
                processed: 3,
                already_passing: 1,
                repaired: 1,
                unchanged: 1,
            }
        );
        assert!(img.compartments["methods/arity1"]
            .iter()
            .any(|f| f.content == "(add v0 c3)" && f.verified));
    }
}
