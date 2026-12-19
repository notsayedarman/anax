#!/usr/bin/env python3
"""Minimal MCQ benchmark probe for the local baseline.

Runs one llama-cli process per item. Slow but honest: every item, prompt and
raw output is recorded. Writes protocol, JSONL rows and a summary next to each
other in reports/.

Usage:
  uv run --python 3.12 --with datasets python scripts/eval_mcq.py \
      --benchmark hellaswag --n 40 --model models/granite-4.0-h-1b-Q4_K_M.gguf
"""
import argparse
import datetime
import json
import os
import re
import subprocess
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_LLAMA = os.path.join(ROOT, "tools/llama.cpp/build/bin/llama-cli")
LETTERS = "ABCD"
RANDOM_BASELINE = {
    "hellaswag": 0.25,
    "mmlu": 0.25,
    "arc": 0.25,
    "piqa": 0.5,
    "bbh": 0.5,
    "svamp": None,
    "gsm8k": None,
}


def load_items(benchmark, n):
    from datasets import load_dataset

    if benchmark == "hellaswag":
        ds = load_dataset("Rowan/hellaswag", split="validation")
        items = []
        for ex in ds.select(range(min(n, len(ds)))):
            ctx = ex["ctx"]
            endings = ex["endings"]
            prompt = (
                f"{ctx}\nWhich ending is most plausible?\n"
                + "\n".join(f"{LETTERS[i]}. {e}" for i, e in enumerate(endings))
                + "\nAnswer with one letter."
            )
            items.append({"id": ex["ind"], "prompt": prompt, "gold": LETTERS[int(ex["label"])]})
        return items
    if benchmark == "mmlu":
        ds = load_dataset("cais/mmlu", "all", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = (
                f"{ex['question']}\n"
                + "\n".join(f"{LETTERS[j]}. {c}" for j, c in enumerate(ex["choices"]))
                + "\nAnswer with one letter."
            )
            items.append({"id": str(i), "prompt": prompt, "gold": LETTERS[int(ex["answer"])]})
        return items
    if benchmark == "piqa":
        ds = load_dataset("lighteval/piqa", "plain_text", split="validation")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = f"{ex['goal']}\nA. {ex['sol1']}\nB. {ex['sol2']}\nAnswer with one letter."
            items.append({"id": str(i), "prompt": prompt, "gold": "A" if ex["label"] == 0 else "B"})
        return items
    if benchmark == "arc":
        ds = load_dataset("allenai/ai2_arc", "ARC-Challenge", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            labels = ex["choices"]["label"]
            texts = ex["choices"]["text"]
            prompt = (
                f"{ex['question']}\n"
                + "\n".join(f"{l}. {t}" for l, t in zip(labels, texts))
                + "\nAnswer with one letter."
            )
            items.append({"id": ex["id"], "prompt": prompt, "gold": ex["answerKey"]})
        return items
    if benchmark == "bbh":
        ds = load_dataset("lukaemon/bbh", "boolean_expressions", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = ex["input"] + "\nAnswer with True or False."
            items.append({"id": str(i), "prompt": prompt, "gold": ex["target"].strip().lower(), "kind": "bool", "max_new": 16})
        return items
    if benchmark == "svamp":
        ds = load_dataset("ChilleD/SVAMP", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = f"{ex['Body']} {ex['Question']}\nSolve step by step. End with '#### <number>'."
            items.append({"id": str(i), "prompt": prompt, "gold": str(ex["Answer"]).strip(), "kind": "gen", "max_new": 256})
        return items
    if benchmark == "gsm8k":
        ds = load_dataset("openai/gsm8k", "main", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = ex["question"] + "\nSolve step by step. End with '#### <number>'."
            items.append(
                {
                    "id": str(i),
                    "prompt": prompt,
                    "gold": ex["answer"].split("####")[-1].strip(),
                    "kind": "gen",
                    "max_new": 256,
                }
            )
        return items
    raise SystemExit(f"unknown benchmark {benchmark}")


def run_item(llama, model, prompt, max_new=8):
    cmd = [llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(max_new), "--temp", "0", "--no-warmup", "-t", "4"]
    t0 = time.monotonic()
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    elapsed_ms = round((time.monotonic() - t0) * 1000)
    return out.stdout + out.stderr, elapsed_ms


def extract_letter(text):
    tail = text.split("Answer with one letter.")[-1]
    found = re.findall(r"\b([A-E])\b", tail)
    return found[0] if found else None


def extract_number(text):
    tail = text.split("####")[-1]
    found = re.findall(r"-?[\d,]+(?:\.\d+)?", tail)
    return found[0].replace(",", "") if found else None


def extract_bool(text):
    tail = text.split("Answer with True or False.")[-1]
    found = re.findall(r"\b(True|False)\b", tail)
    return found[-1].lower() if found else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--benchmark", required=True)
    ap.add_argument("--n", type=int, default=40)
    ap.add_argument("--model", required=True)
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    args = ap.parse_args()

    model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)
    items = load_items(args.benchmark, args.n)
    budgets = sorted({item.get("max_new", 8) for item in items})
    out_dir = os.path.join(
        ROOT, "reports", f"eval-{args.benchmark}-{datetime.datetime.now():%Y%m%d-%H%M%S}"
    )
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: {args.benchmark}\n"
            f"runner: {args.llama}\n"
            f"model: {model} ({os.path.getsize(model)} bytes)\n"
            f"protocol: 0-shot, n={len(items)}, --temp 0, -n per item {budgets}, threads 4, CPU only\n"
            f"hardware: {os.uname().machine}, i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: probe, not a final claim. One run, no seeds.\n"
        )

    correct = 0
    rows = []
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, item in enumerate(items):
            raw, elapsed_ms = run_item(args.llama, model, item["prompt"], item.get("max_new", 8))
            if item.get("kind") == "bool":
                pred = extract_bool(raw)
            elif item.get("kind") == "gen":
                pred = extract_number(raw)
            else:
                pred = extract_letter(raw)
            ok = pred == item["gold"]
            correct += ok
            row = {
                "k": k,
                "id": item["id"],
                "gold": item["gold"],
                "pred": pred,
                "correct": ok,
                "elapsed_ms": elapsed_ms,
                "raw_tail": raw[-300:],
            }
            rows.append(row)
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(items)}] gold={item['gold']} pred={pred} ok={ok} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": args.benchmark,
        "n": len(items),
        "correct": correct,
        "accuracy": correct / len(items) if items else 0.0,
        "random_baseline": RANDOM_BASELINE.get(args.benchmark),
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
