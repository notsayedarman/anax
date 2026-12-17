#!/usr/bin/env bash
# SWE-bench Verified evaluation wrapper (official harness).
#
# Uses the official swebench package + Docker images. Validate the harness with
# the gold patch first, then pass a predictions JSONL produced by the mind:
#   scripts/eval_swebench.sh gold sympy__sympy-20590
#   scripts/eval_swebench.sh reports/swebench-preds.jsonl
#
# The model-patch side needs the full agent loop; until then this reports the
# harness status honestly (gold validates the pipeline, not the model).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PRED="${1:-gold}"
INSTANCE="${2:-}"
DATASET="${3:-princeton-nlp/SWE-bench_Verified}"
RUN_ID="mosaic-$(date +%Y%m%d-%H%M%S)"
ARGS=(--dataset_name "$DATASET" --predictions_path "$PRED" --max_workers 1 --run_id "$RUN_ID")
if [ -n "$INSTANCE" ]; then
  ARGS+=(--instance_ids "$INSTANCE")
fi
echo "protocol: official swebench harness, dataset $DATASET, predictions=$PRED, instance=${INSTANCE:-all}, run_id=$RUN_ID, docker"
cd "$ROOT"
exec uv run --python 3.12 --with swebench python -m swebench.harness.run_evaluation "${ARGS[@]}"
