# AGENTS.md

Anax is a local, single-user AI runtime written in Rust. It stores learned
methods in a versioned Mind Image (`.anax`; legacy `.mosaic` images still load),
answers from it, and hosts small GGUF models on one Linux machine. `GOAL.md` is
the project contract (project was Compact Mosaic; product is Anax; CLI is
`anax`). Default branch: `main`.

## Build and test

- `cargo build --workspace`, `cargo test --workspace`, `cargo clippy --workspace --all-targets`.
  Clippy must be 0 warnings; full suite is 477 tests, 0 failures.
- One test: `cargo test -p anax-core <name>`. Unit tests live inline
  (`#[cfg(test)] mod tests`); the only integration test is
  `crates/anax-kv/tests/kv_exact.rs`.
- Edition 2024: use a current toolchain (let-chains).
- `crates/anax-kv/build.rs` compiles `shim.cpp` with `g++` and links
  `tools/llama.cpp/build/bin`. The workspace does not build until that local
  llama.cpp build exists. `MOSAIC_LLAMA_DIR` overrides the llama.cpp root.
  Full setup: `docs/SETUP.md`.
- KV tests load `models/granite-4.0-h-1b-Q4_K_M.gguf` (or `MOSAIC_MODEL`) and
  skip when absent.
- JEPA real-scale tests (`induced_real_block0`, `induced_full_forward`) need
  `MOSAIC_JEPA=<path-to-gguf>` and run in the release profile (~6s and
  minutes-scale respectively). They skip when the model is absent.

## Workspace crates

- `crates/anax-core`: library (Mind Image, assimilation, routing/retrieval,
  KV bookkeeping, GGUF reader, JEPA encoder).
- `crates/anax-cli`: the `anax` binary. `src/main.rs` is the Clap command tree;
  one module per command group under `src/commands/`. Engine daemon lives in
  `src/engine/` (`mod.rs`, `state.rs`, `sync.rs`, `image.rs`, `methods.rs`,
  `branch.rs`, `sense.rs`, `env.rs`, `kv.rs`, `debate.rs`, `stream.rs`,
  `native.rs`).
- `crates/anax-env`: MiniGrid line-protocol bridge, learners, world models.
- `crates/anax-kv`: FFI adapter over llama.cpp sequence state.
- `crates/anax-mcp-server`: stdio JSON-RPC MCP server, wiki-restricted search.

## Run the CLI

- Run from the repository root; commands use relative paths such as
  `models/...` and `tools/llama.cpp/build/bin/...`.
- `cargo run -p anax-cli -- doctor` (or `./target/debug/anax doctor`)
  reports what is missing and how to fix it.
- Stateless commands run in-process. Stateful commands (memory branches,
  environment session, VRAM residency) go through the engine daemon:
  `anax engine start`, `anax runtime branch list`, `anax engine stop`.
- Daemon: Unix socket mode 0600 by default; optional TCP listener via
  `anax engine start --tcp-listen 127.0.0.1:0` (idea #20 cross-machine
  transport; same line protocol as the socket). The health endpoint reports
  the TCP address. No network listener by default.
- `anax runtime` mirrors every daemon endpoint and `--start` auto-launches
  the engine. `anax shell` is an interactive loop where each line runs as its
  own `anax` process. `anax agent chat|sessions` is the CLI agent (tools,
  permission gate, JSONL sessions). `anax events` follows daemon events;
  `anax experience` runs feedback learning.
- MiniGrid commands (`env`, `discover`, `methods`, `learn`, `learn-options`,
  `learn-multi`, `map`, `map-image`, `runtime env`) spawn
  `uv run --python 3.12 --with minigrid python scripts/minigrid_bridge.py`,
  so `uv` must be installed. Run from the repo root.
- Python probes use ad-hoc `uv run --python 3.12 --with <package> python
  scripts/...`. No requirements file; do not add one. Some probes need local
  data under `data/` (gitignored).
- `feed` writes `reports/feed-progress.json`; use `anax logs --follow` for the
  engine log.
- `anax measure -- COMMAND` records wall time, peak RSS and VRAM of the
  command's process tree.

## Conventions that are easy to miss

- Read `GOAL.md`, `docs/DECISIONS.md` and `docs/LIMITATIONS.md` before
  architectural changes. Numbers in `docs/STATUS.md` are claims, not current
  facts: rerun tests instead of trusting a count.
- Every benchmark writes `protocol.txt` next to its numbers in
  `reports/<name>-<timestamp>/` (protocol, hardware, baseline, caveats). Keep
  that convention. `reports/`, `data/`, `models/`, `tools/`, `target/`,
  `*.anax` and `*.mosaic` are gitignored: never commit weights, datasets,
  reports or built binaries.
- The engine crates (`anax-core`, `anax-env`, `anax-kv`) have zero external
  dependencies. The CLI (`anax-cli`) carries the terminal-UI dependencies
  (Clap, anyhow, owo-colors, comfy-table, dialoguer, indicatif, tracing).
  Adding more there is a design decision recorded in `docs/DECISIONS.md`.
- Mind Image writes go through `MindImage::save_atomic` (fsync, single rename,
  retention policy). `journal.rs` is the durable append/replay layer
  (`save_durable`/`open_durable`) for crash replay. Mind Image checksums and
  ledger hashes are BLAKE3 (format 3 adds optional Ed25519 signature over the
  content digest and ledger head); journal and KV spill keep FNV-1a for
  torn-write detection.
- One user, one machine, Linux only; no multi-tenant isolation. The engine
  daemon binds a local Unix socket, not a network port (TCP listener is
  opt-in via `--tcp-listen`).
- The GitHub remote is private. Never change its visibility.
- Mind Images are `.anax` files; the historical `.mosaic` extension, `MOSAIC1`
  magic, `MOSAIC_*` environment variables and the persisted `compact-mosaic`
  mind id are still read, so existing images and configurations keep working
  across the renames.
- Benchmarks and caveats: `docs/BENCHMARKS.md`.
