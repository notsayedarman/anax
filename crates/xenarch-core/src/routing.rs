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
}

impl Router {
    pub fn from_image(image: &MindImage) -> Self {
        let mut methods = Vec::new();
        let mut by_arity: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for (comp, facets) in &image.compartments {
            for f in facets {
                if f.verified
                    && f.kind == FacetKind::Procedure
                    && let Ok(e) = Expr::parse(&f.content)
                {
                    by_arity.entry(e.arity()).or_default().push(methods.len());
                    methods.push((comp.clone(), f.name.clone(), e));
                }
            }
        }
        Router { methods, by_arity }
    }

    /// First parsed method of the query's arity, in stable image order, that
    /// applies. Filtering by arity is behaviour-preserving: `Expr::eval`
    /// refuses inputs whose length differs from the method's arity.
    pub fn route(&self, inputs: &[f64]) -> Option<Route> {
        let candidates = self.by_arity.get(&inputs.len())?;
        for &i in candidates {
            let (comp, name, e) = &self.methods[i];
            if let Some(value) = e.eval(inputs) {
                return Some(Route {
                    compartment: comp.clone(),
                    method: name.clone(),
                    value,
                });
            }
        }
        None
    }
}

/// First verified procedure facet, in stable image order, that applies.
pub fn route(image: &MindImage, inputs: &[f64]) -> Option<Route> {
    Router::from_image(image).route(inputs)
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
}
