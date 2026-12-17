#!/usr/bin/env python3
"""IFEval probe with a documented subset of verifiable instruction checks.

Prompts whose instructions are all supported count toward strict accuracy.
Prompts with any unsupported instruction are excluded and reported as
coverage, never silently counted as failures or passes.

Usage:
  uv run --python 3.12 --with datasets python scripts/eval_ifeval.py \
      --n 20 --model models/granite-4.0-h-1b-Q4_K_M.gguf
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


def words(t):
    return re.findall(r"\S+", t)


def sentences(t):
    return [s for s in re.split(r"[.!?]\s+", t.strip()) if s]


def check(inst, kw, text):
    """True/False for a supported instruction, None when unsupported."""
    if inst == "length_constraints:number_words":
        n, num = len(words(text)), kw["num_words"]
        return n >= num if kw.get("relation") == "at least" else (n <= num if kw.get("relation") == "less than" else n == num)
    if inst == "length_constraints:number_sentences":
        n, num = len(sentences(text)), kw["num_sentences"]
        return n >= num if kw.get("relation") == "at least" else (n <= num if kw.get("relation") == "less than" else n == num)
    if inst == "detectable_format:number_bullet_lists":
        return sum(1 for l in text.splitlines() if l.strip().startswith(("* ", "- "))) >= kw["num_bullets"]
    if inst == "detectable_format:title":
        return bool(re.search(r"<<[^<>]+>>", text))
    if inst == "change_case:english_lowercase":
        return not re.search(r"[A-Z]", text)
    if inst == "change_case:english_uppercase":
        return not re.search(r"[a-z]", text)
    if inst == "detectable_content:number_placeholders":
        return len(re.findall(r"\[[^\]]*\]", text)) >= kw["num_placeholders"]
    if inst == "startend:end_checker":
        return text.strip().endswith(kw["end_phrase"])
    if inst == "startend:quotation":
        t = text.strip()
        return t.startswith('"') and t.endswith('"')
    if inst == "keywords:existence":
        return all(k.lower() in text.lower() for k in kw["keywords"])
    if inst == "keywords:forbidden_words":
        return all(k.lower() not in text.lower() for k in kw["forbidden_words"])
    if inst == "punctuation:no_comma":
        return "," not in text
    if inst == "detectable_format:json_format":
        try:
            json.loads(text.strip())
            return True
        except Exception:
            return False
    if inst == "detectable_format:number_highlighted_sections":
        return len(re.findall(r"\*[^*\n]+\*", text)) >= kw["num_highlights"]
    if inst == "detectable_content:postscript":
        return kw.get("postscript_marker", "P.S.") in text
    return None


def run_item(llama, model, prompt, max_new):
    cmd = [llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(max_new), "--temp", "0", "--no-warmup", "-t", "4", "-st"]
    t0 = time.monotonic()
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
    return out.stdout + out.stderr, round((time.monotonic() - t0) * 1000)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=20)
    ap.add_argument("--max-new", type=int, default=256)
    ap.add_argument("--model", required=True)
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    args = ap.parse_args()

    from datasets import load_dataset

    model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)
    ds = load_dataset("google/IFEval", split="train")
    ds = ds.select(range(min(args.n, len(ds))))
    out_dir = os.path.join(ROOT, "reports", f"eval-ifeval-{datetime.datetime.now():%Y%m%d-%H%M%S}")
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: IFEval (google/IFEval, train split, first {len(ds)} prompts)\n"
            f"runner: {args.llama}\n"
            f"model: {model} ({os.path.getsize(model)} bytes)\n"
            f"protocol: single-turn chat template (-st), --temp 0, -n {args.max_new}, threads 4, CPU only\n"
            f"scoring: documented subset of instruction checks; unsupported prompts excluded from accuracy and reported as coverage\n"
            f"hardware: i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: probe, not a final claim. One run, no seeds.\n"
        )

    supported = 0
    passed = 0
    per_type = {}
    rows = []
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, ex in enumerate(ds):
            raw, elapsed_ms = run_item(args.llama, model, ex["prompt"], args.max_new)
            response = raw.split("Exiting...")[0]
            # Drop the echoed prompt line when the runner prints it.
            if response.startswith("> "):
                response = response.split("\n", 1)[-1]
            checks = []
            for inst, kw in zip(ex["instruction_id_list"], ex["kwargs"]):
                r = check(inst, kw, response)
                checks.append({"instruction": inst, "supported": r is not None, "pass": r})
                if r is not None:
                    per_type.setdefault(inst, [0, 0])
                    per_type[inst][0] += int(r)
                    per_type[inst][1] += 1
            all_supported = all(c["supported"] for c in checks)
            prompt_pass = all_supported and all(c["pass"] for c in checks)
            if all_supported:
                supported += 1
                passed += int(prompt_pass)
            row = {
                "k": k,
                "key": ex["key"] if "key" in ex else str(k),
                "elapsed_ms": elapsed_ms,
                "all_supported": all_supported,
                "pass": prompt_pass,
                "checks": checks,
                "response_tail": response[-300:],
            }
            rows.append(row)
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(ds)}] supported={all_supported} pass={prompt_pass} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": "ifeval",
        "n": len(ds),
        "supported_prompts": supported,
        "coverage": supported / len(ds) if ds else 0.0,
        "strict_accuracy_on_supported": passed / supported if supported else None,
        "per_instruction": {k: {"pass": v[0], "n": v[1]} for k, v in sorted(per_type.items())},
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
