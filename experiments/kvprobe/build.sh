#!/usr/bin/env bash
# Build the KV-cache adapter probe against the local llama.cpp build.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CXX="${CXX:-g++}"
"$CXX" -O2 -std=c++17 "$ROOT/experiments/kvprobe/kvprobe.cpp" \
  -I "$ROOT/tools/llama.cpp/include" \
  -I "$ROOT/tools/llama.cpp/ggml/include" \
  -L "$ROOT/tools/llama.cpp/build/bin" \
  -lllama -lggml -lggml-base -lggml-cpu \
  -Wl,-rpath,"$ROOT/tools/llama.cpp/build/bin" \
  -o "$ROOT/experiments/kvprobe/kvprobe"
echo "built $ROOT/experiments/kvprobe/kvprobe"
