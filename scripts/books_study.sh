#!/usr/bin/env bash
# Step-by-step study: what does Anax learn from a real textbook corpus?
#
#  0  question
#  1  fetch a bounded slice of the Hugging Face dataset (only if absent)
#  2  look at the raw records before parsing them
#  3  derive one dataset per book: heading line -> cleaned title
#  4  look at the derived rows before feeding
#  5  feed, with the CLI's own preview of the first dataset
#  6  inspect what committed and what quarantined
#  7  write the report (protocol + outputs)
#
# Usage: scripts/books_study.sh [MAX_BOOKS]      (default 10)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
BOOKS="${1:-10}"
DIR=data/open-access-books
SLICE="$DIR/first200.jsonl"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/anax-books-XXXXXX")"
IMAGE="$WORK/books.anax"
STAMP=$(date +%Y%m%d-%H%M%S)
OUT="reports/books-study-$STAMP"
BIN=target/release/anax

step() { printf '\n=== %s ===\n' "$*"; }

step "0 · question"
echo "Can the text-method language learn a real transformation from a textbook corpus,"
echo "and how often does it commit versus quarantine? One dataset per book, one image."

step "1 · fetch a bounded slice (the dataset is 443 MB; 200 records is enough)"
mkdir -p "$DIR"
if [ ! -s "$SLICE" ]; then
  curl -sSfL "https://huggingface.co/datasets/benxh/open-access-books-v1/resolve/main/finalData.jsonl" \
    | head -n 200 > "$SLICE" || true
fi
echo "slice: $(wc -l < "$SLICE") records, $(du -h "$SLICE" | cut -f1)"

step "2 · look at the raw records before parsing them"
python3 - "$SLICE" <<'PY'
import json, sys
with open(sys.argv[1]) as handle:
    for i, line in enumerate(handle):
        if i >= 2:
            break
        d = json.loads(line)
        print(f"[{i}] {d.get('name')} · {d.get('year')} · {d.get('license')} · content {len(d.get('content') or ''):,} chars")
PY

step "3 · derive one dataset per book (heading lines -> cleaned titles)"
rm -rf "$DIR/pairs"
python3 scripts/make_books_pairs.py --input "$SLICE" --out "$DIR/pairs" --max-books "$BOOKS"

step "4 · look at the derived rows before feeding"
FIRST=$(head -1 "$DIR/pairs/manifest.txt")
echo "first dataset: $FIRST ($(wc -l < "$FIRST") rows)"
head -3 "$FIRST" | sed 's/^/  /'

step "5 · feed (the CLI previews the first dataset as well)"
cargo build -q --release -p anax-cli
mkdir -p "$OUT"
"$BIN" feed --manifest "$DIR/pairs/manifest.txt" --image "$IMAGE" --batch 25 \
  --max-ops 3 --keep-comments --state "$OUT/feed-progress.json" | tee "$OUT/feed.txt" | tail -2

step "6 · inspect what committed and what quarantined"
"$BIN" image show "$IMAGE" > "$OUT/image-summary.txt"
"$BIN" image show "$IMAGE" --text | grep -E '^  Skill.*verified=true' > "$OUT/committed.txt" || true
grep -E 'compartment' "$OUT/image-summary.txt"
echo "committed methods: $(wc -l < "$OUT/committed.txt")"
head -3 "$OUT/committed.txt" | sed 's/^/  /'

step "7 · record"
{
  echo "study: textbook corpus feed"
  echo "date: $(date -Is)"
  echo "dataset: benxh/open-access-books-v1 (Hugging Face), CC-licensed textbooks"
  echo "slice: $SLICE ($(wc -l < "$SLICE") records)"
  echo "derived: $(wc -l < "$DIR/pairs/manifest.txt") books as datasets"
  echo "command: $BIN feed --manifest $DIR/pairs/manifest.txt --image <tmp>/books.anax --batch 25 --max-ops 3 --keep-comments"
  echo "result: $(tail -1 "$OUT/feed.txt")"
  echo "note: prose is not transformation data; headings are the one real transform."
  echo "hardware: $(uname -srm), $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
} > "$OUT/protocol.txt"
echo "wrote $OUT"
