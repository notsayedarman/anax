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
    Pow(Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Abs(Box<Expr>),
    Min(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Mod(Box<Expr>, Box<Expr>),
    /// Conditional (idea #19 language extension): `cond != 0` selects the
    /// second operand, else the third. Enables branches in authored kernels.
    Select(Box<Expr>, Box<Expr>, Box<Expr>),
    /// Bounded fold (idea #19 language extension): `count` iterations over
    /// inputs[0..count]. `init` runs in the outer scope; each `step` runs
    /// with scope `[acc, elem, idx, outer inputs...]` (v0 = accumulator,
    /// v1 = current element, v2 = iteration index, v3+ = outer inputs
    /// shifted by three). The index enables variable-length processing:
    /// mask elements at or beyond a runtime length carried in an input.
    Fold {
        count: usize,
        init: Box<Expr>,
        step: Box<Expr>,
    },
    /// Runtime-count fold (idea #19): like `Fold`, but the iteration count
    /// is read from `inputs[count_var]` at evaluation time. Elements are
    /// the inputs in order, skipping the count slot itself, first `count`
    /// of them. `arity()` reports the declared minimum
    /// (`count_var + 1` at least); `eval` routes FoldDyn trees through
    /// `eval_dyn`, which does not require `inputs.len() == arity()`.
    FoldDyn {
        count_var: usize,
        init: Box<Expr>,
        step: Box<Expr>,
    },
    /// Expression-count fold (idea #19): like `FoldDyn`, but the iteration
    /// count is an arbitrary expression evaluated in the outer scope
    /// (saturating `as usize` cast). Elements are inputs[0..count];
    /// lengths encoded in-stream (e.g. a u64 length prefix) work because
    /// the count expression can decode them from the leading slots.
    /// Declared arity is a minimum; `eval` bypasses the strict arity
    /// check via `has_dynamic`.
    FoldN {
        count: Box<Expr>,
        init: Box<Expr>,
        step: Box<Expr>,
    },
    /// Greatest integer <= operand (idea #19 language extension): with
    /// div/mod this gives byte extraction from a packed word.
    Floor(Box<Expr>),
    /// Dynamic index (idea #19 language extension): `inputs[idx]` where
    /// idx is the operand truncated to usize (saturating). Enables
    /// token-pair loops (score_j accessing K_j[d] by computed offset).
    /// Like FoldDyn, trees containing Index bypass the strict arity check
    /// in `eval` (declared arity is a minimum).
    Index(Box<Expr>),
    /// A meta-method: invoke another verified method from the image by
    /// compartment and name, passing the same inputs. `arity` is declared so
    /// the call can be bucketed and routed like any other method.
    Call {
        arity: usize,
        compartment: String,
        name: String,
    },
}

impl Expr {
    pub fn eval(&self, inputs: &[f64]) -> Option<f64> {
        if matches!(self, Expr::Call { .. }) {
            return None; // resolved by the router, not by pure eval
        }
        // Runtime-count folds and dynamic indexing accept variable-length
        // input by design.
        if self.has_dynamic() {
            return self.eval_unchecked(inputs);
        }
        // A method applies only to exactly its arity: extra inputs are not ignored.
        if inputs.len() != self.arity() {
            return None;
        }
        self.eval_unchecked(inputs)
    }

    /// True when this tree contains a runtime-count `FoldDyn` anywhere.
    pub fn has_fold_dyn(&self) -> bool {
        match self {
            Expr::FoldDyn { .. } => true,
            Expr::Var(_) | Expr::Const(_) | Expr::Call { .. } => false,
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
            | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => {
                a.has_fold_dyn() || b.has_fold_dyn()
            }
            Expr::Neg(a) | Expr::Abs(a) | Expr::Floor(a) => a.has_fold_dyn(),
            Expr::Index(a) => a.has_fold_dyn(),
            Expr::Select(c, a, b) => c.has_fold_dyn() || a.has_fold_dyn() || b.has_fold_dyn(),
            Expr::Fold { init, step, .. } => init.has_fold_dyn() || step.has_fold_dyn(),
            Expr::FoldN { count, init, step } => {
                count.has_fold_dyn() || init.has_fold_dyn() || step.has_fold_dyn()
            }
        }
    }

    /// True when evaluation may need inputs beyond the declared arity
    /// (runtime-count fold or dynamic index anywhere in the tree).
    pub fn has_dynamic(&self) -> bool {
        match self {
            Expr::FoldDyn { .. } | Expr::FoldN { .. } | Expr::Index(_) => true,
            Expr::Var(_) | Expr::Const(_) | Expr::Call { .. } => false,
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
            | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => {
                a.has_dynamic() || b.has_dynamic()
            }
            Expr::Neg(a) | Expr::Abs(a) | Expr::Floor(a) => a.has_dynamic(),
            Expr::Select(c, a, b) => c.has_dynamic() || a.has_dynamic() || b.has_dynamic(),
            Expr::Fold { init, step, .. } => init.has_dynamic() || step.has_dynamic(),
        }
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
            Expr::Pow(a, b) => {
                let x = a.eval_unchecked(inputs)?;
                let y = b.eval_unchecked(inputs)?;
                x.powf(y)
            }
            Expr::Neg(a) => -(a.eval_unchecked(inputs)?),
            Expr::Abs(a) => a.eval_unchecked(inputs)?.abs(),
            Expr::Min(a, b) => a.eval_unchecked(inputs)?.min(b.eval_unchecked(inputs)?),
            Expr::Max(a, b) => a.eval_unchecked(inputs)?.max(b.eval_unchecked(inputs)?),
            Expr::Mod(a, b) => {
                let d = b.eval_unchecked(inputs)?;
                if d == 0.0 {
                    return None;
                }
                a.eval_unchecked(inputs)? % d
            }
            Expr::Select(c, a, b) => {
                let cond = c.eval_unchecked(inputs)?;
                if cond != 0.0 {
                    a.eval_unchecked(inputs)?
                } else {
                    b.eval_unchecked(inputs)?
                }
            }
            Expr::Floor(a) => a.eval_unchecked(inputs)?.floor(),
            Expr::Index(i) => {
                let idx = i.eval_unchecked(inputs)? as usize;
                *inputs.get(idx)?
            }
            Expr::Fold { count, init, step } => {
                let mut acc = init.eval_unchecked(inputs)?;
                // One scope buffer reused across iterations (only the
                // [acc, elem, idx] head changes per step).
                let mut scope: Vec<f64> = Vec::with_capacity(inputs.len() + 3);
                scope.resize(3, 0.0);
                scope.extend_from_slice(inputs);
                for i in 0..*count {
                    let elem = *inputs.get(i)?;
                    scope[0] = acc;
                    scope[1] = elem;
                    scope[2] = i as f64;
                    acc = step.eval_unchecked(&scope)?;
                }
                acc
            }
            Expr::FoldDyn {
                count_var,
                init,
                step,
            } => {
                let raw = *inputs.get(*count_var)?;
                let n = raw as usize;
                let mut acc = init.eval_unchecked(inputs)?;
                let mut scope: Vec<f64> = Vec::with_capacity(inputs.len() + 3);
                scope.resize(3, 0.0);
                scope.extend_from_slice(inputs);
                let mut taken = 0usize;
                for (idx, &val) in inputs.iter().enumerate() {
                    if taken >= n {
                        break;
                    }
                    if idx == *count_var {
                        continue;
                    }
                    scope[0] = acc;
                    scope[1] = val;
                    scope[2] = taken as f64;
                    acc = step.eval_unchecked(&scope)?;
                    taken += 1;
                }
                if taken < n {
                    return None;
                }
                acc
            }
            Expr::FoldN { count, init, step } => {
                let n = count.eval_unchecked(inputs)? as usize;
                let mut acc = init.eval_unchecked(inputs)?;
                let mut scope: Vec<f64> = Vec::with_capacity(inputs.len() + 3);
                scope.resize(3, 0.0);
                scope.extend_from_slice(inputs);
                for i in 0..n {
                    let elem = *inputs.get(i)?;
                    scope[0] = acc;
                    scope[1] = elem;
                    scope[2] = i as f64;
                    acc = step.eval_unchecked(&scope)?;
                }
                acc
            }
            Expr::Call { .. } => 0.0, // resolved by the router, not by pure eval
        };
        if v.is_finite() { Some(v) } else { None }
    }

    /// Highest variable index plus one.
    pub fn arity(&self) -> usize {
        match self {
            Expr::Var(i) => i + 1,
            Expr::Const(_) => 0,
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
            | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => {
                a.arity().max(b.arity())
            }
            Expr::Neg(a) | Expr::Abs(a) | Expr::Floor(a) | Expr::Index(a) => a.arity(),
            Expr::Select(c, a, b) => c.arity().max(a.arity()).max(b.arity()),
            Expr::Fold { count, init, step } => (*count)
                .max(init.arity())
                .max(step.arity().saturating_sub(3)),
            Expr::FoldDyn {
                count_var,
                init,
                step,
            } => (*count_var + 1)
                .max(init.arity())
                .max(step.arity().saturating_sub(3)),
            Expr::FoldN { count, init, step } => count
                .arity()
                .max(init.arity())
                .max(step.arity().saturating_sub(3)),
            Expr::Call { arity, .. } => *arity,
        }
    }

    pub fn size(&self) -> usize {
        match self {
            Expr::Var(_) | Expr::Const(_) => 1,
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | Expr::Div(a, b)
            | Expr::Pow(a, b) | Expr::Min(a, b) | Expr::Max(a, b) | Expr::Mod(a, b) => {
                1 + a.size() + b.size()
            }
            Expr::Neg(_) | Expr::Abs(_) => 2,
            Expr::Floor(a) | Expr::Index(a) => 1 + a.size(),
            Expr::Select(c, a, b) => 1 + c.size() + a.size() + b.size(),
            Expr::Fold { init, step, .. } | Expr::FoldDyn { init, step, .. } => {
                1 + init.size() + step.size()
            }
            Expr::FoldN { count, init, step } => {
                1 + count.size() + init.size() + step.size()
            }
            Expr::Call { .. } => 3,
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
            Expr::Pow(a, b) => format!("(pow {} {})", a.to_text(), b.to_text()),
            Expr::Neg(a) => format!("(neg {})", a.to_text()),
            Expr::Abs(a) => format!("(abs {})", a.to_text()),
            Expr::Min(a, b) => format!("(min {} {})", a.to_text(), b.to_text()),
            Expr::Max(a, b) => format!("(max {} {})", a.to_text(), b.to_text()),
            Expr::Mod(a, b) => format!("(mod {} {})", a.to_text(), b.to_text()),
            Expr::Select(c, a, b) => {
                format!("(sel {} {} {})", c.to_text(), a.to_text(), b.to_text())
            }
            Expr::Floor(a) => format!("(floor {})", a.to_text()),
            Expr::Index(a) => format!("(index {})", a.to_text()),
            Expr::Fold { count, init, step } => {
                format!("(fold {count} {} {})", init.to_text(), step.to_text())
            }
            Expr::FoldDyn {
                count_var,
                init,
                step,
            } => format!(
                "(folddyn {count_var} {} {})",
                init.to_text(),
                step.to_text()
            ),
            Expr::FoldN { count, init, step } => {
                format!("(foldn {} {} {})", count.to_text(), init.to_text(), step.to_text())
            }
            Expr::Call { arity, compartment, name } => {
                format!("(call {arity} {compartment} {name})")
            }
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
            match op {
                "neg" | "abs" | "floor" | "index" => {
                    let a = parse_expr(tokens, pos)?;
                    let close = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    if close != ")" {
                        return Err(MethodError::Parse("expected )".into()));
                    }
                    Ok(match op {
                        "neg" => Expr::Neg(Box::new(a)),
                        "floor" => Expr::Floor(Box::new(a)),
                        "index" => Expr::Index(Box::new(a)),
                        _ => Expr::Abs(Box::new(a)),
                    })
                }
                "sel" => {
                    let c = parse_expr(tokens, pos)?;
                    let a = parse_expr(tokens, pos)?;
                    let b = parse_expr(tokens, pos)?;
                    let close = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    if close != ")" {
                        return Err(MethodError::Parse("expected )".into()));
                    }
                    Ok(Expr::Select(
                        Box::new(c),
                        Box::new(a),
                        Box::new(b),
                    ))
                }
                "fold" => {
                    let count_tok = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    let count: usize = count_tok.parse().map_err(|_| bad())?;
                    let init = parse_expr(tokens, pos)?;
                    let step = parse_expr(tokens, pos)?;
                    let close = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    if close != ")" {
                        return Err(MethodError::Parse("expected )".into()));
                    }
                    Ok(Expr::Fold {
                        count,
                        init: Box::new(init),
                        step: Box::new(step),
                    })
                }
                "folddyn" => {
                    let count_tok = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    let count_var: usize = count_tok.parse().map_err(|_| bad())?;
                    let init = parse_expr(tokens, pos)?;
                    let step = parse_expr(tokens, pos)?;
                    let close = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    if close != ")" {
                        return Err(MethodError::Parse("expected )".into()));
                    }
                    Ok(Expr::FoldDyn {
                        count_var,
                        init: Box::new(init),
                        step: Box::new(step),
                    })
                }
                "foldn" => {
                    let count = parse_expr(tokens, pos)?;
                    let init = parse_expr(tokens, pos)?;
                    let step = parse_expr(tokens, pos)?;
                    let close = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    if close != ")" {
                        return Err(MethodError::Parse("expected )".into()));
                    }
                    Ok(Expr::FoldN {
                        count: Box::new(count),
                        init: Box::new(init),
                        step: Box::new(step),
                    })
                }
                "call" => {
                    let arity_tok = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    let arity: usize = arity_tok.parse().map_err(|_| bad())?;
                    let compartment = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    let name = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    let close = *tokens.get(*pos).ok_or_else(bad)?;
                    *pos += 1;
                    if close != ")" {
                        return Err(MethodError::Parse("expected )".into()));
                    }
                    Ok(Expr::Call {
                        arity,
                        compartment: compartment.to_string(),
                        name: name.to_string(),
                    })
                }
                _ => {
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
                        "pow" => Expr::Pow(Box::new(a), Box::new(b)),
                        "mod" => Expr::Mod(Box::new(a), Box::new(b)),
                        "min" => Expr::Min(Box::new(a), Box::new(b)),
                        "max" => Expr::Max(Box::new(a), Box::new(b)),
                        _ => return Err(MethodError::Parse(op.into())),
                    })
                }
            }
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
        let mut cs: Vec<f64> = vec![0.0, 1.0, 2.0, -1.0];
        for r in rows.iter() {
            cs.extend(r.inputs.iter().copied());
            cs.push(r.output);
        }
        // Add negated inputs and outputs so negative constants are reachable.
        let negs: Vec<f64> = cs.iter().copied().map(|v| -v).collect();
        cs.extend(negs);
        // Sort by magnitude so truncation keeps small constants (0, ±1, ±2…);
        // sorting by value let large datasets push them out entirely.
        cs.sort_by(|a, b| a.abs().total_cmp(&b.abs()).then_with(|| a.total_cmp(b)));
        cs.dedup();
        cs.truncate(24);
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
            // Binary operators.
            for left_size in 1..size - 1 {
                let right_size = size - 1 - left_size;
                for a in &prev[left_size - 1] {
                    for b in &prev[right_size - 1] {
                        for op in 0..8 {
                            level.push(match op {
                                0 => Expr::Add(Box::new(a.clone()), Box::new(b.clone())),
                                1 => Expr::Sub(Box::new(a.clone()), Box::new(b.clone())),
                                2 => Expr::Mul(Box::new(a.clone()), Box::new(b.clone())),
                                3 => Expr::Div(Box::new(a.clone()), Box::new(b.clone())),
                                4 => Expr::Pow(Box::new(a.clone()), Box::new(b.clone())),
                                5 => Expr::Mod(Box::new(a.clone()), Box::new(b.clone())),
                                6 => Expr::Min(Box::new(a.clone()), Box::new(b.clone())),
                                7 => Expr::Max(Box::new(a.clone()), Box::new(b.clone())),
                                _ => unreachable!(),
                            });
                        }
                    }
                }
            }
            // Unary operators.
            if size >= 2 {
                for a in &prev[size - 2] {
                    level.push(Expr::Neg(Box::new(a.clone())));
                    level.push(Expr::Abs(Box::new(a.clone())));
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

/// Cross-arity transfer candidates (idea #24): lift arity-(n-1) library
/// methods to arity n by combining with the last variable under each binary
/// root op, in both operand orders. Library methods of other arities are
/// skipped. Callers check fit against rows before enumerating.
pub fn transfer_candidates(library: &[Expr], arity: usize) -> Vec<Expr> {
    if arity == 0 {
        return Vec::new();
    }
    let last = Expr::Var(arity - 1);
    let mut out = Vec::new();
    for m in library {
        if m.arity() != arity - 1 {
            continue;
        }
        let m = m.clone();
        out.extend([
            Expr::Add(Box::new(m.clone()), Box::new(last.clone())),
            Expr::Sub(Box::new(m.clone()), Box::new(last.clone())),
            Expr::Sub(Box::new(last.clone()), Box::new(m.clone())),
            Expr::Mul(Box::new(m.clone()), Box::new(last.clone())),
            Expr::Div(Box::new(m.clone()), Box::new(last.clone())),
            Expr::Div(Box::new(last.clone()), Box::new(m.clone())),
            Expr::Min(Box::new(m.clone()), Box::new(last.clone())),
            Expr::Max(Box::new(m.clone()), Box::new(last.clone())),
        ]);
    }
    out
}

/// Induce with cross-arity transfer (idea #24): try lifted library methods
/// first (smallest first, MDL), then fall back to plain enumeration.
pub fn induce_with_transfer(
    rows: &[Example],
    arity: usize,
    max_nodes: usize,
    library: &[Expr],
) -> Option<Expr> {
    let mut candidates = transfer_candidates(library, arity);
    candidates.sort_by_key(|e| e.size());
    if let Some(found) = candidates
        .iter()
        .find(|e| e.size() <= max_nodes && pass_rate(e, rows) == 1.0)
    {
        return Some(found.clone());
    }
    induce(rows, arity, max_nodes)
}

/// Emit an induced method as a self-contained Rust function (idea #15,
/// source form): the induced program as portable, inspectable source that a
/// host toolchain can compile and run at native speed. The runtime itself
/// does not execute the emitted code (no in-process JIT compiler); the
/// interpreter remains the execution path. Division/modulo emit the same
/// zero guard as `eval_unchecked`. A `Call` meta-method has no pure value,
/// so it emits `0.0` with a comment.
pub fn emit_rust(expr: &Expr) -> String {
    format!(
        "pub fn induced(v: &[f64]) -> Option<f64> {{\n    Some({})\n}}\n",
        emit_expr(expr, "v")
    )
}

fn emit_expr(expr: &Expr, var: &str) -> String {
    match expr {
        Expr::Var(i) => format!("{var}[{i}]"),
        Expr::Const(c) => format!("{c:?}"),
        Expr::Add(a, b) => format!("({} + {})", emit_expr(a, var), emit_expr(b, var)),
        Expr::Sub(a, b) => format!("({} - {})", emit_expr(a, var), emit_expr(b, var)),
        Expr::Mul(a, b) => format!("({} * {})", emit_expr(a, var), emit_expr(b, var)),
        Expr::Div(a, b) => format!(
            "{{ let d = {}; if d == 0.0 {{ return None; }} {} / d }}",
            emit_expr(b, var),
            emit_expr(a, var)
        ),
        Expr::Mod(a, b) => format!(
            "{{ let d = {}; if d == 0.0 {{ return None; }} {} % d }}",
            emit_expr(b, var),
            emit_expr(a, var)
        ),
        Expr::Pow(a, b) => format!("({}).powf({})", emit_expr(a, var), emit_expr(b, var)),
        Expr::Neg(a) => format!("(-{})", emit_expr(a, var)),
        Expr::Select(c, a, b) => format!(
            "(if ({}) != 0.0 {{ {} }} else {{ {} }})",
            emit_expr(c, var),
            emit_expr(a, var),
            emit_expr(b, var)
        ),
        Expr::Floor(a) => format!("({}).floor()", emit_expr(a, var)),
        Expr::Index(a) => format!("{var}[({}) as usize]", emit_expr(a, var)),
        Expr::Fold { count, init, step } => format!(
            "{{ let mut acc = {}; for i in 0..{count} {{ let elem = {var}[i]; let scope: Vec<f64> = std::iter::once(acc).chain(std::iter::once(elem)).chain(std::iter::once(i as f64)).chain({var}.iter().copied()).collect(); acc = {}; }} acc }}",
            emit_expr(init, var),
            emit_expr(step, "scope"),
        ),
        Expr::FoldDyn {
            count_var,
            init,
            step,
        } => format!(
            "{{ let mut acc = {}; let n = {var}[{count_var}] as usize; let mut taken = 0usize; for (idx, elem) in {var}.iter().enumerate() {{ if taken >= n {{ break; }} if idx == {count_var} {{ continue; }} let scope: Vec<f64> = std::iter::once(acc).chain(std::iter::once(*elem)).chain(std::iter::once(taken as f64)).chain({var}.iter().copied()).collect(); acc = {}; taken += 1; }} acc }}",
            emit_expr(init, var),
            emit_expr(step, "scope"),
        ),
        Expr::FoldN { count, init, step } => format!(
            "{{ let mut acc = {}; let n = ({}) as usize; for i in 0..n {{ let elem = {var}[i]; let scope: Vec<f64> = std::iter::once(acc).chain(std::iter::once(elem)).chain(std::iter::once(i as f64)).chain({var}.iter().copied()).collect(); acc = {}; }} acc }}",
            emit_expr(init, var),
            emit_expr(count, var),
            emit_expr(step, "scope"),
        ),
        Expr::Abs(a) => format!("({}).abs()", emit_expr(a, var)),
        Expr::Min(a, b) => format!("({}).min({})", emit_expr(a, var), emit_expr(b, var)),
        Expr::Max(a, b) => format!("({}).max({})", emit_expr(a, var), emit_expr(b, var)),
        Expr::Call { compartment, name, .. } => {
            format!("/* call {compartment}::{name} resolved by router */ 0.0")
        }
    }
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

/// Permanent held-out chamber (idea #6): pinned examples a method must pass
/// to be committed, in addition to the per-dataset held-out split. Rows are
/// stored as Belief facets (`inputs=>output`, Debug formatting) in
/// `chamber/arity{n}`; they are never routed to (not Procedure facets).
pub fn chamber_rows(image: &MindImage, arity: usize) -> Vec<Example> {
    let comp = format!("chamber/arity{arity}");
    let mut rows = Vec::new();
    if let Some(facets) = image.compartments.get(&comp) {
        for f in facets {
            if f.kind != FacetKind::Belief {
                continue;
            }
            let Some((ins, out)) = f.content.split_once("=>") else {
                continue;
            };
            let inputs: Option<Vec<f64>> = ins
                .split(',')
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().parse().ok())
                .collect();
            let (Some(inputs), Ok(output)) = (inputs, out.trim().parse()) else {
                continue;
            };
            rows.push(Example { inputs, output });
        }
    }
    rows
}

/// Pin rows into the chamber, grouped by arity. Non-finite rows are skipped.
/// Returns the number of rows added; appends one ledger record when > 0.
pub fn chamber_add(image: &mut MindImage, rows: &[Example]) -> usize {
    let mut added = 0usize;
    let base_id = image.ledger.len() as u64;
    for r in rows {
        if !r.output.is_finite() || r.inputs.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let ins = r
            .inputs
            .iter()
            .map(|v| format!("{v:?}"))
            .collect::<Vec<_>>()
            .join(",");
        image.add_facet(
            format!("chamber/arity{}", r.inputs.len()),
            Facet {
                id: base_id + added as u64 + 1,
                kind: FacetKind::Belief,
                name: format!("chamber/row{}", base_id + added as u64 + 1),
                content: format!("{ins}=>{:?}", r.output),
                verified: true,
            },
        );
        added += 1;
    }
    if added > 0 {
        image.append_ledger("chamber.add", format!("rows={added}"));
    }
    added
}

/// Pass rate of `expr` on its arity's chamber rows. An empty chamber passes
/// trivially (1.0), preserving pre-chamber behaviour.
pub fn chamber_pass_rate(image: &MindImage, expr: &Expr) -> f64 {
    let rows = chamber_rows(image, expr.arity());
    if rows.is_empty() {
        1.0
    } else {
        pass_rate(expr, &rows)
    }
}

/// Symbolic-neural hybrid verification (idea #13): a proposer (neural head,
/// retrieval, LLM — anything) emits candidate expressions; the symbolic
/// verifier accepts the first that fits `rows` exactly and passes the image
/// chamber at the held-out threshold. Proposals are data; unverifiable ones
/// never reach the image.
pub fn propose_and_verify(
    image: &MindImage,
    proposals: &[Expr],
    rows: &[Example],
) -> Option<Expr> {
    proposals
        .iter()
        .find(|e| {
            pass_rate(e, rows) == 1.0
                && chamber_pass_rate(image, e) >= DEFAULT_MIN_HELD_OUT
        })
        .cloned()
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
                // Permanent held-out chamber (idea #6): the method must also
                // pass the pinned rows. An empty chamber passes trivially.
                let chamber = chamber_pass_rate(image, &m.expr);
                if chamber < DEFAULT_MIN_HELD_OUT {
                    image.add_facet(
                        "quarantine".to_string(),
                        Facet {
                            id,
                            kind: FacetKind::Belief,
                            name: format!("{dataset}/rejected{i}"),
                            content: diagnosis_text(
                                Cause::HeldOutBelowThreshold,
                                m.support,
                                chamber,
                            ),
                            verified: false,
                        },
                    );
                    image.append_ledger(
                        "assimilate.chamber_reject",
                        format!(
                            "dataset={dataset} arity={} chamber={chamber:.2} method={}",
                            m.arity,
                            m.expr.to_text()
                        ),
                    );
                    quarantined += 1;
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
                        "dataset={dataset} arity={} support={} fit={:.2} held_out={:.2} chamber={chamber:.2} method={}",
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

    #[test]
    fn chamber_rows_round_trip_through_facets() {
        let mut img = MindImage::new("compact-mosaic", 1);
        let rows = vec![row(&[1.0, 2.0], 3.0), row(&[-0.5, 2.25], 1.75)];
        assert_eq!(chamber_add(&mut img, &rows), 2);
        assert_eq!(chamber_rows(&img, 2), rows);
        assert!(chamber_rows(&img, 1).is_empty());
        assert!(img.ledger.iter().any(|r| r.op == "chamber.add"));
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn chamber_pass_rate_defaults_to_one_without_rows() {
        let img = MindImage::new("compact-mosaic", 1);
        let e = Expr::parse("(add v0 v1)").unwrap();
        assert_eq!(chamber_pass_rate(&img, &e), 1.0);
    }

    fn committed_add() -> AdoptionOutcome {
        AdoptionOutcome::Committed(Method {
            expr: Expr::parse("(add v0 v1)").unwrap(),
            arity: 2,
            support: 20,
            fit_pass: 1.0,
            held_out_pass: 1.0,
        })
    }

    #[test]
    fn chamber_rejects_method_that_fails_pinned_rows() {
        let mut img = MindImage::new("compact-mosaic", 1);
        // Chamber pins subtraction; the induced addition must be rejected.
        chamber_add(
            &mut img,
            &[row(&[5.0, 3.0], 2.0), row(&[10.0, 4.0], 6.0)],
        );
        let (committed, quarantined) = adopt(&mut img, "ds", &[committed_add()]);
        assert_eq!((committed, quarantined), (0, 1));
        assert!(img
            .ledger
            .iter()
            .any(|r| r.op == "assimilate.chamber_reject"));
        let verified_procedures: usize = img
            .compartments
            .values()
            .flatten()
            .filter(|f| f.verified && f.kind == FacetKind::Procedure)
            .count();
        assert_eq!(verified_procedures, 0, "rejected method is not committed");
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn chamber_accepts_method_that_passes_pinned_rows() {
        let mut img = MindImage::new("compact-mosaic", 1);
        chamber_add(
            &mut img,
            &[row(&[5.0, 3.0], 8.0), row(&[10.0, 4.0], 14.0)],
        );
        let (committed, quarantined) = adopt(&mut img, "ds", &[committed_add()]);
        assert_eq!((committed, quarantined), (1, 0));
        assert!(img.compartments["methods/arity2"]
            .iter()
            .any(|f| f.verified && f.content == "(add v0 v1)"));
        assert_eq!(img.verify_ledger(), Ok(()));
    }

    #[test]
    fn transfer_lifts_previous_arity_method() {
        // Library knows x+y (arity 2); arity-3 rows are x+y+z.
        let library = vec![Expr::parse("(add v0 v1)").unwrap()];
        let rows: Vec<Example> = (0..12)
            .map(|i| {
                row(
                    &[i as f64, (i % 3) as f64, (i % 5) as f64],
                    (i + i % 3 + i % 5) as f64,
                )
            })
            .collect();
        let found = induce_with_transfer(&rows, 3, 7, &library).expect("transfer fit");
        assert_eq!(found.to_text(), "(add (add v0 v1) v2)");
    }

    #[test]
    fn transfer_falls_back_to_enumeration() {
        let library = vec![Expr::parse("(neg v0)").unwrap()];
        let rows: Vec<Example> = (0..12)
            .map(|i| row(&[i as f64, (i % 3) as f64], (i + i % 3) as f64))
            .collect();
        let found = induce_with_transfer(&rows, 2, 5, &library).expect("plain induction");
        assert_eq!(pass_rate(&found, &rows), 1.0);
    }

    #[test]
    fn transfer_candidates_skip_wrong_arity() {
        let library = vec![Expr::parse("(add v0 v1)").unwrap()];
        assert!(transfer_candidates(&library, 2).is_empty());
        assert_eq!(transfer_candidates(&library, 3).len(), 8);
        assert!(transfer_candidates(&library, 0).is_empty());
    }

    #[test]
    fn emit_rust_shows_induced_program_as_source() {
        let src = emit_rust(&Expr::parse("(add (mul v0 c2) c1)").unwrap());
        assert!(src.contains("pub fn induced(v: &[f64]) -> Option<f64>"), "{src}");
        assert!(src.contains("(v[0] * 2.0)"), "{src}");
        assert!(src.contains("+ 1.0"), "{src}");
        let guarded = emit_rust(&Expr::parse("(div v0 v1)").unwrap());
        assert!(guarded.contains("d == 0.0"), "zero guard emitted: {guarded}");
    }

    #[test]
    fn fold_sums_inputs_and_round_trips() {
        let e = Expr::parse("(fold 3 c0 (add v0 v1))").unwrap();
        assert_eq!(e.arity(), 3);
        assert_eq!(e.eval(&[1.0, 2.0, 3.0]), Some(6.0));
        assert_eq!(e.eval(&[1.0, 2.0]), None, "fold needs all counted inputs");
        assert_eq!(Expr::parse(&e.to_text()).unwrap(), e);
        assert!(emit_rust(&e).contains("for i in 0..3"), "{}", emit_rust(&e));
    }

    #[test]
    fn folddyn_runtime_count_and_dyn_eval() {
        let e = Expr::parse("(folddyn 3 c0 (add v0 v1))").unwrap();
        assert!(e.has_fold_dyn());
        assert_eq!(e.eval(&[1.0, 2.0, 3.0, 3.0]), Some(6.0));
        assert_eq!(e.eval(&[1.0, 2.0, 3.0, 2.0]), Some(3.0), "count from input");
        assert_eq!(e.eval(&[1.0, 2.0]), None, "count slot missing");
        assert_eq!(e.eval(&[1.0, 2.0, 3.0, 9.0]), None, "count exceeds inputs");
        assert_eq!(Expr::parse(&e.to_text()).unwrap(), e);
        assert!(emit_rust(&e).contains("as usize"), "{}", emit_rust(&e));
        assert!(!Expr::parse("(add v0 v1)").unwrap().has_fold_dyn());
    }

    #[test]
    fn foldn_expression_count_eval() {
        // count is an expression (v2), inputs feed v0/v1; sum v0+v1 repeated
        // v2 times starting from 0 -> count*(1+2).
        let e = Expr::parse("(foldn v2 c0 (add v0 v1))").unwrap();
        assert!(e.has_dynamic());
        assert!(!e.has_fold_dyn());
        assert_eq!(e.arity(), 3);
        assert_eq!(e.eval(&[1.0, 2.0, 3.0]), Some(6.0), "1+2+3");
        assert_eq!(e.eval(&[1.0, 2.0, 0.0]), Some(0.0), "zero count");
        assert_eq!(e.eval(&[1.0, 2.0, 4.0]), None, "count exceeds inputs");
        assert_eq!(e.eval(&[1.0, 2.0]), None, "count slot missing");
        assert_eq!(Expr::parse(&e.to_text()).unwrap(), e);
        assert!(
            emit_rust(&e).contains("for i in 0..n"),
            "{}",
            emit_rust(&e)
        );
        // Round trip through emitted rust is not run (no JIT); text is the
        // stored form.
        assert_eq!(e.to_text(), "(foldn v2 c0 (add v0 v1))");
    }

    #[test]
    fn index_reads_dynamic_input_slot() {
        let e = Expr::parse("(index v0)").unwrap();
        assert!(e.has_dynamic());
        assert_eq!(e.eval(&[2.0, 10.0, 20.0, 30.0]), Some(20.0));
        assert_eq!(e.eval(&[9.0, 10.0]), None, "index out of range");
        assert_eq!(Expr::parse(&e.to_text()).unwrap(), e);
        assert!(emit_rust(&e).contains("as usize"), "{}", emit_rust(&e));
    }

    #[test]
    fn propose_and_verify_picks_symbolically_sound_proposal() {
        let mut img = MindImage::new("compact-mosaic", 1);
        // Chamber pins subtraction; rows fit addition. The verifier must
        // reject the fitting-but-chamber-failing proposal.
        chamber_add(&mut img, &[row(&[5.0, 3.0], 2.0)]);
        let rows = vec![row(&[5.0, 3.0], 8.0), row(&[10.0, 4.0], 14.0)];
        let add = Expr::parse("(add v0 v1)").unwrap();
        let sub = Expr::parse("(sub v0 v1)").unwrap();
        assert_eq!(
            propose_and_verify(&img, std::slice::from_ref(&add), &rows),
            None
        );
        // With subtraction-fitting rows the sound proposal wins over add.
        let sub_rows = vec![row(&[5.0, 3.0], 2.0), row(&[10.0, 4.0], 6.0)];
        assert_eq!(
            propose_and_verify(&img, &[add, sub.clone()], &sub_rows),
            Some(sub)
        );
    }
}
