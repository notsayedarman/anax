#!/usr/bin/env python3
"""Derive text-transform pairs from textbook markdown headings.

Each book's heading lines ("# Title", "## Section", ...) become (raw line,
cleaned title) pairs: the text-method language can express stripping prefixes
and trimming, so this asks whether it learns a book's heading convention.

The books are prose, not transformation data, so this is the honest way to feed
them: a real transformation that exists in the corpus, one dataset per book.

Usage:
  python3 scripts/make_books_pairs.py --input data/open-access-books/first200.jsonl \
      --out data/open-access-books/pairs --max-books 20
"""

import argparse
import json
import re
from pathlib import Path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--input", default="data/open-access-books/first200.jsonl")
    ap.add_argument("--out", default="data/open-access-books/pairs")
    ap.add_argument("--max-books", type=int, default=20)
    ap.add_argument("--min-rows", type=int, default=20)
    args = ap.parse_args()

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    manifest = []
    books = 0
    with open(args.input) as handle:
        for index, line in enumerate(handle):
            if books >= args.max_books:
                break
            doc = json.loads(line)
            content = doc.get("content") or ""
            pairs = []
            for row in content.splitlines():
                stripped = row.strip()
                if not stripped.startswith("#"):
                    continue
                cleaned = stripped.lstrip("#").strip()
                if cleaned and cleaned != stripped:
                    pairs.append((stripped, cleaned))
            if len(pairs) < args.min_rows:
                continue
            slug = re.sub(r"[^a-z0-9]+", "-", (doc.get("name") or f"book{index}").lower())
            slug = slug.strip("-")[:40] or "book"
            path = out / f"{slug}-{index:03d}.tsv"
            path.write_text("\n".join(f"{a}\t{b}" for a, b in pairs) + "\n")
            manifest.append(str(path))
            books += 1
    (out / "manifest.txt").write_text("\n".join(manifest) + "\n")
    print(f"wrote {books} datasets to {out}")


if __name__ == "__main__":
    main()
