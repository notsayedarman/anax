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
import string
from pathlib import Path


def remove_vowels(text):
    return "".join(c for c in text if c.lower() not in "aeiou")


def sort_chars(text):
    return "".join(sorted(text))


def duplicate(text):
    return "".join(c * 2 for c in text)


def capitalize_words(text):
    return " ".join(w.capitalize() for w in text.split(" "))


def caesar(text, shift):
    out = []
    for c in text:
        if "a" <= c <= "z":
            out.append(chr((ord(c) - 97 + shift) % 26 + 97))
        else:
            out.append(c)
    return "".join(out)


def middle(text):
    i, j = text.find("["), text.find("]")
    return text[i + 1 : j] if 0 <= i < j else text


def word(rng):
    return "".join(rng.choice(string.ascii_lowercase) for _ in range(rng.randrange(3, 9)))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="data/ool-families")
    ap.add_argument("--per-family", type=int, default=40)
    ap.add_argument("--rows", type=int, default=40)
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument(
        "--text-per-family",
        type=int,
        default=0,
        help="text-transform families per out-of-language design (0 = numeric only)",
    )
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

    text_families = [
        ("vow", remove_vowels),
        ("srt", sort_chars),
        ("dup", duplicate),
        ("cap", capitalize_words),
        ("cae", lambda s: caesar(s, 3)),
        ("mid", middle),
    ]
    for prefix, transform in text_families:
        for k in range(args.text_per_family):
            rows = []
            for _ in range(args.rows):
                base = " ".join(word(rng) for _ in range(rng.randrange(1, 4)))
                if prefix == "mid":
                    base = f"[{base}]{word(rng)}"
                target = transform(base)
                if target != base:
                    rows.append(f"{base}\t{target}")
            if len(rows) < 8:
                continue
            path = out / f"{prefix}-{k:04d}.tsv"
            path.write_text("\n".join(rows) + "\n")
            manifest.append(str(path))

    (out / "manifest.txt").write_text("\n".join(manifest) + "\n")
    print(f"wrote {len(manifest)} datasets to {out}")


if __name__ == "__main__":
    main()
