//! Text assimilation v0 (M11): induce executable string-transform methods from
//! input/output pairs, verify on held-out rows, commit or quarantine. Same
//! discipline as numeric assimilation, different method language.

use crate::assimilate::{Cause, diagnosis_text};
use crate::image::{Facet, FacetKind, MindImage};

/// One primitive text operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextOp {
    Upper,
    Lower,
    Trim,
    Reverse,
    StripPrefix(String),
    StripSuffix(String),
    AddPrefix(String),
    AddSuffix(String),
    Replace(String, String),
    Take(usize),
    Drop(usize),
    Capitalize,
}

impl TextOp {
    pub fn apply(&self, s: &str) -> String {
        match self {
            TextOp::Upper => s.to_uppercase(),
            TextOp::Lower => s.to_lowercase(),
            TextOp::Trim => s.trim().to_string(),
            TextOp::Reverse => s.chars().rev().collect(),
            TextOp::StripPrefix(p) => s.strip_prefix(p.as_str()).unwrap_or(s).to_string(),
            TextOp::StripSuffix(p) => s.strip_suffix(p.as_str()).unwrap_or(s).to_string(),
            TextOp::AddPrefix(p) => format!("{p}{s}"),
            TextOp::AddSuffix(p) => format!("{s}{p}"),
            TextOp::Replace(a, b) => s.replacen(a.as_str(), b, 1),
            TextOp::Take(n) => s.chars().take(*n).collect(),
            TextOp::Drop(n) => s.chars().skip(*n).collect(),
            TextOp::Capitalize => {
                let mut c = s.chars();
                match c.next() {
                    None => String::new(),
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                }
            }
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            TextOp::Upper => "upper".into(),
            TextOp::Lower => "lower".into(),
            TextOp::Trim => "trim".into(),
            TextOp::Reverse => "reverse".into(),
            TextOp::StripPrefix(p) => format!("strip_prefix[{}]", escape_operand(p, false)),
            TextOp::StripSuffix(p) => format!("strip_suffix[{}]", escape_operand(p, false)),
            TextOp::AddPrefix(p) => format!("add_prefix[{}]", escape_operand(p, false)),
            TextOp::AddSuffix(p) => format!("add_suffix[{}]", escape_operand(p, false)),
            // '-' is escaped too: replace operands are separated by "->".
            TextOp::Replace(a, b) => format!(
                "replace[{}->{}]",
                escape_operand(a, true),
                escape_operand(b, true)
            ),
            TextOp::Take(n) => format!("take[{n}]"),
            TextOp::Drop(n) => format!("drop[{n}]"),
            TextOp::Capitalize => "capitalize".into(),
        }
    }
}

/// Escape the delimiters of the method text. `escape_dash` also escapes '-',
/// which only `replace[...]` needs because its operands are split on "->".
fn escape_operand(s: &str, escape_dash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '|' | '[' | ']') || (escape_dash && c == '-') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Inverse of `escape_operand`. A backslash before an unknown character is
/// kept, so text written by the old unescaped format still parses.
fn unescape_operand(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(n) if matches!(n, '\\' | '|' | '[' | ']' | '-') => out.push(n),
            Some(n) => {
                out.push('\\');
                out.push(n);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Split a program on unescaped " | ".
fn split_program(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == ' ' && text[i..].starts_with(" | ") {
            parts.push(&text[start..i]);
            iter.next(); // '|'
            iter.next(); // ' '
            start = i + 3;
        }
    }
    parts.push(&text[start..]);
    parts
}

/// Byte index of the first unescaped `pat`.
fn find_unescaped(text: &str, pat: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if text[i..].starts_with(pat) {
            return Some(i);
        }
    }
    None
}

/// A program: operations applied left to right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMethod(pub Vec<TextOp>);

impl TextMethod {
    pub fn apply(&self, s: &str) -> String {
        self.0.iter().fold(s.to_string(), |acc, op| op.apply(&acc))
    }

    pub fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|o| o.to_text())
            .collect::<Vec<_>>()
            .join(" | ")
    }

    pub fn parse(text: &str) -> Option<Self> {
        // Strip the tag and exactly one closing bracket: the operand itself may
        // end with ']', which to_text escapes.
        let inner = |p: &str, tag: &str| -> Option<String> {
            Some(unescape_operand(p.strip_prefix(tag)?.strip_suffix(']')?))
        };
        let mut ops = Vec::new();
        for part in split_program(text) {
            let op = match part {
                "upper" => TextOp::Upper,
                "lower" => TextOp::Lower,
                "trim" => TextOp::Trim,
                "reverse" => TextOp::Reverse,
                p if p.starts_with("strip_prefix[") => {
                    TextOp::StripPrefix(inner(p, "strip_prefix[")?)
                }
                p if p.starts_with("strip_suffix[") => {
                    TextOp::StripSuffix(inner(p, "strip_suffix[")?)
                }
                p if p.starts_with("add_prefix[") => TextOp::AddPrefix(inner(p, "add_prefix[")?),
                p if p.starts_with("add_suffix[") => TextOp::AddSuffix(inner(p, "add_suffix[")?),
                p if p.starts_with("replace[") => {
                    let inner = p.strip_prefix("replace[")?.strip_suffix(']')?;
                    let i = find_unescaped(inner, "->")?;
                    let (a, b) = (&inner[..i], &inner[i + 2..]);
                    TextOp::Replace(unescape_operand(a), unescape_operand(b))
                }
                p if p.starts_with("take[") => {
                    let n: usize = p[5..p.len() - 1].parse().ok()?;
                    TextOp::Take(n)
                }
                p if p.starts_with("drop[") => {
                    let n: usize = p[5..p.len() - 1].parse().ok()?;
                    TextOp::Drop(n)
                }
                "capitalize" => TextOp::Capitalize,
                _ => return None,
            };
            ops.push(op);
        }
        Some(TextMethod(ops))
    }
}

fn common_prefix(xs: &[String]) -> String {
    let mut it = xs.iter();
    let Some(first) = it.next() else {
        return String::new();
    };
    let mut p = first.clone();
    for x in it {
        while !x.starts_with(&p) {
            p.pop();
            if p.is_empty() {
                return p;
            }
        }
    }
    p
}

fn common_suffix(xs: &[String]) -> String {
    let mut it = xs.iter();
    let Some(first) = it.next() else {
        return String::new();
    };
    let mut p: String = first.chars().rev().collect();
    for x in it {
        let r: String = x.chars().rev().collect();
        while !r.starts_with(&p) {
            p.pop();
            if p.is_empty() {
                return p;
            }
        }
    }
    p.chars().rev().collect()
}

/// One (input, output) pair for text assimilation.
pub type TextRow = (String, String);
/// Fit and held-out halves of a split.
pub type TextSplit = (Vec<TextRow>, Vec<TextRow>);

/// Candidate primitives suggested by the data (bounded).
pub fn candidate_ops(rows: &[TextRow]) -> Vec<TextOp> {
    let ins: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    let outs: Vec<String> = rows.iter().map(|r| r.1.clone()).collect();
    let mut ops = vec![TextOp::Upper, TextOp::Lower, TextOp::Trim, TextOp::Reverse];
    let pin = common_prefix(&ins);
    if !pin.is_empty() {
        ops.push(TextOp::StripPrefix(pin.clone()));
    }
    let sin = common_suffix(&ins);
    if !sin.is_empty() {
        ops.push(TextOp::StripSuffix(sin));
    }
    let pout = common_prefix(&outs);
    if !pout.is_empty() {
        ops.push(TextOp::AddPrefix(pout.clone()));
    }
    let sout = common_suffix(&outs);
    if !sout.is_empty() {
        ops.push(TextOp::AddSuffix(sout));
    }
    if !pin.is_empty() && !pout.is_empty() {
        ops.push(TextOp::Replace(pin, pout));
    }
    // take[n] / drop[n]: consistent length changes across all rows.
    let take_ns: Vec<usize> = rows
        .iter()
        .filter(|(i, o)| i.len() >= o.len() && i.starts_with(o.as_str()))
        .map(|(_, o)| o.len())
        .collect();
    if take_ns.len() == rows.len() && !take_ns.is_empty() {
        ops.push(TextOp::Take(take_ns[0]));
    }
    let drop_ns: Vec<usize> = rows
        .iter()
        .filter(|(i, o)| i.len() >= o.len() && i.ends_with(o.as_str()))
        .map(|(i, o)| i.len() - o.len())
        .collect();
    if drop_ns.len() == rows.len() && !drop_ns.is_empty() {
        ops.push(TextOp::Drop(drop_ns[0]));
    }
    // capitalize: any input starts lowercase, output starts uppercase.
    if rows.iter().any(|(i, o)| {
        i.chars().next().is_some_and(|c| c.is_lowercase())
            && o.chars().next().is_some_and(|c| c.is_uppercase())
    }) {
        ops.push(TextOp::Capitalize);
    }
    ops
}

/// Enumerate programs shortest-first (MDL); return the first that fits all rows.
pub fn induce_text(rows: &[TextRow], max_ops: usize) -> Option<TextMethod> {
    if rows.is_empty() {
        return None;
    }
    let ops = candidate_ops(rows);
    let mut frontier = vec![TextMethod(Vec::new())];
    for _ in 0..max_ops {
        let mut next = Vec::new();
        for prog in &frontier {
            for op in &ops {
                let mut p = prog.clone();
                p.0.push(op.clone());
                if rows.iter().all(|(i, o)| p.apply(i) == *o) {
                    return Some(p);
                }
                next.push(p);
            }
        }
        // Dedupe by behaviour on the first row: equivalent programs are one.
        let mut seen = std::collections::BTreeSet::new();
        next.retain(|p| seen.insert(p.apply(&rows[0].0)));
        frontier = next;
    }
    None
}

/// The same input with different outputs: no method can fit it.
fn text_is_noisy(rows: &[TextRow]) -> bool {
    let mut seen: std::collections::BTreeMap<&str, &str> = Default::default();
    for (input, output) in rows {
        match seen.get(input.as_str()) {
            Some(previous) if *previous != output => return true,
            Some(_) => {}
            None => {
                seen.insert(input, output);
            }
        }
    }
    false
}

/// Seeded 70/30 split. Seed 0 is the historical interleaved split; other
/// seeds shuffle deterministically (SplitMix64) and cut 70/30.
pub fn split_text_seeded(rows: &[TextRow], seed: u64) -> TextSplit {
    if seed == 0 {
        return split_text(rows);
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let mut state = seed;
    for i in (1..order.len()).rev() {
        let j = (crate::assimilate::splitmix(&mut state) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    let cut = order.len() * 7 / 10;
    (
        order[..cut].iter().map(|&i| rows[i].clone()).collect(),
        order[cut..].iter().map(|&i| rows[i].clone()).collect(),
    )
}

/// Deterministic 70/30 split.
pub fn split_text(rows: &[TextRow]) -> TextSplit {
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

/// Result of the text method-extraction vs raw-chunk ablation.
#[derive(Debug, Clone, PartialEq)]
pub struct TextChunkComparison {
    /// The induced method, in its stored text form.
    pub method_text: Option<String>,
    /// Bytes of that stored form.
    pub method_bytes: usize,
    /// Held-out accuracy of the method.
    pub method_held_out: f64,
    /// Best raw-row prefix within the method's bytes: (rows, bytes, accuracy).
    /// None when no method was induced, so there is nothing to compare.
    pub best_chunk: Option<(usize, usize, f64)>,
    pub fit_rows: usize,
    pub held_rows: usize,
}

/// Raw row cost: input, a separator, output.
fn row_bytes(input: &str, output: &str) -> usize {
    input.len() + 1 + output.len()
}

/// Levenshtein distance over chars, two rows.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Method extraction vs raw chunks at equal bytes for text rows.
///
/// The chunk arm stores raw (input, output) pairs and answers by exact input
/// match, then nearest neighbour by edit distance. Its accuracy is measured for
/// every prefix of the fit rows; the reported baseline is the best prefix whose
/// bytes do not exceed the method's stored text form.
pub fn compare_text_method_vs_chunks(rows: &[TextRow], max_ops: usize) -> TextChunkComparison {
    compare_text_method_vs_chunks_seeded(rows, max_ops, 0)
}

/// The same comparison on a seeded split.
pub fn compare_text_method_vs_chunks_seeded(
    rows: &[TextRow],
    max_ops: usize,
    seed: u64,
) -> TextChunkComparison {
    let (fit, held) = split_text_seeded(rows, seed);
    let method = induce_text(&fit, max_ops);
    let method_text = method.as_ref().map(TextMethod::to_text);
    let method_bytes = method_text.as_ref().map(String::len).unwrap_or(0);
    let method_held_out = match &method {
        Some(m) if !held.is_empty() => {
            held.iter().filter(|(i, o)| m.apply(i) == *o).count() as f64 / held.len() as f64
        }
        Some(_) => 1.0,
        None => 0.0,
    };
    let mut best_chunk: Option<(usize, usize, f64)> = None;
    if method.is_some() {
        let mut bytes = 0usize;
        for k in 0..=fit.len() {
            if k > 0 {
                bytes += row_bytes(&fit[k - 1].0, &fit[k - 1].1);
            }
            if bytes > method_bytes {
                break;
            }
            let stored = &fit[..k];
            let accuracy = if held.is_empty() {
                0.0
            } else {
                let hits = held
                    .iter()
                    .filter(|(input, output)| {
                        let predicted = stored
                            .iter()
                            .find(|(stored_input, _)| stored_input == input)
                            .map(|(_, stored_output)| stored_output.clone())
                            .or_else(|| {
                                stored
                                    .iter()
                                    .min_by_key(|(stored_input, _)| {
                                        edit_distance(stored_input, input)
                                    })
                                    .map(|(_, stored_output)| stored_output.clone())
                            });
                        predicted.as_deref() == Some(output.as_str())
                    })
                    .count();
                hits as f64 / held.len() as f64
            };
            if best_chunk
                .map(|(_, _, best)| accuracy >= best)
                .unwrap_or(true)
            {
                best_chunk = Some((k, bytes, accuracy));
            }
        }
    }
    TextChunkComparison {
        method_text,
        method_bytes,
        method_held_out,
        best_chunk,
        fit_rows: fit.len(),
        held_rows: held.len(),
    }
}

/// Induce on the fit split, verify on held-out, and write a Skill facet plus a
/// Ledger record. Returns (committed, held-out pass rate).
pub fn assimilate_text(
    image: &mut MindImage,
    dataset: &str,
    rows: &[TextRow],
    max_ops: usize,
) -> (bool, f64) {
    let (committed, pass, _) = assimilate_text_diagnosed(image, dataset, rows, max_ops);
    (committed, pass)
}

/// Same as [`assimilate_text`], and returns the cause when it was not adopted.
pub fn assimilate_text_diagnosed(
    image: &mut MindImage,
    dataset: &str,
    rows: &[TextRow],
    max_ops: usize,
) -> (bool, f64, Option<Cause>) {
    let (fit, held) = split_text(rows);
    let Some(method) = induce_text(&fit, max_ops) else {
        // Nothing was learned: the ledger records the miss; the image stores no noise.
        let cause = if text_is_noisy(rows) {
            Cause::Noisy
        } else {
            Cause::Unrepresentable
        };
        image.append_ledger(
            "assimilate.no_method",
            format!("dataset={dataset} text cause={}", cause.name()),
        );
        return (false, 0.0, Some(cause));
    };
    let pass = if held.is_empty() {
        1.0
    } else {
        held.iter().filter(|(i, o)| method.apply(i) == *o).count() as f64 / held.len() as f64
    };
    if pass >= 0.9 {
        let id = image.ledger.len() as u64 + 1;
        image.add_facet(
            "methods/text",
            Facet {
                id,
                kind: FacetKind::Skill,
                name: format!("{dataset}/text{id}"),
                content: method.to_text(),
                verified: true,
            },
        );
        image.append_ledger(
            "assimilate.commit",
            format!(
                "dataset={dataset} kind=text held_out={pass:.2} method={}",
                method.to_text()
            ),
        );
        (true, pass, None)
    } else {
        let cause = if text_is_noisy(rows) {
            Cause::Noisy
        } else {
            Cause::HeldOutBelowThreshold
        };
        let id = image.ledger.len() as u64 + 1;
        image.add_facet(
            "quarantine",
            Facet {
                id,
                kind: FacetKind::Skill,
                name: format!("{dataset}/text{id}"),
                content: format!(
                    "{}\nmethod {}",
                    diagnosis_text(cause, rows.len(), pass),
                    method.to_text()
                ),
                verified: false,
            },
        );
        image.append_ledger(
            "assimilate.quarantine",
            format!(
                "dataset={dataset} kind=text held_out={pass:.2} cause={}",
                cause.name()
            ),
        );
        (false, pass, Some(cause))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn induces_case_change() {
        let r = rows(&[("hello", "HELLO"), ("world", "WORLD"), ("rust", "RUST")]);
        assert_eq!(induce_text(&r, 2).unwrap().to_text(), "upper");
    }

    #[test]
    fn induces_strip_and_append() {
        let r = rows(&[("id-123", "123!"), ("id-456", "456!"), ("id-789", "789!")]);
        let m = induce_text(&r, 3).unwrap();
        assert_eq!(m.apply("id-000"), "000!");
    }

    #[test]
    fn method_text_roundtrips() {
        let m = TextMethod(vec![
            TextOp::StripPrefix("x-".into()),
            TextOp::Upper,
            TextOp::AddSuffix("!".into()),
        ]);
        assert_eq!(TextMethod::parse(&m.to_text()).unwrap(), m);
        assert!(TextMethod::parse("bogus").is_none());
    }

    #[test]
    fn operands_with_closing_brackets_roundtrip() {
        for op in [
            TextOp::AddSuffix("]".into()),
            TextOp::StripPrefix("]x".into()),
            TextOp::Replace("a".into(), "]".into()),
        ] {
            let m = TextMethod(vec![op]);
            let parsed = TextMethod::parse(&m.to_text()).expect("method text must parse");
            assert_eq!(parsed, m, "{}", m.to_text());
            assert_eq!(parsed.apply("x"), m.apply("x"));
        }
    }

    #[test]
    fn operands_with_delimiters_roundtrip() {
        // Regression: " | " separates ops and "->" separates replace operands,
        // so operands containing them must be escaped.
        for op in [
            TextOp::Replace("x->y".into(), "z".into()),
            TextOp::Replace("a-b".into(), "c-d".into()),
            TextOp::AddSuffix(" | x".into()),
            TextOp::StripPrefix("a|b".into()),
        ] {
            let m = TextMethod(vec![op]);
            let text = m.to_text();
            let parsed = TextMethod::parse(&text).unwrap_or_else(|| panic!("parse {text}"));
            assert_eq!(parsed, m, "{text}");
            assert_eq!(parsed.apply("x"), m.apply("x"), "{text}");
        }
    }

    #[test]
    fn commits_verified_and_quarantines_unfit() {
        let mut img = MindImage::new("compact-mosaic", 1);
        let r = rows(&[
            ("hello", "HELLO"),
            ("world", "WORLD"),
            ("rust", "RUST"),
            ("code", "CODE"),
        ]);
        let (ok, pass) = assimilate_text(&mut img, "case", &r, 2);
        assert!(ok);
        assert_eq!(pass, 1.0);
        assert_eq!(img.verify_ledger(), Ok(()));

        let mut img2 = MindImage::new("compact-mosaic", 1);
        let nonsense = rows(&[("a", "zzz"), ("b", "qqq"), ("c", "vvv"), ("d", "www")]);
        let (ok2, _) = assimilate_text(&mut img2, "noise", &nonsense, 1);
        assert!(!ok2);
        assert!(
            !img2.compartments.contains_key("quarantine"),
            "nothing learned must not become a facet"
        );
        assert_eq!(img2.ledger.len(), 1, "the miss is recorded in the ledger");
    }

    #[test]
    fn split_is_deterministic() {
        let r = rows(&[
            ("a", "b"),
            ("c", "d"),
            ("e", "f"),
            ("g", "h"),
            ("i", "j"),
            ("k", "l"),
            ("m", "n"),
            ("o", "p"),
            ("q", "r"),
            ("s", "t"),
        ]);
        let (f1, h1) = split_text(&r);
        let (f2, h2) = split_text(&r);
        assert_eq!((f1, h1.clone()), (f2, h2));
        assert_eq!(h1.len(), 3, "indices 7, 8, 9 are held out");
    }
}

#[cfg(test)]
mod chunk_tests {
    use super::*;

    fn rows(pairs: &[(&str, &str)]) -> Vec<TextRow> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn method_generalizes_where_raw_rows_at_equal_bytes_do_not() {
        let data = rows(&[
            ("item-1", "1!"),
            ("item-2", "2!"),
            ("item-3", "3!"),
            ("item-4", "4!"),
            ("item-5", "5!"),
            ("item-6", "6!"),
            ("item-7", "7!"),
            ("item-8", "8!"),
            ("item-9", "9!"),
            ("item-10", "10!"),
        ]);
        let c = compare_text_method_vs_chunks(&data, 3);
        assert!(c.method_text.is_some());
        assert_eq!(c.method_held_out, 1.0, "the pipeline generalizes");
        assert!(c.method_bytes > 0);
        let (_, bytes, accuracy) = c.best_chunk.expect("chunk arm ran");
        assert!(bytes <= c.method_bytes, "equal-or-fewer bytes");
        assert!(
            accuracy < 1.0,
            "raw rows at equal bytes cannot reach 1.0: {accuracy}"
        );
    }

    #[test]
    fn no_method_means_no_comparison() {
        let data = rows(&[("a", "zzz"), ("b", "qqq"), ("c", "vvv"), ("d", "www")]);
        let c = compare_text_method_vs_chunks(&data, 1);
        assert_eq!(c.method_text, None);
        assert_eq!(c.method_bytes, 0);
        assert_eq!(c.method_held_out, 0.0);
        assert_eq!(c.best_chunk, None);
    }

    #[test]
    fn seeded_text_splits_are_deterministic_and_disjoint() {
        let data = rows(&[
            ("a", "A"),
            ("b", "B"),
            ("c", "C"),
            ("d", "D"),
            ("e", "E"),
            ("f", "F"),
            ("g", "G"),
            ("h", "H"),
            ("i", "I"),
            ("j", "J"),
        ]);
        let a = split_text_seeded(&data, 7);
        assert_eq!(a, split_text_seeded(&data, 7));
        assert_eq!((a.0.len(), a.1.len()), (7, 3));
        assert_ne!(a, split_text_seeded(&data, 8));
        assert_eq!(split_text_seeded(&data, 0), split_text(&data));
        let mut all: Vec<TextRow> = a.0.into_iter().chain(a.1).collect();
        all.sort();
        let mut expected = data.clone();
        expected.sort();
        assert_eq!(all, expected, "the split only permutes rows");
    }

    #[test]
    fn text_quarantine_records_the_cause() {
        let mut image = MindImage::new("compact-mosaic", 1);
        let nonsense = rows(&[("a", "zzz"), ("b", "qqq"), ("c", "vvv"), ("d", "www")]);
        let (ok, _, cause) = assimilate_text_diagnosed(&mut image, "noise", &nonsense, 1);
        assert!(!ok);
        assert_eq!(cause, Some(Cause::Unrepresentable));

        // The fit rows teach strip_prefix[x-]; the held-out rows break it.
        let mut mixed: Vec<TextRow> = (0..7)
            .map(|_| ("x-a".to_string(), "a".to_string()))
            .collect();
        mixed.extend((0..3).map(|_| ("x-b".to_string(), "zzz".to_string())));
        let mut image = MindImage::new("compact-mosaic", 1);
        let (ok, pass, cause) = assimilate_text_diagnosed(&mut image, "mixed", &mixed, 1);
        assert!(!ok, "held-out pass {pass}");
        assert_eq!(cause, Some(Cause::HeldOutBelowThreshold));
        let facet = &image.compartments["quarantine"][0];
        assert!(facet.content.starts_with("diagnosis v1"));
        assert!(facet.content.contains("cause held-out-below-threshold"));
    }

    #[test]
    fn row_cost_counts_both_strings_and_the_separator() {
        assert_eq!(row_bytes("abc", "de"), 6);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("same", "same"), 0);
    }
}
