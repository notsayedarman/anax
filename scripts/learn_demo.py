#!/usr/bin/env python3
"""Readable Python demo of the learner used in Compact Mosaic.

Mirrors the Rust implementations so they can be studied side by side:

- region descriptor : direction + 3x3 neighbourhood (MiniGrid indexes [x][y][c])
- world model       : exact count table (state, action) -> next state
- discovery policy  : pick the action with the highest predictive uncertainty
- Q-learning        : tabular values over hashed states (no weight training)
- learning progress : windowed mean return

Run:
  uv run --python 3.12 --with minigrid python scripts/learn_demo.py --episodes 300

This is a research demo: it learns by memory growth, never by gradients.
"""
import argparse
import collections
import random

import gymnasium as gym
import minigrid  # noqa: F401  (registers the environments)

ACTIONS = 7  # MiniGrid: left, right, forward, pickup, drop, toggle, done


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
    """Count-based action-conditioned transition model."""

    def __init__(self):
        self.counts = collections.defaultdict(collections.Counter)  # (s, a) -> {next: n}

    def observe(self, s, a, next_s, reward):
        self.counts[(s, a)][next_s] += 1

    def predict(self, s, a):
        c = self.counts.get((s, a))
        if not c:
            return None, 0.0
        next_s, k = c.most_common(1)[0]
        return next_s, k / sum(c.values())

    def uncertainty(self, s, a):
        """1.0 when unseen, else 1 - probability of the most likely outcome."""
        next_s, confidence = self.predict(s, a)
        return 1.0 if next_s is None else 1.0 - confidence

    def known(self, s, a):
        return (s, a) in self.counts


class QLearning:
    """Tabular Q-learning: values in memory, updated from experience."""

    def __init__(self, n_actions, alpha=0.2, gamma=0.95):
        self.q = collections.defaultdict(float)
        self.n = n_actions
        self.alpha = alpha
        self.gamma = gamma

    def best(self, s):
        return max(range(self.n), key=lambda a: self.q[(s, a)])

    def update(self, s, a, reward, next_s):
        bootstrap = max(self.q[(next_s, b)] for b in range(self.n)) if next_s is not None else 0.0
        target = reward + self.gamma * bootstrap
        self.q[(s, a)] += self.alpha * (target - self.q[(s, a)])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--env", default="MiniGrid-Empty-5x5-v0")
    ap.add_argument("--episodes", type=int, default=300)
    ap.add_argument("--max-steps", type=int, default=100)
    ap.add_argument("--seed", type=int, default=0)
    args = ap.parse_args()

    env = gym.make(args.env)
    wm = WorldModel()
    q = QLearning(ACTIONS)
    rng = random.Random(args.seed)
    returns = []
    hits = [0, 0]  # correct, scored

    for ep in range(args.episodes):
        obs, _ = env.reset(seed=ep)
        s = region_descriptor(obs)
        ret = 0.0
        for _ in range(args.max_steps):
            # Epsilon-greedy policy; the world model is scored in parallel.
            if rng.random() < 0.2:
                a = rng.randrange(ACTIONS)
            else:
                a = q.best(s)

            # Score predictions before updating (only for known pairs).
            predicted, _ = wm.predict(s, a)
            if predicted is not None:
                hits[1] += 1

            obs, reward, terminated, truncated, _ = env.step(a)
            s2 = region_descriptor(obs)
            if predicted is not None and predicted == s2:
                hits[0] += 1
            wm.observe(s, a, s2, reward)
            q.update(s, a, reward, None if (terminated or truncated) else s2)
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
