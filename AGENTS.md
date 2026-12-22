# AGENTS.md

XenArchy is a local, single-user AI runtime written in Rust. It stores learned
methods in a versioned Mind Image (`.mosaic`), answers from it, and hosts small GGUF
models on one Linux machine. `GOAL.md` is the project contract, written when the
project was named Compact Mosaic: the product is now XenArchy and the CLI is
`xenarch`. Default branch: `master`.

## Build and test

- `cargo build --workspace`, `cargo test --workspace`.
- One test: `cargo test -p xenarch-core <name>`. Unit tests live inline in each source file
  (`#[cfg(test)] mod tests`); the only integration test is `crates/xenarch-kv/tests/kv_exact.rs`.
- Edition 2024: use a current toolchain (the code uses let-chains).
- `crates/xenarch-kv/build.rs` compiles `shim.cpp` with `g++` and links
  `tools/llama.cpp/build/bin`. The workspace does not build until that local llama.cpp
  build exists. `MOSAIC_LLAMA_DIR` overrides the llama.cpp root. Full setup: `docs/SETUP.md`.
- The KV tests load `models/granite-4.0-h-1b-Q4_K_M.gguf` (or `MOSAIC_MODEL`) and skip
  when it is absent.

## Run the CLI

- Run from the repository root: commands use relative paths such as `models/...` and
  `tools/llama.cpp/build/bin/...`.
- `cargo run -p xenarch-cli -- doctor` (or `./target/debug/xenarch doctor`) reports what
  is missing and how to fix it.
- The CLI is the primary interface. Stateless commands run in-process. Stateful commands
  (memory branches, an environment session, VRAM residency) go through the engine daemon:
  `xenarch engine start`, `xenarch runtime branch list`, `xenarch engine stop`. The
  daemon listens on a Unix socket with mode 0600; there is no network listener and no
  browser surface. `xenarch runtime` mirrors every daemon endpoint and `--start`
  auto-launches the engine; `xenarch shell` is an interactive loop (line editing, history,
  command completion) where each line runs as its own `xenarch` process. `xenarch agent chat|sessions` is the CLI agent (tools,
  permission gate, JSONL sessions), `xenarch events` follows daemon events and
  `xenarch experience` runs feedback learning.
- MiniGrid commands (`env`, `discover`, `methods`, `learn`, `learn-options`, `learn-multi`,
  `map`, `map-image`, and `runtime env`) spawn
  `uv run --python 3.12 --with minigrid python scripts/minigrid_bridge.py`, so `uv` must be
  installed. The library resolves the script from the repository root; run from the root.
- Python probes use ad-hoc `uv run --python 3.12 --with <package> python scripts/...`.
  There is no requirements file; do not add one. Some probes need local data under
  `data/` (gitignored), e.g. `data/locomo/locomo10.json` for `scripts/eval_locomo.py`.
- `feed` writes `reports/feed-progress.json`; the former web progress page is gone. Read
  the file, and use `xenarch logs --follow` for the engine log.
- `xenarch measure -- COMMAND` records wall time, peak RSS and VRAM of the command's
  process tree.

## Layout

- `crates/xenarch-core`: the library. Mind Image (`image.rs`), assimilation
  (`assimilate.rs`, `text.rs`), routing and retrieval, KV bookkeeping (`kv.rs`), residency,
  planner and agent, GGUF reader, JEPA encoder.
- `crates/xenarch-cli`: the binary `xenarch`. `src/main.rs` is the Clap command tree and
  dispatch; one module per command group. `daemon*.rs` is the Unix-socket engine daemon
  (state, image, methods, branches, environment, senses).
- `crates/xenarch-env`: MiniGrid line-protocol bridge, learners, world models.
- `crates/xenarch-kv`: FFI adapter over llama.cpp sequence state. The C shim keeps
  `llama.h` types on the C++ side; Rust sees opaque pointers only.
- `scripts/`: benchmark probes, demos, paper generation. `experiments/`: standalone probes
  (`kvprobe` builds with `build.sh`). `docs/`: design documents. `paper/`: the paper.

## Conventions that are easy to miss

- Read `GOAL.md`, `docs/DECISIONS.md` and `docs/LIMITATIONS.md` before architectural
  changes. Numbers in `docs/STATUS.md` are claims, not current facts: rerun tests instead
  of trusting a count.
- Every benchmark writes `protocol.txt` next to its numbers in
  `reports/<name>-<timestamp>/` (protocol, hardware, baseline, caveats). Keep that
  convention. `reports/`, `data/`, `models/`, `tools/`, `target/` and `*.mosaic` are
  gitignored: never commit weights, datasets, reports or built binaries.
- The engine crates (`xenarch-core`, `xenarch-env`, `xenarch-kv`) have zero external
  dependencies. The CLI application crate (`xenarch-cli`) carries the terminal-UI
  dependencies (Clap, anyhow, owo-colors, comfy-table, dialoguer, indicatif, tracing).
  Adding more there is a design decision recorded in `docs/DECISIONS.md`.
- Mind Image writes go through `MindImage::save_atomic` (fsync, single rename, retention
  policy). `journal.rs` is the durable append/replay layer (`save_durable`/`open_durable`)
  for crash replay. Mind Image checksums and ledger hashes are BLAKE3 (format 3 adds an optional
  Ed25519 signature over the content digest and ledger head); the journal and KV spill keep
  FNV-1a for torn-write detection.
- One user, one machine, Linux only; no multi-tenant isolation. The engine daemon binds a
  local Unix socket, not a network port.
- The GitHub remote is private. Never change its visibility.
- The Mind Image format keeps its historical names (`.mosaic` extension, `MOSAIC1` magic,
  `MOSAIC_*` environment variables, the persisted `compact-mosaic` mind id) so existing
  images and configurations keep working across the XenArchy rename.
- Benchmarks and their caveats: `docs/BENCHMARKS.md`.
