#!/usr/bin/env python3
"""Readable Python demo of the learner used in Compact Mosaic.

Mirrors the Rust implementations so they can be studied side by side:

- region descriptor : direction + 3x3 neighbourhood (MiniGrid indexes [x][y][c])
- world model       : exact count table (state, action) -> next state + reward
- Q-learning        : tabular values over hashed states (no weight training)
- learning progress : windowed mean return, and optional error-decrease bonus

Optional improvements under test (off by default):
  --planner         one-step model-based planning over predicted next states
  --lp-bonus        intrinsic reward from prediction-error decrease
  --adaptive-alpha  count-based learning rate alpha = 1/(1+N)^0.8

Run:
  uv run --python 3.12 --with minigrid python scripts/learn_demo.py --episodes 300
"""
import argparse
import collections
import random

import gymnasium as gym
import minigrid  # noqa: F401  (registers the environments)

ACTIONS = 7  # MiniGrid: left, right, forward, pickup, drop, toggle, done


def random_argmax(values, rng):
    """Argmax with random tie-breaking (max() alone always picks index 0)."""
    best = max(values)
    return rng.choice([i for i, v in enumerate(values) if v == best])


def region_descriptor(obs):
    """Direction plus the 3x3 cells around the agent.

    MiniGrid's image is (view, view, 3) indexed [x][y][channel]. The view is
    egocentric: the agent is centred and faces "up".
    """
    img = obs["image"]
    cx = cy = img.shape[0] // 2
    out = [int(obs["direction"])]
    for x in range(cx - 1, cx + 2):
        for y in range(cy - 1, cy + 2):
            out.extend(int(v) for v in img[x, y])
    return tuple(out)


class WorldModel:
    """Count-based action-conditioned transition and reward model."""

    def __init__(self):
        self.counts = collections.defaultdict(collections.Counter)  # (s, a) -> {next: n}
        self.reward_sum = collections.defaultdict(float)

    def observe(self, s, a, next_s, reward):
        self.counts[(s, a)][next_s] += 1
        self.reward_sum[(s, a)] += reward

    def predict(self, s, a):
        c = self.counts.get((s, a))
        if not c:
            return None, 0.0
        next_s, k = c.most_common(1)[0]
        return next_s, k / sum(c.values())

    def expected_reward(self, s, a):
        c = self.counts.get((s, a))
        return 0.0 if not c else self.reward_sum[(s, a)] / sum(c.values())

    def uncertainty(self, s, a):
        """1.0 when unseen, else 1 - probability of the most likely outcome."""
        next_s, confidence = self.predict(s, a)
        return 1.0 if next_s is None else 1.0 - confidence

    def known(self, s, a):
        return (s, a) in self.counts


class QLearning:
    """Tabular Q-learning: values in memory, updated from experience."""

    def __init__(self, n_actions, gamma=0.95, adaptive_alpha=False):
        self.q = collections.defaultdict(float)
        self.visits = collections.defaultdict(int)
        self.n = n_actions
        self.gamma = gamma
        self.adaptive_alpha = adaptive_alpha

    def alpha(self, s, a):
        if not self.adaptive_alpha:
            return 0.2
        return max(0.05, 1.0 / (1 + self.visits[(s, a)]) ** 0.8)

    def best(self, s, rng):
        return random_argmax([self.q[(s, a)] for a in range(self.n)], rng)

    def update(self, s, a, reward, next_s):
        self.visits[(s, a)] += 1
        bootstrap = max(self.q[(next_s, b)] for b in range(self.n)) if next_s is not None else 0.0
        target = reward + self.gamma * bootstrap
        self.q[(s, a)] += self.alpha(s, a) * (target - self.q[(s, a)])


class LearningProgress:
    """Prediction-error decrease per (state, action), as an intrinsic reward."""

    def __init__(self):
        self.err = {}

    def bonus(self, s, a, hit):
        old = self.err.get((s, a), 1.0)
        new = 0.5 * old + 0.5 * (0.0 if hit else 1.0)
        self.err[(s, a)] = new
        return max(0.0, old - new)


def plan(wm, q, s, n_actions):
    """One-step model-based planning: best predicted one-step value."""
    best_a, best_v = 0, float("-inf")
    for a in range(n_actions):
        predicted, confidence = wm.predict(s, a)
        if predicted is None:
            value = 1.0  # optimistic for unknown transitions
        else:
            value = wm.expected_reward(s, a) + confidence * max(q.q[(predicted, b)] for b in range(n_actions))
        if value > best_v:
            best_a, best_v = a, value
    return best_a


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--env", default="MiniGrid-Empty-5x5-v0")
    ap.add_argument("--episodes", type=int, default=300)
    ap.add_argument("--max-steps", type=int, default=100)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--planner", action="store_true")
    ap.add_argument("--lp-bonus", action="store_true")
    ap.add_argument("--adaptive-alpha", action="store_true")
    args = ap.parse_args()

    env = gym.make(args.env)
    wm = WorldModel()
    q = QLearning(ACTIONS, adaptive_alpha=args.adaptive_alpha)
    lp = LearningProgress()
    rng = random.Random(args.seed)
    returns = []
    hits = [0, 0]  # correct, scored

    for ep in range(args.episodes):
        obs, _ = env.reset(seed=ep)
        s = region_descriptor(obs)
        ret = 0.0
        for _ in range(args.max_steps):
            if args.planner and rng.random() >= 0.2:
                a = plan(wm, q, s, ACTIONS)
            elif rng.random() < 0.2:
                a = rng.randrange(ACTIONS)
            else:
                a = q.best(s, rng)

            predicted, _ = wm.predict(s, a)
            obs, reward, terminated, truncated, _ = env.step(a)
            s2 = region_descriptor(obs)
            hit = predicted is not None and predicted == s2
            if predicted is not None:
                hits[1] += 1
                hits[0] += int(hit)

            intrinsic = lp.bonus(s, a, hit) if (args.lp_bonus and predicted is not None) else 0.0
            wm.observe(s, a, s2, reward)
            q.update(s, a, reward + intrinsic, None if (terminated or truncated) else s2)
            ret += reward
            s = s2
            if terminated or truncated:
                break
        returns.append(ret)
        if (ep + 1) % 50 == 0:
            window = returns[-50:]
            print(
                f"episode {ep+1:4d}  mean_return={sum(window)/len(window):.3f}  "
                f"states={len({k[0] for k in q.q})}  transitions={len(wm.counts)}  "
                f"prediction_acc={hits[0]/hits[1]:.3f} (n={hits[1]})"
            )
    env.close()


if __name__ == "__main__":
    main()
