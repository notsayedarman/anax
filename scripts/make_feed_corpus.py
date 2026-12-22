#!/usr/bin/env python3
"""Write a large corpus of small transformation datasets for bulk feeding.

Two families, deterministic from a seed:
  num-*.csv   numeric rows; the last column is a small arithmetic expression
  txt-*.tsv   text pairs; the transform is a short pipeline of the engine's ops

The manifest lists every file, one path per line, for:
  anax feed --manifest data/feed-corpus/manifest.txt --image mind.mosaic

Usage:
  uv run --python 3.12 python scripts/make_feed_corpus.py --out data/feed-corpus --count 3000
"""

import argparse
import random
from pathlib import Path

NUMERIC_OPS = {"+": "add", "-": "sub", "*": "mul", "/": "div"}
CONSTANTS = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0, 12.0]
TEXT_PREFIXES = ["id-", "in_", "row", "x", "pre"]
TEXT_SUFFIXES = ["!", "?", "-out", "_end", "!"]


def gen_expr(rng, arity, depth=0):
    """A small expression tree: ('v', i) | ('c', x) | (op, a, b)."""
    if depth >= 2 or rng.random() < 0.45:
        if rng.random() < 0.6:
            return ("v", rng.randrange(arity))
        return ("c", rng.choice(CONSTANTS))
    op = rng.choice(list(NUMERIC_OPS))
    if op == "/":
        # Division only by a non-zero constant: rows must stay finite.
        return (op, gen_expr(rng, arity, depth + 1), ("c", rng.choice([1.0, 2.0, 4.0, 5.0])))
    return (op, gen_expr(rng, arity, depth + 1), gen_expr(rng, arity, depth + 1))


def eval_expr(expr, xs):
    if expr[0] == "v":
        return xs[expr[1]]
    if expr[0] == "c":
        return expr[1]
    a, b = eval_expr(expr[1], xs), eval_expr(expr[2], xs)
    return a + b if expr[0] == "+" else a - b if expr[0] == "-" else a * b


def expr_text(expr):
    if expr[0] == "v":
        return f"v{expr[1]}"
    if expr[0] == "c":
        return f"c{expr[1]}"
    return f"({NUMERIC_OPS[expr[0]]} {expr_text(expr[1])} {expr_text(expr[2])})"


def apply_ops(text, ops):
    for op in ops:
        kind = op[0]
        if kind == "upper":
            text = text.upper()
        elif kind == "lower":
            text = text.lower()
        elif kind == "trim":
            text = text.strip()
        elif kind == "reverse":
            text = text[::-1]
        elif kind == "strip_prefix" and text.startswith(op[1]):
            text = text[len(op[1]):]
        elif kind == "strip_suffix" and text.endswith(op[1]):
            text = text[: -len(op[1])]
        elif kind == "add_prefix":
            text = op[1] + text
        elif kind == "add_suffix":
            text = text + op[1]
        elif kind == "replace":
            text = text.replace(op[1], op[2], 1)
    return text


def gen_text(rng, rows_per_dataset):
    prefix = rng.choice(TEXT_PREFIXES)
    suffix = rng.choice(TEXT_SUFFIXES)
    ops = rng.choice(
        [
            [("strip_prefix", prefix), ("add_suffix", suffix)],
            [("strip_prefix", prefix), ("upper",), ("add_suffix", suffix)],
            [("add_prefix", prefix), ("lower",)],
            [("strip_suffix", suffix), ("reverse",)],
            [("replace", prefix, suffix)],
            [("trim",), ("upper",)],
            [("add_prefix", prefix), ("reverse",)],
            [("strip_suffix", suffix), ("lower",), ("add_prefix", prefix)],
            [("replace", prefix, suffix), ("upper",)],
            [("add_suffix", suffix), ("reverse",), ("add_prefix", prefix)],
        ]
    )
    rows = []
    for i in range(rows_per_dataset):
        core = f"{rng.randrange(100)}{rng.choice(['a', 'b', 'xy'])}{i}"
        source = (prefix + core) if rng.random() < 0.7 else (core + suffix)
        target = apply_ops(source, ops)
        if target != source:
            rows.append((source, target))
    return ops, rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="data/feed-corpus")
    ap.add_argument("--count", type=int, default=3000)
    ap.add_argument("--seed", type=int, default=0xC0FFEE)
    ap.add_argument("--rows", type=int, default=30)
    ap.add_argument("--max-arity", type=int, default=3)
    args = ap.parse_args()
    rows_per_dataset = max(6, args.rows)

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    rng = random.Random(args.seed)
    manifest = []
    numeric = 0
    text = 0
    for k in range(args.count):
        if k % 2 == 0:
            arity = 1 + (k % args.max_arity)
            expr = gen_expr(rng, arity)
            rows = []
            for _ in range(rows_per_dataset):
                xs = [float(rng.randrange(-9, 10)) for _ in range(arity)]
                rows.append(",".join(str(int(v)) if v == int(v) else v for v in xs) + "," + str(eval_expr(expr, xs)))
            path = out / f"num-{k:05d}.csv"
            path.write_text("\n".join(rows) + "\n")
            numeric += 1
        else:
            ops, rows = gen_text(rng, rows_per_dataset)
            if len(rows) < 8:
                continue
            path = out / f"txt-{k:05d}.tsv"
            path.write_text("\n".join(f"{a}\t{b}" for a, b in rows) + "\n")
            text += 1
        manifest.append(str(path))
    (out / "manifest.txt").write_text("\n".join(manifest) + "\n")
    print(f"wrote {len(manifest)} datasets to {out} ({numeric} numeric, {text} text)")
    print(f"manifest: {out / 'manifest.txt'}")


if __name__ == "__main__":
    main()
