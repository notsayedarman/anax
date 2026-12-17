#!/usr/bin/env python3
"""LoCoMo probe: long-conversation QA with retrieval over dialogue turns.

The conversation is too long for the 4096 window, so the harness retrieves the
top-k turns by lexical overlap with the question, asks the model, and also
reports evidence recall@k. Categories 1-4 are scored (5 is adversarial).

Data provenance: locomo10.json mirrored by justis-xu/oak-locomo (repo claims
MIT); the dataset originates from Snap's LoCoMo. Research use only.

Usage:
  uv run --python 3.12 python scripts/eval_locomo.py \
      --n 20 --model models/granite-4.0-h-1b-Q4_K_M.gguf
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
K = 10


def normalize(s):
    s = str(s).lower()
    s = "".join(ch for ch in s if ch not in string.punctuation)
    return " ".join(s.split())


def f1(pred, gold):
    p, g = normalize(pred).split(), normalize(gold).split()
    if not p or not g:
        return 0.0
    counts = {}
    for w in p:
        counts[w] = counts.get(w, 0) + 1
    hits = 0
    for w in g:
        if counts.get(w, 0) > 0:
            hits += 1
            counts[w] -= 1
    if hits == 0:
        return 0.0
    precision, recall = hits / len(p), hits / len(g)
    return 2 * precision * recall / (precision + recall)


def flatten(conv):
    turns = []
    keys = [k for k in conv if re.fullmatch(r"session_\d+", k)]
    for key in sorted(keys, key=lambda k: int(k.split("_")[1])):
        turns.extend(conv[key])
    return turns


def retrieve(question, turns, k):
    qwords = set(normalize(question).split())
    scored = []
    for t in turns:
        tw = set(normalize(t["text"]).split())
        score = len(qwords & tw) / (len(qwords) + 1e-9)
        scored.append((score, t))
    scored.sort(key=lambda x: -x[0])
    return [t for _, t in scored[:k]]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=20)
    ap.add_argument("--max-new", type=int, default=48)
    ap.add_argument("--model", required=True)
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    ap.add_argument("--data", default=os.path.join(ROOT, "data/locomo/locomo10.json"))
    args = ap.parse_args()

    model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)
    convs = json.load(open(args.data))
    items = []
    for c in convs:
        turns = flatten(c["conversation"])
        for q in c["qa"]:
            if q["category"] in (1, 2, 3, 4):
                items.append((c["sample_id"], q, turns))
    items = items[: args.n]
    out_dir = os.path.join(ROOT, "reports", f"eval-locomo-{datetime.datetime.now():%Y%m%d-%H%M%S}")
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: LoCoMo (locomo10.json, categories 1-4, first {len(items)} items)\n"
            f"runner: {args.llama}\n"
            f"model: {model} ({os.path.getsize(model)} bytes)\n"
            f"protocol: lexical top-{K} turn retrieval, -c 4096, --temp 0, -n {args.max_new}, --no-display-prompt, threads 4, CPU only\n"
            f"scoring: token F1 and normalized exact match vs the gold answer; evidence recall@{K}\n"
            f"baseline: empty answer (F1 0)\n"
            f"data: {args.data} (mirror justis-xu/oak-locomo, MIT tag; original Snap LoCoMo)\n"
            f"hardware: i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: probe, not a final claim. Lexical retrieval is a v0, not the embedding organ.\n"
        )

    scores = []
    ems = []
    recalls = []
    per_cat = {}
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, (sample, q, turns) in enumerate(items):
            retrieved = retrieve(q["question"], turns, K)
            context = "\n".join(f"{t['speaker']}: {t['text']}" for t in retrieved)
            prompt = f"{context}\n\nQuestion: {q['question']}\nAnswer briefly."
            cmd = [args.llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(args.max_new), "--temp", "0", "--no-warmup", "-t", "4", "--no-display-prompt"]
            t0 = time.monotonic()
            out = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
            elapsed_ms = round((time.monotonic() - t0) * 1000)
            lines = (out.stdout + out.stderr).strip().splitlines()
            pred = lines[0].strip() if lines else ""
            gold = q["answer"]
            score = f1(pred, gold)
            em = float(normalize(pred) == normalize(gold))
            got = {t["dia_id"] for t in retrieved}
            want = set(q["evidence"])
            recall = len(got & want) / len(want) if want else 0.0
            scores.append(score)
            ems.append(em)
            recalls.append(recall)
            per_cat.setdefault(q["category"], []).append(score)
            row = {"k": k, "sample": sample, "category": q["category"], "question": q["question"], "gold": gold, "pred": pred, "f1": score, "em": em, "evidence_recall": recall, "elapsed_ms": elapsed_ms}
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(items)}] cat={q['category']} f1={score:.3f} em={em:.0f} ev_recall={recall:.2f} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": "locomo",
        "n": len(items),
        "mean_f1": sum(scores) / len(scores) if scores else 0.0,
        "exact_match": sum(ems) / len(ems) if ems else 0.0,
        "mean_evidence_recall_at_k": sum(recalls) / len(recalls) if recalls else 0.0,
        "per_category_f1": {str(c): sum(v) / len(v) for c, v in sorted(per_cat.items())},
        "empty_baseline_f1": 0.0,
        "k": K,
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
