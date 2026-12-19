//! REINFORCE with a softmax linear policy: the policy itself is the learned
//! artifact, with a running-mean baseline. No value table.

use crate::Rng;

/// Softmax linear policy over discrete actions.
#[derive(Debug, Clone)]
pub struct SoftmaxPolicy {
    weights: Vec<f32>,
    n_features: usize,
    n_actions: usize,
    lr: f32,
    baseline: f32,
    baseline_n: u64,
}

impl SoftmaxPolicy {
    pub fn new(n_features: usize, n_actions: usize, lr: f32) -> Self {
        SoftmaxPolicy {
            weights: vec![0.0; n_features * n_actions],
            n_features,
            n_actions,
            lr,
            baseline: 0.0,
            baseline_n: 0,
        }
    }

    fn logits(&self, feats: &[f32]) -> Vec<f32> {
        (0..self.n_actions)
            .map(|a| {
                let w = &self.weights[a * self.n_features..(a + 1) * self.n_features];
                w.iter().zip(feats).map(|(w, f)| w * f).sum::<f32>()
            })
            .collect()
    }

    pub fn probs(&self, feats: &[f32]) -> Vec<f32> {
        let logits = self.logits(feats);
        let max = logits.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<f32> = logits.iter().map(|l| (l - max).exp()).collect();
        let sum: f32 = exps.iter().sum();
        exps.iter().map(|e| e / sum).collect()
    }

    /// Sample an action from the policy.
    pub fn sample(&self, feats: &[f32], rng: &mut Rng) -> u8 {
        let probs = self.probs(feats);
        let r = (rng.next_u64() as f64 / u64::MAX as f64) as f32;
        let mut acc = 0.0;
        for (a, p) in probs.iter().enumerate() {
            acc += p;
            if r <= acc {
                return a as u8;
            }
        }
        (self.n_actions - 1) as u8
    }

    /// One REINFORCE update: `ret` is the return that followed the action.
    pub fn update(&mut self, feats: &[f32], action: u8, ret: f32) {
        let probs = self.probs(feats);
        self.baseline_n += 1;
        self.baseline += (ret - self.baseline) / self.baseline_n as f32;
        let advantage = ret - self.baseline;
        for a in 0..self.n_actions {
            let grad = if a == action as usize { 1.0 } else { 0.0 } - probs[a];
            let w = &mut self.weights[a * self.n_features..(a + 1) * self.n_features];
            for (wi, f) in w.iter_mut().zip(feats) {
                *wi += self.lr * advantage * grad * f;
            }
        }
    }

    pub fn baseline(&self) -> f32 {
        self.baseline
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probs_are_a_distribution() {
        let p = SoftmaxPolicy::new(3, 4, 0.01);
        let probs = p.probs(&[1.0, 0.5, -0.2]);
        assert_eq!(probs.len(), 4);
        assert!((probs.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(probs.iter().all(|p| *p > 0.0 && *p < 1.0));
    }

    #[test]
    fn reinforce_learns_a_bandit() {
        // One feature; action 1 pays 1.0, the rest pay 0.
        let mut p = SoftmaxPolicy::new(1, 3, 0.05);
        let mut rng = Rng::new(7);
        let feats = [1.0f32];
        for _ in 0..2000 {
            let a = p.sample(&feats, &mut rng);
            let ret = if a == 1 { 1.0 } else { 0.0 };
            p.update(&feats, a, ret);
        }
        let probs = p.probs(&feats);
        assert!(
            probs[1] > 0.8,
            "policy must favor the paying action: {probs:?}"
        );
        assert!(p.baseline() > 0.0);
    }
}
