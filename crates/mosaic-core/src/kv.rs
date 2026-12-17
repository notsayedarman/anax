//! Branching KV block store (GOAL.md 6.4, M6): fork, snapshot, rollback,
//! copy-on-write, eviction and spill with exact semantics.
//!
//! Blocks are immutable and reference-counted. Branches share block ids until
//! one writes, which clones the block (COW). A dropped branch releases its
//! references; a block is evicted only at zero references. Spill serializes a
//! zero-reference block to a byte store and reload restores it exactly.
//!
//! The Runtime adapter to the model's real KV cache is open; this is the
//! bookkeeping layer it will use.

use std::collections::BTreeMap;
use std::sync::Arc;

/// One immutable KV block.
#[derive(Debug, Clone, PartialEq)]
pub struct KvBlock {
    pub id: u64,
    pub tokens: Vec<u32>,
    pub values: Vec<f32>,
}

/// Reference-counted block storage shared by all branches.
#[derive(Debug, Default)]
pub struct KvStore {
    blocks: BTreeMap<u64, Arc<KvBlock>>,
    refs: BTreeMap<u64, usize>,
    spilled: BTreeMap<u64, Vec<u8>>,
    next_id: u64,
}

fn encode(b: &KvBlock) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&b.id.to_le_bytes());
    out.extend_from_slice(&(b.tokens.len() as u32).to_le_bytes());
    for t in &b.tokens {
        out.extend_from_slice(&t.to_le_bytes());
    }
    for v in &b.values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn decode(bytes: &[u8]) -> Option<KvBlock> {
    let id = u64::from_le_bytes(bytes.get(0..8)?.try_into().ok()?);
    let n = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
    let mut pos = 12;
    let mut tokens = Vec::with_capacity(n);
    for _ in 0..n {
        tokens.push(u32::from_le_bytes(bytes.get(pos..pos + 4)?.try_into().ok()?));
        pos += 4;
    }
    let mut values = Vec::new();
    while pos + 4 <= bytes.len() {
        values.push(f32::from_le_bytes(bytes[pos..pos + 4].try_into().ok()?));
        pos += 4;
    }
    Some(KvBlock { id, tokens, values })
}

impl KvStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a block and hand one reference to the caller.
    pub fn append(&mut self, tokens: &[u32], values: &[f32]) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.blocks.insert(id, Arc::new(KvBlock { id, tokens: tokens.to_vec(), values: values.to_vec() }));
        self.refs.insert(id, 1);
        id
    }

    pub fn block(&self, id: u64) -> Option<&KvBlock> {
        self.blocks.get(&id).map(|b| b.as_ref())
    }

    pub fn refcount(&self, id: u64) -> usize {
        self.refs.get(&id).copied().unwrap_or(0)
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    pub fn retain(&mut self, id: u64) {
        *self.refs.entry(id).or_insert(0) += 1;
    }

    /// Drop one reference. An unreferenced block stays in memory until it is
    /// explicitly evicted or spilled.
    pub fn release(&mut self, id: u64) {
        if let Some(n) = self.refs.get_mut(&id) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.refs.remove(&id);
            }
        }
    }

    /// Remove an unreferenced block. Refuses while any branch holds it.
    pub fn evict(&mut self, id: u64) -> bool {
        if self.refcount(id) != 0 {
            return false;
        }
        self.blocks.remove(&id).is_some()
    }

    /// Copy of a block under a new id with one reference (COW step).
    pub fn clone_block(&mut self, id: u64) -> Option<u64> {
        let b = self.blocks.get(&id)?.as_ref().clone();
        let new_id = self.next_id;
        self.next_id += 1;
        self.blocks.insert(new_id, Arc::new(KvBlock { id: new_id, tokens: b.tokens, values: b.values }));
        self.refs.insert(new_id, 1);
        Some(new_id)
    }

    /// Spill an unreferenced block to the byte store. Refuses if still referenced.
    pub fn spill(&mut self, id: u64) -> bool {
        if self.refcount(id) != 0 {
            return false;
        }
        match self.blocks.get(&id) {
            Some(b) => {
                self.spilled.insert(id, encode(b));
                self.blocks.remove(&id);
                true
            }
            None => false,
        }
    }

    /// Reload a spilled block. Bytes are restored exactly.
    pub fn reload(&mut self, id: u64) -> bool {
        match self.spilled.get(&id).and_then(|b| decode(b)) {
            Some(b) => {
                self.blocks.insert(id, Arc::new(b));
                self.refs.insert(id, 1);
                self.spilled.remove(&id);
                true
            }
            None => false,
        }
    }

    pub fn is_spilled(&self, id: u64) -> bool {
        self.spilled.contains_key(&id)
    }
}

/// One branch: an ordered list of shared block ids.
#[derive(Debug, Clone, PartialEq)]
pub struct KvBranch {
    pub name: String,
    blocks: Vec<u64>,
    snapshot: Option<Vec<u64>>,
}

impl KvBranch {
    /// Root branch with no blocks.
    pub fn root(name: impl Into<String>) -> Self {
        KvBranch { name: name.into(), blocks: Vec::new(), snapshot: None }
    }

    /// Fork: shares every block (references retained), no data copied.
    pub fn fork(store: &mut KvStore, name: impl Into<String>, from: &KvBranch) -> Self {
        for id in &from.blocks {
            store.retain(*id);
        }
        KvBranch { name: name.into(), blocks: from.blocks.clone(), snapshot: None }
    }

    pub fn blocks(&self) -> &[u64] {
        &self.blocks
    }

    /// Append a fresh block.
    pub fn append(&mut self, store: &mut KvStore, tokens: &[u32], values: &[f32]) {
        let id = store.append(tokens, values);
        self.blocks.push(id);
    }

    /// COW write at the last position: clone the shared block, then replace.
    pub fn cow_write_last(&mut self, store: &mut KvStore) -> bool {
        let Some(&old) = self.blocks.last() else {
            return false;
        };
        let Some(new) = store.clone_block(old) else {
            return false;
        };
        *self.blocks.last_mut().unwrap() = new;
        store.release(old);
        true
    }

    /// Mark the current block list read-only as a snapshot point.
    pub fn snapshot(&mut self) {
        self.snapshot = Some(self.blocks.clone());
    }

    /// Roll back to the snapshot point exactly. Later blocks are released.
    pub fn rollback(&mut self, store: &mut KvStore) -> bool {
        let Some(saved) = self.snapshot.clone() else {
            return false;
        };
        for id in &self.blocks {
            store.release(*id);
        }
        self.blocks = saved.clone();
        for id in &saved {
            store.retain(*id);
        }
        true
    }

    /// Drop the branch and release every reference.
    pub fn evict(self, store: &mut KvStore) {
        for id in self.blocks {
            store.release(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with_block() -> (KvStore, KvBranch) {
        let mut store = KvStore::new();
        let mut root = KvBranch::root("root");
        root.append(&mut store, &[1, 2, 3], &[0.5, 1.5, 2.5]);
        (store, root)
    }

    #[test]
    fn fork_shares_then_cow_isolates() {
        let (mut store, root) = store_with_block();
        let mut child = KvBranch::fork(&mut store, "child", &root);
        assert_eq!(root.blocks(), child.blocks());
        assert_eq!(store.refcount(root.blocks()[0]), 2);
        assert!(child.cow_write_last(&mut store));
        assert_ne!(root.blocks(), child.blocks(), "COW must give the child a new block");
        assert_eq!(store.refcount(root.blocks()[0]), 1);
        let parent_values = store.block(root.blocks()[0]).unwrap().values.clone();
        let child_values = store.block(child.blocks()[0]).unwrap().values.clone();
        assert_eq!(parent_values, child_values, "COW keeps the bytes");
    }

    #[test]
    fn snapshot_rollback_is_exact() {
        let (mut store, mut b) = store_with_block();
        b.snapshot();
        b.append(&mut store, &[9], &[9.0]);
        assert_eq!(b.blocks().len(), 2);
        assert!(b.rollback(&mut store));
        assert_eq!(b.blocks().len(), 1);
        assert_eq!(store.refcount(b.blocks()[0]), 1);
    }

    #[test]
    fn eviction_only_at_zero_refs() {
        let (mut store, root) = store_with_block();
        let child = KvBranch::fork(&mut store, "child", &root);
        let id = root.blocks()[0];
        child.clone().evict(&mut store);
        assert!(!store.evict(id), "parent still references the block");
        assert_eq!(store.len(), 1);
        root.clone().evict(&mut store);
        assert!(store.evict(id));
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn spill_refuses_live_block_and_roundtrips_dead_one() {
        let (mut store, root) = store_with_block();
        let id = root.blocks()[0];
        assert!(!store.spill(id), "referenced block must not spill");
        let bytes_before = store.block(id).unwrap().clone();
        root.evict(&mut store);
        assert!(store.spill(id));
        assert!(store.is_spilled(id));
        assert!(store.block(id).is_none());
        assert!(store.reload(id));
        assert_eq!(store.block(id), Some(&bytes_before));
        assert!(!store.is_spilled(id));
    }
}
