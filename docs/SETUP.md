# Setup

Reproducible from a fresh Omarchy/Arch-like Linux. No sudo is used anywhere.

## Prerequisites

- Rust and Cargo (built with 1.100.1).
- `uv` for Python 3.12 environments (system Python is only used for stdlib scripts).
- git, cmake, gcc, g++, make.
- Optional: Docker (SWE-bench harness), NVIDIA driver with Vulkan (GPU runs).

## Build the project

```bash
cargo build --workspace
cargo test --workspace
```

Expected: 200+ tests pass, including `crates/xenarch-kv` exactness tests when a local GGUF and the
llama.cpp build exist (otherwise they skip).

## Local inference toolchain (gitignored)

```bash
mkdir -p tools models
git clone --depth 1 https://github.com/ggml-org/llama.cpp tools/llama.cpp
cmake -B tools/llama.cpp/build -DCMAKE_BUILD_TYPE=Release -DGGML_CUDA=OFF -DLLAMA_CURL=OFF
cmake --build tools/llama.cpp/build -j8 --target llama-cli llama-bench llama-perplexity llama-mtmd-cli llama-tts
```

Vulkan (measured on the MX150; needs headers if not installed system-wide):

```bash
git clone --depth 1 https://github.com/KhronosGroup/Vulkan-Headers tools/Vulkan-Headers
cmake -B tools/llama.cpp/build-vk -DGGML_VULKAN=ON -DCMAKE_BUILD_TYPE=Release -DLLAMA_CURL=OFF \
  -DVulkan_INCLUDE_DIR="$PWD/tools/Vulkan-Headers/include"
cmake --build tools/llama.cpp/build-vk -j8 --target llama-cli llama-bench llama-mtmd-cli llama-tts
```

Hearing:

```bash
git clone --depth 1 https://github.com/ggerganov/whisper.cpp tools/whisper.cpp
(cd tools/whisper.cpp && sh ./models/download-ggml-model.sh base && cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build -j8 --target whisper-cli)
```

## Models (gitignored, permissive licenses recorded in docs/DECISIONS.md D4)

```bash
curl -L -o models/granite-4.0-h-1b-Q4_K_M.gguf https://huggingface.co/ibm-granite/granite-4.0-h-1b-GGUF/resolve/main/granite-4.0-h-1b-Q4_K_M.gguf
curl -L -o models/SmolVLM-256M-Instruct-Q8_0.gguf https://huggingface.co/ggml-org/SmolVLM-256M-Instruct-GGUF/resolve/main/SmolVLM-256M-Instruct-Q8_0.gguf
curl -L -o models/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf https://huggingface.co/ggml-org/SmolVLM-256M-Instruct-GGUF/resolve/main/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf
curl -L -o models/Kokoro-82M-F32.gguf https://huggingface.co/ggml-org/Kokoro-82M-GGUF/resolve/main/Kokoro-82M-F32.gguf
curl -L -o models/mmproj-Kokoro-82M-F16.gguf https://huggingface.co/ggml-org/Kokoro-82M-GGUF/resolve/main/mmproj-Kokoro-82M-F16.gguf
curl -L -o models/lejepa-vits16-pretrain-in1k-f16.gguf https://huggingface.co/jepacpp/lejepa-vits16-pretrain-in1k-GGUF/resolve/main/lejepa-vits16-pretrain-in1k-f16.gguf
```

## Run

```bash
cargo run -p xenarch-cli -- doctor
# or, after `cargo build -p xenarch-cli`:
./target/debug/xenarch doctor
./target/debug/xenarch engine start   # stateful operations run in the engine daemon
scripts/demo.sh
```

`doctor` reports readiness in plain language and names the fix for anything missing. The
engine daemon listens on a local Unix socket (`$XDG_RUNTIME_DIR/xenarchy/engine.sock` by
default); `xenarch engine stop` shuts it down.

## Benchmarks

See `docs/BENCHMARKS.md`. Raw runs and protocol files land in `reports/` (gitignored).
Datasets are fetched on demand into `data/` (gitignored) by the scripts or `uv`.
