#!/usr/bin/env bash
# Repeat a probe N times and print the headline metrics of each run.
# Final claims need three seeds/repeats (GOAL.md 9.5); this is the runner.
#
# usage: scripts/repeat_probe.sh 3 uv run --python 3.12 --with datasets \
#          python scripts/eval_mcq.py --benchmark mmlu --n 40 --model models/...
set -euo pipefail
N="${1:?usage: repeat_probe.sh N COMMAND...}"
shift
for i in $(seq 1 "$N"); do
  echo "=== run $i/$N: $* ==="
  "$@" 2>&1 | grep -E '"(benchmark|config|n|accuracy|mean_f1|pass_at_1|exact_match|strict_accuracy_on_supported|mean_evidence_recall_at_k|coverage)"' || true
done
