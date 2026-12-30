//! Deterministic method routing and its reload fingerprint (GOAL.md 6.2, M2).
//!
//! Routing is a pure function of the image: compartment order is stable, facet
//! order is stable, so the same image routes to the same method with the same
//! value. The fingerprint makes "identical routing after reload" checkable.

use crate::assimilate::Expr;
use crate::image::{FacetKind, MindImage};

/// The method chosen for one query.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub compartment: String,
    pub method: String,
    pub value: f64,
}

/// Methods parsed once, reusable across queries. `route` rebuilds this per
/// call, so prefer it when routing many inputs against one image.
#[derive(Debug, Default)]
pub struct Router {
    methods: Vec<(String, String, Expr)>,
    /// arity -> indices into `methods`, in insertion order.
    by_arity: std::collections::BTreeMap<usize, Vec<usize>>,
    /// Indices of runtime-count (FoldDyn) methods, tried for any input
    /// length after the exact-arity candidates.
    dyn_indices: Vec<usize>,
}

impl Router {
    pub fn from_image(image: &MindImage) -> Self {
        let mut methods = Vec::new();
        let mut by_arity: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        let mut dyn_indices = Vec::new();
        for (comp, facets) in &image.compartments {
            for f in facets {
                if f.verified
                    && f.kind == FacetKind::Procedure
                    && let Ok(e) = Expr::parse(&f.content)
                {
                    if e.has_dynamic() {
                        dyn_indices.push(methods.len());
                    }
                    by_arity.entry(e.arity()).or_default().push(methods.len());
                    methods.push((comp.clone(), f.name.clone(), e));
                }
            }
        }
        Router {
            methods,
            by_arity,
            dyn_indices,
        }
    }

    /// First parsed method of the query's arity, in stable image order, that
    /// applies. Filtering by arity is behaviour-preserving: `Expr::eval`
    /// refuses inputs whose length differs from the method's arity. A `Call`
    /// meta-method invokes another verified method with the same inputs.
    /// Runtime-count (FoldDyn) methods are additionally tried for every
    /// input length after the exact-arity candidates, in image order.
    pub fn route(&self, inputs: &[f64]) -> Option<Route> {
        let mut tried: Vec<usize> = Vec::new();
        if let Some(candidates) = self.by_arity.get(&inputs.len()) {
            for &i in candidates {
                tried.push(i);
                if let Some(route) = self.try_method(i, inputs) {
                    return Some(route);
                }
            }
        }
        for &i in &self.dyn_indices {
            if tried.contains(&i) {
                continue;
            }
            if let Some(route) = self.try_method(i, inputs) {
                return Some(route);
            }
        }
        None
    }

    fn try_method(&self, i: usize, inputs: &[f64]) -> Option<Route> {
        let (comp, name, e) = &self.methods[i];
        let value = match e {
            Expr::Call {
                compartment, name: callee, ..
            } => self.eval_call(compartment, callee, inputs, 8),
            _ => e.eval(inputs),
        }?;
        Some(Route {
            compartment: comp.clone(),
            method: name.clone(),
            value,
        })
    }

    /// Resolve a `Call` meta-method: find the verified method named `callee`
    /// in `compartment` and evaluate it with `inputs`. Depth-limited (8) to
    /// prevent infinite recursion through mutually-calling methods.
    fn eval_call(
        &self,
        compartment: &str,
        callee: &str,
        inputs: &[f64],
        depth: u8,
    ) -> Option<f64> {
        if depth == 0 {
            return None;
        }
        let target = self
            .methods
            .iter()
            .find(|(c, n, _)| c == compartment && n == callee)?;
        match &target.2 {
            Expr::Call { compartment, name: callee, .. } => {
                self.eval_call(compartment, callee, inputs, depth - 1)
            }
            e => e.eval(inputs),
        }
    }
}

/// First verified procedure facet, in stable image order, that applies.
pub fn route(image: &MindImage, inputs: &[f64]) -> Option<Route> {
    Router::from_image(image).route(inputs)
}

/// Multi-agent debate (idea #16), in-process form: route the same inputs
/// through several images (one method set per agent) and return the value
/// holding a strict majority of all agents, with its vote count. Ties,
/// no-majority, and empty input return `None`. Multi-daemon transport is
/// client-side: each daemon already answers `POST /api/ask` over its own
/// Unix socket, and a client can collect the same votes from N daemons.
pub fn debate_answer(images: &[&MindImage], inputs: &[f64]) -> Option<(f64, usize)> {
    let needed = images.len() / 2 + 1;
    let values: Vec<f64> = images
        .iter()
        .filter_map(|img| route(img, inputs).map(|r| r.value))
        .collect();
    majority_value(&values, needed)
}

/// Majority vote over already-collected agent answers (idea #16 transport
/// form): `values` holds one entry per agent (`None` = abstained/errored,
/// still counted in `total_agents` for the strict-majority threshold).
pub fn debate_values(values: &[Option<f64>], total_agents: usize) -> Option<(f64, usize)> {
    let needed = total_agents / 2 + 1;
    let answered: Vec<f64> = values.iter().flatten().copied().collect();
    majority_value(&answered, needed)
}

fn majority_value(values: &[f64], needed: usize) -> Option<(f64, usize)> {
    let mut votes: Vec<(u64, f64, usize)> = Vec::new();
    for &value in values {
        let bits = value.to_bits();
        match votes.iter_mut().find(|(b, _, _)| *b == bits) {
            Some((_, _, n)) => *n += 1,
            None => votes.push((bits, value, 1)),
        }
    }
    votes
        .into_iter()
        .find(|(_, _, n)| *n >= needed)
        .map(|(_, value, n)| (value, n))
}

/// Stable string per probe: compartment, method and exact value bits.
pub fn routing_fingerprint(image: &MindImage, probes: &[Vec<f64>]) -> Vec<String> {
    let router = Router::from_image(image);
    probes
        .iter()
        .map(|p| match router.route(p) {
            Some(r) => format!("{}|{}|{:016x}", r.compartment, r.method, r.value.to_bits()),
            None => "none".into(),
        })
        .collect()
}

/// Fixed probes covering arities 1 to 4.
pub fn default_probes() -> Vec<Vec<f64>> {
    (1..=4)
        .map(|a| (0..a).map(|i| i as f64 + 1.0).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Facet;

    fn image() -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "double".into(),
                content: "(mul v0 c2)".into(),
                verified: true,
            },
        );
        img.add_facet(
            "methods/arity2",
            Facet {
                id: 2,
                kind: FacetKind::Procedure,
                name: "sum".into(),
                content: "(add v0 v1)".into(),
                verified: true,
            },
        );
        img
    }

    #[test]
    fn routes_by_arity() {
        assert_eq!(route(&image(), &[3.0]).unwrap().value, 6.0);
        assert_eq!(route(&image(), &[3.0, 4.0]).unwrap().value, 7.0);
        assert_eq!(route(&image(), &[3.0, 4.0]).unwrap().method, "sum");
        assert_eq!(route(&image(), &[3.0, 4.0, 5.0]), None);
    }

    #[test]
    fn unverified_methods_are_never_routed_to() {
        let mut img = image();
        img.compartments.get_mut("methods/arity1").unwrap()[0].verified = false;
        assert_eq!(route(&img, &[3.0]), None);
    }

    #[test]
    fn reload_fingerprint_is_identical() {
        let img = image();
        let reloaded = MindImage::decode(&img.encode().unwrap()).unwrap();
        assert_eq!(
            routing_fingerprint(&img, &default_probes()),
            routing_fingerprint(&reloaded, &default_probes())
        );
        assert_eq!(routing_fingerprint(&img, &default_probes()).len(), 4);
    }

    #[test]
    fn router_reuses_parsed_methods_with_identical_results() {
        let img = image();
        let router = Router::from_image(&img);
        for p in default_probes() {
            assert_eq!(router.route(&p), route(&img, &p));
        }
        assert_eq!(router.route(&[3.0, 4.0]).unwrap().method, "sum");
    }

    #[test]
    fn fingerprint_is_stable_across_calls() {
        let img = image();
        assert_eq!(
            routing_fingerprint(&img, &default_probes()),
            routing_fingerprint(&img, &default_probes())
        );
    }

    #[test]
    fn arity_index_covers_every_method_once() {
        let router = Router::from_image(&image());
        let total: usize = router.by_arity.values().map(Vec::len).sum();
        assert_eq!(total, router.methods.len());
        assert_eq!(router.by_arity.len(), 2, "arities 1 and 2 are present");
        for indices in router.by_arity.values() {
            assert!(indices.windows(2).all(|w| w[0] < w[1]), "stable order");
        }
    }

    fn delegating_image() -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        // `via-base` comes first, so routing reaches it before `base`.
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "via-base".into(),
                content: "(call 1 methods/arity1 base)".into(),
                verified: true,
            },
        );
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 2,
                kind: FacetKind::Procedure,
                name: "broken".into(),
                content: "(div v0 c0)".into(),
                verified: true,
            },
        );
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 3,
                kind: FacetKind::Procedure,
                name: "base".into(),
                content: "(neg v0)".into(),
                verified: true,
            },
        );
        img
    }

    #[test]
    fn route_resolves_call_meta_method() {
        let img = delegating_image();
        let r = route(&img, &[3.0]).expect("via-base should delegate to base");
        assert_eq!(r.method, "via-base");
        assert_eq!(r.value, -3.0);
    }

    #[test]
    fn unresolved_call_returns_none() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "orphan".into(),
                content: "(call 1 methods/arity1 nonexistent)".into(),
                verified: true,
            },
        );
        assert_eq!(route(&img, &[3.0]), None);
    }

    #[test]
    fn mutually_calling_methods_do_not_loop() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "a".into(),
                content: "(call 1 methods/arity1 b)".into(),
                verified: true,
            },
        );
        img.add_facet(
            "methods/arity1",
            Facet {
                id: 2,
                kind: FacetKind::Procedure,
                name: "b".into(),
                content: "(call 1 methods/arity1 a)".into(),
                verified: true,
            },
        );
        assert_eq!(
            route(&img, &[3.0]),
            None,
            "depth-limited call must terminate"
        );
    }

    fn image_with(content: &str) -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity2",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "m".into(),
                content: content.into(),
                verified: true,
            },
        );
        img
    }

    #[test]
    fn debate_returns_strict_majority_value() {
        let a = image_with("(add v0 v1)");
        let b = image_with("(add v0 v1)");
        let c = image_with("(mul v0 v1)");
        assert_eq!(
            debate_answer(&[&a, &b, &c], &[2.0, 3.0]),
            Some((5.0, 2)),
            "two agents agree on 5, one dissents with 6"
        );
    }

    #[test]
    fn debate_without_majority_is_none() {
        let a = image_with("(add v0 v1)");
        let b = image_with("(mul v0 v1)");
        assert_eq!(debate_answer(&[&a, &b], &[2.0, 3.0]), None);
        assert_eq!(debate_answer(&[], &[2.0, 3.0]), None);
    }

    #[test]
    fn route_falls_back_to_fold_dyn_methods() {
        // Declared arity is 4 (count_var 3 + 1). A 5-input query misses the
        // arity bucket and must reach the method via the dyn fallback:
        // inputs [1,2,3,T=2,99] sum the first T=2 elements (count slot 3).
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "methods/arity4",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "dynsum".into(),
                content: "(folddyn 3 c0 (add v0 v1))".into(),
                verified: true,
            },
        );
        let r = route(&img, &[1.0, 2.0, 3.0, 2.0, 99.0]).expect("dyn fallback routes");
        assert_eq!(r.method, "dynsum");
        assert_eq!(r.value, 3.0, "runtime count 2 respected");
        // Exact-arity query still works through the bucket.
        let r2 = route(&img, &[1.0, 2.0, 3.0, 3.0]).unwrap();
        assert_eq!(r2.value, 6.0);
    }

    #[test]
    fn debate_values_counts_abstentions_in_denominator() {
        assert_eq!(
            debate_values(&[Some(5.0), Some(5.0), Some(6.0)], 3),
            Some((5.0, 2))
        );
        assert_eq!(
            debate_values(&[Some(5.0), None], 2),
            None,
            "one abstention denies strict majority"
        );
        assert_eq!(debate_values(&[], 0), None);
    }
}
