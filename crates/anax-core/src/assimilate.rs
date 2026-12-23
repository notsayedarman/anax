//! Assimilation v0: dataset rows to induced, verified, committed methods
//! (GOAL.md 6.5, A17). Methods are small executable expressions over numeric
//! inputs, stored in the Mind Image as Procedure Facets with a Ledger record.
//!
//! Pipeline: clean -> map -> organize by arity -> induce (enumerative synthesis
//! with MDL ordering) -> verify on held-out rows -> commit or quarantine.

use crate::image::{Facet, FacetKind, MindImage};
use std::fmt;

/// One normalized row: numeric inputs and the observed output.
#[derive(Debug, Clone, PartialEq)]
pub struct Example {
    pub inputs: Vec<f64>,
    pub output: f64,
}

/// A named dataset after cleaning.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub name: String,
    pub rows: Vec<Example>,
}

/// Executable method body.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Var(usize),
    Const(f64),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn eval(&self, inputs: &[f64]) -> Option<f64> {
        // A method applies only to exactly its arity: extra inputs are not ignored.
        if inputs.len() != self.arity() {
            return None;
        }
        self.eval_unchecked(inputs)
    }

    fn eval_unchecked(&self, inputs: &[f64]) -> Option<f64> {
        let v = match self {
            Expr::Var(i) => *inputs.get(*i)?,
            Expr::Const(c) => *c,
            Expr::Add(a, b) => a.eval_unchecked(inputs)? + b.eval_unchecked(inputs)?,
            Expr::Sub(a, b) => a.eval_unchecked(inputs)? - b.eval_unchecked(inputs)?,
            Expr::Mul(a, b) => a.eval_unchecked(inputs)? * b.eval_unchecked(inputs)?,
            Expr::Div(a, b) => {
                let d = b.eval_unchecked(inputs)?;
                if d == 0.0 {
                    return None;
                }
                a.eval_unchecked(inputs)? / d
            }
        };
        if v.is_finite() { Some(v) } else { None }
    }

    /// Highest variable index plus one.
    pub fn arity(&self) -> usize {
        match self {
            Expr::Var(i) => i + 1,
            Expr::Const(_) => 0,
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b) => {
                a.arity().max(b.arity())
            }
        }
    }

    pub fn size(&self) -> usize {
        match self {
            Expr::Var(_) | Expr::Const(_) => 1,
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b) => {
                1 + a.size() + b.size()
            }
        }
    }

    /// Prefix s-expression, the stored form of a method.
    pub fn to_text(&self) -> String {
        match self {
            Expr::Var(i) => format!("v{i}"),
            Expr::Const(c) => format!("c{c}"),
            Expr::Add(a, b) => format!("(add {} {})", a.to_text(), b.to_text()),
            Expr::Sub(a, b) => format!("(sub {} {})", a.to_text(), b.to_text()),
            Expr::Mul(a, b) => format!("(mul {} {})", a.to_text(), b.to_text()),
            Expr::Div(a, b) => format!("(div {} {})", a.to_text(), b.to_text()),
        }
    }

    pub fn parse(text: &str) -> Result<Expr, MethodError> {
        let normalized = text.replace('(', " ( ").replace(')', " ) ");
        let tokens: Vec<&str> = normalized.split_whitespace().collect();
        let mut pos = 0;
        let e = parse_expr(&tokens, &mut pos)?;
        if pos != tokens.len() {
            return Err(MethodError::Parse(text.into()));
        }
        Ok(e)
    }
}

fn parse_expr(tokens: &[&str], pos: &mut usize) -> Result<Expr, MethodError> {
    let tok = *tokens
        .get(*pos)
        .ok_or(MethodError::Parse("unexpected end".into()))?;
    *pos += 1;
    let bad = || MethodError::Parse(tok.into());
    match tok {
        "(" => {
            let op = *tokens.get(*pos).ok_or_else(bad)?;
            *pos += 1;
            let a = parse_expr(tokens, pos)?;
            let b = parse_expr(tokens, pos)?;
            let close = *tokens.get(*pos).ok_or_else(bad)?;
            *pos += 1;
            if close != ")" {
                return Err(MethodError::Parse("expected )".into()));
            }
            Ok(match op {
                "add" => Expr::Add(Box::new(a), Box::new(b)),
                "sub" => Expr::Sub(Box::new(a), Box::new(b)),
                "mul" => Expr::Mul(Box::new(a), Box::new(b)),
                "div" => Expr::Div(Box::new(a), Box::new(b)),
                _ => return Err(MethodError::Parse(op.into())),
            })
        }
        ")" => Err(bad()),
        t if t.starts_with('v') => t[1..].parse().map(Expr::Var).map_err(|_| bad()),
        t if t.starts_with('c') => t[1..].parse().map(Expr::Const).map_err(|_| bad()),
        _ => Err(bad()),
    }
}

/// A verified method ready to commit.
#[derive(Debug, Clone, PartialEq)]
pub struct Method {
    pub expr: Expr,
    pub arity: usize,
    pub support: usize,
    pub fit_pass: f64,
    pub held_out_pass: f64,
}

#[derive(Debug)]
pub enum MethodError {
    Parse(String),
}

impl fmt::Display for MethodError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MethodError::Parse(s) => write!(f, "cannot parse method: {s}"),
        }
    }
}

/// What happened to one group of rows.
#[derive(Debug, Clone, PartialEq)]
pub enum AdoptionOutcome {
    Committed(Method),
    Quarantined {
        arity: usize,
        rows: usize,
        cause: Cause,
        held_out_pass: f64,
    },
}

/// Why a candidate was not adopted: the cause, not just the failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Too few rows to verify anything.
    BelowSupport,
    /// No method within the search bound: the language cannot express it.
    Unrepresentable,
    /// The same inputs map to different outputs: no function can fit them.
    Noisy,
    /// A method fit the training rows but not the held-out rows.
    HeldOutBelowThreshold,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Cause::BelowSupport => "below-support",
            Cause::Unrepresentable => "unrepresentable",
            Cause::Noisy => "noisy",
            Cause::HeldOutBelowThreshold => "held-out-below-threshold",
        }
    }

    /// What would resolve it, stored next to the cause.
    pub fn advice(self) -> &'static str {
        match self {
            Cause::BelowSupport => "collect more rows for this arity",
            Cause::Unrepresentable => "raise max-nodes or extend the method language",
            Cause::Noisy => "clean conflicting rows, or split the dataset",
            Cause::HeldOutBelowThreshold => {
                "more held-out data, a simpler rule, or a lower threshold"
            }
        }
    }
}

/// The machine-readable diagnosis stored in the quarantine chamber.
pub fn diagnosis_text(cause: Cause, rows: usize, held_out_pass: f64) -> String {
    format!(
        "diagnosis v1\ncause {}\nadvice {}\nrows {rows}\nheld_out_pass {held_out_pass:.2}\n",
        cause.name(),
        cause.advice()
    )
}

/// The same inputs with different outputs: no function can fit them.
pub fn is_noisy(rows: &[Example]) -> bool {
    let mut seen: std::collections::BTreeMap<String, f64> = Default::default();
    for row in rows {
        let key = format!("{:?}", row.inputs);
        match seen.get(&key) {
            Some(previous) if *previous != row.output => return true,
            Some(_) => {}
            None => {
                seen.insert(key, row.output);
            }
        }
    }
    false
}

/// Clean: drop non-finite rows and exact duplicates, keep order.
pub fn clean(name: &str, raw: Vec<Example>) -> Dataset {
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = Vec::new();
    for r in raw {
        if !r.output.is_finite() || r.inputs.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let key = format!("{:?}->{:?}", r.inputs, r.output);
        if seen.insert(key) {
            rows.push(r);
        }
    }
    Dataset {
        name: name.into(),
        rows,
    }
}

/// Deterministic 70/30 split, interleaved so both sides see all orderings.
pub(crate) fn split(rows: &[Example]) -> (Vec<Example>, Vec<Example>) {
    let mut fit = Vec::new();
    let mut held = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if i % 10 < 7 {
            fit.push(r.clone())
        } else {
            held.push(r.clone())
        }
    }
    (fit, held)
}

/// SplitMix64 step: a reproducible shuffle without a dependency.
pub(crate) fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

/// Seeded 70/30 split. Seed 0 is the historical interleaved split; any other
/// seed shuffles once (Fisher-Yates) and then cuts 70/30.
pub(crate) fn split_seeded(rows: &[Example], seed: u64) -> (Vec<Example>, Vec<Example>) {
    if seed == 0 {
        return split(rows);
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let mut state = seed;
    for i in (1..order.len()).rev() {
        let j = (splitmix(&mut state) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    let cut = order.len() * 7 / 10;
    (
        order[..cut].iter().map(|&i| rows[i].clone()).collect(),
        order[cut..].iter().map(|&i| rows[i].clone()).collect(),
    )
}

pub(crate) fn pass_rate(expr: &Expr, rows: &[Example]) -> f64 {
    if rows.is_empty() {
        return 0.0;
    }
    let ok = rows
        .iter()
        .filter(|r| matches!(expr.eval(&r.inputs), Some(v) if (v - r.output).abs() < 1e-9))
        .count();
    ok as f64 / rows.len() as f64
}

/// Result of the method-extraction vs raw-chunk ablation (RQ2, paper §5).
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkComparison {
    /// Bytes of the induced method artifact: expression nodes x `Expr` size.
    pub method_bytes: usize,
    /// Held-out exact-match accuracy of the induced method(s).
    pub method_held_out: f64,
    /// Best chunk baseline whose stored bytes do not exceed `method_bytes`:
    /// (stored rows, stored bytes, held-out accuracy).
    pub best_chunk: Option<(usize, usize, f64)>,
    pub fit_rows: usize,
    pub held_rows: usize,
}

/// Method extraction vs raw chunks at equal-or-fewer bytes.
///
/// The chunk arm keeps raw rows and answers by exact input match, then nearest
/// neighbour (L1) at the same arity. Its accuracy is measured for every prefix
/// of the fit rows; the reported baseline is the best prefix whose stored bytes
/// do not exceed the method artifact's bytes. Accounting: a chunk row costs
/// `8 * (inputs + 1)` bytes; a method costs `size_of::<Expr>()` per node.
pub fn compare_method_vs_chunks(ds: &Dataset, max_nodes: usize) -> ChunkComparison {
    compare_method_vs_chunks_seeded(ds, max_nodes, 0)
}

/// The same comparison on a seeded split, so one lucky split cannot carry it.
pub fn compare_method_vs_chunks_seeded(
    ds: &Dataset,
    max_nodes: usize,
    seed: u64,
) -> ChunkComparison {
    let (fit, held) = split_seeded(&ds.rows, seed);
    let mut methods: Vec<(usize, Expr)> = Vec::new();
    let mut arities: Vec<usize> = fit.iter().map(|r| r.inputs.len()).collect();
    arities.sort_unstable();
    arities.dedup();
    for arity in arities {
        let rows: Vec<Example> = fit
            .iter()
            .filter(|r| r.inputs.len() == arity)
            .cloned()
            .collect();
        if let Some(e) = induce(&rows, arity, max_nodes) {
            methods.push((arity, e));
        }
    }
    // Serialized artifact accounting: the stored text form of each method,
    // the same measure the text arm and the Mind Image use.
    let method_bytes: usize = methods.iter().map(|(_, e)| e.to_text().len()).sum();
    let method_held_out = accuracy(held.iter().map(|q| {
        let pred = methods
            .iter()
            .find(|(a, _)| *a == q.inputs.len())
            .and_then(|(_, e)| e.eval(&q.inputs));
        (pred, q.output)
    }));

    let row_bytes = |r: &Example| {
        let inputs = r
            .inputs
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",");
        inputs.len() + 1 + r.output.to_string().len()
    };
    let l1 = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum() };
    let mut best_chunk: Option<(usize, usize, f64)> = None;
    let mut bytes = 0usize;
    for k in 0..=fit.len() {
        if k > 0 {
            bytes += row_bytes(&fit[k - 1]);
        }
        if bytes > method_bytes {
            break;
        }
        let acc = accuracy(held.iter().map(|q| {
            let stored = &fit[..k];
            let pred = stored
                .iter()
                .find(|r| r.inputs == q.inputs)
                .map(|r| r.output)
                .or_else(|| {
                    stored
                        .iter()
                        .filter(|r| r.inputs.len() == q.inputs.len())
                        .min_by(|a, b| {
                            l1(&a.inputs, &q.inputs).total_cmp(&l1(&b.inputs, &q.inputs))
                        })
                        .map(|r| r.output)
                });
            (pred, q.output)
        }));
        if best_chunk.as_ref().is_none_or(|(_, _, best)| acc >= *best) {
            best_chunk = Some((k, bytes, acc));
        }
    }
    ChunkComparison {
        method_bytes,
        method_held_out,
        best_chunk,
        fit_rows: fit.len(),
        held_rows: held.len(),
    }
}

fn accuracy(pairs: impl Iterator<Item = (Option<f64>, f64)>) -> f64 {
    let (mut ok, mut n) = (0usize, 0usize);
    for (pred, expected) in pairs {
        n += 1;
        if matches!(pred, Some(v) if (v - expected).abs() < 1e-9) {
            ok += 1;
        }
    }
    if n == 0 { 0.0 } else { ok as f64 / n as f64 }
}

/// Enumerative synthesis, smallest expression first (MDL), pruned by
/// observational equivalence on probe rows.
pub fn induce(rows: &[Example], arity: usize, max_nodes: usize) -> Option<Expr> {
    if rows.is_empty() {
        return None;
    }
    let probe_inputs: Vec<Vec<f64>> = {
        let mut ps: Vec<Vec<f64>> = rows.iter().take(3).map(|r| r.inputs.clone()).collect();
        // Asymmetric synthetic probes: prevent symmetry aliasing such as
        // add(v0,v0) shadowing add(v0,v1) when real rows have equal inputs.
        for k in 1..=2 {
            ps.push(
                (0..arity)
                    .map(|j| (j as f64 + 1.0) * (k as f64 + 1.0) + 0.5 * j as f64)
                    .collect(),
            );
        }
        ps
    };
    let consts: Vec<f64> = {
        let mut cs: Vec<f64> = vec![0.0, 1.0, 2.0];
        for r in rows.iter().take(8) {
            cs.extend(r.inputs.iter().copied());
            cs.push(r.output);
        }
        cs.sort_by(|a, b| a.total_cmp(b));
        cs.dedup();
        cs.truncate(12);
        cs
    };
    let mut prev: Vec<Vec<Expr>> = Vec::new();
    for size in 1..=max_nodes {
        let mut level: Vec<Expr> = Vec::new();
        if size == 1 {
            for i in 0..arity {
                level.push(Expr::Var(i));
            }
            for c in &consts {
                level.push(Expr::Const(*c));
            }
        } else {
            for left_size in 1..size - 1 {
                let right_size = size - 1 - left_size;
                for a in &prev[left_size - 1] {
                    for b in &prev[right_size - 1] {
                        for op in 0..4 {
                            level.push(match op {
                                0 => Expr::Add(Box::new(a.clone()), Box::new(b.clone())),
                                1 => Expr::Sub(Box::new(a.clone()), Box::new(b.clone())),
                                2 => Expr::Mul(Box::new(a.clone()), Box::new(b.clone())),
                                _ => Expr::Div(Box::new(a.clone()), Box::new(b.clone())),
                            });
                        }
                    }
                }
            }
        }
        // Fit check on the full level first: pruning is a heuristic and must
        // never hide an expression that fits the data.
        if let Some(found) = level.iter().find(|e| pass_rate(e, rows) == 1.0) {
            return Some(found.clone());
        }
        // Observational equivalence: keep one expression per probe signature.
        let mut seen = std::collections::BTreeMap::new();
        level.retain(|e| {
            let sig: Vec<String> = probe_inputs
                .iter()
                .map(|p| format!("{:?}", e.eval_unchecked(p)))
                .collect();
            seen.insert(sig, ()).is_none()
        });
        prev.push(level);
    }
    None
}

const MIN_SUPPORT: usize = 4;
/// Default held-out pass rate for a commit (Tessera used 0.5; D10 compares them).
pub const DEFAULT_MIN_HELD_OUT: f64 = 0.9;

/// Organize by arity, induce one method per group, verify on held-out rows,
/// commit or quarantine with the default threshold.
pub fn assimilate(dataset: &Dataset, max_nodes: usize) -> Vec<AdoptionOutcome> {
    assimilate_with(dataset, max_nodes, DEFAULT_MIN_HELD_OUT)
}

/// Same pipeline with an explicit held-out threshold.
pub fn assimilate_with(
    dataset: &Dataset,
    max_nodes: usize,
    min_held_out: f64,
) -> Vec<AdoptionOutcome> {
    let mut by_arity: std::collections::BTreeMap<usize, Vec<Example>> = Default::default();
    for r in &dataset.rows {
        by_arity.entry(r.inputs.len()).or_default().push(r.clone());
    }
    let mut outcomes = Vec::new();
    for (arity, rows) in by_arity {
        if rows.len() < MIN_SUPPORT {
            outcomes.push(AdoptionOutcome::Quarantined {
                arity,
                rows: rows.len(),
                cause: Cause::BelowSupport,
                held_out_pass: 0.0,
            });
            continue;
        }
        let (fit, held) = split(&rows);
        match induce(&fit, arity, max_nodes) {
            Some(expr) => {
                let fit_pass = pass_rate(&expr, &fit);
                // Tiny datasets leave no held-out rows; same rule as text assimilation.
                let held_out_pass = if held.is_empty() {
                    1.0
                } else {
                    pass_rate(&expr, &held)
                };
                let method = Method {
                    arity,
                    support: rows.len(),
                    fit_pass,
                    held_out_pass,
                    expr,
                };
                if fit_pass == 1.0 && held_out_pass >= min_held_out {
                    outcomes.push(AdoptionOutcome::Committed(method));
                } else {
                    let cause = if is_noisy(&rows) {
                        Cause::Noisy
                    } else {
                        Cause::HeldOutBelowThreshold
                    };
                    outcomes.push(AdoptionOutcome::Quarantined {
                        arity,
                        rows: rows.len(),
                        cause,
                        held_out_pass,
                    });
                }
            }
            None => outcomes.push(AdoptionOutcome::Quarantined {
                arity,
                rows: rows.len(),
                cause: if is_noisy(&rows) {
                    Cause::Noisy
                } else {
                    Cause::Unrepresentable
                },
                held_out_pass: 0.0,
            }),
        }
    }
    outcomes
}

/// Commit verified methods into the image, one facet and ledger record each.
/// Quarantined groups are recorded as unverified facets with their reason.
pub fn adopt(image: &mut MindImage, dataset: &str, outcomes: &[AdoptionOutcome]) -> (usize, usize) {
    let (mut committed, mut quarantined) = (0, 0);
    for (i, o) in outcomes.iter().enumerate() {
        let id = image.ledger.len() as u64 + 1;
        match o {
            AdoptionOutcome::Committed(m) => {
                let comp = format!("methods/arity{}", m.arity);
                let duplicate = image
                    .compartments
                    .get(&comp)
                    .map(|fs| {
                        fs.iter().any(|f| {
                            f.verified
                                && f.kind == FacetKind::Procedure
                                && f.content == m.expr.to_text()
                        })
                    })
                    .unwrap_or(false);
                if duplicate {
                    image.append_ledger(
                        "assimilate.duplicate",
                        format!(
                            "dataset={dataset} arity={} method={}",
                            m.arity,
                            m.expr.to_text()
                        ),
                    );
                    committed += 1;
                    continue;
                }
                image.add_facet(
                    comp,
                    Facet {
                        id,
                        kind: FacetKind::Procedure,
                        name: format!("{dataset}/method{i}"),
                        content: m.expr.to_text(),
                        verified: true,
                    },
                );
                image.append_ledger(
                    "assimilate.commit",
                    format!(
                        "dataset={dataset} arity={} support={} fit={:.2} held_out={:.2} method={}",
                        m.arity,
                        m.support,
                        m.fit_pass,
                        m.held_out_pass,
                        m.expr.to_text()
                    ),
                );
                committed += 1;
            }
            AdoptionOutcome::Quarantined {
                arity,
                rows,
                cause,
                held_out_pass,
            } => {
                image.add_facet(
                    "quarantine".to_string(),
                    Facet {
                        id,
                        kind: FacetKind::Belief,
                        name: format!("{dataset}/rejected{i}"),
                        content: diagnosis_text(*cause, *rows, *held_out_pass),
                        verified: false,
                    },
                );
                image.append_ledger(
                    "assimilate.quarantine",
                    format!(
                        "dataset={dataset} arity={arity} rows={rows} cause={} held_out={held_out_pass:.2}",
                        cause.name()
                    ),
                );
                quarantined += 1;
            }
        }
    }
    (committed, quarantined)
}

/// Answer from the image alone, via deterministic routing.
pub fn answer_from_image(image: &MindImage, inputs: &[f64]) -> Option<f64> {
    crate::routing::route(image, inputs).map(|r| r.value)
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

    fn add_dataset() -> Dataset {
        let rows = (0..20)
            .map(|i| row(&[i as f64, (i * 2) as f64], i as f64 * 3.0))
            .collect();
        clean("add-v0", rows)
    }

    #[test]
    fn induces_sum_and_commits() {
        let ds = add_dataset();
        let outcomes = assimilate(&ds, 5);
        assert_eq!(outcomes.len(), 1);
        match &outcomes[0] {
            AdoptionOutcome::Committed(m) => {
                assert_eq!(m.held_out_pass, 1.0);
                assert_eq!(m.expr.to_text(), "(add v0 v1)");
            }
            other => panic!("expected commit, got {other:?}"),
        }
    }

    #[test]
    fn method_extraction_beats_chunks_at_equal_bytes() {
        // Product rule: the method generalizes exactly; 1-NN over sparse raw
        // rows at the same byte budget cannot.
        let mut rows = Vec::new();
        for i in 1..=12 {
            for j in 1..=12 {
                rows.push(Example {
                    inputs: vec![i as f64, j as f64],
                    output: (i * j) as f64,
                });
            }
        }
        let ds = clean("mul", rows);
        let c = compare_method_vs_chunks(&ds, 5);
        eprintln!("{c:?}");
        assert_eq!(c.method_held_out, 1.0, "the product method generalizes");
        assert!(
            c.best_chunk.as_ref().expect("chunk arm ran").2 < 1.0,
            "raw chunks at equal bytes must not reach the method accuracy"
        );
    }

    #[test]
    fn seeded_splits_are_deterministic_disjoint_and_seed_dependent() {
        let rows: Vec<Example> = (0..20).map(|i| row(&[i as f64], i as f64)).collect();
        let a = split_seeded(&rows, 7);
        assert_eq!(a, split_seeded(&rows, 7), "same seed, same split");
        assert_eq!((a.0.len(), a.1.len()), (14, 6));
        assert_ne!(
            a,
            split_seeded(&rows, 8),
            "different seeds shuffle differently"
        );
        assert_eq!(
            split_seeded(&rows, 0),
            split(&rows),
            "seed 0 keeps the old split"
        );
        for seed in 1..5u64 {
            let (fit, held) = split_seeded(&rows, seed);
            let mut all: Vec<Example> = fit.into_iter().chain(held).collect();
            all.sort_by(|x, y| x.output.total_cmp(&y.output));
            let expected: Vec<Example> = (0..20).map(|i| row(&[i as f64], i as f64)).collect();
            assert_eq!(all, expected, "the split only permutes rows");
        }
    }

    #[test]
    fn equal_bytes_result_holds_across_seeds() {
        let mut rows = Vec::new();
        for i in 1..=12 {
            for j in 1..=12 {
                rows.push(Example {
                    inputs: vec![i as f64, j as f64],
                    output: (i * j) as f64,
                });
            }
        }
        let ds = clean("mul-seeds", rows);
        for seed in 0..4 {
            let c = compare_method_vs_chunks_seeded(&ds, 5, seed);
            assert_eq!(c.method_held_out, 1.0, "seed {seed}");
            assert!(
                c.best_chunk.as_ref().expect("chunk arm ran").2 < 1.0,
                "seed {seed}: raw chunks at equal bytes must not reach the method accuracy"
            );
        }
    }

    #[test]
    fn quarantine_records_the_cause() {
        let tiny = clean("tiny", vec![row(&[1.0], 2.0), row(&[2.0], 4.0)]);
        assert!(matches!(
            assimilate(&tiny, 5)[0],
            AdoptionOutcome::Quarantined {
                cause: Cause::BelowSupport,
                ..
            }
        ));

        let alternating: Vec<Example> = (0..20)
            .map(|i| row(&[i as f64], if i % 2 == 0 { 1.0 } else { 0.0 }))
            .collect();
        let ds = clean("unrep", alternating);
        assert!(matches!(
            assimilate(&ds, 1)[0],
            AdoptionOutcome::Quarantined {
                cause: Cause::Unrepresentable,
                ..
            }
        ));

        // One input, many outputs: no function can fit it.
        let conflicting: Vec<Example> = (0..20).map(|i| row(&[1.0], i as f64)).collect();
        let ds = clean("noisy", conflicting);
        assert!(matches!(
            assimilate(&ds, 3)[0],
            AdoptionOutcome::Quarantined {
                cause: Cause::Noisy,
                ..
            }
        ));

        // A clean rule that fails only on held-out rows.
        let rows: Vec<Example> = (0..20)
            .map(|i| {
                let (x, y) = (i as f64, (i % 7) as f64 + 1.0);
                let noise = if i % 10 == 7 { 1.0 } else { 0.0 };
                row(&[x, y], x + y + noise)
            })
            .collect();
        let ds = clean("overfit", rows);
        let strict = assimilate_with(&ds, 5, DEFAULT_MIN_HELD_OUT);
        match &strict[0] {
            AdoptionOutcome::Quarantined {
                cause,
                held_out_pass,
                ..
            } => {
                assert_eq!(*cause, Cause::HeldOutBelowThreshold);
                assert!(*held_out_pass < DEFAULT_MIN_HELD_OUT);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn diagnosis_text_names_the_cause_and_the_advice() {
        let text = diagnosis_text(Cause::Noisy, 12, 0.4);
        assert!(text.starts_with("diagnosis v1\n"));
        assert!(text.contains("cause noisy"));
        assert!(text.contains("advice clean conflicting rows"));
        assert!(text.contains("held_out_pass 0.40"));
    }

    #[test]
    fn non_finite_rows_do_not_panic() {
        let rows = vec![
            Example {
                inputs: vec![f64::NAN],
                output: f64::INFINITY,
            },
            row(&[1.0], 1.0),
        ];
        let _ = induce(&rows, 1, 3);
    }

    #[test]
    fn threshold_changes_adoption_decision() {
        // Fit rows are clean; held-out rows (i%10 == 7) carry 2 of 6 errors,
        // so held-out pass is ~0.67: committed at 0.5, quarantined at 0.9.
        let rows = (0..20)
            .map(|i| {
                let (x, y) = (i as f64, (i % 7) as f64 + 1.0);
                let noise = if i % 10 == 7 { 1.0 } else { 0.0 };
                row(&[x, y], x + y + noise)
            })
            .collect();
        let ds = clean("threshold", rows);
        let loose = assimilate_with(&ds, 5, 0.5);
        let strict = assimilate_with(&ds, 5, DEFAULT_MIN_HELD_OUT);
        assert!(
            matches!(loose[0], AdoptionOutcome::Committed(_)),
            "0.5 should adopt: {loose:?}"
        );
        assert!(
            matches!(strict[0], AdoptionOutcome::Quarantined { .. }),
            "0.9 should quarantine: {strict:?}"
        );
        if let AdoptionOutcome::Committed(m) = &loose[0] {
            assert!(m.held_out_pass > 0.5 && m.held_out_pass < 0.9);
        }
    }

    #[test]
    fn induces_affine_rule_with_constants() {
        // Regression: probe equivalence once used strict-arity eval, pruning every
        // constant at higher arity, so rules like 2x+1 became unreachable.
        let rows: Vec<Example> = (0..20)
            .map(|x| row(&[x as f64], 2.0 * x as f64 + 1.0))
            .collect();
        let m = induce(&rows, 1, 7).expect("affine method");
        assert_eq!(pass_rate(&m, &rows), 1.0);
        assert_eq!(m.eval(&[5.0]), Some(11.0));
    }

    #[test]
    fn noisy_group_is_quarantined() {
        let mut rows: Vec<Example> = (0..20).map(|i| row(&[i as f64], i as f64 * 2.0)).collect();
        rows[3].output += 0.5;
        rows[13].output += 1.5;
        rows[17].output += 2.5;
        let ds = clean("noisy", rows);
        let outcomes = assimilate(&ds, 5);
        assert!(matches!(outcomes[0], AdoptionOutcome::Quarantined { .. }));
    }

    #[test]
    fn tiny_group_is_quarantined() {
        let ds = clean("tiny", vec![row(&[1.0], 2.0), row(&[2.0], 4.0)]);
        let outcomes = assimilate(&ds, 5);
        assert!(matches!(
            outcomes[0],
            AdoptionOutcome::Quarantined { rows: 2, .. }
        ));
    }

    #[test]
    fn exact_method_on_small_dataset_is_not_penalized_for_missing_held_out_rows() {
        // 4-9 rows leave the held-out split empty; an exact method must still commit.
        let rows: Vec<Example> = (0..5)
            .map(|i| row(&[i as f64, (i % 3) as f64], (i + i % 3) as f64))
            .collect();
        let ds = clean("small", rows);
        let outcomes = assimilate(&ds, 5);
        assert!(
            matches!(outcomes[0], AdoptionOutcome::Committed(_)),
            "{outcomes:?}"
        );
    }

    #[test]
    fn clean_dedupes_and_drops_non_finite() {
        let ds = clean(
            "c",
            vec![
                row(&[1.0], 2.0),
                row(&[1.0], 2.0),
                row(&[f64::NAN], 1.0),
                row(&[2.0], f64::INFINITY),
            ],
        );
        assert_eq!(ds.rows.len(), 1);
    }

    #[test]
    fn text_roundtrip() {
        for text in [
            "v0",
            "c1.5",
            "(add v0 (mul c2 v1))",
            "(div (sub v1 c0.5) v2)",
        ] {
            assert_eq!(Expr::parse(text).unwrap().to_text(), text);
        }
        assert!(Expr::parse("(add v0)").is_err());
        assert!(Expr::parse("v0 v1").is_err());
    }

    #[test]
    fn adoption_writes_verified_facets_and_ledger() {
        let ds = add_dataset();
        let outcomes = assimilate(&ds, 5);
        let mut img = MindImage::new("compact-mosaic", 1);
        let (c, q) = adopt(&mut img, &ds.name, &outcomes);
        assert_eq!((c, q), (1, 0));
        assert_eq!(img.verify_ledger(), Ok(()));
        let facet = &img.compartments["methods/arity2"][0];
        assert!(facet.verified);
        assert_eq!(facet.content, "(add v0 v1)");
        assert_eq!(answer_from_image(&img, &[2.0, 5.0]), Some(7.0));
    }

    #[test]
    fn duplicate_methods_are_not_stored_twice() {
        let ds = add_dataset();
        let outcomes = assimilate(&ds, 5);
        let mut img = MindImage::new("compact-mosaic", 1);
        adopt(&mut img, &ds.name, &outcomes);
        adopt(&mut img, &ds.name, &outcomes);
        assert_eq!(
            img.compartments["methods/arity2"].len(),
            1,
            "identical verified method must be stored once"
        );
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn answer_survives_image_reload() {
        let ds = add_dataset();
        let outcomes = assimilate(&ds, 5);
        let mut img = MindImage::new("compact-mosaic", 1);
        adopt(&mut img, &ds.name, &outcomes);
        let reloaded = MindImage::decode(&img.encode().unwrap()).unwrap();
        assert_eq!(answer_from_image(&reloaded, &[10.0, 4.0]), Some(14.0));
    }
}
