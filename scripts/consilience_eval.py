#!/usr/bin/env python3
"""Compare the consilience readout against its baselines on a labeled set.

For each claim in the set, runs the real scorer:

    anax consilience --input <sources.json> --json

and collects three rankings:

  readout     the model's score
  baseline    support - clash (the trivial comparator)
  count       independence x number of sources (expected independent sources)

Each is scored by AUROC against the claim labels (1 = well supported). With a
small set, AUROC is coarse; the report says so.

Usage:
  uv run --python 3.12 python scripts/consilience_eval.py
"""

import argparse
import datetime
import json
import platform
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def auroc(scores, labels):
    """Rank-based AUROC with ties counted as half (Mann-Whitney U)."""
    positives = [s for s, l in zip(scores, labels) if l == 1]
    negatives = [s for s, l in zip(scores, labels) if l == 0]
    if not positives or not negatives:
        return None
    wins = 0.0
    for p in positives:
        for n in negatives:
            if p > n:
                wins += 1.0
            elif p == n:
                wins += 0.5
    return wins / (len(positives) * len(negatives))


def score_claim(binary, sources):
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as handle:
        json.dump(sources, handle)
        path = handle.name
    try:
        out = subprocess.run(
            [binary, "consilience", "--input", path, "--json"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    finally:
        Path(path).unlink()
    return json.loads(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", default="experiments/consilience/claims.json")
    ap.add_argument("--binary", default=str(ROOT / "target/debug/anax"))
    ap.add_argument("--out", default=None)
    args = ap.parse_args()

    data = json.loads((ROOT / args.set).read_text())
    claims = data["claims"]
    rows = []
    for claim in claims:
        result = score_claim(args.binary, claim["sources"])
        rows.append(
            {
                "id": claim["id"],
                "label": claim["label"],
                "sources": len(claim["sources"]),
                "readout": result["score"],
                "baseline": result["baseline"],
                "count": result["independence"] * len(claim["sources"]),
                "support": result["support"],
                "clash": result["clash"],
                "independence": result["independence"],
            }
        )

    labels = [r["label"] for r in rows]
    summary = {}
    for metric in ("readout", "baseline", "count", "support", "independence"):
        summary[metric] = auroc([r[metric] for r in rows], labels)

    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    out = Path(args.out) if args.out else ROOT / "reports" / f"consilience-eval-{stamp}"
    out.mkdir(parents=True, exist_ok=True)
    protocol = f"""study: consilience readout vs baselines
binary: {args.binary}
claim set: {args.set} ({len(claims)} claims; rubric in the file)
metrics: readout = model score; baseline = support - clash; count = independence x sources
statistic: AUROC against the claim labels (1 = well supported)
hardware: {platform.machine()}, {platform.processor() or 'unknown'}
date: {datetime.datetime.now().isoformat()}
caveat: one annotator, hand-assigned source features, {len(claims)} claims - AUROC is coarse
        and this is a signal test, not a benchmark.
"""
    (out / "protocol.txt").write_text(protocol)
    with (out / "rows.jsonl").open("w") as handle:
        for row in rows:
            handle.write(json.dumps(row) + "\n")
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")

    print(f"{'claim':<22} {'label':>5} {'readout':>8} {'baseline':>9} {'count':>7}")
    for r in rows:
        print(f"{r['id']:<22} {r['label']:>5} {r['readout']:>8.3f} {r['baseline']:>9.3f} {r['count']:>7.2f}")
    print()
    print(f"{'metric':<14} AUROC")
    for metric, value in summary.items():
        shown = "n/a" if value is None else f"{value:.3f}"
        print(f"{metric:<14} {shown}")
    print(f"wrote {out.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
