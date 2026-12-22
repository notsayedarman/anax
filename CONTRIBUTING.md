# Contributing to Anax

The repository is private, so contributions come from people who already have access. This
guide applies to them.

## Before you start

- Read [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/GLOSSARY.md`](docs/GLOSSARY.md)
  and [`docs/LIMITATIONS.md`](docs/LIMITATIONS.md).
- For anything larger than a bug fix, open a feature request first and describe the
  capability you want, not only the implementation.
- Never report a security problem in an issue: see [`SECURITY.md`](SECURITY.md).

## Development

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo llvm-cov --workspace --summary-only   # coverage (needs cargo-llvm-cov + llvm-tools)
```

The `anax-kv` crate and the CLI's `kv` feature need a local llama.cpp build and a GGUF
model; see [`docs/SETUP.md`](docs/SETUP.md). Their tests skip when the model is absent.

## Rules the code follows

1. **Engine crates stay dependency-free** except the recorded cryptography exceptions
   (`blake3`, `ed25519-dalek` in `anax-core`). Terminal-UI dependencies belong to
   `anax-cli`. Adding one anywhere is a design decision recorded in `docs/DECISIONS.md`.
2. **One `unsafe` seam.** All FFI lives in `anax-kv` behind a hand-written C header and a
   C++ shim. No Rust struct mirrors a llama.cpp struct.
3. **Names are interfaces.** Follow `docs/GLOSSARY.md`; the banned-word lint is
   `scripts/naming_lint.sh`.
4. **Tests live with the code** (`#[cfg(test)] mod tests`), and behavior changes need one.
5. **Measurements carry their protocol.** Every benchmark writes `protocol.txt` next to
   its numbers under `reports/`.
6. **Never rewrite history in the records.** `GOAL.md`, `docs/DECISIONS.md` and
   `docs/MILESTONES.md` are append-only; add a dated note instead.
7. **No weight training** in the runtime, and no hidden network calls.

## Pull requests

- One coherent change per PR, with the test or command that proves it.
- Use the [pull request template](.github/PULL_REQUEST_TEMPLATE.md).
- Say which crates and which documented claims it touches.
- CI must pass (tests and clippy; the KV jobs are local-only).

## AI-assisted contributions

AI assistance is allowed and must be disclosed in the PR description. The human submitting
the change is responsible for understanding and defending it. The repository itself is
substantially AI-assisted under human direction; see `MAINTAINERS.md`.

## Feature requests

Describe the capability, who needs it, what evidence would show it works, and what would
make it a failure. "I want 10x" is not a request; "the system should answer after source
removal with a traced file set" is.

## Bug reports

Include the command, the expected and actual output, the version (`anax --version`), the OS,
and whether local models or llama.cpp were involved. A minimal reproduction is worth more
than a screenshot.

## Recognition

Contributors are named in the release notes for the version that includes their change and
in [`CONTRIBUTORS.md`](CONTRIBUTORS.md).
