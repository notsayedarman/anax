//! R-max exploration over a deterministic transition model (M11).
//!
//! The agent keeps an explicit model of observed transitions. Unvisited
//! state-action pairs are assumed to give the maximum reward and stay in the
//! same state ("optimism under uncertainty"). Value iteration over that
//! optimistic model yields an exploration policy that finishes in polynomial
//! episodes on deterministic environments. No weights are trained.

use std::collections::{BTreeMap, BTreeSet};

/// One observed transition.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Transition {
    next: u64,
    reward: f32,
    visits: u32,
    terminal: bool,
}

/// R-max planner. States are opaque hashes supplied by the caller.
#[derive(Debug)]
pub struct RMax {
    model: BTreeMap<(u64, u8), Transition>,
    states: BTreeSet<u64>,
    q: BTreeMap<(u64, u8), f32>,
    pub n_actions: usize,
    pub gamma: f32,
    pub r_max: f32,
}

impl RMax {
    pub fn new(n_actions: usize, gamma: f32) -> Self {
        RMax {
            model: BTreeMap::new(),
            states: BTreeSet::new(),
            q: BTreeMap::new(),
            n_actions,
            gamma,
            r_max: 1.0,
        }
    }

    /// Record one transition. Re-observing the same pair keeps the max reward
    /// and the latest next state; MiniGrid transitions are deterministic.
    pub fn observe(&mut self, s: u64, a: u8, next: u64, reward: f32, terminal: bool) {
        self.states.insert(s);
        if !terminal {
            self.states.insert(next);
        }
        let t = self.model.entry((s, a)).or_insert(Transition {
            next,
            reward,
            visits: 0,
            terminal,
        });
        t.next = next;
        t.reward = t.reward.max(reward);
        t.visits += 1;
        t.terminal = terminal;
    }

    pub fn known(&self, s: u64, a: u8) -> bool {
        self.model.contains_key(&(s, a))
    }

    pub fn q_value(&self, s: u64, a: u8) -> f32 {
        self.q.get(&(s, a)).copied().unwrap_or(0.0)
    }

    pub fn max_q(&self, s: u64) -> f32 {
        (0..self.n_actions as u8)
            .map(|a| self.q_value(s, a))
            .fold(f32::MIN, f32::max)
    }

    /// Greedy action; ties go to the lowest action index.
    pub fn best_action(&self, s: u64) -> u8 {
        let mut best = 0u8;
        for a in 1..self.n_actions as u8 {
            if self.q_value(s, a) > self.q_value(s, best) {
                best = a;
            }
        }
        best
    }

    /// Optimistic value iteration over the observed model. Unknown pairs are
    /// worth `r_max` and self-loop, so an unexplored action stays attractive.
    pub fn replan(&mut self, sweeps: usize) {
        for _ in 0..sweeps {
            let mut delta = 0.0f32;
            for &s in &self.states {
                for a in 0..self.n_actions as u8 {
                    let target = match self.model.get(&(s, a)) {
                        Some(t) if t.terminal => t.reward,
                        Some(t) => t.reward + self.gamma * self.max_q(t.next),
                        None => self.r_max + self.gamma * self.max_q(s),
                    };
                    let entry = self.q.entry((s, a)).or_insert(0.0);
                    let diff = (target - *entry).abs();
                    *entry = target;
                    delta = delta.max(diff);
                }
            }
            if delta < 1e-4 {
                break;
            }
        }
    }

    /// Pairs the policy has seen at least once.
    pub fn known_pairs(&self) -> usize {
        self.model.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unexplored_action_is_preferred() {
        let mut p = RMax::new(3, 0.9);
        // Action 0 is known to be a dead end; actions 1 and 2 are unknown.
        p.observe(0, 0, 1, 0.0, false);
        p.observe(1, 0, 1, 0.0, false);
        p.replan(50);
        assert_ne!(p.best_action(0), 0, "known dead end must not be greedy");
        assert!(p.q_value(0, 1) > p.q_value(0, 0));
    }

    #[test]
    fn known_reward_becomes_optimal() {
        let mut p = RMax::new(2, 0.9);
        // Both actions at state 0 are known: no optimism left to prefer 0.
        p.observe(0, 0, 1, 0.0, true);
        p.observe(0, 1, 2, 1.0, true);
        p.replan(100);
        assert_eq!(p.best_action(0), 1);
    }

    #[test]
    fn optimism_decays_after_the_model_is_complete() {
        let mut p = RMax::new(1, 0.9);
        p.observe(0, 0, 0, 0.0, true);
        p.replan(100);
        assert_eq!(p.best_action(0), 0);
        assert_eq!(p.q_value(0, 0), 0.0);
        assert_eq!(p.known_pairs(), 1);
    }
}
