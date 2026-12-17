//! Predictive world model over grid observations + the discovery loop (M11).
//!
//! The model is memory, not weights: a table of (state, action) -> outcome
//! counts. The loop picks the action with the highest uncertainty, observes,
//! and updates. Prediction accuracy is measured only on transitions that were
//! already known, so the curve shows learning, not first-sight luck.

use crate::Rng;
use std::collections::BTreeMap;

/// Stable hash of an observation's latent state: direction + image bytes.
pub fn state_key(direction: u8, image: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut eat = |b: u8| {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    };
    eat(direction);
    for b in image {
        eat(*b);
    }
    h
}

/// Observation hash plus a bounded action history, to break aliasing when the
/// observation is partial. `cap` actions are remembered (4 bits each).
#[derive(Debug, Clone)]
pub struct StateMemory {
    history: u64,
    cap: u8,
}

impl StateMemory {
    pub fn new(cap: u8) -> Self {
        StateMemory { history: 0, cap: cap.min(16) }
    }

    fn mask(&self) -> u64 {
        if self.cap >= 16 { u64::MAX } else { (1u64 << (4 * self.cap as u32)) - 1 }
    }

    /// The memory-augmented state key for an observation hash.
    pub fn key(&self, obs_hash: u64) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in obs_hash.to_le_bytes().iter().chain(self.history.to_le_bytes().iter()) {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }

    /// Record an action; older actions fall out beyond the cap.
    pub fn push(&mut self, action: u8) {
        self.history = ((self.history << 4) | (action as u64 & 0xf)) & self.mask();
    }

    pub fn history(&self) -> u64 {
        self.history
    }
}

/// Counts for one (state, action) pair.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub visits: u32,
    pub next: BTreeMap<u64, u32>,
    pub reward_sum: f32,
}

/// What the model expects from one action in one state.
#[derive(Debug, Clone, PartialEq)]
pub struct Prediction {
    pub next_state: Option<u64>,
    pub confidence: f32,
    pub expected_reward: f32,
}

/// Count-based action-conditioned transition model.
#[derive(Debug, Clone, Default)]
pub struct WorldModel {
    table: BTreeMap<(u64, u8), Stats>,
}

impl WorldModel {
    pub fn observe(&mut self, state: u64, action: u8, next: u64, reward: f32) {
        let s = self.table.entry((state, action)).or_default();
        s.visits += 1;
        *s.next.entry(next).or_default() += 1;
        s.reward_sum += reward;
    }

    pub fn predict(&self, state: u64, action: u8) -> Prediction {
        match self.table.get(&(state, action)) {
            None => Prediction { next_state: None, confidence: 0.0, expected_reward: 0.0 },
            Some(s) => {
                let (next, count) = s.next.iter().max_by_key(|(_, c)| **c).map(|(k, c)| (*k, *c)).unwrap();
                Prediction {
                    next_state: Some(next),
                    confidence: count as f32 / s.visits as f32,
                    expected_reward: s.reward_sum / s.visits as f32,
                }
            }
        }
    }

    /// 1.0 for an unseen pair, otherwise 1 - most likely outcome probability.
    pub fn uncertainty(&self, state: u64, action: u8) -> f32 {
        match self.table.get(&(state, action)) {
            None => 1.0,
            Some(s) => 1.0 - *s.next.values().max().unwrap_or(&0) as f32 / s.visits as f32,
        }
    }

    pub fn known(&self, state: u64, action: u8) -> bool {
        self.table.contains_key(&(state, action))
    }

    pub fn visits(&self, state: u64, action: u8) -> u32 {
        self.table.get(&(state, action)).map(|s| s.visits).unwrap_or(0)
    }

    pub fn transitions(&self) -> usize {
        self.table.len()
    }

    pub fn total_visits(&self) -> u32 {
        self.table.values().map(|s| s.visits).sum()
    }
}

/// Exploration by uncertainty plus a measured prediction record.
#[derive(Debug, Clone)]
pub struct Discovery {
    pub model: WorldModel,
    rng: Rng,
    predicted: u64,
    correct: u64,
    /// prior visits (capped at 4) -> (hits, n)
    buckets: BTreeMap<u8, (u64, u64)>,
}

impl Discovery {
    pub fn new(seed: u64) -> Self {
        Discovery { model: WorldModel::default(), rng: Rng::new(seed), predicted: 0, correct: 0, buckets: BTreeMap::new() }
    }

    /// Highest-uncertainty action, random tie-break. Unseen actions win first.
    pub fn choose(&mut self, state: u64, n_actions: usize) -> u8 {
        let mut best = 0u8;
        let mut best_unc = f32::NEG_INFINITY;
        let mut best_tie = 0u64;
        for a in 0..n_actions as u8 {
            let unc = self.model.uncertainty(state, a);
            let tie = self.rng.next_u64();
            if unc > best_unc || (unc == best_unc && tie > best_tie) {
                best = a;
                best_unc = unc;
                best_tie = tie;
            }
        }
        best
    }

    /// Update the model. Returns a scored hit only when the pair was known.
    pub fn observe(&mut self, state: u64, action: u8, next: u64, reward: f32) -> Option<bool> {
        let prior = self.model.visits(state, action);
        let known = self.model.known(state, action);
        let pred = self.model.predict(state, action);
        self.model.observe(state, action, next, reward);
        if known {
            self.predicted += 1;
            let hit = pred.next_state == Some(next);
            if hit {
                self.correct += 1;
            }
            let e = self.buckets.entry(prior.min(4) as u8).or_insert((0, 0));
            e.0 += hit as u64;
            e.1 += 1;
            Some(hit)
        } else {
            None
        }
    }

    /// (prior visits capped at 4, accuracy, n) per bucket: learning vs experience.
    pub fn bucket_accuracy(&self) -> Vec<(u8, f32, u64)> {
        self.buckets.iter().map(|(b, (h, n))| (*b, *h as f32 / *n as f32, *n)).collect()
    }

    pub fn predicted(&self) -> u64 {
        self.predicted
    }

    /// Accuracy on repeated transitions, none until something repeats.
    pub fn accuracy(&self) -> Option<f32> {
        (self.predicted > 0).then(|| self.correct as f32 / self.predicted as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_key_is_stable_and_sensitive() {
        assert_eq!(state_key(1, &[1, 2, 3]), state_key(1, &[1, 2, 3]));
        assert_ne!(state_key(1, &[1, 2, 3]), state_key(2, &[1, 2, 3]));
        assert_ne!(state_key(1, &[1, 2, 3]), state_key(1, &[1, 2, 4]));
    }

    #[test]
    fn prediction_becomes_confident() {
        let mut m = WorldModel::default();
        for _ in 0..3 {
            m.observe(10, 1, 20, 0.5);
        }
        let p = m.predict(10, 1);
        assert_eq!(p.next_state, Some(20));
        assert_eq!(p.confidence, 1.0);
        assert!((p.expected_reward - 0.5).abs() < 1e-6);
        assert_eq!(m.uncertainty(10, 1), 0.0);
    }

    #[test]
    fn ambiguity_lowers_confidence() {
        let mut m = WorldModel::default();
        m.observe(1, 0, 2, 0.0);
        m.observe(1, 0, 3, 0.0);
        assert_eq!(m.predict(1, 0).confidence, 0.5);
        assert_eq!(m.uncertainty(1, 0), 0.5);
    }

    #[test]
    fn unknown_pairs_are_maximally_uncertain() {
        let m = WorldModel::default();
        assert_eq!(m.uncertainty(7, 7), 1.0);
        assert_eq!(m.predict(7, 7).next_state, None);
        assert!(!m.known(7, 7));
    }

    #[test]
    fn discovery_prefers_unseen_actions() {
        let mut d = Discovery::new(1);
        d.model.observe(5, 0, 6, 0.0);
        d.model.observe(5, 1, 7, 0.0);
        // action 2 is unseen: uncertainty 1.0 beats known deterministic pairs (0.0)
        assert_eq!(d.choose(5, 3), 2);
    }

    #[test]
    fn accuracy_counts_only_repeats() {
        let mut d = Discovery::new(2);
        assert_eq!(d.observe(1, 0, 2, 0.0), None);
        assert_eq!(d.observe(1, 0, 2, 0.0), Some(true));
        assert_eq!(d.observe(1, 0, 3, 0.0), Some(false));
        assert_eq!(d.predicted(), 2);
        assert_eq!(d.accuracy(), Some(0.5));
    }

    #[test]
    fn bucket_accuracy_tracks_experience() {
        let mut d = Discovery::new(0);
        d.observe(1, 0, 2, 0.0);
        d.observe(1, 0, 2, 0.0); // prior 1: hit
        d.observe(1, 0, 3, 0.0); // prior 2: miss
        assert_eq!(d.bucket_accuracy(), vec![(1, 1.0, 1), (2, 0.0, 1)]);
    }

    #[test]
    fn state_memory_disambiguates_by_history() {
        let obs = state_key(1, &[7, 7, 7]);
        let mut a = StateMemory::new(4);
        let mut b = StateMemory::new(4);
        assert_eq!(a.key(obs), b.key(obs), "same observation, same empty history");
        a.push(1);
        assert_ne!(a.key(obs), b.key(obs), "different history must give a different key");
        assert_eq!(a.key(obs), a.key(obs), "deterministic");
    }

    #[test]
    fn state_memory_is_bounded() {
        let mut m = StateMemory::new(2);
        m.push(1);
        m.push(2);
        let after_two = m.history();
        m.push(3);
        m.push(4);
        assert_eq!(m.history(), 0x34, "only the last two actions survive");
        assert_eq!(after_two, 0x12);
    }
}
