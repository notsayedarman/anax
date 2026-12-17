#!/usr/bin/env bash
# Scripted end-to-end demo (deliverable 5).
#
# Shows, in order: readiness, Mind Image lifecycle, Assimilation from a CSV,
# answering from methods, drawing adopted methods, source removal followed by
# an answer from the image alone, and the hierarchy-vs-flat ablation.
#
# Usage: scripts/demo.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CLI="$ROOT/target/debug/mosaic-cli"
WORK="$(mktemp -d /tmp/opencode/mosaic-demo-XXXXXX)"
IMAGE="$WORK/mind.mosaic"
CSV="$WORK/arith.csv"

step() { printf '\n=== %s ===\n' "$1"; }

cd "$ROOT"
cargo build -q -p mosaic-cli

step "readiness"
"$CLI" doctor

step "create the Mind Image"
"$CLI" image init "$IMAGE"

step "write a dataset (source)"
python3 - "$CSV" <<'PY'
import sys
with open(sys.argv[1], "w") as f:
    f.write("x,y,out\n")
    for x in range(6):
        for y in range(5):
            f.write(f"{x},{y},{x + y}\n")
PY
wc -l "$CSV"

step "assimilate: induce, verify, commit"
"$CLI" assimilate --dataset "$CSV" --image "$IMAGE" --max-nodes 5

step "answer from the image"
"$CLI" ask --image "$IMAGE" --inputs 7,8

step "draw adopted methods"
"$CLI" draw --image "$IMAGE" --out "$WORK/drawing.svg"
head -c 160 "$WORK/drawing.svg"; echo

step "remove the source"
mv "$CSV" "$CSV.removed"
test -e "$CSV" && echo "source still present" || echo "source at $CSV: gone"

step "answer again, source gone"
"$CLI" ask --image "$IMAGE" --inputs 3,9

step "reload identity check"
"$CLI" image verify "$IMAGE"

step "inspect the image"
"$CLI" image show "$IMAGE"

step "RQ2 ablation (quick)"
"$CLI" ablate --methods 60 --queries 100 --repeats 10

step "speech out, then hearing it back"
"$CLI" sense --kind speech --input "Compact Mosaic can speak and hear." --output "$WORK/speech.wav"
"$CLI" sense --kind hearing --input "$WORK/speech.wav"

step "agent planner (dry run: nothing executes)"
"$CLI" plan --task "Remember the demo passed, then read the notes." --n 48 --dry-run --base "$WORK/agent"

printf '\nDemo artifacts: %s\n' "$WORK"
