# Third-party dependencies

Transparency for what Anax uses. `Cargo.lock` is authoritative for exact versions; the
licenses below come from the installed crates' metadata.

## Engine crates (`anax-core`, `anax-env`, `anax-kv`)

| Crate | Version | License | Why |
|---|---|---|---|
| `blake3` | 1.8 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | Mind Image checksum and ledger hashes |
| `ed25519-dalek` | 2.2 | BSD-3-Clause | Optional Mind Image signatures |

Everything else in the engine crates is the Rust standard library.

## CLI application crate (`anax-cli`)

| Crate | Version | License | Why |
|---|---|---|---|
| `anyhow` | 1.0 | MIT OR Apache-2.0 | Error context at the command boundary |
| `clap` | 4.6 | MIT OR Apache-2.0 | Command tree |
| `clap_complete` | 4.6 | MIT OR Apache-2.0 | Completion scripts |
| `comfy-table` | 7.2 | MIT | Tables |
| `crossterm` | 0.29 | MIT | Terminal control (TUI) |
| `dialoguer` | 0.11 | MIT | Confirmation prompts |
| `indicatif` | 0.17 | MIT | Progress indicators |
| `libc` | 0.2 | MIT OR Apache-2.0 | SIGPIPE default on Unix |
| `owo-colors` | 4.4 | MIT | Colored status output |
| `rustyline` | 19.0 | MIT | Line editing and history |
| `tracing-subscriber` | 0.3 | MIT | Verbose logging |

## Local toolchains (not distributed with this repository)

| Project | License | Role |
|---|---|---|
| llama.cpp / ggml | MIT | Inference, GGUF, GPU backends (vendored locally in `tools/`, gitignored) |
| whisper.cpp | MIT | Hearing sense |
| MiniGrid | Apache-2.0 | Environment (`uv`, Python 3.12) |
| Gymnasium | MIT | Environment API |
| Hugging Face `datasets` | Apache-2.0 | Benchmark data in the probe scripts |
| reportlab | BSD-3-Clause | Paper PDF generation |
| `uv` | Apache-2.0 / MIT | Python environments |

## Model weights and datasets

Models are downloaded locally and are not part of this repository. Each carries its own
license, recorded in `docs/DECISIONS.md` D4 (permissive only: Apache-2.0, MIT, BSD family
where verified). Datasets (LoCoMo, LongBench, ARC-AGI, MMLU, HumanEval, ...) are used for
research evaluation under their own terms and are not redistributed here; `data/` is
gitignored.

## Attribution

The Apache-2.0 `NOTICE` file names the project's own notices. This page covers third-party
components. If you redistribute Anax, keep `LICENSE`, `NOTICE` and this page.
