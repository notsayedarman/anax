# Compact Mosaic

A portable, versioned mind: a fixed Runtime loads a Mind Image (`.mosaic`), hosts multiple
organ models on local GPU and CPU, assimilates datasets into verified hierarchical methods, and
grows by memory. Project name: Mosaic Runtime.

Status: M11 in progress; M9 (2 GiB envelope) and M10 (paper) are partial. See `GOAL.md` for the contract,
`docs/DECISIONS.md` for resolved decisions and `docs/MILESTONES.md` for evidence.
Setup: `docs/SETUP.md`. Limits: `docs/LIMITATIONS.md`. Benchmarks: `docs/BENCHMARKS.md`.

## Hardware target

2 GiB VRAM, 8 GiB RAM minimum. Development machine: Intel i7-8550U, 15 GiB RAM,
NVIDIA MX150 (2048 MiB), Omarchy Linux.

## Build and test

```bash
cargo build --workspace
cargo test --workspace
```

## CLI

```bash
# Readiness report: OS, CPU, RAM, GPU, models, runner.
cargo run -p mosaic-cli -- doctor

# VRAM admission against the 2048 MiB budget with the 64 MiB default reserve.
cargo run -p mosaic-cli -- budget --required-mib 1200 --reserve-mib 64

# Mind Image: create, inspect, reload-verify.
cargo run -p mosaic-cli -- image init /tmp/mind.mosaic
cargo run -p mosaic-cli -- image show /tmp/mind.mosaic
cargo run -p mosaic-cli -- image verify /tmp/mind.mosaic

# Assimilate a CSV (last column is the output) into the image, then answer.
cargo run -p mosaic-cli -- assimilate --dataset rows.csv --image /tmp/mind.mosaic
cargo run -p mosaic-cli -- ask --image /tmp/mind.mosaic --inputs 3,4

# Draw verified methods as SVG (drawing organ).
cargo run -p mosaic-cli -- draw --image /tmp/mind.mosaic --out drawing.svg

# RQ2 ablation: hierarchical vs flat method lookup.
cargo run --release -p mosaic-cli -- ablate --methods 400 --queries 200 --repeats 20
```

## Senses (local tooling, gitignored)

- Generator: llama.cpp + a GGUF model in `models/`.
- Vision: `llama-mtmd-cli` + SmolVLM-256M and its mmproj.
- Hearing: whisper.cpp + a multilingual whisper model.
- Speech: `llama-tts` + Kokoro-82M GGUF.

Each sense runs as a separate pooled process; at most one heavy sense is hot at a time.

## License

Apache-2.0. See `LICENSE` and `NOTICE`.

## Contact

Sayed Arman - sayedarman9064@gmail.com - for questions, collaboration or use of the benchmarks.

