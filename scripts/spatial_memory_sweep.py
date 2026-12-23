#!/usr/bin/env python3
"""Multi-seed probe: 2D spatial memory.

Two questions, three seeds each, three MiniGrid environments:
  1. Navigation: the `map` policy (frontier exploration + goal planning +
     key/door unblocking) success rate.
  2. Descriptor ablation: the 10-byte memory descriptor vs the 10-byte
     object view descriptor, at equal length and layout, in the NN discovery
     loop.

Writes reports/spatial-memory-<timestamp>/ with protocol.txt, runs.jsonl and
summary.json, following the repository report convention.

Run from the repository root:
  uv run --python 3.12 python scripts/spatial_memory_sweep.py
"""

import datetime
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENVS = sys.argv[1:] or [
    "MiniGrid-Empty-5x5-v0",
    "MiniGrid-DoorKey-5x5-v0",
    "MiniGrid-MultiRoom-N2-S4-v0",
]
SEEDS = [1, 2, 3]
# Descriptor modes for the ablation; override with DESCRIPTORS=object,memory5.
DESCRIPTORS = os.environ.get("DESCRIPTORS", "object,memory").split(",")
EPISODES = 10
MAP_MAX_STEPS = 400
K = 5

MAP_RE = re.compile(r"episodes=(\d+) successes=(\d+) success_rate=([\d.]+) mean_steps=([\d.]+)")
NN_RE = re.compile(
    r"model=nn seed=(\d+) descriptor=(\S+) k=(\d+) entries=(\d+) predicted=(\d+) "
    r"accuracy=Some\(([\d.]+)\) coverage=([\d.]+)"
)


def cli(args):
    cmd = ["cargo", "run", "-q", "--release", "-p", "anax-cli", "--", *args]
    proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr)
        raise SystemExit(f"command failed: {' '.join(cmd)}")
    return proc.stdout.strip().splitlines()


def run_map(env, seed):
    lines = cli(["map", "--env-id", env, "--seed", str(seed),
                 "--episodes", str(EPISODES), "--max-steps", str(MAP_MAX_STEPS)])
    m = MAP_RE.search(lines[-1])
    if not m:
        raise SystemExit(f"unparsable map output: {lines[-1]!r}")
    return {
        "mode": "map",
        "env": env,
        "seed": seed,
        "episodes": int(m.group(1)),
        "successes": int(m.group(2)),
        "success_rate": float(m.group(3)),
        "mean_steps": float(m.group(4)),
    }


def run_discover(env, seed, descriptor):
    lines = cli(["discover", "--model", "nn", "--env-id", env, "--seed", str(seed),
                 "--episodes", str(EPISODES), "--k", str(K), "--descriptor", descriptor])
    m = NN_RE.search(lines[-1])
    if not m:
        raise SystemExit(f"unparsable discover output: {lines[-1]!r}")
    return {
        "mode": f"discover-{descriptor}",
        "env": env,
        "seed": seed,
        "entries": int(m.group(4)),
        "predicted": int(m.group(5)),
        "accuracy": float(m.group(6)),
        "coverage": float(m.group(7)),
    }


def summarize(runs):
    out = {}
    for r in runs:
        key = f"{r['mode']}|{r['env']}"
        metric = "success_rate" if r["mode"] == "map" else "accuracy"
        vals = out.setdefault(key, {"mode": r["mode"], "env": r["env"], metric: []})
        vals[metric].append(r[metric])
    for v in out.values():
        for metric, xs in list(v.items()):
            if isinstance(xs, list):
                v[metric] = {
                    "mean": round(sum(xs) / len(xs), 4),
                    "min": min(xs),
                    "max": max(xs),
                    "seeds": xs,
                }
    return out


def cpu():
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "unknown"


def main():
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    out_dir = ROOT / "reports" / f"spatial-memory-{stamp}"
    out_dir.mkdir(parents=True)

    runs = []
    for env in ENVS:
        for seed in SEEDS:
            runs.append(run_map(env, seed))
            for d in DESCRIPTORS:
                runs.append(run_discover(env, seed, d))
            print(f"{env} seed={seed}: done", flush=True)

    with (out_dir / "runs.jsonl").open("w") as f:
        for r in runs:
            f.write(json.dumps(r) + "\n")

    summary = summarize(runs)
    (out_dir / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")

    protocol = f"""benchmark: spatial-memory (2D map navigation + memory vs view descriptor)
runner: cargo run -q -p anax-cli -- map | discover --model nn
envs: {", ".join(ENVS)}
seeds: {SEEDS} (episode reset seeds = seed + episode index)
episodes: {EPISODES} per run
map: max-steps {MAP_MAX_STEPS}; success = environment reward > 0
discover: k={K}; descriptors memory (10-byte, 2D map) vs object (10-byte, current view)
hardware: {platform.machine()}, {cpu()}
date: {datetime.datetime.now().isoformat()}
note: probe, not a final claim. Three seeds, ten episodes, toy grid environments;
      MiniGrid rewards favor short paths, so success rate saturates early on small rooms.
"""
    (out_dir / "protocol.txt").write_text(protocol)
    print(f"wrote {out_dir.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
