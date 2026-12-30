//! Predictive world model over grid observations + the discovery loop (M11).
//!
//! The model is memory, not weights: a table of (state, action) -> outcome
//! counts. The loop picks the action with the highest uncertainty, observes,
//! and updates. Prediction accuracy is measured only on transitions that were
//! already known, so the curve shows learning, not first-sight luck.

use crate::Rng;
use std::collections::{BTreeMap, VecDeque};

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
        StateMemory {
            history: 0,
            cap: cap.min(16),
        }
    }

    fn mask(&self) -> u64 {
        if self.cap >= 16 {
            u64::MAX
        } else {
            (1u64 << (4 * self.cap as u32)) - 1
        }
    }

    /// The memory-augmented state key for an observation hash.
    pub fn key(&self, obs_hash: u64) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in obs_hash
            .to_le_bytes()
            .iter()
            .chain(self.history.to_le_bytes().iter())
        {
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
            None => Prediction {
                next_state: None,
                confidence: 0.0,
                expected_reward: 0.0,
            },
            Some(s) => {
                let (next, count) = s
                    .next
                    .iter()
                    .max_by_key(|(_, c)| **c)
                    .map(|(k, c)| (*k, *c))
                    .unwrap();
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
        self.table
            .get(&(state, action))
            .map(|s| s.visits)
            .unwrap_or(0)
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
pub struct DiscoveryRun {
    pub model: WorldModel,
    rng: Rng,
    predicted: u64,
    correct: u64,
    /// prior visits (capped at 4) -> (hits, n)
    buckets: BTreeMap<u8, (u64, u64)>,
}

impl DiscoveryRun {
    pub fn new(seed: u64) -> Self {
        DiscoveryRun {
            model: WorldModel::default(),
            rng: Rng::new(seed),
            predicted: 0,
            correct: 0,
            buckets: BTreeMap::new(),
        }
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

    /// Intrinsic-reward observation (idea #10, environment as teacher):
    /// returns the scored hit plus the blended reward
    /// `reward + k * (uncertainty reduction from this observation)`.
    /// Exploring to shrink world-model uncertainty is rewarded directly;
    /// callers learning from reward (Q-learning, policy gradient) can use
    /// the blended value. The model itself stores only the extrinsic part.
    pub fn observe_curious(
        &mut self,
        state: u64,
        action: u8,
        next: u64,
        reward: f32,
        k: f32,
    ) -> (Option<bool>, f32) {
        let before = self.model.uncertainty(state, action);
        let hit = self.observe(state, action, next, reward);
        let after = self.model.uncertainty(state, action);
        (hit, reward + k * (before - after).max(0.0))
    }

    /// (prior visits capped at 4, accuracy, n) per bucket: learning vs experience.
    pub fn bucket_accuracy(&self) -> Vec<(u8, f32, u64)> {
        self.buckets
            .iter()
            .map(|(b, (h, n))| (*b, *h as f32 / *n as f32, *n))
            .collect()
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
    fn curious_observation_rewards_uncertainty_reduction() {
        let mut run = DiscoveryRun::new(7);
        // First visit: uncertainty 1.0 -> 0.0, bonus = k * 1.0.
        let (hit, blended) = run.observe_curious(10, 1, 20, 0.5, 2.0);
        assert_eq!(hit, None);
        assert!((blended - 2.5).abs() < 1e-6, "got {blended}");
        // Repeat deterministic transition: no uncertainty left to remove.
        let (hit, blended) = run.observe_curious(10, 1, 20, 0.5, 2.0);
        assert_eq!(hit, Some(true));
        assert!((blended - 0.5).abs() < 1e-6, "got {blended}");
        // Extrinsic reward stored in the model stays unblended.
        assert_eq!(run.model.predict(10, 1).expected_reward, 0.5);
    }

    #[test]
    fn discovery_prefers_unseen_actions() {
        let mut d = DiscoveryRun::new(1);
        d.model.observe(5, 0, 6, 0.0);
        d.model.observe(5, 1, 7, 0.0);
        // action 2 is unseen: uncertainty 1.0 beats known deterministic pairs (0.0)
        assert_eq!(d.choose(5, 3), 2);
    }

    #[test]
    fn accuracy_counts_only_repeats() {
        let mut d = DiscoveryRun::new(2);
        assert_eq!(d.observe(1, 0, 2, 0.0), None);
        assert_eq!(d.observe(1, 0, 2, 0.0), Some(true));
        assert_eq!(d.observe(1, 0, 3, 0.0), Some(false));
        assert_eq!(d.predicted(), 2);
        assert_eq!(d.accuracy(), Some(0.5));
    }

    #[test]
    fn bucket_accuracy_tracks_experience() {
        let mut d = DiscoveryRun::new(0);
        d.observe(1, 0, 2, 0.0);
        d.observe(1, 0, 2, 0.0); // prior 1: hit
        d.observe(1, 0, 3, 0.0); // prior 2: miss
        assert_eq!(d.bucket_accuracy(), vec![(1, 1.0, 1), (2, 0.0, 1)]);
    }

    #[test]
    fn state_memory_disambiguates_by_history() {
        let obs = state_key(1, &[7, 7, 7]);
        let mut a = StateMemory::new(4);
        let b = StateMemory::new(4);
        assert_eq!(
            a.key(obs),
            b.key(obs),
            "same observation, same empty history"
        );
        a.push(1);
        assert_ne!(
            a.key(obs),
            b.key(obs),
            "different history must give a different key"
        );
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

/// Byte-level Hamming distance with a length penalty.
pub fn hamming(a: &[u8], b: &[u8]) -> usize {
    let mut d = a.len().abs_diff(b.len());
    for (x, y) in a.iter().zip(b) {
        if x != y {
            d += 1;
        }
    }
    d
}

#[derive(Debug, Clone, PartialEq)]
struct NearestNeighborEntry {
    state: Vec<u8>,
    action: u8,
    next: Vec<u8>,
    reward: f32,
}

/// What the nearest neighbours expect.
#[derive(Debug, Clone, PartialEq)]
pub struct NearestNeighborPrediction {
    pub next: Option<Vec<u8>>,
    pub confidence: f32,
    pub expected_reward: f32,
}

/// kNN keeps only this many recent transitions. The exact table is the
/// long-term memory; this model is the generalizer.
pub const MAX_NN_ENTRIES: usize = 100_000;

/// `position_weights` scores at most this many recent transitions, so its
/// pairwise statistic stays bounded (shortcut: a sample, not every entry;
/// upgrade to an exact streaming estimator if weight precision matters).
pub const WEIGHT_SAMPLE: usize = 1_000;

/// k-nearest-neighbour transition model over state descriptors. Generalizes
/// across distinct-but-similar states, which exact-match counting cannot.
#[derive(Debug, Clone, Default)]
pub struct NearestNeighborModel {
    entries: VecDeque<NearestNeighborEntry>,
}

impl NearestNeighborModel {
    pub fn observe(&mut self, state: &[u8], action: u8, next: &[u8], reward: f32) {
        if self.entries.len() >= MAX_NN_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(NearestNeighborEntry {
            state: state.to_vec(),
            action,
            next: next.to_vec(),
            reward,
        });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn predict(&self, state: &[u8], action: u8, k: usize) -> NearestNeighborPrediction {
        let mut candidates: Vec<(usize, &NearestNeighborEntry)> = self
            .entries
            .iter()
            .filter(|e| e.action == action)
            .map(|e| (hamming(state, &e.state), e))
            .collect();
        if candidates.is_empty() {
            return NearestNeighborPrediction {
                next: None,
                confidence: 0.0,
                expected_reward: 0.0,
            };
        }
        candidates.sort_by_key(|(d, _)| *d);
        candidates.truncate(k.max(1));
        let total = candidates.len() as f32;
        let mut counts: BTreeMap<&[u8], usize> = BTreeMap::new();
        let mut reward = 0.0;
        for (_, e) in &candidates {
            *counts.entry(e.next.as_slice()).or_default() += 1;
            reward += e.reward;
        }
        let (next, count) = counts.into_iter().max_by_key(|(_, c)| *c).unwrap();
        NearestNeighborPrediction {
            next: Some(next.to_vec()),
            confidence: count as f32 / total,
            expected_reward: reward / total,
        }
    }

    pub fn uncertainty(&self, state: &[u8], action: u8, k: usize) -> f32 {
        let p = self.predict(state, action, k);
        match p.next {
            None => 1.0,
            Some(_) => 1.0 - p.confidence,
        }
    }
}

/// Exploration plus measured generalization for the NN model.
#[derive(Debug, Clone)]
pub struct NearestNeighborDiscovery {
    pub model: NearestNeighborModel,
    rng: Rng,
    k: usize,
    steps: u64,
    predicted: u64,
    correct: u64,
}

impl NearestNeighborDiscovery {
    pub fn new(seed: u64, k: usize) -> Self {
        NearestNeighborDiscovery {
            model: NearestNeighborModel::default(),
            rng: Rng::new(seed),
            k: k.max(1),
            steps: 0,
            predicted: 0,
            correct: 0,
        }
    }

    pub fn choose(&mut self, state: &[u8], n_actions: usize) -> u8 {
        let mut best = 0u8;
        let mut best_unc = f32::NEG_INFINITY;
        let mut best_tie = 0u64;
        for a in 0..n_actions as u8 {
            let unc = self.model.uncertainty(state, a, self.k);
            let tie = self.rng.next_u64();
            if unc > best_unc || (unc == best_unc && tie > best_tie) {
                best = a;
                best_unc = unc;
                best_tie = tie;
            }
        }
        best
    }

    /// Score only when at least one same-action neighbour existed.
    pub fn observe(&mut self, state: &[u8], action: u8, next: &[u8], reward: f32) -> Option<bool> {
        let pred = self.model.predict(state, action, self.k);
        let known = pred.next.is_some();
        self.model.observe(state, action, next, reward);
        self.steps += 1;
        if known {
            self.predicted += 1;
            let hit = pred.next.as_deref() == Some(next);
            if hit {
                self.correct += 1;
            }
            Some(hit)
        } else {
            None
        }
    }

    pub fn predicted(&self) -> u64 {
        self.predicted
    }

    pub fn accuracy(&self) -> Option<f32> {
        (self.predicted > 0).then(|| self.correct as f32 / self.predicted as f32)
    }

    /// Fraction of steps where a prediction was possible.
    pub fn coverage(&self) -> f32 {
        if self.steps == 0 {
            0.0
        } else {
            self.predicted as f32 / self.steps as f32
        }
    }
}

#[cfg(test)]
mod nn_tests {
    use super::*;

    #[test]
    fn hamming_counts_differences_and_length_penalty() {
        assert_eq!(hamming(&[1, 2, 3], &[1, 2, 3]), 0);
        assert_eq!(hamming(&[1, 2, 3], &[1, 9, 3]), 1);
        assert_eq!(hamming(&[1, 2], &[1, 2, 3]), 1);
    }

    #[test]
    fn nn_generalizes_from_a_near_neighbour() {
        let mut m = NearestNeighborModel::default();
        m.observe(&[0, 0, 0], 1, &[9, 9], 1.0);
        m.observe(&[0, 0, 1], 1, &[9, 9], 1.0);
        // Never seen exactly, but one byte away from both entries.
        let p = m.predict(&[0, 0, 2], 1, 2);
        assert_eq!(p.next, Some(vec![9, 9]));
        assert_eq!(p.confidence, 1.0);
    }

    #[test]
    fn nn_refuses_without_candidates() {
        let m = NearestNeighborModel::default();
        assert_eq!(m.predict(&[1], 3, 5).next, None);
        assert_eq!(m.uncertainty(&[1], 3, 5), 1.0);
    }

    #[test]
    fn nn_discovery_scores_only_known() {
        let mut d = NearestNeighborDiscovery::new(1, 2);
        assert_eq!(d.observe(&[0], 0, &[1], 0.0), None);
        assert_eq!(d.observe(&[0], 0, &[1], 0.0), Some(true));
        assert_eq!(d.accuracy(), Some(1.0));
        assert_eq!(d.coverage(), 0.5);
    }

    #[test]
    fn nn_memory_is_bounded_to_the_recent_entries() {
        let mut m = NearestNeighborModel::default();
        for i in 0..(MAX_NN_ENTRIES + 10) {
            m.observe(&[(i % 251) as u8], 0, &[1], 0.0);
        }
        assert_eq!(
            m.len(),
            MAX_NN_ENTRIES,
            "memory must not grow without bound"
        );
    }
}

/// Hash a raw state descriptor for the exact-match table.
pub fn desc_hash(desc: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in desc {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Exact-match first, nearest-neighbour fallback. Keeps both models and
/// reports which source answered and how accurate each one is.
#[derive(Debug, Clone)]
pub struct HybridDiscovery {
    pub exact: WorldModel,
    pub nn: NearestNeighborModel,
    rng: Rng,
    k: usize,
    exact_n: u64,
    exact_correct: u64,
    nn_n: u64,
    nn_correct: u64,
    /// prior exact visits (capped at 4) -> (hits, n); 0 means the NN answered.
    buckets: BTreeMap<u8, (u64, u64)>,
}

impl HybridDiscovery {
    pub fn new(seed: u64, k: usize) -> Self {
        HybridDiscovery {
            exact: WorldModel::default(),
            nn: NearestNeighborModel::default(),
            rng: Rng::new(seed),
            k: k.max(1),
            exact_n: 0,
            exact_correct: 0,
            nn_n: 0,
            nn_correct: 0,
            buckets: BTreeMap::new(),
        }
    }

    pub fn choose(&mut self, state: &[u8], n_actions: usize) -> u8 {
        let key = desc_hash(state);
        let mut best = 0u8;
        let mut best_unc = f32::NEG_INFINITY;
        let mut best_tie = 0u64;
        for a in 0..n_actions as u8 {
            let unc = if self.exact.known(key, a) {
                self.exact.uncertainty(key, a)
            } else {
                self.nn.uncertainty(state, a, self.k)
            };
            let tie = self.rng.next_u64();
            if unc > best_unc || (unc == best_unc && tie > best_tie) {
                best = a;
                best_unc = unc;
                best_tie = tie;
            }
        }
        best
    }

    /// Exact match answers when the pair is known; otherwise NN. Returns a hit
    /// only when some model had a prediction.
    pub fn observe(&mut self, state: &[u8], action: u8, next: &[u8], reward: f32) -> Option<bool> {
        let key = desc_hash(state);
        let next_key = desc_hash(next);
        let prior = self.exact.visits(key, action);
        let hit = if self.exact.known(key, action) {
            let ok = self.exact.predict(key, action).next_state == Some(next_key);
            self.exact_n += 1;
            if ok {
                self.exact_correct += 1;
            }
            Some(ok)
        } else {
            match self.nn.predict(state, action, self.k).next {
                None => None,
                Some(p) => {
                    let ok = p == next;
                    self.nn_n += 1;
                    if ok {
                        self.nn_correct += 1;
                    }
                    Some(ok)
                }
            }
        };
        if let Some(h) = hit {
            let e = self.buckets.entry(prior.min(4) as u8).or_insert((0, 0));
            e.0 += h as u64;
            e.1 += 1;
        }
        self.exact.observe(key, action, next_key, reward);
        self.nn.observe(state, action, next, reward);
        hit
    }

    pub fn predicted(&self) -> u64 {
        self.exact_n + self.nn_n
    }

    pub fn accuracy(&self) -> Option<f32> {
        let n = self.predicted();
        (n > 0).then(|| (self.exact_correct + self.nn_correct) as f32 / n as f32)
    }

    pub fn exact_accuracy(&self) -> Option<f32> {
        (self.exact_n > 0).then(|| self.exact_correct as f32 / self.exact_n as f32)
    }

    pub fn nn_accuracy(&self) -> Option<f32> {
        (self.nn_n > 0).then(|| self.nn_correct as f32 / self.nn_n as f32)
    }

    pub fn exact_predictions(&self) -> u64 {
        self.exact_n
    }

    pub fn nn_predictions(&self) -> u64 {
        self.nn_n
    }

    pub fn bucket_accuracy(&self) -> Vec<(u8, f32, u64)> {
        self.buckets
            .iter()
            .map(|(b, (h, n))| (*b, *h as f32 / *n as f32, *n))
            .collect()
    }
}

#[cfg(test)]
mod hybrid_tests {
    use super::*;

    #[test]
    fn hybrid_prefers_exact_then_falls_back() {
        let mut d = HybridDiscovery::new(1, 3);
        // First sight: no exact entry, NN has no candidates either.
        assert_eq!(d.observe(&[1, 2], 0, &[3, 4], 0.0), None);
        // Second sight of the exact same pair: exact answers.
        assert_eq!(d.observe(&[1, 2], 0, &[3, 4], 0.0), Some(true));
        assert_eq!(d.exact_predictions(), 1);
        assert_eq!(d.nn_predictions(), 0);
        // A similar but unseen state: NN answers.
        let hit = d.observe(&[1, 3], 0, &[3, 4], 0.0);
        assert_eq!(hit, Some(true));
        assert_eq!(d.nn_predictions(), 1);
    }

    #[test]
    fn hybrid_buckets_separate_nn_from_exact() {
        let mut d = HybridDiscovery::new(2, 2);
        d.observe(&[0], 1, &[9], 0.0); // no prediction, seeds exact + nn
        d.observe(&[0], 1, &[9], 0.0); // exact, prior 1
        d.observe(&[5], 1, &[9], 0.0); // nn fallback, prior 0
        let buckets = d.bucket_accuracy();
        assert!(buckets.iter().any(|(b, _, n)| *b == 0 && *n == 1));
        assert!(buckets.iter().any(|(b, _, n)| *b == 1 && *n == 1));
    }

    #[test]
    fn hybrid_accuracy_aggregates() {
        let mut d = HybridDiscovery::new(3, 1);
        d.observe(&[0], 0, &[1], 0.0);
        d.observe(&[0], 0, &[1], 0.0);
        d.observe(&[7], 0, &[1], 0.0); // nn predicts [1] correctly
        assert_eq!(d.accuracy(), Some(1.0));
        assert_eq!(d.exact_accuracy(), Some(1.0));
        assert_eq!(d.nn_accuracy(), Some(1.0));
    }
}

/// Region-restricted descriptor: direction plus the 3x3 cell neighbourhood
/// around the agent (centre of an egocentric view). Far cells are ignored, so
/// similarity reflects local state instead of the whole frame.
pub fn region_descriptor(
    direction: u8,
    image: &[u8],
    width: usize,
    height: usize,
    channels: usize,
) -> Vec<u8> {
    // MiniGrid places the agent at (width / 2, height - 1), facing "up" in
    // the rotated view. The region must be centred on the agent, not the view.
    let (cx, cy) = (width / 2, height.saturating_sub(1));
    let mut out = vec![direction];
    for y in cy.saturating_sub(1)..=(cy + 1).min(height.saturating_sub(1)) {
        for x in cx.saturating_sub(1)..=(cx + 1).min(width.saturating_sub(1)) {
            for c in 0..channels {
                out.push(
                    image
                        .get((x * height + y) * channels + c)
                        .copied()
                        .unwrap_or(0),
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod region_tests {
    use super::*;

    #[test]
    fn region_descriptor_has_expected_size() {
        let img = vec![0u8; 7 * 7 * 3];
        // The agent sits on the bottom row, so its patch is 3 x 2 cells.
        assert_eq!(region_descriptor(1, &img, 7, 7, 3).len(), 1 + 6 * 3);
    }

    #[test]
    fn region_is_centred_on_the_agent() {
        let plain = vec![0u8; 7 * 7 * 3];
        // (3,3) is the view centre, three cells ahead of the agent: ignored.
        let mut view_centre = plain.clone();
        view_centre[((3 * 7) + 3) * 3] = 9;
        assert_eq!(
            region_descriptor(0, &plain, 7, 7, 3),
            region_descriptor(0, &view_centre, 7, 7, 3),
            "the old view-centre patch must no longer be sampled"
        );
        // (3,5) is directly ahead of the agent at (3,6): seen.
        let mut ahead = plain.clone();
        ahead[((3 * 7) + 5) * 3] = 9;
        assert_ne!(
            region_descriptor(0, &plain, 7, 7, 3),
            region_descriptor(0, &ahead, 7, 7, 3),
            "the cell in front of the agent must be sampled"
        );
    }

    #[test]
    fn region_ignores_far_cells() {
        let a = vec![0u8; 7 * 7 * 3];
        let mut b = a.clone();
        b[0] = 9; // far corner (0,0)
        assert_eq!(
            region_descriptor(0, &a, 7, 7, 3),
            region_descriptor(0, &b, 7, 7, 3)
        );
    }

    #[test]
    fn region_direction_matters() {
        let img = vec![0u8; 7 * 7 * 3];
        assert_ne!(
            region_descriptor(0, &img, 7, 7, 3),
            region_descriptor(1, &img, 7, 7, 3)
        );
    }
}

/// A generalized transition rule induced from repeated (state, action) -> next
/// observations. `mask` marks the descriptor positions that determine `next`.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionRule {
    pub action: u8,
    pub mask: Vec<bool>,
    pub pattern: Vec<u8>,
    pub next: Vec<u8>,
    pub support: u32,
}

impl TransitionRule {
    pub fn specificity(&self) -> usize {
        self.mask.iter().filter(|m| **m).count()
    }

    pub fn matches(&self, state: &[u8]) -> bool {
        self.mask.len() == state.len()
            && self
                .mask
                .iter()
                .zip(state)
                .enumerate()
                .all(|(i, (m, v))| !*m || self.pattern[i] == *v)
    }
}

/// Compact, executable method memory induced from transition counts.
#[derive(Debug, Clone, Default)]
pub struct TransitionRuleMemory {
    methods: Vec<TransitionRule>,
}

impl TransitionRuleMemory {
    /// Group transitions by (action, next) and generalize each group: a position
    /// is kept in the mask only when every member agrees on its value.
    pub fn induce(model: &NearestNeighborModel, min_support: u32, max_methods: usize) -> Self {
        let max_len = model
            .entries
            .iter()
            .map(|e| e.state.len())
            .max()
            .unwrap_or(0);
        let groups: Vec<Vec<usize>> = (0..max_len).map(|i| vec![i]).collect();
        Self::induce_with_groups(model, min_support, max_methods, &groups)
    }

    /// Same induction, but positions are bundled into structural groups (e.g.
    /// one group per image cell). A group is kept whole or dropped whole: a
    /// cell either matches exactly or is ignored, never half-matched.
    pub fn induce_with_groups(
        model: &NearestNeighborModel,
        min_support: u32,
        max_methods: usize,
        groups: &[Vec<usize>],
    ) -> Self {
        let mut grouped: BTreeMap<(u8, Vec<u8>), Vec<&NearestNeighborEntry>> = BTreeMap::new();
        for e in &model.entries {
            grouped
                .entry((e.action, e.next.clone()))
                .or_default()
                .push(e);
        }
        let mut methods = Vec::new();
        for ((action, next), entries) in grouped {
            if entries.len() < min_support as usize {
                continue;
            }
            let len = entries[0].state.len();
            if entries.iter().any(|e| e.state.len() != len) {
                continue;
            }
            let mut mask = vec![false; len];
            let mut pattern = vec![0u8; len];
            for group in groups {
                if group.iter().any(|i| *i >= len) {
                    continue;
                }
                let agree = group
                    .iter()
                    .all(|i| entries.iter().all(|e| e.state[*i] == entries[0].state[*i]));
                if agree {
                    for i in group {
                        mask[*i] = true;
                        pattern[*i] = entries[0].state[*i];
                    }
                }
            }
            if !mask.iter().any(|m| *m) {
                continue; // would match everything: not a method
            }
            methods.push(TransitionRule {
                action,
                mask,
                pattern,
                next,
                support: entries.len() as u32,
            });
        }
        methods.sort_by(|a, b| {
            b.support
                .cmp(&a.support)
                .then(b.specificity().cmp(&a.specificity()))
        });
        methods.truncate(max_methods);
        TransitionRuleMemory { methods }
    }

    pub fn len(&self) -> usize {
        self.methods.len()
    }

    pub fn is_empty(&self) -> bool {
        self.methods.is_empty()
    }

    /// Most specific matching method, then highest support.
    pub fn predict(&self, state: &[u8], action: u8) -> Option<&TransitionRule> {
        self.methods
            .iter()
            .filter(|m| m.action == action && m.matches(state))
            .max_by_key(|m| (m.specificity(), m.support))
    }
}

#[cfg(test)]
mod method_tests {
    use super::*;

    fn train_model() -> NearestNeighborModel {
        let mut m = NearestNeighborModel::default();
        // Same action and outcome from two states differing only in the last byte.
        m.observe(&[1, 2, 9], 0, &[7, 7], 0.0);
        m.observe(&[1, 2, 8], 0, &[7, 7], 0.0);
        m.observe(&[1, 2, 3], 0, &[7, 7], 0.0);
        m
    }

    #[test]
    fn induced_method_drops_irrelevant_positions() {
        let mem = TransitionRuleMemory::induce(&train_model(), 2, 100);
        assert_eq!(mem.len(), 1);
        let m = mem.predict(&[1, 2, 55], 0).unwrap();
        assert_eq!(m.mask, vec![true, true, false]);
        assert_eq!(m.pattern, vec![1, 2, 0]);
        assert_eq!(m.next, vec![7, 7]);
        assert_eq!(m.support, 3);
    }

    #[test]
    fn method_generalizes_where_exact_has_no_entry() {
        let model = train_model();
        let mem = TransitionRuleMemory::induce(&model, 2, 100);
        let unseen = [1, 2, 77];
        assert!(!model.entries.iter().any(|e| e.state == unseen));
        assert!(mem.predict(&unseen, 0).is_some());
        assert!(mem.predict(&[9, 9, 9], 0).is_none());
        assert!(mem.predict(&[1, 2, 9], 1).is_none(), "action must match");
    }

    #[test]
    fn low_support_groups_are_not_methods() {
        let mut m = NearestNeighborModel::default();
        m.observe(&[1], 0, &[2], 0.0);
        assert!(TransitionRuleMemory::induce(&m, 2, 100).is_empty());
    }

    #[test]
    fn most_specific_method_wins() {
        let mut m = NearestNeighborModel::default();
        for _ in 0..5 {
            m.observe(&[1, 0], 0, &[9], 0.0);
        }
        for _ in 0..2 {
            m.observe(&[1, 1], 0, &[8], 0.0);
        }
        let mem = TransitionRuleMemory::induce(&m, 2, 100);
        assert_eq!(mem.predict(&[1, 0], 0).unwrap().next, vec![9]);
        assert_eq!(mem.predict(&[1, 1], 0).unwrap().next, vec![8]);
        assert!(
            mem.predict(&[1, 2], 0).is_none(),
            "a specific method must not match a different state"
        );
    }

    #[test]
    fn support_breaks_ties_between_conflicting_methods() {
        let mut m = NearestNeighborModel::default();
        for _ in 0..3 {
            m.observe(&[1, 0], 0, &[9], 0.0);
        }
        for _ in 0..2 {
            m.observe(&[1, 0], 0, &[8], 0.0);
        }
        let mem = TransitionRuleMemory::induce(&m, 2, 100);
        assert_eq!(
            mem.predict(&[1, 0], 0).unwrap().next,
            vec![9],
            "higher support wins the tie"
        );
    }
}

#[cfg(test)]
mod structural_tests {
    use super::*;

    #[test]
    fn structural_groups_keep_or_drop_whole_cells() {
        let mut m = NearestNeighborModel::default();
        // Two entries: cell [1,2] differs in its first byte, agrees in its second.
        m.observe(&[0, 1, 5], 0, &[9], 0.0);
        m.observe(&[0, 2, 5], 0, &[9], 0.0);
        let groups = vec![vec![0usize], vec![1, 2]];
        let mem = TransitionRuleMemory::induce_with_groups(&m, 2, 100, &groups);
        let method = mem.predict(&[0, 7, 5], 0).unwrap();
        // Direction kept; the whole cell is dropped although byte 2 agreed.
        assert_eq!(method.mask, vec![true, false, false]);
        // Byte-wise induction would have kept byte 2.
        let bytewise = TransitionRuleMemory::induce(&m, 2, 100);
        assert_eq!(
            bytewise.predict(&[0, 7, 5], 0).unwrap().mask,
            vec![true, false, true]
        );
    }
}

/// Per-position informativeness weights learned from the transition table.
///
/// For every pair of same-action entries: if agreeing at position p makes the
/// next state agree more often than disagreeing at p does, p gets weight.
/// Raw Hamming treats every byte as equally important; this measures it.
pub fn position_weights(model: &NearestNeighborModel) -> Vec<f32> {
    // Bounded recent sample: the pairwise statistic is O(sample^2 * positions).
    let recent: Vec<&NearestNeighborEntry> =
        model.entries.iter().rev().take(WEIGHT_SAMPLE).collect();
    let n = recent.first().map(|e| e.state.len()).unwrap_or(0);
    let mut weights = vec![0.0f32; n];
    if n == 0 {
        return weights;
    }
    let mut by_action: BTreeMap<u8, Vec<&NearestNeighborEntry>> = BTreeMap::new();
    for e in recent {
        by_action.entry(e.action).or_default().push(e);
    }
    let mut groups = 0.0f32;
    for entries in by_action.values() {
        if entries.len() < 2 {
            continue;
        }
        groups += 1.0;
        let mut same = vec![0u64; n];
        let mut same_next = vec![0u64; n];
        let mut diff = vec![0u64; n];
        let mut diff_next = vec![0u64; n];
        for i in 0..entries.len() {
            for j in i + 1..entries.len() {
                let next_same = entries[i].next == entries[j].next;
                for p in 0..n {
                    if entries[i].state[p] == entries[j].state[p] {
                        same[p] += 1;
                        if next_same {
                            same_next[p] += 1;
                        }
                    } else {
                        diff[p] += 1;
                        if next_same {
                            diff_next[p] += 1;
                        }
                    }
                }
            }
        }
        for p in 0..n {
            let a = if same[p] > 0 {
                same_next[p] as f32 / same[p] as f32
            } else {
                0.0
            };
            let b = if diff[p] > 0 {
                diff_next[p] as f32 / diff[p] as f32
            } else {
                0.0
            };
            weights[p] += (a - b).max(0.0);
        }
    }
    if groups > 0.0 {
        for w in &mut weights {
            *w /= groups;
        }
    }
    weights
}

/// Hamming distance with per-position weights.
pub fn weighted_hamming(a: &[u8], b: &[u8], w: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .enumerate()
        .map(|(i, (x, y))| {
            if x != y {
                w.get(i).copied().unwrap_or(1.0)
            } else {
                0.0
            }
        })
        .sum()
}

impl NearestNeighborModel {
    /// k-NN with a learned metric instead of unweighted Hamming.
    pub fn predict_weighted(
        &self,
        state: &[u8],
        action: u8,
        k: usize,
        w: &[f32],
    ) -> NearestNeighborPrediction {
        let mut candidates: Vec<(f32, &NearestNeighborEntry)> = self
            .entries
            .iter()
            .filter(|e| e.action == action)
            .map(|e| (weighted_hamming(state, &e.state, w), e))
            .collect();
        if candidates.is_empty() {
            return NearestNeighborPrediction {
                next: None,
                confidence: 0.0,
                expected_reward: 0.0,
            };
        }
        candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        candidates.truncate(k.max(1));
        let total = candidates.len() as f32;
        let mut counts: BTreeMap<&[u8], usize> = BTreeMap::new();
        let mut reward = 0.0;
        for (_, e) in &candidates {
            *counts.entry(e.next.as_slice()).or_default() += 1;
            reward += e.reward;
        }
        let (next, count) = counts.into_iter().max_by_key(|(_, c)| *c).unwrap();
        NearestNeighborPrediction {
            next: Some(next.to_vec()),
            confidence: count as f32 / total,
            expected_reward: reward / total,
        }
    }
}

#[cfg(test)]
mod metric_tests {
    use super::*;

    #[test]
    fn weights_favor_predictive_positions() {
        let mut m = NearestNeighborModel::default();
        // Position 0 determines the next state; position 1 is noise.
        for i in 0..10u8 {
            let next = if i % 2 == 0 { vec![1u8] } else { vec![2u8] };
            m.observe(&[i % 2, i], 0, &next, 0.0);
        }
        let w = position_weights(&m);
        assert!(w[0] > w[1], "position 0 must outweigh noise: {w:?}");
    }

    #[test]
    fn weighted_hamming_respects_weights() {
        let w = vec![10.0f32, 0.0];
        assert_eq!(weighted_hamming(&[1, 1], &[2, 1], &w), 10.0);
        assert_eq!(weighted_hamming(&[1, 1], &[1, 2], &w), 0.0);
    }

    #[test]
    fn weighted_prediction_beats_noise() {
        let mut m = NearestNeighborModel::default();
        for i in 0..10u8 {
            let next = if i % 2 == 0 { vec![1u8] } else { vec![2u8] };
            m.observe(&[i % 2, i], 0, &next, 0.0);
        }
        let w = position_weights(&m);
        let p = m.predict_weighted(&[0, 99], 0, 1, &w);
        assert_eq!(p.next, Some(vec![1]));
    }

    #[test]
    fn position_weights_use_a_bounded_recent_sample() {
        let mut m = NearestNeighborModel::default();
        for i in 0..(WEIGHT_SAMPLE + 100) {
            m.observe(
                &[(i % 7) as u8, (i % 13) as u8],
                (i % 2) as u8,
                &[(i % 3) as u8],
                0.0,
            );
        }
        let mut edited = m.clone();
        // Change only the oldest entry: it is outside the sample window.
        edited.entries[0].next = vec![9];
        assert_eq!(position_weights(&m), position_weights(&edited));
    }
}

/// Order-invariant slot descriptor: the multiset of 3-byte cell tuples in the
/// 3x3 neighbourhood, sorted. Same cells in any arrangement give the same key,
/// so it tests whether spatial arrangement matters for prediction.
pub fn slot_descriptor(
    direction: u8,
    image: &[u8],
    width: usize,
    height: usize,
    channels: usize,
) -> Vec<u8> {
    // Same agent-centred patch as `region_descriptor`: MiniGrid puts the
    // agent at (width / 2, height - 1), so the two descriptors stay comparable.
    let (cx, cy) = (width / 2, height.saturating_sub(1));
    let mut cells: Vec<[u8; 3]> = Vec::new();
    for y in cy.saturating_sub(1)..=(cy + 1).min(height.saturating_sub(1)) {
        for x in cx.saturating_sub(1)..=(cx + 1).min(width.saturating_sub(1)) {
            let mut cell = [0u8; 3];
            for (c, slot) in cell.iter_mut().enumerate().take(channels.min(3)) {
                *slot = image
                    .get((x * height + y) * channels + c)
                    .copied()
                    .unwrap_or(0);
            }
            cells.push(cell);
        }
    }
    cells.sort();
    let mut out = vec![direction];
    for cell in cells {
        out.extend_from_slice(&cell);
    }
    out
}

#[cfg(test)]
mod slot_tests {
    use super::*;

    #[test]
    fn slot_descriptor_is_permutation_invariant() {
        let mut img = vec![0u8; 7 * 7 * 3];
        // two distinct cells inside the agent-centred patch
        img[((3 * 7) + 5) * 3] = 5;
        img[((2 * 7) + 6) * 3] = 9;
        let a = slot_descriptor(0, &img, 7, 7, 3);
        // swap the two cells
        let mut img2 = vec![0u8; 7 * 7 * 3];
        img2[((3 * 7) + 5) * 3] = 9;
        img2[((2 * 7) + 6) * 3] = 5;
        let b = slot_descriptor(0, &img2, 7, 7, 3);
        assert_eq!(a, b);
        assert_eq!(a.len(), 1 + 6 * 3);
    }

    #[test]
    fn slot_descriptor_indexes_x_then_y() {
        let mut img = vec![0u8; 7 * 7 * 3];
        img[((2 * 7) + 5) * 3] = 5; // [x][y][c]: x=2, y=5 (inside the patch)
        let d = slot_descriptor(0, &img, 7, 7, 3);
        assert!(
            d.windows(3).any(|w| w[0] == 5),
            "a marker at [x][y] must be read as [x][y], got {d:?}"
        );
    }
}

/// Object-centric descriptor for MiniGrid views: direction plus, for the
/// nearest key, door and goal, the offset from the agent (clipped to the
/// view) and the door's state byte. 255 marks an absent object.
///
/// MiniGrid puts the agent at `(width / 2, height - 1)` of its rotated view,
/// facing "up", so `dx` is right and `dy` is backwards (`dy < 0` is ahead).
pub fn object_descriptor(
    direction: u8,
    image: &[u8],
    width: usize,
    height: usize,
    channels: usize,
) -> Vec<u8> {
    // MiniGrid object ids: 4 door, 5 key, 8 goal.
    object_descriptor_for(direction, image, width, height, channels, &[5, 4, 8])
}

/// Same as `object_descriptor`, for an explicit object list (for example
/// adding ball 6 and box 7).
pub fn object_descriptor_for(
    direction: u8,
    image: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    targets: &[u8],
) -> Vec<u8> {
    let (cx, cy) = ((width / 2) as isize, height as isize - 1);
    let mut out = vec![direction];
    for target in targets.iter().copied() {
        let mut best: Option<(isize, isize, u8)> = None;
        for y in 0..height {
            for x in 0..width {
                // MiniGrid encodes images as [x][y][channel].
                let obj = image.get((x * height + y) * channels).copied().unwrap_or(0);
                if obj != target {
                    continue;
                }
                let dx = x as isize - cx;
                let dy = y as isize - cy;
                let state = if channels > 2 {
                    image
                        .get((x * height + y) * channels + 2)
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                };
                if best
                    .map(|(bx, by, _)| dx * dx + dy * dy < bx * bx + by * by)
                    .unwrap_or(true)
                {
                    best = Some((dx, dy, state));
                }
            }
        }
        match best {
            Some((dx, dy, st)) => {
                out.push((dx + 3).clamp(0, 6) as u8);
                out.push((dy + 3).clamp(0, 6) as u8);
                out.push(if target == 4 { st } else { 0 });
            }
            None => out.extend([255u8, 255u8, 0u8]),
        }
    }
    out
}

#[cfg(test)]
mod object_tests {
    use super::*;

    fn blank() -> Vec<u8> {
        let mut img = vec![0u8; 7 * 7 * 3];
        for i in 0..49 {
            img[i * 3] = 1; // empty
        }
        img
    }

    fn put(img: &mut [u8], x: usize, y: usize, obj: u8, state: u8) {
        let i = (x * 7 + y) * 3;
        img[i] = obj;
        img[i + 2] = state;
    }

    #[test]
    fn offsets_are_relative_to_the_agent() {
        let mut img = blank();
        put(&mut img, 5, 3, 5, 0); // key two cells to the right
        put(&mut img, 1, 1, 4, 2); // locked door up-left
        let d = object_descriptor(0, &img, 7, 7, 3);
        assert_eq!(d.len(), 10);
        assert_eq!(&d[1..4], &[5, 0, 0], "key dx=+2 -> 5, dy=-3 (ahead) -> 0");
        assert_eq!(
            &d[4..7],
            &[1, 0, 2],
            "door dx=-2 -> 1, dy=-5 clamped -> 0, state 2"
        );
    }

    #[test]
    fn absent_objects_are_marked() {
        let img = blank();
        let d = object_descriptor(1, &img, 7, 7, 3);
        assert_eq!(&d[1..4], &[255, 255, 0]);
        assert_eq!(d[0], 1);
    }

    #[test]
    fn nearest_instance_wins() {
        let mut img = blank();
        put(&mut img, 4, 3, 8, 0); // goal adjacent
        put(&mut img, 0, 0, 8, 0); // goal far away
        let d = object_descriptor(0, &img, 7, 7, 3);
        assert_eq!(&d[7..9], &[4, 0], "nearest goal: dx=+1 -> 4, dy=-3 -> 0");
    }
}
