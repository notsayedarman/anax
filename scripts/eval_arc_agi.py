#!/usr/bin/env python3
"""ARC-AGI probe: grid puzzles rendered as text.

Trivial baseline per item: echoing the test input grid. Scoring is exact grid
match. Small model, so a near-zero score is the expected, honest outcome.

Usage:
  uv run --python 3.12 python scripts/eval_arc_agi.py \
      --n 20 --model models/granite-4.0-h-1b-Q4_K_M.gguf
"""
import argparse
import datetime
import glob
import json
import os
import subprocess
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_LLAMA = os.path.join(ROOT, "tools/llama.cpp/build/bin/llama-cli")


def render(grid):
    return "\n".join("".join(str(c) for c in row) for row in grid)


def build_prompt(task):
    parts = []
    for pair in task["train"]:
        parts.append("Input:\n%s\nOutput:\n%s" % (render(pair["input"]), render(pair["output"])))
    parts.append("Input:\n%s\nOutput:" % render(task["test"][0]["input"]))
    return "\n\n".join(parts)


def parse_grid(text):
    tail = text.split("Output:")[-1]
    lines = [l.strip() for l in tail.splitlines() if l.strip()]
    grid = []
    for line in lines:
        if all(ch.isdigit() for ch in line):
            grid.append([int(c) for c in line])
        elif grid:
            break
    return grid


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=20)
    ap.add_argument("--max-new", type=int, default=512)
    ap.add_argument("--model", required=True)
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    ap.add_argument("--dir", default=os.path.join(ROOT, "data/arc-agi"))
    args = ap.parse_args()

    model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)
    files = sorted(glob.glob(os.path.join(args.dir, "*.json")))[: args.n]
    out_dir = os.path.join(ROOT, "reports", f"eval-arc-agi-{datetime.datetime.now():%Y%m%d-%H%M%S}")
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: ARC-AGI-1 evaluation puzzles (fchollet/ARC-AGI master), first {len(files)} tasks\n"
            f"runner: {args.llama}\n"
            f"model: {model} ({os.path.getsize(model)} bytes)\n"
            f"protocol: text-rendered grids, train pairs as few-shot, --temp 0, -c 4096, -n {args.max_new}, threads 4, CPU only\n"
            f"scoring: exact grid match; trivial baseline: echo the test input grid\n"
            f"hardware: i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: probe, not a final claim. One run, no seeds.\n"
        )

    solved = 0
    baseline = 0
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, path in enumerate(files):
            task = json.load(open(path))
            prompt = build_prompt(task)
            cmd = [args.llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(args.max_new), "--temp", "0", "--no-warmup", "-t", "4"]
            t0 = time.monotonic()
            out = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
            elapsed_ms = round((time.monotonic() - t0) * 1000)
            pred = parse_grid(out.stdout + out.stderr)
            gold = task["test"][0]["output"]
            ok = pred == gold
            echo_ok = task["test"][0]["input"] == gold
            solved += ok
            baseline += echo_ok
            row = {"k": k, "task": os.path.basename(path), "gold_shape": [len(gold), len(gold[0])], "pred_shape": [len(pred), len(pred[0])] if pred and pred[0] else None, "correct": ok, "echo_baseline": echo_ok, "elapsed_ms": elapsed_ms}
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(files)}] solved={ok} echo={echo_ok} pred={row['pred_shape']} gold={row['gold_shape']} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": "arc-agi",
        "n": len(files),
        "solved": solved,
        "exact_match": solved / len(files) if files else 0.0,
        "echo_baseline": baseline / len(files) if files else 0.0,
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
