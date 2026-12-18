//! A minimal observe-plan-act loop, generic over the environment and the
//! policy. The Runtime can drive any environment that implements
//! [`Environment`] with any memory-backed policy that implements [`Policy`].

/// One environment transition.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopStep<Obs> {
    pub observation: Obs,
    pub reward: f32,
    pub done: bool,
}

/// What the loop needs from an environment.
pub trait Environment {
    type Observation;
    type Action: Copy;
    fn reset(&mut self, seed: u64) -> Self::Observation;
    fn step(&mut self, action: Self::Action) -> LoopStep<Self::Observation>;
}

/// What the loop needs from a policy. `act` chooses from the current
/// observation; `record` sees the outcome so memory can be updated.
pub trait Policy<E: Environment> {
    /// Called at the start of each episode, before the first observation.
    fn begin(&mut self, _seed: u64) {}
    fn act(&mut self, observation: &E::Observation, env: &E) -> E::Action;
    fn record(&mut self, observation: &E::Observation, action: E::Action, reward: f32, done: bool);
}

/// Outcome of one episode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Episode {
    pub steps: usize,
    pub total_reward: f32,
    pub success: bool,
}

/// Run `episodes` episodes, each capped at `max_steps`. Episode `i` resets
/// the environment with `seed + i`. Success is a positive terminal reward.
pub fn run<E: Environment, P: Policy<E>>(
    env: &mut E,
    policy: &mut P,
    episodes: usize,
    max_steps: usize,
    seed: u64,
) -> Vec<Episode> {
    let mut out = Vec::with_capacity(episodes);
    for ep in 0..episodes {
        policy.begin(seed.wrapping_add(ep as u64));
        let mut observation = env.reset(seed.wrapping_add(ep as u64));
        let mut steps = 0usize;
        let mut total_reward = 0.0f32;
        let mut success = false;
        while steps < max_steps {
            let action = policy.act(&observation, env);
            let step = env.step(action);
            steps += 1;
            total_reward += step.reward;
            let done = step.done;
            if done && step.reward > 0.0 {
                success = true;
            }
            policy.record(&step.observation, action, step.reward, done);
            observation = step.observation;
            if done {
                break;
            }
        }
        out.push(Episode {
            steps,
            total_reward,
            success,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-dimensional corridor of `n` cells: the agent starts at 0 and
    /// earns 1.0 by stepping onto cell `n - 1`.
    struct Corridor {
        n: usize,
        pos: usize,
    }

    impl Environment for Corridor {
        type Observation = usize;
        type Action = u8;
        fn reset(&mut self, seed: u64) -> usize {
            self.pos = (seed as usize) % self.n;
            self.pos
        }
        fn step(&mut self, action: u8) -> LoopStep<usize> {
            match action {
                0 => self.pos = self.pos.saturating_sub(1),
                1 => self.pos = (self.pos + 1).min(self.n - 1),
                _ => {}
            }
            let done = self.pos == self.n - 1;
            LoopStep {
                observation: self.pos,
                reward: if done { 1.0 } else { 0.0 },
                done,
            }
        }
    }

    /// Always walks right; records what it saw.
    struct Right {
        seen: Vec<usize>,
        rewarded: usize,
    }

    impl Policy<Corridor> for Right {
        fn act(&mut self, observation: &usize, _env: &Corridor) -> u8 {
            self.seen.push(*observation);
            1
        }
        fn record(&mut self, _observation: &usize, _action: u8, reward: f32, _done: bool) {
            if reward > 0.0 {
                self.rewarded += 1;
            }
        }
    }

    #[test]
    fn runs_episodes_and_reports_success() {
        let mut env = Corridor { n: 5, pos: 0 };
        let mut policy = Right {
            seen: Vec::new(),
            rewarded: 0,
        };
        let out = run(&mut env, &mut policy, 2, 10, 0);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|e| e.success));
        assert_eq!(out[0].steps, 4, "four steps from cell 0 to cell 4");
        assert_eq!(policy.rewarded, 2);
    }

    #[test]
    fn respects_the_step_cap() {
        let mut env = Corridor { n: 100, pos: 0 };
        let mut policy = Right {
            seen: Vec::new(),
            rewarded: 0,
        };
        let out = run(&mut env, &mut policy, 1, 7, 0);
        assert_eq!(out[0].steps, 7);
        assert!(!out[0].success);
    }

    #[test]
    fn seeds_vary_the_start() {
        let mut env = Corridor { n: 5, pos: 0 };
        let mut policy = Right {
            seen: Vec::new(),
            rewarded: 0,
        };
        let out = run(&mut env, &mut policy, 3, 10, 2);
        assert_eq!(policy.seen[0], 2, "first episode starts at seed % n");
        assert!(out.iter().all(|e| e.success));
    }
}
