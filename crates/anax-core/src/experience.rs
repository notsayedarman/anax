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

fn retire(image: &mut MindImage, method_text: &str) {
    for facets in image.compartments.values_mut() {
        for f in facets {
            if f.kind == FacetKind::Procedure && f.content == method_text {
                f.verified = false;
            }
        }
    }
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
    let mut reports = Vec::new();
    for (arity, rows) in by_arity {
        let (fit, held) = assimilate::split(&rows);
        let old = current_method(image, arity);
        let before = old
            .as_ref()
            .and_then(|(_, text)| Expr::parse(text).ok())
            .map(|e| assimilate::pass_rate(&e, &held))
            .unwrap_or(0.0);
        let new_expr = assimilate::induce(&fit, arity, max_nodes)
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
            if let Some((_, old_text)) = &old {
                retire(image, old_text);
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
}
