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

use crate::image::fnv1a;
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
    out.extend_from_slice(&(b.values.len() as u32).to_le_bytes());
    for t in &b.tokens {
        out.extend_from_slice(&t.to_le_bytes());
    }
    for v in &b.values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let sum = fnv1a(&out);
    out.extend_from_slice(&sum.to_le_bytes());
    out
}

fn decode(bytes: &[u8]) -> Option<KvBlock> {
    // Checksum first: a corrupt payload must never reach the parser.
    let (body, sum) = bytes.split_at(bytes.len().checked_sub(8)?);
    if fnv1a(body) != u64::from_le_bytes(sum.try_into().ok()?) {
        return None;
    }
    let id = u64::from_le_bytes(body.get(0..8)?.try_into().ok()?);
    let n = u32::from_le_bytes(body.get(8..12)?.try_into().ok()?) as usize;
    let nv = u32::from_le_bytes(body.get(12..16)?.try_into().ok()?) as usize;
    // Cap counts by the bytes that remain before allocating.
    let rest = body.len().checked_sub(16)?;
    if n.checked_mul(4)?.checked_add(nv.checked_mul(4)?)? != rest {
        return None;
    }
    let mut pos = 16;
    let mut tokens = Vec::with_capacity(n);
    for _ in 0..n {
        tokens.push(u32::from_le_bytes(
            body.get(pos..pos + 4)?.try_into().ok()?,
        ));
        pos += 4;
    }
    let mut values = Vec::with_capacity(nv);
    for _ in 0..nv {
        values.push(f32::from_le_bytes(
            body.get(pos..pos + 4)?.try_into().ok()?,
        ));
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
        self.blocks.insert(
            id,
            Arc::new(KvBlock {
                id,
                tokens: tokens.to_vec(),
                values: values.to_vec(),
            }),
        );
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

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn retain(&mut self, id: u64) {
        // A ref for a block that no longer exists can never be released by
        // evict(), which would leak the id forever.
        if self.blocks.contains_key(&id) {
            *self.refs.entry(id).or_insert(0) += 1;
        }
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
        self.blocks.insert(
            new_id,
            Arc::new(KvBlock {
                id: new_id,
                tokens: b.tokens,
                values: b.values,
            }),
        );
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
///
/// Not `Clone`: a copy would duplicate ownership of the same refcounted ids
/// without retaining them, so evicting one copy would underflow the other.
#[derive(Debug, PartialEq)]
pub struct KvBranch {
    pub name: String,
    blocks: Vec<u64>,
    snapshot: Option<Vec<u64>>,
}

impl KvBranch {
    /// Root branch with no blocks.
    pub fn root(name: impl Into<String>) -> Self {
        KvBranch {
            name: name.into(),
            blocks: Vec::new(),
            snapshot: None,
        }
    }

    /// Fork: shares every block (references retained), no data copied.
    pub fn fork(store: &mut KvStore, name: impl Into<String>, from: &KvBranch) -> Self {
        for id in &from.blocks {
            store.retain(*id);
        }
        KvBranch {
            name: name.into(),
            blocks: from.blocks.clone(),
            snapshot: None,
        }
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

/// A branch whose KV is organized per transformer layer (D10).
///
/// Each layer appends blocks independently. The committed length is the
/// minimum token count across layers: a token is readable only when every
/// layer has committed it. The version counter advances on append and
/// rollback, so a stale handle is detectable.
/// Not `Clone`, for the same refcount reason as [`KvBranch`].
#[derive(Debug, PartialEq)]
pub struct LayeredBranch {
    pub name: String,
    layers: BTreeMap<u32, Vec<u64>>,
    version: u64,
    snapshot: Option<(BTreeMap<u32, Vec<u64>>, u64)>,
}

impl LayeredBranch {
    pub fn new(name: impl Into<String>) -> Self {
        LayeredBranch {
            name: name.into(),
            layers: BTreeMap::new(),
            version: 0,
            snapshot: None,
        }
    }

    /// Share every block of `parent`; no data copied.
    pub fn fork(store: &mut KvStore, name: impl Into<String>, parent: &LayeredBranch) -> Self {
        for ids in parent.layers.values() {
            for id in ids {
                store.retain(*id);
            }
        }
        LayeredBranch {
            name: name.into(),
            layers: parent.layers.clone(),
            version: parent.version,
            snapshot: None,
        }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn layers(&self) -> Vec<u32> {
        self.layers.keys().copied().collect()
    }

    /// Append a block to one layer. Other layers are untouched.
    pub fn append(&mut self, store: &mut KvStore, layer: u32, tokens: &[u32], values: &[f32]) {
        let id = store.append(tokens, values);
        self.layers.entry(layer).or_default().push(id);
        self.version += 1;
    }

    /// Tokens committed in one layer.
    pub fn layer_len(&self, store: &KvStore, layer: u32) -> usize {
        self.layers
            .get(&layer)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| store.block(*id))
                    .map(|b| b.tokens.len())
                    .sum()
            })
            .unwrap_or(0)
    }

    /// Minimum committed tokens across layers: what is actually readable.
    pub fn committed_len(&self, store: &KvStore) -> usize {
        self.layers
            .keys()
            .map(|l| self.layer_len(store, *l))
            .min()
            .unwrap_or(0)
    }

    /// A token is readable only if its layer has it and every layer committed it.
    pub fn readable(&self, store: &KvStore, layer: u32, index: usize) -> bool {
        index < self.layer_len(store, layer) && index < self.committed_len(store)
    }

    /// Read one token id at a committed index.
    pub fn token(&self, store: &KvStore, layer: u32, index: usize) -> Option<u32> {
        if !self.readable(store, layer, index) {
            return None;
        }
        let mut seen = 0;
        for id in self.layers.get(&layer)? {
            let b = store.block(*id)?;
            if index < seen + b.tokens.len() {
                return b.tokens.get(index - seen).copied();
            }
            seen += b.tokens.len();
        }
        None
    }

    pub fn snapshot(&mut self) {
        self.snapshot = Some((self.layers.clone(), self.version));
    }

    /// Restore the snapshot exactly; blocks added since are released.
    pub fn rollback(&mut self, store: &mut KvStore) -> bool {
        let Some((saved_layers, saved_version)) = self.snapshot.clone() else {
            return false;
        };
        for ids in self.layers.values() {
            for id in ids {
                store.release(*id);
            }
        }
        self.layers = saved_layers;
        self.version = saved_version + 1;
        for ids in self.layers.values() {
            for id in ids {
                store.retain(*id);
            }
        }
        true
    }

    pub fn evict(self, store: &mut KvStore) {
        for ids in self.layers.values() {
            for id in ids {
                store.release(*id);
            }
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
    fn retain_missing_block_does_not_leak_a_ref() {
        let mut store = KvStore::new();
        store.retain(42);
        assert_eq!(store.refcount(42), 0);
        assert!(store.block(42).is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn fork_shares_then_cow_isolates() {
        let (mut store, root) = store_with_block();
        let mut child = KvBranch::fork(&mut store, "child", &root);
        assert_eq!(root.blocks(), child.blocks());
        assert_eq!(store.refcount(root.blocks()[0]), 2);
        assert!(child.cow_write_last(&mut store));
        assert_ne!(
            root.blocks(),
            child.blocks(),
            "COW must give the child a new block"
        );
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
        child.evict(&mut store);
        assert!(!store.evict(id), "parent still references the block");
        assert_eq!(store.len(), 1);
        root.evict(&mut store);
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

    #[test]
    fn spill_decode_rejects_corruption() {
        let (mut store, root) = store_with_block();
        let id = root.blocks()[0];
        root.evict(&mut store);
        assert!(store.spill(id));
        let good = store.spilled.get(&id).unwrap().clone();

        let put = |store: &mut KvStore, bytes: Vec<u8>| {
            store.spilled.insert(id, bytes);
        };

        put(&mut store, good[..good.len() - 1].to_vec());
        assert!(!store.reload(id), "truncated payload");

        let mut trailing = good.clone();
        trailing.extend_from_slice(&[0, 0, 0, 0]);
        put(&mut store, trailing);
        assert!(!store.reload(id), "trailing bytes");

        let mut flipped = good.clone();
        let n = flipped.len();
        flipped[n - 9] ^= 0xff;
        put(&mut store, flipped);
        assert!(!store.reload(id), "checksum mismatch");

        let mut huge = good;
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        let n = huge.len();
        let sum = fnv1a(&huge[..n - 8]);
        huge[n - 8..].copy_from_slice(&sum.to_le_bytes());
        put(&mut store, huge);
        assert!(!store.reload(id), "token count capped by payload size");
    }

    #[test]
    fn committed_length_is_min_across_layers() {
        let mut store = KvStore::new();
        let mut b = LayeredBranch::new("b");
        b.append(&mut store, 0, &[1, 2, 3], &[1.0]);
        b.append(&mut store, 1, &[4, 5], &[2.0]);
        assert_eq!(b.layer_len(&store, 0), 3);
        assert_eq!(b.layer_len(&store, 1), 2);
        assert_eq!(b.committed_len(&store), 2);
        assert!(b.readable(&store, 0, 1));
        assert!(
            !b.readable(&store, 0, 2),
            "layer 1 has not committed token 2"
        );
        assert_eq!(b.token(&store, 0, 1), Some(2));
        assert_eq!(b.token(&store, 0, 2), None);
    }

    #[test]
    fn version_advances_on_append_and_rollback() {
        let mut store = KvStore::new();
        let mut b = LayeredBranch::new("b");
        let v0 = b.version();
        b.append(&mut store, 0, &[1], &[0.0]);
        assert_eq!(b.version(), v0 + 1);
        b.snapshot();
        b.append(&mut store, 0, &[2], &[0.0]);
        assert_eq!(b.version(), v0 + 2);
        assert!(b.rollback(&mut store));
        assert_eq!(
            b.version(),
            v0 + 2,
            "rollback is a new version state, never a reuse"
        );
        assert_eq!(b.layer_len(&store, 0), 1);
    }

    #[test]
    fn fork_shares_and_isolates_layers() {
        let mut store = KvStore::new();
        let mut parent = LayeredBranch::new("p");
        parent.append(&mut store, 0, &[1, 2], &[0.0]);
        let mut child = LayeredBranch::fork(&mut store, "c", &parent);
        assert_eq!(store.refcount(parent.layers[&0][0]), 2);
        child.append(&mut store, 0, &[3], &[0.0]);
        assert_eq!(parent.layer_len(&store, 0), 2);
        assert_eq!(child.layer_len(&store, 0), 3);
        assert_eq!(child.version(), parent.version() + 1);
    }

    #[test]
    fn layered_eviction_releases_all() {
        let mut store = KvStore::new();
        let mut b = LayeredBranch::new("b");
        b.append(&mut store, 0, &[1], &[0.0]);
        b.append(&mut store, 1, &[2], &[0.0]);
        assert_eq!(store.len(), 2);
        b.evict(&mut store);
        assert_eq!(store.refcount(0), 0);
        assert_eq!(store.refcount(1), 0);
    }
}
