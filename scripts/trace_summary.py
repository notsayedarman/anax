#!/usr/bin/env python3
"""Rank where a map-policy episode wastes its steps.

Runs `mosaic-cli map --trace` for each seed and summarizes:
  - outcome (success, steps),
  - action histogram,
  - top (action, object in front) pairs,
  - top revisited cells with the dominant repeat interval (loop length).

Usage (from the repository root):
  uv run --python 3.12 python scripts/trace_summary.py 7 8 --env MiniGrid-ObstructedMaze-Full-v1
"""

import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINE = re.compile(
    r"pos=\((-?\d+), (-?\d+)\) dir=(\d+).*?action=(\d+)|"
    r"pos=\((-?\d+), (-?\d+)\) dir=(\d+).*?front=Some\(MapCell \{ obj: (\d+),.*?action=(\d+)"
)


def run(seed, env, max_steps):
    cmd = [
        "cargo", "run", "-q", "-p", "mosaic-cli", "--", "map",
        "--env-id", env, "--seed", str(seed), "--episodes", "1",
        "--max-steps", str(max_steps), "--trace",
    ]
    proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if proc.returncode != 0:
        sys.exit(proc.stderr[-2000:])
    return proc.stdout.strip().splitlines()[-1], proc.stderr.splitlines()


def summarize(seed, env, max_steps):
    outcome, lines = run(seed, env, max_steps)
    acts, pairs, positions = Counter(), Counter(), []
    for line in lines:
        m = re.search(r"pos=\((-?\d+), (-?\d+)\)", line)
        a = re.search(r"action=(\d+)", line)
        if not m or not a:
            continue
        positions.append((int(m.group(1)), int(m.group(2))))
        acts[int(a.group(1))] += 1
        front = re.search(r"front=Some\(MapCell \{ obj: (\d+)", line)
        if front:
            pairs[(int(a.group(1)), int(front.group(1)))] += 1
    visits = Counter(positions)
    gaps = {}
    for cell, _ in visits.most_common(3):
        idx = [i for i, p in enumerate(positions) if p == cell]
        # Consecutive lines can share a cell (turns); only count real returns.
        diffs = Counter(b - a for a, b in zip(idx, idx[1:]) if b - a > 1)
        gaps[cell] = diffs.most_common(1)[0] if diffs else (None, 0)
    print(f"seed={seed} {outcome}")
    print(f"  actions: {dict(sorted(acts.items()))}")
    print(f"  top action/object: {pairs.most_common(5)}")
    for cell, n in visits.most_common(3):
        print(f"  cell {cell}: visited {n}x, dominant repeat every {gaps[cell][0]} steps")


def main():
    argv = sys.argv[1:]
    env = "MiniGrid-ObstructedMaze-Full-v1"
    max_steps = 5000
    if "--env" in argv:
        i = argv.index("--env")
        env = argv[i + 1]
        del argv[i:i + 2]
    if "--max-steps" in argv:
        i = argv.index("--max-steps")
        max_steps = int(argv[i + 1])
        del argv[i:i + 2]
    for seed in argv or ["7", "8"]:
        summarize(int(seed), env, max_steps)


if __name__ == "__main__":
    main()
