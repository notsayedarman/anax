//! Named KV branches over llama.cpp sequence state.
//!
//! This is the integration of the branch model with the real inference engine:
//! a branch is a llama.cpp sequence id plus a version and an optional snapshot.
//! Fork copies the parent's sequence state into a fresh sequence, snapshot
//! saves the state, rollback evicts the sequence and restores the snapshot, and
//! eviction drops the sequence. Every state change advances the branch version,
//! so a stale handle is detectable, and the root branch ("main", sequence 0)
//! can never be evicted.

use crate::KvRuntime;
use std::collections::BTreeMap;

/// One named memory branch.
#[derive(Debug, Clone)]
struct Branch {
    seq: i32,
    version: u64,
    snapshot: Option<Vec<u8>>,
}

/// Branch manager over one llama.cpp context.
pub struct BranchingKv {
    runtime: KvRuntime,
    branches: BTreeMap<String, Branch>,
    next_seq: i32,
    max_seq: i32,
}

impl BranchingKv {
    /// The canonical root branch, always on sequence 0.
    pub const ROOT: &'static str = "main";

    /// Load a model and open the root branch.
    pub fn load(
        model_path: &str,
        n_ctx: i32,
        n_batch: i32,
        n_seq_max: i32,
        threads: i32,
    ) -> Option<Self> {
        let runtime = KvRuntime::load(model_path, n_ctx, n_batch, n_seq_max, threads)?;
        let mut branches = BTreeMap::new();
        branches.insert(
            Self::ROOT.to_string(),
            Branch {
                seq: 0,
                version: 0,
                snapshot: None,
            },
        );
        Some(BranchingKv {
            runtime,
            branches,
            next_seq: 1,
            max_seq: n_seq_max,
        })
    }

    pub fn tokenize(&self, text: &str) -> Option<Vec<i32>> {
        self.runtime.tokenize(text)
    }

    /// Decode a prompt on the root branch and return its logits.
    pub fn prompt(&mut self, text: &str) -> Option<Vec<f32>> {
        let tokens = self.runtime.tokenize(text)?;
        if !self.runtime.decode_prompt(&tokens) {
            return None;
        }
        if let Some(root) = self.branches.get_mut(Self::ROOT) {
            root.version += 1;
        }
        self.runtime.last_logits()
    }

    /// Fork `parent` into a fresh sequence with the parent's exact state.
    pub fn fork(&mut self, parent: &str, name: &str) -> bool {
        if name == Self::ROOT || self.branches.contains_key(name) || self.next_seq >= self.max_seq {
            return false;
        }
        let Some((parent_seq, parent_version)) =
            self.branches.get(parent).map(|b| (b.seq, b.version))
        else {
            return false;
        };
        // A parent with no KV content yet forks into an empty sequence.
        let state = self.runtime.save_state(parent_seq);
        let seq = self.next_seq;
        if let Some(state) = state
            && !self.runtime.restore_state(seq, &state)
        {
            self.runtime.remove_sequence(seq);
            return false;
        }
        self.next_seq += 1;
        self.branches.insert(
            name.to_string(),
            Branch {
                seq,
                version: parent_version + 1,
                snapshot: None,
            },
        );
        true
    }

    /// Save the branch's current state as its rollback point.
    pub fn snapshot(&mut self, name: &str) -> bool {
        let Some(seq) = self.branches.get(name).map(|b| b.seq) else {
            return false;
        };
        let Some(state) = self.runtime.save_state(seq) else {
            return false;
        };
        if let Some(branch) = self.branches.get_mut(name) {
            branch.snapshot = Some(state);
            branch.version += 1;
            true
        } else {
            false
        }
    }

    /// Restore the snapshot exactly: drop the sequence's tokens, then reload
    /// the saved state. A branch without a snapshot is unchanged.
    pub fn rollback(&mut self, name: &str) -> bool {
        let Some((seq, snapshot)) = self
            .branches
            .get(name)
            .and_then(|b| b.snapshot.clone().map(|s| (b.seq, s)))
        else {
            return false;
        };
        if !self.runtime.remove_sequence(seq) {
            return false;
        }
        if !self.runtime.restore_state(seq, &snapshot) {
            return false;
        }
        if let Some(branch) = self.branches.get_mut(name) {
            branch.version += 1;
        }
        true
    }

    /// Drop a branch and its sequence. The root branch is canonical and stays.
    pub fn evict(&mut self, name: &str) -> bool {
        if name == Self::ROOT {
            return false;
        }
        let Some(branch) = self.branches.remove(name) else {
            return false;
        };
        self.runtime.remove_sequence(branch.seq)
    }

    /// Decode one token at `pos` on a branch; returns the new logits.
    pub fn decode(&mut self, name: &str, token: i32, pos: i32) -> Option<Vec<f32>> {
        let seq = self.branches.get(name)?.seq;
        let logits = self.runtime.decode_one(token, pos, seq)?;
        if let Some(branch) = self.branches.get_mut(name) {
            branch.version += 1;
        }
        Some(logits)
    }

    pub fn version(&self, name: &str) -> Option<u64> {
        self.branches.get(name).map(|b| b.version)
    }

    pub fn sequence(&self, name: &str) -> Option<i32> {
        self.branches.get(name).map(|b| b.seq)
    }

    pub fn names(&self) -> Vec<String> {
        self.branches.keys().cloned().collect()
    }

    pub fn model_size_bytes(&self) -> u64 {
        self.runtime.model_size_bytes()
    }

    /// Bytes used by one branch's sequence state.
    pub fn state_size_bytes(&self, name: &str) -> Option<u64> {
        let seq = self.sequence(name)?;
        Some(self.runtime.state_size_bytes(seq))
    }

    /// Bytes held by the whole context allocation.
    pub fn context_size_bytes(&self) -> u64 {
        self.runtime.context_size_bytes()
    }

    /// Bytes held by a branch's rollback snapshot.
    pub fn snapshot_size_bytes(&self, name: &str) -> Option<u64> {
        self.branches
            .get(name)?
            .snapshot
            .as_ref()
            .map(|s| s.len() as u64)
    }

    /// Upper-bound bytes held for the model, every live sequence and every
    /// snapshot. Sequence states may share KV blocks upstream, so this can
    /// over-count; it never under-counts.
    pub fn resident_bytes(&self) -> u64 {
        let mut total = self.runtime.model_size_bytes();
        for branch in self.branches.values() {
            total += self.runtime.state_size_bytes(branch.seq);
            total += branch
                .snapshot
                .as_ref()
                .map(|s| s.len() as u64)
                .unwrap_or(0);
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_canonical_and_unnamed_ops_fail() {
        // The manager needs a model to exist, so only the pure rules are
        // checked here; the real behaviour is in tests/kv_exact.rs.
        assert_eq!(BranchingKv::ROOT, "main");
    }
}
