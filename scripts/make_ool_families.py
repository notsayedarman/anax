#!/usr/bin/env python3
"""Write out-of-language numeric datasets for the equal-bytes study.

Families the current method language cannot express:
  mod-*.csv  out = (a*x + b*y) % m          (no modulo operator)
  pie-*.csv  out = x if x < 0 else c*x + 1  (no conditionals)
  noi-*.csv  out = x + y + noise            (not a function of the inputs)

Usage:
  python3 scripts/make_ool_families.py --out data/ool-families --per-family 40
"""

import argparse
import random
from pathlib import Path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="data/ool-families")
    ap.add_argument("--per-family", type=int, default=40)
    ap.add_argument("--rows", type=int, default=40)
    ap.add_argument("--seed", type=int, default=7)
    args = ap.parse_args()

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    rng = random.Random(args.seed)
    manifest = []
    for k in range(args.per_family):
        # modulo: arity 2
        a, b, m = rng.randrange(1, 5), rng.randrange(0, 9), rng.choice([3, 5, 7, 11])
        rows = [
            f"{x},{y},{(a * x + b * y) % m}"
            for x, y in (
                (rng.randrange(-9, 10), rng.randrange(-9, 10)) for _ in range(args.rows)
            )
        ]
        path = out / f"mod-{k:04d}.csv"
        path.write_text("\n".join(rows) + "\n")
        manifest.append(str(path))

        # piecewise: arity 1
        c = rng.randrange(1, 4)
        rows = []
        for _ in range(args.rows):
            x = rng.randrange(-9, 10)
            rows.append(f"{x},{x if x < 0 else c * x + 1}")
        path = out / f"pie-{k:04d}.csv"
        path.write_text("\n".join(rows) + "\n")
        manifest.append(str(path))

        # noisy: arity 2, same input can map to different outputs
        rows = []
        for _ in range(args.rows):
            x, y = rng.randrange(-9, 10), rng.randrange(-9, 10)
            noise = rng.choice([0, 0, 0, 1, -1])
            rows.append(f"{x},{y},{x + y + noise}")
        path = out / f"noi-{k:04d}.csv"
        path.write_text("\n".join(rows) + "\n")
        manifest.append(str(path))

    (out / "manifest.txt").write_text("\n".join(manifest) + "\n")
    print(f"wrote {len(manifest)} datasets to {out}")


if __name__ == "__main__":
    main()
