//! Tabular Q-learning over hashed state descriptors (M11).
//!
//! Training without weight updates: values live in memory, updated from
//! experience. This is the policy-learning counterpart of the world model.

use std::collections::BTreeMap;

/// Action values keyed by (state hash, action).
#[derive(Debug, Clone)]
pub struct QTable {
    q: BTreeMap<(u64, u8), f32>,
    pub alpha: f32,
    pub gamma: f32,
}

impl QTable {
    pub fn new(alpha: f32, gamma: f32) -> Self {
        QTable {
            q: BTreeMap::new(),
            alpha,
            gamma,
        }
    }

    pub fn value(&self, state: u64, action: u8) -> f32 {
        self.q.get(&(state, action)).copied().unwrap_or(0.0)
    }

    pub fn len(&self) -> usize {
        self.q.len()
    }

    pub fn is_empty(&self) -> bool {
        self.q.is_empty()
    }

    /// Highest-value action; ties go to the lowest action index.
    pub fn best_action(&self, state: u64, n_actions: usize) -> u8 {
        let mut best = 0u8;
        for a in 1..n_actions as u8 {
            if self.value(state, a) > self.value(state, best) {
                best = a;
            }
        }
        best
    }

    pub fn max_value(&self, state: u64, n_actions: usize) -> f32 {
        self.value(state, self.best_action(state, n_actions))
    }

    /// Update toward an explicit target (semi-MDP options already applied
    /// their own discount to the return).
    pub fn update_target(&mut self, state: u64, action: u8, target: f32) {
        let entry = self.q.entry((state, action)).or_insert(0.0);
        *entry += self.alpha * (target - *entry);
    }

    /// One Q-learning update. `next_state` is None at a terminal transition.
    pub fn update(
        &mut self,
        state: u64,
        action: u8,
        reward: f32,
        next_state: Option<u64>,
        n_actions: usize,
    ) {
        let bootstrap = next_state
            .map(|s| self.max_value(s, n_actions))
            .unwrap_or(0.0);
        let target = reward + self.gamma * bootstrap;
        let entry = self.q.entry((state, action)).or_insert(0.0);
        *entry += self.alpha * (target - *entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_moves_toward_reward() {
        let mut q = QTable::new(0.5, 0.9);
        q.update(1, 2, 1.0, None, 4);
        assert_eq!(q.value(1, 2), 0.5);
        q.update(1, 2, 1.0, None, 4);
        assert_eq!(q.value(1, 2), 0.75);
    }

    #[test]
    fn bootstraps_from_next_state() {
        let mut q = QTable::new(0.5, 0.5);
        q.update(2, 0, 10.0, None, 4); // q(2,0) = 5
        q.update(1, 0, 0.0, Some(2), 4); // target = 0.5 * 5 = 2.5 -> 1.25
        assert_eq!(q.value(1, 0), 1.25);
    }

    #[test]
    fn best_action_breaks_ties_low() {
        let q = QTable::new(0.1, 0.9);
        assert_eq!(q.best_action(9, 4), 0, "all zero -> lowest action");
    }

    #[test]
    fn best_action_picks_max() {
        let mut q = QTable::new(0.5, 0.9);
        q.update(3, 0, 1.0, None, 4);
        q.update(3, 2, 2.0, None, 4);
        assert_eq!(q.best_action(3, 4), 2);
        assert_eq!(q.max_value(3, 4), 1.0);
    }
}

/// Linear function approximation over state features, one weight row per
/// action. A local learning rule (TD update on a small head), not base-model
/// weight training; justified by the tabular learner's failure on DoorKey.
#[derive(Debug, Clone)]
pub struct LinearQ {
    w: Vec<f32>,
    n_features: usize,
    n_actions: usize,
    pub alpha: f32,
    pub gamma: f32,
}

impl LinearQ {
    pub fn new(n_features: usize, n_actions: usize, alpha: f32, gamma: f32) -> Self {
        LinearQ {
            w: vec![0.0; n_features * n_actions],
            n_features,
            n_actions,
            alpha,
            gamma,
        }
    }

    pub fn value(&self, features: &[f32], action: u8) -> f32 {
        if action as usize >= self.n_actions {
            return 0.0;
        }
        let base = action as usize * self.n_features;
        features
            .iter()
            .take(self.n_features)
            .enumerate()
            .map(|(i, f)| self.w[base + i] * f)
            .sum()
    }

    pub fn best_action(&self, features: &[f32], n_actions: usize) -> u8 {
        let mut best = 0u8;
        for a in 1..n_actions as u8 {
            if self.value(features, a) > self.value(features, best) {
                best = a;
            }
        }
        best
    }

    pub fn max_value(&self, features: &[f32], n_actions: usize) -> f32 {
        self.value(features, self.best_action(features, n_actions))
    }

    pub fn update(
        &mut self,
        features: &[f32],
        action: u8,
        reward: f32,
        next_features: Option<&[f32]>,
        n_actions: usize,
    ) {
        if action as usize >= self.n_actions {
            return;
        }
        let q = self.value(features, action);
        let bootstrap = next_features
            .map(|f| self.max_value(f, n_actions))
            .unwrap_or(0.0);
        let target = reward + self.gamma * bootstrap;
        let delta = self.alpha * (target - q);
        let base = action as usize * self.n_features;
        for (i, f) in features.iter().take(self.n_features).enumerate() {
            self.w[base + i] += delta * f;
        }
    }

    pub fn weights(&self) -> &[f32] {
        &self.w
    }
}

#[cfg(test)]
mod linear_tests {
    use super::*;

    #[test]
    fn zero_weights_predict_zero() {
        let q = LinearQ::new(3, 7, 0.1, 0.9);
        assert_eq!(q.value(&[1.0, 2.0, 3.0], 2), 0.0);
        assert_eq!(q.best_action(&[1.0, 2.0, 3.0], 7), 0);
    }

    #[test]
    fn update_moves_toward_reward() {
        let mut q = LinearQ::new(2, 7, 0.5, 0.9);
        let f = [1.0, 0.0];
        q.update(&f, 1, 1.0, None, 7);
        assert!((q.value(&f, 1) - 0.5).abs() < 1e-6);
        q.update(&f, 1, 1.0, None, 7);
        assert!((q.value(&f, 1) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn generalizes_across_similar_features() {
        let mut q = LinearQ::new(2, 7, 0.5, 0.9);
        for _ in 0..20 {
            q.update(&[1.0, 0.0], 0, 1.0, None, 7);
        }
        // Similar feature vector shares most of the learned value.
        assert!(q.value(&[0.9, 0.0], 0) > 0.5);
        assert!(q.value(&[1.0, 0.0], 0) > q.value(&[0.0, 1.0], 0));
    }

    #[test]
    fn supports_more_actions_and_features_than_the_minigrid_default() {
        let mut q = LinearQ::new(3, 9, 0.5, 0.9);
        let f = [1.0, 0.0, 2.0];
        assert_eq!(q.value(&f, 8), 0.0);
        q.update(&f, 8, 1.0, None, 9);
        assert!(q.value(&f, 8) > 0.0);
    }
}

#[cfg(test)]
mod target_tests {
    use super::*;

    #[test]
    fn explicit_target_moves_halfway() {
        let mut q = QTable::new(0.5, 0.9);
        q.update_target(1, 2, 2.0);
        assert_eq!(q.value(1, 2), 1.0);
        q.update_target(1, 2, 2.0);
        assert_eq!(q.value(1, 2), 1.5);
    }
}
