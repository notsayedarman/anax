#!/usr/bin/env bash
# 2 GiB envelope measurement: run granite on the MX150 through Vulkan, sample
# nvidia-smi while it runs, and record peak VRAM next to the raw output.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/tools/llama.cpp/build-vk/bin/llama-cli"
MODEL="${1:-$ROOT/models/granite-4.0-h-1b-Q4_K_M.gguf}"
NGL="${2:-99}"
DEVICE="${3:-Vulkan1}"
CTX="${4:-4096}"
OUT="$ROOT/reports/vram-envelope-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$OUT"
{
  echo "benchmark: 2 GiB VRAM envelope"
  echo "runner: $BIN (Vulkan backend)"
  echo "model: $MODEL ($(stat -c %s "$MODEL") bytes)"
  echo "device: $DEVICE (NVIDIA GeForce MX150; nvidia-smi total 2048 MiB, Vulkan reports 2294 MiB)"
  echo "flags: -ngl $NGL, -c $CTX, -n 64, --temp 0, --no-warmup"
  echo "sampling: nvidia-smi memory.used every 0.2 s, peak = max sample"
  echo "hardware: $(uname -srm), i7-8550U"
  echo "date: $(date -Is)"
} > "$OUT/protocol.txt"

"$BIN" -m "$MODEL" -p "The capital of France is" -c "$CTX" -n 64 --temp 0 --no-warmup -ngl "$NGL" --device "$DEVICE" > "$OUT/run.txt" 2>&1 &
PID=$!
MAX=0; SUM=0; N=0
while kill -0 "$PID" 2>/dev/null; do
  U=$(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits | head -1)
  U=${U:-0}
  if [ "$U" -gt "$MAX" ]; then MAX=$U; fi
  SUM=$((SUM + U)); N=$((N + 1))
  sleep 0.2
done
wait "$PID" || RC=$?
RC=${RC:-0}
MEAN=$((N > 0 ? SUM / N : 0))
echo "peak_vram_mib=$MAX mean_vram_mib=$MEAN samples=$N exit=$RC" | tee -a "$OUT/protocol.txt"
tail -n 5 "$OUT/run.txt"
if [ "$MAX" -gt 2048 ]; then echo "FAIL: peak exceeds 2048 MiB"; exit 1; fi
if [ "$RC" -ne 0 ]; then echo "FAIL: runner exited $RC"; exit 1; fi
echo "PASS: peak $MAX MiB <= 2048 MiB and runner exited 0"
echo "raw: $OUT"
