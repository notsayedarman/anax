#!/usr/bin/env python3
"""Line-protocol bridge to MiniGrid.

stdin commands (one per line):
  reset <seed>
  step <action>
  close

stdout replies (tab separated, one line each):
  OBS <direction> <x> <y> <comma image bytes> <reward> <done> <mission>

The mission is stripped of tabs and newlines. Everything else is numeric.
"""
import sys

import gymnasium as gym
import minigrid  # noqa: F401  (registers the environments)


def emit(env, obs, reward, done):
    image = ",".join(str(int(v)) for v in obs["image"].flatten())
    mission = obs["mission"].replace("\t", " ").replace("\n", " ")
    x, y = env.unwrapped.agent_pos
    print(
        f"OBS\t{obs['direction']}\t{int(x)}\t{int(y)}\t{image}\t{reward}\t{int(done)}\t{mission}",
        flush=True,
    )


def main():
    env_id = sys.argv[1] if len(sys.argv) > 1 else "MiniGrid-Empty-5x5-v0"
    env = gym.make(env_id)
    try:
        for line in sys.stdin:
            parts = line.split()
            if not parts:
                continue
            if parts[0] == "reset":
                obs, _ = env.reset(seed=int(parts[1]))
                emit(env, obs, 0.0, False)
            elif parts[0] == "step":
                obs, reward, terminated, truncated, _ = env.step(int(parts[1]))
                emit(env, obs, reward, terminated or truncated)
            elif parts[0] == "close":
                break
    finally:
        env.close()


if __name__ == "__main__":
    main()
