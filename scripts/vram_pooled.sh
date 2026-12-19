#!/usr/bin/env bash
# Pooled 2 GiB envelope: generator + vision hot on the MX150, hearing + speech
# running in RAM at the same time. Samples VRAM and system memory while all
# four run, and records peaks next to raw logs.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
AVAIL_MIB=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo)
if [ "$AVAIL_MIB" -lt 6144 ]; then
  echo "REFUSED: ${AVAIL_MIB} MiB available, need >= 6144 MiB to pool four organs without risking an OOM" >&2
  exit 1
fi
VK="$ROOT/tools/llama.cpp/build-vk/bin"
CPU="$ROOT/tools/llama.cpp/build/bin"
WS="$ROOT/tools/whisper.cpp/build/bin/whisper-cli"
VB="$ROOT/tools/whisper.cpp/build/bin/whisper-vad-speech-segments"
VM="$ROOT/tools/whisper.cpp/models/for-tests-silero-v6.2.0-ggml.bin"
WM="$ROOT/tools/whisper.cpp/models/ggml-base.bin"
IMG="${1:-$ROOT/.config-preview.png}"
if [ ! -f "$IMG" ]; then
  IMG="/home/raze/.config/omarchy/plugins/io.github.murali-lns.task-manager/preview.png"
fi
OUT="$ROOT/reports/vram-pooled-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$OUT"

{
  echo "benchmark: pooled organ envelope (2 GiB VRAM budget)"
  echo "hot on GPU: generator granite Q4_K_M (-ngl 99 Vulkan1). All senses in RAM (pooling rule: one heavy thing hot)."
  echo "in RAM: hearing whisper base, speech Kokoro-82M, JEPA ViT-S encoder (Rust), e5-small embedding, Silero VAD, Qwen3 reranker server"
  echo "not included: nothing selected; see docs/DECISIONS.md D4 for the slate"
  echo "sampling: nvidia-smi memory.used + /proc/meminfo every 0.2 s"
  echo "threads: 2 per process (4 processes)"
  echo "hardware: $(uname -srm), i7-8550U, MX150 2048 MiB"
  echo "date: $(date -Is)"
} > "$OUT/protocol.txt"

"$VK/llama-cli" -m "$ROOT/models/granite-4.0-h-1b-Q4_K_M.gguf" -c 4096 -ngl 99 --device Vulkan1 -p "Count from one to ten." -n 32 --temp 0 --no-warmup -t 2 > "$OUT/generator.txt" 2>&1 & P1=$!
"$VK/llama-mtmd-cli" -m "$ROOT/models/SmolVLM-256M-Instruct-Q8_0.gguf" --mmproj "$ROOT/models/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf" -c 4096 -ngl 0 --image "$IMG" -p "Describe briefly." -n 16 --temp 0 -t 2 > "$OUT/vision.txt" 2>&1 & P2=$!
"$WS" -m "$WM" -f "$ROOT/tools/whisper.cpp/samples/jfk.wav" -t 2 > "$OUT/hearing.txt" 2>&1 & P3=$!
"$CPU/llama-tts" -m "$ROOT/models/Kokoro-82M-F32.gguf" --mmproj "$ROOT/models/mmproj-Kokoro-82M-F16.gguf" -p "Pooled senses." --tts-voice af_heart --output "$OUT/speech.wav" > "$OUT/speech.txt" 2>&1 & P4=$!
"$ROOT/target/release/mosaic-cli" jepa --path "$ROOT/models/lejepa-vits16-pretrain-in1k-f16.gguf" --seed 0.5 > "$OUT/jepa.txt" 2>&1 & P5=$!
"$CPU/llama-embedding" -m "$ROOT/models/multilingual-e5-small-q8_0.gguf" -c 512 -p "The mind remembers verified methods." --pooling mean > "$OUT/embedding.txt" 2>&1 & P6=$!
"$VB" --vad-model "$VM" --file "$ROOT/tools/whisper.cpp/samples/jfk.wav" --no-prints > "$OUT/vad.txt" 2>&1 & P7=$!
( timeout -s TERM 30 "$CPU/llama-server" -m "$ROOT/models/qwen3-reranker-0.6b-q8_0.gguf" -c 512 --embeddings --pooling rank --port 8642 > "$OUT/reranker-server.txt" 2>&1 || true ) & P8=$!
( sleep 8; curl -s -m 60 --retry 12 --retry-delay 2 --retry-all-errors http://127.0.0.1:8642/v1/rerank -H 'Content-Type: application/json' -d '{"model":"qwen3-reranker","query":"What is the capital of France?","documents":["Paris is the capital of France.","The mitochondrion is the powerhouse of the cell."]}' > "$OUT/rerank.json" 2>&1 ) & P9=$!

MAXV=0; MAXUSED=0; N=0
while kill -0 "$P1" 2>/dev/null || kill -0 "$P2" 2>/dev/null || kill -0 "$P3" 2>/dev/null || kill -0 "$P4" 2>/dev/null || kill -0 "$P5" 2>/dev/null || kill -0 "$P6" 2>/dev/null || kill -0 "$P7" 2>/dev/null || kill -0 "$P8" 2>/dev/null || kill -0 "$P9" 2>/dev/null; do
  V=$(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits | head -1); V=${V:-0}
  A=$(awk '/MemAvailable/{print $2}' /proc/meminfo); T=$(awk '/MemTotal/{print $2}' /proc/meminfo)
  USED=$(( (T - A) / 1024 ))
  [ "$V" -gt "$MAXV" ] && MAXV=$V
  [ "$USED" -gt "$MAXUSED" ] && MAXUSED=$USED
  N=$((N + 1))
  sleep 0.2
done
RC1=0; wait "$P1" || RC1=$?
RC2=0; wait "$P2" || RC2=$?
RC3=0; wait "$P3" || RC3=$?
RC4=0; wait "$P4" || RC4=$?
RC5=0; wait "$P5" || RC5=$?
RC6=0; wait "$P6" || RC6=$?
RC7=0; wait "$P7" || RC7=$?
RC8=0; wait "$P8" || RC8=$?
RC9=0; wait "$P9" || RC9=$?

echo "peak_vram_mib=$MAXV peak_ram_used_mib=$MAXUSED samples=$N exits=$RC1/$RC2/$RC3/$RC4/$RC5/$RC6/$RC7/$RC8/$RC9" | tee -a "$OUT/protocol.txt"
if [ "$MAXV" -gt 2048 ]; then echo "FAIL: pooled VRAM peak exceeds 2048 MiB"; exit 1; fi
if [ "$RC1$RC2$RC3$RC4$RC5$RC6$RC7$RC8$RC9" != "000000000" ]; then
  echo "FAIL: an organ exited nonzero ($RC1/$RC2/$RC3/$RC4/$RC5/$RC6/$RC7/$RC8/$RC9)"
  exit 1
fi
echo "PASS: pooled VRAM peak $MAXV MiB <= 2048 MiB and every organ exited 0"
tail -n 2 "$OUT/generator.txt"; tail -n 2 "$OUT/vision.txt"
echo "raw: $OUT"
