//! Memory branches over a Mind Image (GOAL.md 6.2, 6.4, M6).
//!
//! A branch is a memory state, never a second self: every branch shares the
//! canonical identity of the base image. Branches hold an overlay of facets
//! over an immutable base (copy-on-write at the facet level), can be
//! snapshotted read-only, rolled back, and evicted. Writes to one branch are
//! invisible to the base and to sibling branches.

use crate::image::{Facet, Identity, LedgerRecord, MindImage};
use std::collections::BTreeMap;

/// One memory branch: overlay facets and its own ledger on top of the base.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub id: String,
    pub parent: Option<String>,
    pub overlay: BTreeMap<String, Vec<Facet>>,
    pub ledger: Vec<LedgerRecord>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchError {
    Unknown(String),
    ReadOnly(String),
    AlreadyExists(String),
}

/// All branches of one canonical mind.
#[derive(Debug, Clone)]
pub struct BranchStore {
    base: MindImage,
    branches: BTreeMap<String, Branch>,
}

impl BranchStore {
    pub fn new(base: MindImage) -> Self {
        BranchStore {
            base,
            branches: BTreeMap::new(),
        }
    }

    pub fn base(&self) -> &MindImage {
        &self.base
    }

    /// The one canonical identity, shared by every branch.
    pub fn identity(&self) -> &Identity {
        &self.base.identity
    }

    pub fn fork(
        &mut self,
        id: impl Into<String>,
        parent: Option<String>,
    ) -> Result<(), BranchError> {
        let id = id.into();
        if self.branches.contains_key(&id) {
            return Err(BranchError::AlreadyExists(id));
        }
        if let Some(p) = &parent {
            if !self.branches.contains_key(p) {
                return Err(BranchError::Unknown(p.clone()));
            }
        }
        self.branches.insert(
            id.clone(),
            Branch {
                id,
                parent,
                overlay: BTreeMap::new(),
                ledger: Vec::new(),
                read_only: false,
            },
        );
        Ok(())
    }

    /// Mark a branch read-only: no further writes until it is evicted.
    pub fn snapshot(&mut self, id: &str) -> Result<(), BranchError> {
        let b = self
            .branches
            .get_mut(id)
            .ok_or_else(|| BranchError::Unknown(id.into()))?;
        b.read_only = true;
        Ok(())
    }

    /// Write a facet into a branch. Refused for snapshots and unknown branches.
    pub fn write(&mut self, id: &str, compartment: &str, facet: Facet) -> Result<(), BranchError> {
        let b = self
            .branches
            .get_mut(id)
            .ok_or_else(|| BranchError::Unknown(id.into()))?;
        if b.read_only {
            return Err(BranchError::ReadOnly(id.into()));
        }
        b.overlay.entry(compartment.into()).or_default().push(facet);
        Ok(())
    }

    /// Discard everything written since the branch was created.
    pub fn rollback(&mut self, id: &str) -> Result<(), BranchError> {
        let b = self
            .branches
            .get_mut(id)
            .ok_or_else(|| BranchError::Unknown(id.into()))?;
        if b.read_only {
            return Err(BranchError::ReadOnly(id.into()));
        }
        b.overlay.clear();
        b.ledger.clear();
        Ok(())
    }

    pub fn evict(&mut self, id: &str) -> Option<Branch> {
        self.branches.remove(id)
    }

    pub fn get(&self, id: &str) -> Option<&Branch> {
        self.branches.get(id)
    }

    /// Effective facets of a branch: base compartments with the overlay applied,
    /// then each ancestor's overlay from the root down.
    pub fn view(&self, id: &str) -> Result<BTreeMap<String, Vec<Facet>>, BranchError> {
        let mut chain: Vec<&Branch> = Vec::new();
        let mut cur = Some(id.to_string());
        while let Some(cid) = cur {
            let b = self
                .branches
                .get(&cid)
                .ok_or_else(|| BranchError::Unknown(cid.clone()))?;
            cur = b.parent.clone();
            chain.push(b);
        }
        let mut view = self.base.compartments.clone();
        for b in chain.iter().rev() {
            for (name, facets) in &b.overlay {
                view.entry(name.clone()).or_default().extend(facets.clone());
            }
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::FacetKind;

    fn base() -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.append_ledger("init", "base");
        img
    }

    fn facet(id: u64, name: &str) -> Facet {
        Facet {
            id,
            kind: FacetKind::Belief,
            name: name.into(),
            content: "c".into(),
            verified: true,
        }
    }

    #[test]
    fn branches_share_one_identity() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.fork("b", Some("a".into())).unwrap();
        assert_eq!(s.identity(), &s.base().identity);
        assert_eq!(s.identity().mind_id, "compact-mosaic");
    }

    #[test]
    fn write_is_isolated_and_cow() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.fork("b", None).unwrap();
        s.write("a", "beliefs", facet(1, "x")).unwrap();
        assert_eq!(s.view("a").unwrap()["beliefs"].len(), 1);
        assert!(s.view("b").unwrap().get("beliefs").is_none());
        assert!(s.base().compartments.is_empty());
    }

    #[test]
    fn snapshot_refuses_writes_and_rollback() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.write("a", "beliefs", facet(1, "x")).unwrap();
        s.snapshot("a").unwrap();
        assert_eq!(
            s.write("a", "beliefs", facet(2, "y")),
            Err(BranchError::ReadOnly("a".into()))
        );
        assert_eq!(s.rollback("a"), Err(BranchError::ReadOnly("a".into())));
    }

    #[test]
    fn rollback_discards_overlay() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.write("a", "beliefs", facet(1, "x")).unwrap();
        s.rollback("a").unwrap();
        assert!(s.view("a").unwrap().is_empty());
    }

    #[test]
    fn evict_removes_branch() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        assert!(s.evict("a").is_some());
        assert!(s.get("a").is_none());
        assert_eq!(s.rollback("a"), Err(BranchError::Unknown("a".into())));
    }

    #[test]
    fn fork_requires_existing_parent() {
        let mut s = BranchStore::new(base());
        assert_eq!(
            s.fork("a", Some("nope".into())),
            Err(BranchError::Unknown("nope".into()))
        );
    }

    #[test]
    fn fork_inherits_parent_overlay() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.write("a", "beliefs", facet(1, "x")).unwrap();
        s.fork("b", Some("a".into())).unwrap();
        assert_eq!(
            s.view("b").unwrap()["beliefs"].len(),
            1,
            "a branch forked from a must see the parent's memory"
        );
        s.write("b", "beliefs", facet(2, "y")).unwrap();
        assert_eq!(s.view("b").unwrap()["beliefs"].len(), 2);
        assert_eq!(
            s.view("a").unwrap()["beliefs"].len(),
            1,
            "the child's write stays in the child"
        );
    }
}
