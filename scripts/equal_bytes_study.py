#!/usr/bin/env python3
"""Run the equal-bytes comparison across many datasets and several seeds.

For each dataset it runs:

    anax assimilate --dataset F --image TMP --chunks --seeds N

and parses the per-seed lines plus the summary. Families are the filename
prefix before the first '-' (num, txt). Writes a timestamped report with
protocol.txt, rows.jsonl and summary.json, following the repository convention.

Usage:
  uv run --python 3.12 python scripts/equal_bytes_study.py --limit 1000 --seeds 5
"""

import argparse
import datetime
import json
import os
import platform
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SEED_RE = re.compile(
    r"^seed (\d+): method_bytes=(\d+) method_held_out=([\d.]+) best_chunk=(.*?) fit=(\d+) held=(\d+)$"
)
SUM_RE = re.compile(
    r"^summary seeds=(\d+): method mean=([\d.]+) spread=([\d.]+); chunk mean=([\d.]+) spread=([\d.]+)$"
)
CHUNK_RE = re.compile(r"Some\(\((\d+), (\d+), ([-\d.e]+)\)\)")
TEXT_RE = re.compile(
    r"^text-chunks: method_bytes=(\d+) method_held_out=([\d.]+) best_chunk=(.*?) fit=(\d+) held=(\d+)$"
)


def run_one(binary, dataset, image, seeds):
    if dataset.endswith(".tsv"):
        # Text methods have no seeded split yet; one documented split.
        cmd = [
            binary,
            "assimilate-text",
            "--dataset",
            dataset,
            "--image",
            str(image),
            "--chunks",
        ]
    else:
        cmd = [
            binary,
            "assimilate",
            "--dataset",
            dataset,
            "--image",
            str(image),
            "--chunks",
            "--seeds",
            str(seeds),
        ]
    proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if proc.returncode != 0:
        return None, (proc.stderr.strip() or proc.stdout.strip())[-300:]
    rows = []
    summary = None
    for line in proc.stdout.splitlines():
        line = line.strip()
        match = SEED_RE.match(line)
        if match:
            chunk = CHUNK_RE.search(match[4])
            rows.append(
                {
                    "seed": int(match[1]),
                    "method_bytes": int(match[2]),
                    "method_held_out": float(match[3]),
                    "chunk_accuracy": float(chunk[3]) if chunk else 0.0,
                    "fit_rows": int(match[5]),
                    "held_rows": int(match[6]),
                }
            )
            continue
        match = TEXT_RE.match(line)
        if match:
            chunk = CHUNK_RE.search(match[3])
            summary = {
                "seeds": 1,
                "method_mean": float(match[2]),
                "method_spread": 0.0,
                "chunk_mean": float(chunk[3]) if chunk else 0.0,
                "chunk_spread": 0.0,
            }
            continue
        match = SUM_RE.match(line)
        if match:
            summary = {
                "seeds": int(match[1]),
                "method_mean": float(match[2]),
                "method_spread": float(match[3]),
                "chunk_mean": float(match[4]),
                "chunk_spread": float(match[5]),
            }
    return {"rows": rows, "summary": summary}, None


def family(path):
    return Path(path).name.split("-")[0]


def cpu():
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "unknown"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest", default="data/feed-corpus/manifest.txt")
    ap.add_argument("--binary", default=str(ROOT / "target/debug/anax"))
    ap.add_argument("--seeds", type=int, default=5)
    ap.add_argument("--limit", type=int, default=1000)
    ap.add_argument("--out", default=None)
    args = ap.parse_args()

    manifest = ROOT / args.manifest
    paths = [
        line.strip()
        for line in manifest.read_text().splitlines()
        if line.strip() and not line.startswith("#")
    ][: args.limit]
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    out = Path(args.out) if args.out else ROOT / "reports" / f"equal-bytes-{stamp}"
    out.mkdir(parents=True, exist_ok=True)
    image = out / "study.anax"

    results = []
    for i, path in enumerate(paths):
        if image.exists():
            image.unlink()
        result, error = run_one(args.binary, path, image, args.seeds)
        results.append(
            {
                "dataset": path,
                "family": family(path),
                "ok": error is None,
                "error": error,
                **(result or {}),
            }
        )
        if (i + 1) % 50 == 0:
            print(f"[{i + 1}/{len(paths)}]", flush=True)

    skipped = sum(1 for r in results if not r["ok"])
    aggregate = {}
    for r in results:
        if not r["ok"] or not r.get("summary"):
            continue
        s = r["summary"]
        a = aggregate.setdefault(
            r["family"],
            {"n": 0, "method": 0.0, "chunk": 0.0, "method_wins": 0, "chunk_wins": 0, "ties": 0},
        )
        a["n"] += 1
        a["method"] += s["method_mean"]
        a["chunk"] += s["chunk_mean"]
        if s["method_mean"] > s["chunk_mean"]:
            a["method_wins"] += 1
        elif s["method_mean"] < s["chunk_mean"]:
            a["chunk_wins"] += 1
        else:
            a["ties"] += 1
    for a in aggregate.values():
        a["method"] = round(a["method"] / a["n"], 4)
        a["chunk"] = round(a["chunk"] / a["n"], 4)

    protocol = f"""benchmark: equal-bytes method memory vs raw chunks, multi-seed
command: {args.binary} assimilate --dataset <F> --image <TMP> --chunks --seeds {args.seeds}
manifest: {manifest} (first {len(paths)} entries)
seeds: 0..{args.seeds - 1} (seed 0 is the historical interleaved split; others shuffle then cut 70/30)
method arm: enumerative synthesis, max_nodes=5, held-out exact match (1e-9)
chunk arm: raw rows, exact input match then 1-NN L1 at same arity; best prefix whose bytes <= method bytes
byte accounting: chunk row = 8*(inputs+1) B, method = size_of::<Expr>() per node
families: filename prefix (num = arithmetic CSV, txt = text-transform TSV)
hardware: {platform.machine()}, {cpu()}
date: {datetime.datetime.now().isoformat()}
caveat: numeric datasets use 5 seeded splits; text-transform datasets use the one
        documented split (no seeded text split yet). The method language covers the numeric
        family by construction. One machine, synthetic rows, no external datasets.
"""
    (out / "protocol.txt").write_text(protocol)
    with (out / "rows.jsonl").open("w") as fh:
        for r in results:
            fh.write(json.dumps(r) + "\n")
    (out / "summary.json").write_text(json.dumps(aggregate, indent=2) + "\n")

    print(f"skipped (unsupported or failed): {skipped}")
    print(f"{'family':<8} {'n':>5} {'method':>8} {'chunk':>8} {'m-wins':>7} {'c-wins':>7} {'ties':>5}")
    for name, a in sorted(aggregate.items()):
        print(
            f"{name:<8} {a['n']:>5} {a['method']:>8.3f} {a['chunk']:>8.3f} "
            f"{a['method_wins']:>7} {a['chunk_wins']:>7} {a['ties']:>5}"
        )
    print(f"wrote {out.relative_to(ROOT) if out.is_absolute() and out.is_relative_to(ROOT) else out}")


if __name__ == "__main__":
    main()
