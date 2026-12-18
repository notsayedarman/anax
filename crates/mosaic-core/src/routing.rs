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

/// First verified procedure facet, in stable image order, that applies.
pub fn route(image: &MindImage, inputs: &[f64]) -> Option<Route> {
    for (comp, facets) in &image.compartments {
        for f in facets {
            if f.verified && f.kind == FacetKind::Procedure {
                if let Ok(e) = Expr::parse(&f.content) {
                    if let Some(value) = e.eval(inputs) {
                        return Some(Route {
                            compartment: comp.clone(),
                            method: f.name.clone(),
                            value,
                        });
                    }
                }
            }
        }
    }
    None
}

/// Stable string per probe: compartment, method and exact value bits.
pub fn routing_fingerprint(image: &MindImage, probes: &[Vec<f64>]) -> Vec<String> {
    probes
        .iter()
        .map(|p| match route(image, p) {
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
        let reloaded = MindImage::decode(&img.encode()).unwrap();
        assert_eq!(
            routing_fingerprint(&img, &default_probes()),
            routing_fingerprint(&reloaded, &default_probes())
        );
        assert_eq!(routing_fingerprint(&img, &default_probes()).len(), 4);
    }

    #[test]
    fn fingerprint_is_stable_across_calls() {
        let img = image();
        assert_eq!(
            routing_fingerprint(&img, &default_probes()),
            routing_fingerprint(&img, &default_probes())
        );
    }
}
