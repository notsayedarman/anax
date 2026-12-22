# Changelog

All notable changes to this project are documented here. Format: Keep a Changelog 1.1.0.
Versioning: Semantic Versioning 2.0.0. While the major version is 0, breaking changes may
ship in a minor version and are called out in the release notes.

## [Unreleased]

## [0.3.0] - 2026-12-22

The first Anax release: the project was renamed from Compact Mosaic through XenArchy to
Anax, and the web application was replaced by a CLI-native runtime.

### Added

- A single `anax` CLI with a full command tree, plus a TUI dashboard (`anax tui`), an
  interactive shell with line editing, history and completion (`anax shell`), and shell
  completion scripts (`anax completions <shell>`).
- A universal installer (`scripts/install.sh`, optional `--completions`) and `docs/INSTALL.md`.
- A local engine daemon over a Unix domain socket (`anax engine ...`) replacing the HTTP
  runtime API, with typed `anax runtime ...` commands for the whole API surface.
- A CLI agent with streaming provider output, gated tools and JSONL sessions
  (`anax agent chat|sessions`), plus `anax events` and `anax experience`.
- Mind Image format 3: BLAKE3 checksum and ledger chain, optional Ed25519 signatures with
  explicit trust (`anax image keygen|sign|verify`); formats 1 and 2 still load.
- The `.anax` default extension for Mind Images; legacy `.mosaic` images still load.
- An optional `kv` feature that lets the daemon host a llama.cpp KV context and account for
  its real allocations (`anax runtime kv ...`).
- A fresh-clone reproduction runbook (`docs/REPRODUCIBILITY.md`).

### Changed

- The project, application and CLI are named Anax (`anax`); crates are `anax-core`,
  `anax-cli`, `anax-env`, `anax-kv`.
- HumanEval and MMLU are reported at official scale (0.396 over 164 problems, 0.526 at
  n=500) next to the existing probes.
- The equal-bytes study is multi-seed and includes out-of-language families.

### Removed

- The browser applications (`apps/gantry`, `apps/portfolio`, `apps/companion`), the HTTP
  runtime API and the web progress page.

### Fixed

- Region and slot descriptor geometry; the plan tool's symlink escape; unbounded spatial
  decoding; GGUF tensor pre-allocation; a broken-pipe panic; a CI workflow that still named
  the pre-rename crate.

## Earlier tags

`anax-v0.1.0` and `anax-v0.2.0` (2026-12-22) are pre-release milestones of the same tree
(the crate version stayed 0.1.0 until 0.3.0). They are kept for the recorded artifacts and
the verified reproduction run; see `git log` and `docs/REPRODUCIBILITY.md`.
