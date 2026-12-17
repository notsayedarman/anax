#!/usr/bin/env bash
# Dev-metrics baseline: llama.cpp speed on the local organ model.
# Writes the protocol next to the raw numbers (GOAL.md 9.5).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MODEL="${1:?usage: bench_llama.sh MODEL.gguf}"
BIN="$ROOT/tools/llama.cpp/build/bin/llama-bench"
[ -x "$BIN" ] || { echo "missing $BIN: build llama.cpp first" >&2; exit 1; }
OUT="$ROOT/reports/llama-bench-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$OUT"
{
  echo "benchmark: llama-bench"
  echo "runner: $("$BIN" --version 2>/dev/null | head -1)"
  echo "model: $MODEL"
  echo "model_bytes: $(stat -c %s "$MODEL")"
  echo "hardware: $(uname -srm)"
  echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
  echo "gpu: $(nvidia-smi --query-gpu=name,memory.total --format=csv,noheader 2>/dev/null || echo none)"
  echo "date: $(date -Is)"
  echo "flags: -p 512 -n 128 -r 3 (3 reps, median reported by llama-bench)"
} > "$OUT/protocol.txt"
"$BIN" -m "$MODEL" -p 512 -n 128 -r 3 | tee "$OUT/llama-bench.txt"
echo "raw: $OUT"
