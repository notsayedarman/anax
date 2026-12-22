# Reproducibility

What a stranger can rebuild from a clone, and what needs local assets. Verified
2026-12-22 in a fresh clone of the tag, with no `tools/`, `models/`, `data/` or `reports/`
present.

## Baseline and pins

| Fact | Value |
|---|---|
| Tag | `anax-v0.2.0` (commit `81720f3`) is the verified run below; later tags exist (`anax-v0.3.0`) and should be re-verified before being cited |
| Rust | `rustc 1.100.1` used for the verified run; the engine crates declare MSRV 1.88 (verified on x86_64 and ARM64 Linux), the CLI follows its dependencies (no declared MSRV) |
| Dependencies | pinned by the committed `Cargo.lock` |
| Python probes | `uv 0.13.12` (ad-hoc `uv run --with ...`, no requirements file) |
| llama.cpp | local checkout at `b8d32bd` (gitignored, not part of the clone) |
| Platform | Linux (Omarchy), i7-8550U, NVIDIA MX150 2048 MiB, 15.5 GiB RAM |

## Reproduce the dependency-free engine

```bash
git clone --depth 1 --branch anax-v0.2.0 <repository> anax-repro
cd anax-repro
cargo test --workspace --exclude anax-kv
cargo clippy --workspace --exclude anax-kv --all-targets -- -D warnings
```

Verified output from the fresh clone:

```
test result: ok. 75 passed; 0 failed ...     (anax-cli)
test result: ok. 152 passed; 0 failed ...    (anax-core)
test result: ok. 97 passed; 0 failed ...     (anax-env)
clippy: Finished ... (exit 0, -D warnings)
```

`anax-kv` is excluded because it links a local llama.cpp build; that is the only
excluded crate, and the CLI does not depend on it.

## Full suite (needs local assets)

1. Build llama.cpp as `docs/SETUP.md` describes (`tools/llama.cpp/build/bin`), or set
   `MOSAIC_LLAMA_DIR` to an existing build.
2. Provide a GGUF at `models/granite-4.0-h-1b-Q4_K_M.gguf` (or set `MOSAIC_MODEL`).
3. Then:

```bash
cargo test --workspace          # adds the 2 KV integration tests against the real model
cargo test -p anax-kv           # restore exactness + independent forks
```

MiniGrid commands additionally need `uv` with the `minigrid` package, and the
benchmark probes need their datasets under `data/` (see `docs/BENCHMARKS.md`).

## Demonstrate end to end

```bash
cargo build -p anax-cli
scripts/demo_e2e.sh            # writes reports/demo-e2e-<timestamp>/ (protocol + transcript)
```

## What a clone does not reproduce

- Raw benchmark artifacts: `reports/` is gitignored by policy. Publishing a hashed
  subset is an open item.
- The KV/model runs without the local llama.cpp build and the GGUF above.
- Absolute timings: the laptop is thermally throttled; compare interleaved A/B runs,
  not single medians (protocols sit next to every recorded run).
