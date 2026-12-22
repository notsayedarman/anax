//! Mind Image chamber taxonomy and the epistemic ledger (D10, A3, A16).
//!
//! Chambers are the canonical top-level namespaces of the image. The taxonomy
//! is enforced by construction: `compartment(chamber, path)` produces
//! `chamber/path`, and `chamber_of` reads it back.
//!
//! Claims are first-class: a statement, a status, and evidence items that can
//! support or contradict it. Contradictory claims are kept side by side, never
//! averaged (A3). Claims round-trip through Belief facets in the epistemic
//! chamber and every adoption is written to the Ledger.

use crate::image::{Facet, FacetKind, MindImage};

/// The canonical chambers of a Mind Image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Chamber {
    Identity,
    Semantic,
    Episodic,
    Procedural,
    Skills,
    Meta,
    Audit,
    Quarantine,
    Scratch,
    Epistemic,
}

impl Chamber {
    pub const ALL: [Chamber; 10] = [
        Chamber::Identity,
        Chamber::Semantic,
        Chamber::Episodic,
        Chamber::Procedural,
        Chamber::Skills,
        Chamber::Meta,
        Chamber::Audit,
        Chamber::Quarantine,
        Chamber::Scratch,
        Chamber::Epistemic,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Chamber::Identity => "identity",
            Chamber::Semantic => "semantic",
            Chamber::Episodic => "episodic",
            Chamber::Procedural => "procedural",
            Chamber::Skills => "skills",
            Chamber::Meta => "meta",
            Chamber::Audit => "audit",
            Chamber::Quarantine => "quarantine",
            Chamber::Scratch => "scratch",
            Chamber::Epistemic => "epistemic",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Chamber::ALL.into_iter().find(|c| c.name() == s)
    }
}

/// Canonical compartment path inside a chamber.
pub fn compartment(chamber: Chamber, path: &str) -> String {
    if path.is_empty() {
        chamber.name().to_string()
    } else {
        format!("{}/{}", chamber.name(), path.trim_matches('/'))
    }
}

/// The chamber a compartment path belongs to, if any.
pub fn chamber_of(compartment_path: &str) -> Option<Chamber> {
    compartment_path
        .split('/')
        .next()
        .and_then(Chamber::from_name)
}

/// Where a claim stands. Several claims may exist for the same statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimStatus {
    Proposed,
    Supported,
    Contradicted,
    Quarantined,
}

impl ClaimStatus {
    fn tag(self) -> &'static str {
        match self {
            ClaimStatus::Proposed => "proposed",
            ClaimStatus::Supported => "supported",
            ClaimStatus::Contradicted => "contradicted",
            ClaimStatus::Quarantined => "quarantined",
        }
    }
    fn from_tag(s: &str) -> Option<Self> {
        [
            ClaimStatus::Proposed,
            ClaimStatus::Supported,
            ClaimStatus::Contradicted,
            ClaimStatus::Quarantined,
        ]
        .into_iter()
        .find(|c| c.tag() == s)
    }
}

/// What produced the evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceKind {
    Test,
    Benchmark,
    Execution,
    Source,
    HumanReview,
}

impl EvidenceKind {
    fn tag(self) -> &'static str {
        match self {
            EvidenceKind::Test => "test",
            EvidenceKind::Benchmark => "benchmark",
            EvidenceKind::Execution => "execution",
            EvidenceKind::Source => "source",
            EvidenceKind::HumanReview => "human",
        }
    }
    fn from_tag(s: &str) -> Option<Self> {
        [
            EvidenceKind::Test,
            EvidenceKind::Benchmark,
            EvidenceKind::Execution,
            EvidenceKind::Source,
            EvidenceKind::HumanReview,
        ]
        .into_iter()
        .find(|k| k.tag() == s)
    }
}

/// One piece of evidence for or against a claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub reference: String,
    pub supports: bool,
}

/// A claim with its status and evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub statement: String,
    pub status: ClaimStatus,
    pub evidence: Vec<Evidence>,
}

impl Claim {
    pub fn new(statement: impl Into<String>) -> Self {
        Claim {
            statement: statement.into(),
            status: ClaimStatus::Proposed,
            evidence: Vec::new(),
        }
    }

    pub fn with_evidence(
        mut self,
        kind: EvidenceKind,
        reference: impl Into<String>,
        supports: bool,
    ) -> Self {
        self.evidence.push(Evidence {
            kind,
            reference: reference.into(),
            supports,
        });
        self
    }

    pub fn status(mut self, status: ClaimStatus) -> Self {
        self.status = status;
        self
    }

    /// Line-oriented text form stored in a Belief facet.
    pub fn to_text(&self) -> String {
        let mut s = String::from("claim v1\n");
        s.push_str(&format!(
            "statement {}\n",
            self.statement.replace(['\n', '\r'], " ")
        ));
        s.push_str(&format!("status {}\n", self.status.tag()));
        for e in &self.evidence {
            s.push_str(&format!(
                "evidence {}|{}|{}\n",
                e.kind.tag(),
                e.reference.replace(['\n', '\r'], " "),
                if e.supports {
                    "supports"
                } else {
                    "contradicts"
                }
            ));
        }
        s
    }

    pub fn from_text(text: &str) -> Result<Claim, String> {
        let mut lines = text.lines();
        if lines.next() != Some("claim v1") {
            return Err("not a claim v1".into());
        }
        let mut claim = Claim::new("");
        for line in lines {
            if let Some(v) = line.strip_prefix("statement ") {
                claim.statement = v.to_string();
            } else if let Some(v) = line.strip_prefix("status ") {
                claim.status = ClaimStatus::from_tag(v).ok_or_else(|| format!("bad status {v}"))?;
            } else if let Some(v) = line.strip_prefix("evidence ") {
                // Parse from the right: the polarity is always the last field,
                // so a reference may itself contain '|'.
                let (rest, polarity) =
                    v.rsplit_once('|').ok_or("missing evidence polarity")?;
                let (kind, reference) =
                    rest.split_once('|').ok_or("missing evidence reference")?;
                let kind = EvidenceKind::from_tag(kind).ok_or("bad evidence kind")?;
                let supports = match polarity {
                    "supports" => true,
                    "contradicts" => false,
                    _ => return Err("bad evidence polarity".into()),
                };
                claim.evidence.push(Evidence {
                    kind,
                    reference: reference.to_string(),
                    supports,
                });
            }
        }
        if claim.statement.is_empty() {
            return Err("empty statement".into());
        }
        Ok(claim)
    }
}

impl MindImage {
    /// Record a claim in the epistemic chamber and the Ledger. Returns its facet id.
    pub fn record_claim(&mut self, claim: &Claim) -> u64 {
        let id = self.ledger.len() as u64 + 1;
        let verified = claim.status == ClaimStatus::Supported;
        self.add_facet(
            compartment(Chamber::Epistemic, "claims"),
            Facet {
                id,
                kind: FacetKind::Belief,
                name: format!("claim/{id}"),
                content: claim.to_text(),
                verified,
            },
        );
        self.append_ledger(
            "epistemic.claim",
            format!(
                "id={id} status={} evidence={}",
                claim.status.tag(),
                claim.evidence.len()
            ),
        );
        id
    }

    /// All readable claims, including contradicted ones (kept, not merged).
    pub fn claims(&self) -> Vec<Claim> {
        self.compartments
            .get(&compartment(Chamber::Epistemic, "claims"))
            .map(|facets| {
                facets
                    .iter()
                    .filter_map(|f| Claim::from_text(&f.content).ok())
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chamber_paths_roundtrip() {
        for c in Chamber::ALL {
            assert_eq!(chamber_of(&compartment(c, "x/y")), Some(c));
            assert_eq!(chamber_of(&compartment(c, "")), Some(c));
        }
        assert_eq!(chamber_of("methods/arity2"), None);
        assert_eq!(Chamber::from_name("nope"), None);
    }

    #[test]
    fn claim_text_roundtrip() {
        let c = Claim::new("the 2 GiB envelope holds")
            .with_evidence(
                EvidenceKind::Benchmark,
                "reports/vram-envelope-20261217-190717",
                true,
            )
            .with_evidence(EvidenceKind::HumanReview, "m0 review", true)
            .status(ClaimStatus::Supported);
        assert_eq!(Claim::from_text(&c.to_text()).unwrap(), c);
    }

    #[test]
    fn evidence_reference_may_contain_a_pipe() {
        // Regression: the polarity is the last field, so parsing from the
        // right keeps a '|' inside the reference instead of losing the claim.
        let c = Claim::new("ambiguous reference")
            .with_evidence(EvidenceKind::Test, "suite::a|b", true)
            .with_evidence(EvidenceKind::Source, "x|y", false)
            .status(ClaimStatus::Contradicted);
        let text = c.to_text();
        assert_eq!(Claim::from_text(&text).unwrap(), c);
        assert!(text.contains("suite::a|b"));
    }

    #[test]
    fn claim_survives_image_reload_with_ledger() {
        let mut img = MindImage::new("compact-mosaic", 1);
        let c = Claim::new("held-out verification prevents wrong commits")
            .with_evidence(
                EvidenceKind::Test,
                "assimilate::tests::noisy_group_is_quarantined",
                true,
            )
            .status(ClaimStatus::Supported);
        let id = img.record_claim(&c);
        assert_eq!(id, 1);
        assert_eq!(img.verify_ledger(), Ok(()));
        let reloaded = MindImage::decode(&img.encode().unwrap()).unwrap();
        assert_eq!(reloaded.claims(), vec![c]);
    }

    #[test]
    fn contradictions_are_kept_not_averaged() {
        let mut img = MindImage::new("compact-mosaic", 1);
        let a = Claim::new("method X generalizes").with_evidence(
            EvidenceKind::Test,
            "held-out 1.0",
            true,
        );
        let b = Claim::new("method X generalizes")
            .with_evidence(EvidenceKind::Test, "held-out 0.0 in domain B", false)
            .status(ClaimStatus::Contradicted);
        img.record_claim(&a);
        img.record_claim(&b);
        let claims = img.claims();
        assert_eq!(claims.len(), 2);
        assert_eq!(claims[0].statement, claims[1].statement);
        assert_ne!(claims[0].status, claims[1].status);
        assert!(
            claims
                .iter()
                .any(|c| c.evidence.iter().any(|e| !e.supports))
        );
    }

    #[test]
    fn unsupported_claim_is_not_marked_verified() {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.record_claim(&Claim::new("unproven"));
        let facets = &img.compartments["epistemic/claims"];
        assert!(!facets[0].verified);
    }
}
