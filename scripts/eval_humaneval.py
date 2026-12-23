#!/usr/bin/env python3
"""HumanEval probe with a bubblewrap sandbox.

Generated code runs with: read-only root, private /dev and /proc, no network,
no new pid namespace leak, workspace-only writes, 10 s timeout.

Usage:
  uv run --python 3.12 --with datasets python scripts/eval_humaneval.py \
      --n 5 --model models/granite-4.0-h-1b-Q4_K_M.gguf
"""
import argparse
import datetime
import json
import os
import re
import subprocess
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_LLAMA = os.path.join(ROOT, "tools/llama.cpp/build/bin/llama-cli")
SANDBOX = ["bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--unshare-net", "--unshare-pid", "--die-with-parent"]
TIMEOUT_S = 10


def continuation(raw, prompt):
    """Only the model's continuation: drop the banner and the echoed prompt.

    llama-cli prints its ASCII banner on stdout before anything else, then
    echoes the prompt after "> ". Everything after the prompt up to the next
    prompt/perf marker is the completion.
    """
    tail = raw
    for needle in (prompt, prompt.rstrip()):
        i = raw.find(needle)
        if i != -1:
            tail = raw[i + len(needle):]
            break
    for marker in ("\n[ Prompt:", "\n> ", "\nExiting..."):
        j = tail.find(marker)
        if j != -1:
            tail = tail[:j]
    return tail


def strip_noise(text):
    """Drop control characters, the loading spinner and log lines."""
    text = "".join(ch for ch in text if ch in "\n\t" or 0x20 <= ord(ch) <= 0x7E)
    lines = []
    for line in text.splitlines():
        if "Loading model" in line:
            continue
        if re.fullmatch(r"[\s|/\\\-_.]+", line or " "):
            continue
        lines.append(line)
    return "\n".join(lines)


def extract_code(raw, prompt):
    text = strip_noise(raw)
    # Models often show an example first: keep the last fenced block.
    blocks = re.findall(r"```(?:python)?\n(.*?)```", text, re.S)
    if blocks:
        text = blocks[-1]
    else:
        lines = text.splitlines()
        start = next(
            (i for i, l in enumerate(lines) if re.match(r"^(def |class |import |from |@)", l)),
            None,
        )
        if start is not None:
            lines = lines[start:]
        text = "\n".join(lines)
    for marker in ["\nif __name__", "\n# Test", "\ndef check(", "\n```"]:
        idx = text.find(marker)
        if idx != -1:
            text = text[:idx]
    return prompt + text


def run_sandboxed(code):
    with tempfile.TemporaryDirectory() as d:
        with open(os.path.join(d, "sol.py"), "w") as f:
            f.write(code)
        cmd = SANDBOX + ["--bind", d, d, "--chdir", d, "python3", "-B", "sol.py"]
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, timeout=TIMEOUT_S)
            return r.returncode == 0, (r.stdout + r.stderr)[-300:]
        except subprocess.TimeoutExpired:
            return False, "timeout"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=5)
    ap.add_argument("--max-new", type=int, default=256)
    ap.add_argument("--model", required=True)
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    args = ap.parse_args()

    from datasets import load_dataset

    model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)
    ds = load_dataset("openai/openai_humaneval", split="test")
    ds = ds.select(range(min(args.n, len(ds))))
    out_dir = os.path.join(ROOT, "reports", f"eval-humaneval-{datetime.datetime.now():%Y%m%d-%H%M%S}")
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: HumanEval (openai/openai_humaneval test, first {len(ds)} problems)\n"
            f"runner: {args.llama}\n"
            f"model: {model} ({os.path.getsize(model)} bytes)\n"
            f"protocol: completion from the official prompt, --temp 0, -c 4096, -n {args.max_new}, --no-display-prompt, threads 4, CPU only\n"
            f"sandbox: {' '.join(SANDBOX)} + bind workspace + python3 -B, timeout {TIMEOUT_S}s\n"
            f"scoring: pass@1, tests from the official `test` field with check(entry_point)\n"
            f"extraction: last fenced block; spinner, banner and prose stripped\n"
            f"baseline: prompt echo without completion\n"
            f"hardware: i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: probe, not a final claim. One run, no seeds.\n"
        )

    passed = 0
    baseline = 0
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, ex in enumerate(ds):
            prompt = ex["prompt"]
            cmd = [args.llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(args.max_new), "--temp", "0", "--no-warmup", "-t", "4", "--no-display-prompt"]
            t0 = time.monotonic()
            out = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
            elapsed_ms = round((time.monotonic() - t0) * 1000)
            raw = out.stdout + out.stderr
            solution = extract_code(continuation(raw, prompt), prompt) + "\n" + ex["test"] + f"\ncheck({ex['entry_point']})\n"
            ok, detail = run_sandboxed(solution)
            base_code = prompt + "\n" + ex["test"] + f"\ncheck({ex['entry_point']})\n"
            base_ok, _ = run_sandboxed(base_code)
            passed += ok
            baseline += base_ok
            row = {"k": k, "task_id": ex["task_id"], "correct": ok, "baseline_prompt_echo": base_ok, "elapsed_ms": elapsed_ms, "detail": detail}
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(ds)}] pass={ok} baseline={base_ok} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": "humaneval",
        "n": len(ds),
        "passed": passed,
        "pass_at_1": passed / len(ds) if len(ds) else 0.0,
        "baseline_prompt_echo": baseline / len(ds) if len(ds) else 0.0,
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
