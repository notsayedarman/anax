//! Memory branches over a Mind Image (GOAL.md 6.2, 6.4, M6).
//!
//! A branch is a memory state, never a second self: every branch shares the
//! canonical identity of the base image. Branches hold an overlay of facets
//! over an immutable base (copy-on-write at the facet level), can be
//! snapshotted read-only, rolled back, and evicted. Writes to one branch are
//! invisible to the base and to sibling branches.

use crate::image::{Facet, Identity, MindImage};
use std::collections::BTreeMap;

/// One memory branch: overlay facets on top of the base.
///
/// A branch is a fork-time snapshot. `overlay` holds the inherited overlay of
/// its ancestors at fork time plus its own writes, so later writes to a parent
/// never appear here. `initial` is the overlay at fork time; rollback restores it.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub id: String,
    pub parent: Option<String>,
    pub overlay: BTreeMap<String, Vec<Facet>>,
    initial: BTreeMap<String, Vec<Facet>>,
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

    /// Replace the base image. Branch overlays and their parent links survive;
    /// the store's identity becomes the new base's identity.
    pub fn set_base(&mut self, base: MindImage) {
        self.base = base;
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
        if let Some(p) = &parent
            && !self.branches.contains_key(p)
        {
            return Err(BranchError::Unknown(p.clone()));
        }
        // Snapshot semantics: materialize the ancestors' overlay now.
        let mut inherited: BTreeMap<String, Vec<Facet>> = BTreeMap::new();
        let mut chain: Vec<&Branch> = Vec::new();
        let mut cur = parent.clone();
        while let Some(cid) = cur {
            let b = self
                .branches
                .get(&cid)
                .ok_or_else(|| BranchError::Unknown(cid.clone()))?;
            cur = b.parent.clone();
            chain.push(b);
        }
        for b in chain.iter().rev() {
            for (name, facets) in &b.overlay {
                inherited
                    .entry(name.clone())
                    .or_default()
                    .extend(facets.clone());
            }
        }
        self.branches.insert(
            id.clone(),
            Branch {
                id,
                parent,
                overlay: inherited.clone(),
                initial: inherited,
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

    /// Discard everything written since the branch was created: restores the
    /// overlay captured at fork time.
    pub fn rollback(&mut self, id: &str) -> Result<(), BranchError> {
        let b = self
            .branches
            .get_mut(id)
            .ok_or_else(|| BranchError::Unknown(id.into()))?;
        if b.read_only {
            return Err(BranchError::ReadOnly(id.into()));
        }
        b.overlay = b.initial.clone();
        Ok(())
    }

    /// Remove a branch. Refused (returns None) while another branch names it as
    /// parent: evicting it would strand the child's view forever.
    pub fn evict(&mut self, id: &str) -> Option<Branch> {
        if self
            .branches
            .values()
            .any(|b| b.parent.as_deref() == Some(id))
        {
            return None;
        }
        self.branches.remove(id)
    }

    pub fn get(&self, id: &str) -> Option<&Branch> {
        self.branches.get(id)
    }

    /// Every branch id, sorted.
    pub fn ids(&self) -> Vec<String> {
        self.branches.keys().cloned().collect()
    }

    /// Effective facets of a branch: base compartments plus this branch's own
    /// overlay (which already contains the ancestors' overlay at fork time).
    pub fn view(&self, id: &str) -> Result<BTreeMap<String, Vec<Facet>>, BranchError> {
        let b = self
            .branches
            .get(id)
            .ok_or_else(|| BranchError::Unknown(id.into()))?;
        let mut view = self.base.compartments.clone();
        for (name, facets) in &b.overlay {
            view.entry(name.clone()).or_default().extend(facets.clone());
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
        assert!(!s.view("b").unwrap().contains_key("beliefs"));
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
    fn child_is_a_fork_time_snapshot_of_the_parent() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.write("a", "beliefs", facet(1, "at-fork")).unwrap();
        s.fork("b", Some("a".into())).unwrap();
        s.write("a", "beliefs", facet(2, "after-fork")).unwrap();
        let b = s.view("b").unwrap();
        assert_eq!(
            b["beliefs"].len(),
            1,
            "post-fork parent write must not leak"
        );
        assert_eq!(b["beliefs"][0].name, "at-fork");
    }

    #[test]
    fn rollback_restores_the_fork_time_overlay() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.write("a", "beliefs", facet(1, "inherited")).unwrap();
        s.fork("b", Some("a".into())).unwrap();
        s.write("b", "beliefs", facet(2, "own")).unwrap();
        s.rollback("b").unwrap();
        let b = s.view("b").unwrap();
        assert_eq!(b["beliefs"].len(), 1);
        assert_eq!(b["beliefs"][0].name, "inherited");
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
    fn evict_refuses_while_a_child_names_the_branch() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.fork("b", Some("a".into())).unwrap();
        assert!(s.evict("a").is_none(), "b still names a as parent");
        assert!(s.get("a").is_some());
        assert!(s.view("b").is_ok());
        assert!(s.evict("b").is_some());
        assert!(s.evict("a").is_some());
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

    #[test]
    fn set_base_keeps_branches_and_their_overlays() {
        let mut s = BranchStore::new(base());
        s.fork("a", None).unwrap();
        s.write("a", "beliefs", facet(1, "x")).unwrap();
        let mut new_base = base();
        new_base.identity.version = 2;
        new_base.append_ledger("update", "v2");
        s.set_base(new_base);
        assert_eq!(s.base().identity.version, 2);
        assert_eq!(s.identity().version, 2);
        assert_eq!(s.view("a").unwrap()["beliefs"].len(), 1);
    }
}
