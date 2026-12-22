//! Retrieval ablation (RQ2): hierarchical method memory vs flat scan at equal
//! bytes. Both sides hold the same methods; only the lookup organization
//! differs. Evaluations per query are counted deterministically; timings are
//! measured interleaved and reported as medians.

use crate::assimilate::Expr;
use crate::image::{FacetKind, MindImage};
use std::collections::BTreeMap;
use std::time::Instant;

/// The same methods seen by both strategies.
#[derive(Debug, Clone, PartialEq)]
pub struct MethodSet {
    /// (arity, expr) in insertion order.
    pub methods: Vec<(usize, Expr)>,
}

impl MethodSet {
    pub fn from_image(image: &MindImage) -> Self {
        let mut methods = Vec::new();
        for facets in image.compartments.values() {
            for f in facets {
                if f.verified
                    && f.kind == FacetKind::Procedure
                    && let Ok(e) = Expr::parse(&f.content)
                {
                    methods.push((e.arity(), e));
                }
            }
        }
        MethodSet { methods }
    }

    /// Deterministic synthetic set for the ablation command.
    pub fn synthetic(n: usize) -> Self {
        Self::synthetic_with_arities(n, 4)
    }

    /// Same, with a configurable number of arity compartments.
    pub fn synthetic_with_arities(n: usize, arities: usize) -> Self {
        let arities = arities.max(1);
        let mut methods = Vec::new();
        for i in 0..n {
            let arity = 1 + i % arities;
            let mut e = Expr::Var(0);
            for v in 1..arity {
                e = Expr::Add(Box::new(e), Box::new(Expr::Var(v)));
            }
            e = Expr::Add(Box::new(e), Box::new(Expr::Const(i as f64)));
            methods.push((arity, e));
        }
        MethodSet { methods }
    }

    /// Approximate in-memory bytes of the shared method storage. Identical for
    /// every arm: the arms differ only in organization, never in stored methods.
    pub fn method_bytes(&self) -> usize {
        self.methods
            .iter()
            .map(|(_, e)| {
                std::mem::size_of::<usize>() + e.size() * std::mem::size_of::<Expr>()
            })
            .sum()
    }

    /// Arity index built once: the fair baseline for the hierarchy claim.
    /// Bytes are counted so the index cost is part of the comparison.
    pub fn arity_index(&self) -> BTreeMap<usize, Vec<&Expr>> {
        let mut index: BTreeMap<usize, Vec<&Expr>> = BTreeMap::new();
        for (arity, e) in &self.methods {
            index.entry(*arity).or_default().push(e);
        }
        index
    }

    /// Query the prebuilt arity index. Same information as the hierarchical
    /// arm; differs only in that the index is explicit and measured.
    pub fn query_indexed(
        index: &BTreeMap<usize, Vec<&Expr>>,
        inputs: &[f64],
    ) -> (Option<f64>, usize) {
        let mut evals = 0;
        if let Some(bucket) = index.get(&inputs.len()) {
            for e in bucket {
                evals += 1;
                if let Some(v) = e.eval(inputs) {
                    return (Some(v), evals);
                }
            }
        }
        (None, evals)
    }

    /// Flat scan: evaluate every method.
    pub fn query_flat(&self, inputs: &[f64]) -> (Option<f64>, usize) {
        let mut evals = 0;
        for (_, e) in &self.methods {
            evals += 1;
            if let Some(v) = e.eval(inputs) {
                return (Some(v), evals);
            }
        }
        (None, evals)
    }

    /// Hierarchical scan: only the arity compartment can match.
    pub fn query_hierarchical(&self, inputs: &[f64]) -> (Option<f64>, usize) {
        let mut evals = 0;
        for (arity, e) in self.methods.iter().filter(|(a, _)| *a == inputs.len()) {
            let _ = arity;
            evals += 1;
            if let Some(v) = e.eval(inputs) {
                return (Some(v), evals);
            }
        }
        (None, evals)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub methods: usize,
    pub queries: usize,
    pub method_bytes: usize,
    pub index_bytes: usize,
    pub flat_evals: usize,
    pub hierarchical_evals: usize,
    pub indexed_evals: usize,
    pub flat_median_ns: u128,
    pub hierarchical_median_ns: u128,
    pub indexed_median_ns: u128,
    pub agree: bool,
}

fn median(mut xs: Vec<u128>) -> u128 {
    xs.sort_unstable();
    xs.get(xs.len() / 2).copied().unwrap_or(0)
}

/// Interleaved A/B/C measurement so thermal drift hits each side equally.
pub fn compare(set: &MethodSet, queries: &[Vec<f64>], repeats: usize) -> Comparison {
    let index = set.arity_index();
    let index_bytes: usize = index
        .values()
        .map(|bucket| {
            std::mem::size_of::<usize>() + bucket.capacity() * std::mem::size_of::<usize>()
        })
        .sum::<usize>()
        + index.len() * std::mem::size_of::<usize>();
    let mut flat_times = Vec::new();
    let mut hier_times = Vec::new();
    let mut indexed_times = Vec::new();
    let (mut flat_evals, mut hier_evals, mut indexed_evals) = (0, 0, 0);
    let mut agree = true;
    for q in queries {
        for r in 0..repeats {
            if r % 2 == 0 {
                let t = Instant::now();
                let (a, n) = set.query_flat(q);
                flat_times.push(t.elapsed().as_nanos());
                flat_evals += n;
                let t = Instant::now();
                let (b, n) = set.query_hierarchical(q);
                hier_times.push(t.elapsed().as_nanos());
                hier_evals += n;
                let t = Instant::now();
                let (c, n) = MethodSet::query_indexed(&index, q);
                indexed_times.push(t.elapsed().as_nanos());
                indexed_evals += n;
                agree &= a == b && b == c;
            } else {
                let t = Instant::now();
                let (c, n) = MethodSet::query_indexed(&index, q);
                indexed_times.push(t.elapsed().as_nanos());
                indexed_evals += n;
                let t = Instant::now();
                let (b, n) = set.query_hierarchical(q);
                hier_times.push(t.elapsed().as_nanos());
                hier_evals += n;
                let t = Instant::now();
                let (a, n) = set.query_flat(q);
                flat_times.push(t.elapsed().as_nanos());
                flat_evals += n;
                agree &= a == b && b == c;
            }
        }
    }
    Comparison {
        methods: set.methods.len(),
        queries: queries.len(),
        method_bytes: set.method_bytes(),
        index_bytes,
        flat_evals,
        hierarchical_evals: hier_evals,
        indexed_evals,
        flat_median_ns: median(flat_times),
        hierarchical_median_ns: median(hier_times),
        indexed_median_ns: median(indexed_times),
        agree,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arity_index_matches_hierarchy_exactly() {
        let set = MethodSet::synthetic(40);
        let index = set.arity_index();
        for q in [
            vec![1.0],
            vec![1.0, 2.0],
            vec![1.0, 2.0, 3.0],
            vec![1.0, 2.0, 3.0, 4.0],
            vec![],
        ] {
            assert_eq!(
                MethodSet::query_indexed(&index, &q),
                set.query_hierarchical(&q),
                "query {q:?}"
            );
        }
        assert!(set.method_bytes() > 0);
    }

    #[test]
    fn both_strategies_agree() {
        let set = MethodSet::synthetic(40);
        for q in [
            vec![1.0],
            vec![1.0, 2.0],
            vec![1.0, 2.0, 3.0],
            vec![1.0, 2.0, 3.0, 4.0],
            vec![],
        ] {
            assert_eq!(
                set.query_flat(&q).0,
                set.query_hierarchical(&q).0,
                "query {q:?}"
            );
        }
    }

    #[test]
    fn hierarchy_evaluates_no_more_than_flat() {
        let set = MethodSet::synthetic(40);
        let queries: Vec<Vec<f64>> = (0..4)
            .map(|a| (0..=a).map(|i| i as f64 + 1.0).collect())
            .collect();
        let c = compare(&set, &queries, 3);
        assert!(c.agree);
        assert!(c.hierarchical_evals <= c.flat_evals);
        assert!(
            c.hierarchical_evals < c.flat_evals,
            "with mixed arities the hierarchy must touch fewer methods"
        );
    }

    #[test]
    fn image_methods_are_read_back_in_order() {
        use crate::image::Facet;
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity2",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "m".into(),
                content: "(add v0 v1)".into(),
                verified: true,
            },
        );
        let set = MethodSet::from_image(&img);
        assert_eq!(set.methods.len(), 1);
        assert_eq!(set.methods[0].0, 2);
    }
}
