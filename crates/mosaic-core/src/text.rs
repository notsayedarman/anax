//! Text assimilation v0 (M11): induce executable string-transform methods from
//! input/output pairs, verify on held-out rows, commit or quarantine. Same
//! discipline as numeric assimilation, different method language.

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
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            TextOp::Upper => "upper".into(),
            TextOp::Lower => "lower".into(),
            TextOp::Trim => "trim".into(),
            TextOp::Reverse => "reverse".into(),
            TextOp::StripPrefix(p) => format!("strip_prefix[{p}]"),
            TextOp::StripSuffix(p) => format!("strip_suffix[{p}]"),
            TextOp::AddPrefix(p) => format!("add_prefix[{p}]"),
            TextOp::AddSuffix(p) => format!("add_suffix[{p}]"),
            TextOp::Replace(a, b) => format!("replace[{a}->{b}]"),
        }
    }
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
        // Strip the tag and exactly one closing bracket: the operand itself may end with ']'.
        let inner = |p: &str, tag: &str| -> Option<String> {
            p.strip_prefix(tag)?.strip_suffix(']').map(str::to_string)
        };
        let mut ops = Vec::new();
        for part in text.split(" | ") {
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
                    let (a, b) = inner.split_once("->")?;
                    TextOp::Replace(a.into(), b.into())
                }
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

/// Candidate primitives suggested by the data (bounded).
pub fn candidate_ops(rows: &[(String, String)]) -> Vec<TextOp> {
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
    ops
}

/// Enumerate programs shortest-first (MDL); return the first that fits all rows.
pub fn induce_text(rows: &[(String, String)], max_ops: usize) -> Option<TextMethod> {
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

/// Deterministic 70/30 split.
pub fn split_text(rows: &[(String, String)]) -> (Vec<(String, String)>, Vec<(String, String)>) {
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

/// Induce on the fit split, verify on held-out, and write a Skill facet plus a
/// Ledger record. Returns (committed, held-out pass rate).
pub fn assimilate_text(
    image: &mut MindImage,
    dataset: &str,
    rows: &[(String, String)],
    max_ops: usize,
) -> (bool, f64) {
    let (fit, held) = split_text(rows);
    let Some(method) = induce_text(&fit, max_ops) else {
        // Nothing was learned: the ledger records the miss; the image stores no noise.
        image.append_ledger("assimilate.no_method", format!("dataset={dataset} text reason=no method"));
        return (false, 0.0);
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
        (true, pass)
    } else {
        let id = image.ledger.len() as u64 + 1;
        image.add_facet(
            "quarantine",
            Facet {
                id,
                kind: FacetKind::Skill,
                name: format!("{dataset}/text{id}"),
                content: method.to_text(),
                verified: false,
            },
        );
        image.append_ledger(
            "assimilate.quarantine",
            format!("dataset={dataset} kind=text held_out={pass:.2}"),
        );
        (false, pass)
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
        assert_eq!(TextMethod::parse("bogus").is_none(), true);
    }

    #[test]
    fn operands_with_closing_brackets_roundtrip() {
        for op in [
            TextOp::AddSuffix("]".into()),
            TextOp::StripPrefix("]x".into()),
            TextOp::Replace("a".into(), "]".into()),
        ] {
            let m = TextMethod(vec![op]);
            let parsed = TextMethod::parse(&m.to_text()).expect(&m.to_text());
            assert_eq!(parsed, m, "{}", m.to_text());
            assert_eq!(parsed.apply("x"), m.apply("x"));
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
        assert!(!img2.compartments.contains_key("quarantine"), "nothing learned must not become a facet");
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
