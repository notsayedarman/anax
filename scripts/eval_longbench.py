#!/usr/bin/env python3
"""LongBench probe (triviaqa config) with an explicit truncation protocol.

The context is truncated to fit the 4096-token runtime window; that is a real
loss of long-context signal and is recorded in the protocol, not hidden.

Usage:
  uv run --python 3.12 --with datasets python scripts/eval_longbench.py \
      --n 10 --model models/granite-4.0-h-1b-Q4_K_M.gguf
"""
import argparse
import datetime
import json
import os
import re
import string
import subprocess
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_LLAMA = os.path.join(ROOT, "tools/llama.cpp/build/bin/llama-cli")
MAX_CONTEXT_CHARS = 12000  # ~3000 tokens at 4 chars/token, leaving room for prompt and answer


def normalize(s):
    s = s.lower()
    s = "".join(ch for ch in s if ch not in string.punctuation)
    return " ".join(s.split())


def f1(pred, gold):
    p, g = normalize(pred).split(), normalize(gold).split()
    if not p or not g:
        return 0.0
    common = {}
    for w in p:
        common[w] = common.get(w, 0) + 1
    hits = 0
    for w in g:
        if common.get(w, 0) > 0:
            hits += 1
            common[w] -= 1
    if hits == 0:
        return 0.0
    precision = hits / len(p)
    recall = hits / len(g)
    return 2 * precision * recall / (precision + recall)


def clean_output(text):
    """Drop spinner/banner/control noise and llama.cpp log lines; keep the answer."""
    text = re.sub(r"[^\x20-\x7e\n]", "", text)
    lines = [l.strip() for l in text.splitlines() if l.strip()]
    lines = [
        l
        for l in lines
        if "Loading model" not in l
        and not l.startswith(("llama_", "load_", "print_info", "main:", "build:", "system_info", "ggml_", "common_", "Exiting", "[ Prompt:", ">"))
    ]
    return lines[-1] if lines else ""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=10)
    ap.add_argument("--config", default="triviaqa")
    ap.add_argument("--max-new", type=int, default=64)
    ap.add_argument("--model", required=True)
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    args = ap.parse_args()

    from datasets import load_dataset

    model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)
    # THUDM/LongBench is script-only on the hub, so use a parquet mirror of the same data.
    ds = load_dataset("Xnhyacinth/LongBench", args.config, split="test")
    ds = ds.select(range(min(args.n, len(ds))))
    out_dir = os.path.join(ROOT, "reports", f"eval-longbench-{args.config}-{datetime.datetime.now():%Y%m%d-%H%M%S}")
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: LongBench config={args.config} (THUDM/LongBench test, first {len(ds)} items)\n"
            f"runner: {args.llama}\n"
            f"model: {model} ({os.path.getsize(model)} bytes)\n"
            f"protocol: context truncated to {MAX_CONTEXT_CHARS} chars (~3000 tokens) to fit -c 4096; --temp 0, -n {args.max_new}, threads 4, CPU only\n"
            f"scoring: token F1 against the first reference answer; trivial baseline: empty prediction (F1 0)\n"
            f"hardware: i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: truncation is a known limitation; probe, not a final claim.\n"
        )

    scores = []
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, ex in enumerate(ds):
            context = ex["context"][:MAX_CONTEXT_CHARS]
            prefix = ex.get("answer_prefix") or "Answer:"
            prompt = f"{context}\n{prefix}"
            cmd = [args.llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(args.max_new), "--temp", "0", "--no-warmup", "-t", "4"]
            t0 = time.monotonic()
            out = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
            elapsed_ms = round((time.monotonic() - t0) * 1000)
            raw = out.stdout + out.stderr
            # The prompt is echoed; the answer follows the last "Answer:" marker.
            tail = raw.rsplit(prefix, 1)[-1] if prefix in raw else raw
            pred = clean_output(tail)
            gold = ex["answers"][0]
            score = f1(pred, gold)
            scores.append(score)
            row = {"k": k, "dataset": ex["dataset"], "pred": pred, "gold": gold, "f1": score, "elapsed_ms": elapsed_ms}
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(ds)}] f1={score:.3f} pred={pred[:60]!r} gold={gold[:60]!r} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": "longbench",
        "config": args.config,
        "n": len(ds),
        "mean_f1": sum(scores) / len(scores) if scores else 0.0,
        "empty_baseline_f1": 0.0,
        "truncated_context_chars": MAX_CONTEXT_CHARS,
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
