# Setup

Reproducible from a fresh Omarchy/Arch-like Linux. No sudo is used anywhere.

## Prerequisites

- Rust and Cargo. Engine crates: MSRV 1.88 (verified). CLI: follows its dependencies; verified with stable 1.100.1.
- `g++`, `make`, `cmake` for the llama.cpp build.
- `uv` for Python 3.12 probes and the MiniGrid bridge.
- git.
- Optional: Docker (SWE-bench harness), NVIDIA driver with Vulkan (GPU runs).

Check the machine first:

```bash
anax doctor        # after a build
```

## Build and test

```bash
cargo build --workspace
cargo test --workspace
```

The workspace builds without local model assets: `anax-kv` needs the llama.cpp build
below, and its integration tests skip when the model is absent. The optional `kv` feature
of the CLI needs the same build:

```bash
cargo test -p anax-cli --features kv
```

## Install

See `docs/INSTALL.md` for the release binary and the completion setup.

```bash
scripts/install.sh                  # ~/.local/bin, config, readiness report
scripts/install.sh --prefix DIR     # elsewhere
```

No sudo and no system changes: the binary, config and state stay under your home
directory.

## Local inference toolchain (gitignored)

```bash
mkdir -p tools models
git clone --depth 1 https://github.com/ggml-org/llama.cpp tools/llama.cpp
cmake -B tools/llama.cpp/build -DCMAKE_BUILD_TYPE=Release -DGGML_CUDA=OFF -DLLAMA_CURL=OFF
cmake --build tools/llama.cpp/build -j8 --target llama-cli llama-bench llama-perplexity llama-mtmd-cli llama-tts llama-server llama-embedding
```

`MOSAIC_LLAMA_DIR` points the build at another llama.cpp root.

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
(cd tools/whisper.cpp && sh ./models/download-ggml-model.sh base && \
  cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build -j8 --target whisper-cli)
```

## Models (gitignored, permissive licenses in `docs/DECISIONS.md` D4)

```bash
curl -L -o models/granite-4.0-h-1b-Q4_K_M.gguf \
  https://huggingface.co/ibm-granite/granite-4.0-h-1b-GGUF/resolve/main/granite-4.0-h-1b-Q4_K_M.gguf
curl -L -o models/SmolVLM-256M-Instruct-Q8_0.gguf \
  https://huggingface.co/ggml-org/SmolVLM-256M-Instruct-GGUF/resolve/main/SmolVLM-256M-Instruct-Q8_0.gguf
curl -L -o models/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf \
  https://huggingface.co/ggml-org/SmolVLM-256M-Instruct-GGUF/resolve/main/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf
curl -L -o models/Kokoro-82M-F32.gguf \
  https://huggingface.co/ggml-org/Kokoro-82M-GGUF/resolve/main/Kokoro-82M-F32.gguf
curl -L -o models/mmproj-Kokoro-82M-F16.gguf \
  https://huggingface.co/ggml-org/Kokoro-82M-GGUF/resolve/main/mmproj-Kokoro-82M-F16.gguf
curl -L -o models/lejepa-vits16-pretrain-in1k-f16.gguf \
  https://huggingface.co/jepacpp/lejepa-vits16-pretrain-in1k-GGUF/resolve/main/lejepa-vits16-pretrain-in1k-f16.gguf
```

`MOSAIC_MODEL` overrides the model path used by the KV tests.

## Run

```bash
cargo run -p anax-cli -- doctor
scripts/demo_e2e.sh          # recorded end-to-end demo
scripts/demo.sh             # wider tour (senses need the model files)
```

The CLI binary is `anax`. Stateful commands use the engine daemon:

```bash
anax engine start
anax runtime branch list
anax engine stop
```

## MiniGrid

```bash
uv run --python 3.12 --with minigrid python scripts/minigrid_bridge.py MiniGrid-Empty-5x5-v0
```

The Rust bridge spawns this itself for `env`, `map` and `runtime env` commands.

## Benchmarks

See `docs/BENCHMARKS.md`. Raw runs and protocol files land in `reports/` (gitignored).
`docs/report-hashes.sha256` fingerprints them.

## Troubleshooting

- `anax doctor` names each missing piece and the fix.
- A build error about `shim.cpp` or `libllama` means the llama.cpp build above is missing.
- KV tests that print "skip: model not found" need the GGUF in `models/` or `MOSAIC_MODEL`.
- MiniGrid commands need `uv` and network access the first time (it fetches the package).
