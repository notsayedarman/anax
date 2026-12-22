<div align="center">
  <img src="branding/banner.png" alt="Anax - a local, memory-centric AI runtime" width="100%" />
</div>

# Anax

**A local, memory-centric AI runtime.**

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-2D5A4C)](LICENSE)
[![Version](https://img.shields.io/badge/version-0.3.0-191813)](CHANGELOG.md)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-7A5318)](Cargo.toml)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux-56534A)](docs/LIMITATIONS.md)
[![Status: research prototype](https://img.shields.io/badge/status-research%20prototype-8A3B32)](docs/STATUS.md)
[![Docs](https://img.shields.io/badge/docs-docs%2Findex.md-D4CEC0)](docs/index.md)

[Overview](#what-is-anax) · [Install](docs/INSTALL.md) · [Docs](docs/index.md) · [Architecture](docs/ARCHITECTURE.md) · [Benchmarks](docs/BENCHMARKS.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [License](#license)

---

## What is Anax?

Anax is a single-user AI runtime for Linux whose primary learned artifact is **memory, not
weights**. It keeps verified, executable methods in a versioned **Mind Image** (`mind.anax`),
routes work to them, and hosts small local models as organs around that memory. It ships as
one CLI binary with a TUI, an interactive shell and a local engine daemon.

## What problem does it solve?

Most systems concentrate capability in model parameters and treat memory as temporary
context. That is expensive to update, opaque to inspect, and lost at restart. Anax makes the
durable artifact an inspectable image: methods are induced from examples, checked on
held-out rows, and either adopted with a ledger entry or quarantined with a reason. With the
source data deleted, the image still answers. It also gives a place for identity,
provenance and policy that a chat context cannot hold.

## Who is it for?

- Researchers and engineers exploring learning without weight updates.
- Developers of local agents who need durable, auditable memory.
- Anyone running small models on modest hardware: the target is 2 GiB VRAM and 8 GiB RAM.

## What makes it different?

- **Memory as the architecture.** The primary artifact is a signed, branchable image with a
  hash-chained ledger - not a context window or an adapter.
- **Verified methods, not raw chunks.** Adoption requires a held-out pass; failures are
  quarantined and recorded.
- **One identity across branches.** Memory branches are states, never second selves.
- **Measured, including the negatives.** The equal-bytes advantage is real in language and
  zero outside it; the "hierarchy" speedup is matched exactly by a plain index. The project
  publishes both.

## Showcase

### Terminal

![Anax terminal interface: help, doctor, the TUI and an end-to-end session](docs/images/terminal.png)

<details><summary>Text version of the recorded session</summary>

```console
$ anax assimilate --dataset arith.csv --image demo.anax
Committed(Method { expr: Add(Var(0), Var(1)), arity: 2, support: 30, fit_pass: 1.0, held_out_pass: 1.0 })
$ anax ask --image demo.anax --inputs 3,9
12
$ mv arith.csv arith.csv.gone      # the source is removed
$ anax ask --image demo.anax --inputs 7,8
15
$ anax image verify demo.anax
PASS identity and routing identical after reload: compact-mosaic v2
```

</details>

### Interfaces

```console
$ anax --help                     the command tree
$ anax tui                        live dashboard: status, image, events, logs
$ anax shell                      interactive shell with completion and history
$ anax engine start               local daemon for stateful commands
$ anax runtime branch list        memory branches
$ anax agent chat "inspect the image"   agent with gated tools
$ anax completions bash           completion script
```

### Feature demonstrations

| Capability | Command | What you see |
|---|---|---|
| Learn a method from data | `anax assimilate --dataset rows.csv --image mind.anax` | committed methods or a quarantine reason |
| Answer without the source | `anax ask --image mind.anax --inputs 3,9` | the routed value |
| Prove reload identity | `anax image verify mind.anax` | PASS plus routing fingerprints |
| Sign and trust | `anax image keygen`, `anax image sign`, `anax image verify --pubkey` | TRUSTED or a refusal |
| Branch memory | `anax runtime branch fork a` | isolated overlay, one identity |
| Host a KV context | `anax runtime kv open models/model.gguf` | real allocation accounting |
| Visualize methods | `anax draw --image mind.anax --out drawing.svg` | an SVG sheet |

### Architecture

```
user
  |
  v
anax CLI (Clap)  ── direct ──>  engine library (anax-core)
  |                                 |
  | stateful                        +--> Mind Image · journal · branches · KV
  v                                 +--> assimilation · routing · retrieval
engine daemon (Unix socket)         +--> residency · budget · senses · gate · planner
  |
  +--> llama.cpp / ggml (C++, local)      inference and GPU backends
  +--> MiniGrid child process (Python)    environment bridge
```

Full diagram and crate responsibilities: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

---

## Technical information

### Features

- Versioned, signed Mind Image with BLAKE3 ledger, journal recovery and memory branches.
- Numeric and text method induction with held-out verification, commit or quarantine.
- Deterministic routing with a reload fingerprint.
- KV branch management over llama.cpp sequence state (optional `kv` feature).
- Explicit VRAM residency and budget state machine fed by real device memory.
- Pooled senses: text, vision, hearing, speech.
- Reversibility-gated tool loop and model-driven planner.
- MiniGrid environment bridge with allocentric spatial memory and a documented negative
  learner record.
- CLI, TUI, shell, completions, installer and a local agent chat with JSONL sessions.

### Technology stack

| Layer | Technology |
|---|---|
| Engine | Rust 2024, four crates (`anax-core`, `anax-env`, `anax-kv`, `anax-cli`) |
| Inference | llama.cpp / ggml (vendored locally, pinned), GGUF |
| Environment | MiniGrid via Gymnasium (Python 3.12, `uv`) |
| Terminal | Clap, crossterm, rustyline, owo-colors, comfy-table, dialoguer, indicatif |
| Persistence | Mind Image format 3 (`MOSAIC1`), BLAKE3, Ed25519, journal |
| Presentation | Self-contained HTML deck, HyperFrames video, PDF |
| Platform | Linux (x86-64), single user, no cloud |

### Installation

```bash
# Released binary (private repository: needs access)
gh release download anax-v0.3.0 --pattern anax --dir ~/.local/bin && chmod +x ~/.local/bin/anax

# Or build and install from source (no sudo)
scripts/install.sh --completions
```

Full guide, completions, update and uninstall: [`docs/INSTALL.md`](docs/INSTALL.md).

### Configuration

`anax config show|get|set|path` manages `~/.config/anax/config.json`:

| Key | Default | Meaning |
|---|---|---|
| `workspace` | current directory | root every user path is bounded to |
| `socket` | `$XDG_RUNTIME_DIR/anax/engine.sock` | engine control socket |
| `vram_mib` | GPU total (probe) or 2048 | VRAM budget |
| `reserve_mib` | 64 | VRAM kept free |
| `model_dir` | `<workspace>/models` | GGUF models |
| `agent_base_url` | `http://127.0.0.1:8081/v1` | OpenAI-compatible endpoint |
| `agent_model` | `granite-4.0-h-1b` | model name |
| `trusted_pubkey` | empty | required Mind Image signer |

### Usage examples

```bash
anax doctor
anax image init /tmp/mind.anax
anax assimilate --dataset rows.csv --image /tmp/mind.anax
anax ask --image /tmp/mind.anax --inputs 3,4
anax ablate --methods 400 --queries 200 --repeats 20
anax map --env-id MiniGrid-Empty-5x5-v0 --show
anax feed --manifest corpus/manifest.txt --image /tmp/mind.anax
anax measure -- cargo test
```

### System requirements

- Linux x86-64, 8 GiB RAM, 2 GiB VRAM target (GPU optional; CPU works).
- Rust 1.88+ to build. Full inference needs a local llama.cpp build and GGUF models
  ([`docs/SETUP.md`](docs/SETUP.md)).
- MiniGrid commands need `uv`.

### Supported platforms

Linux only, and only the development machine has been tested. The engine daemon uses a Unix
domain socket. Windows and macOS are not claimed ([`docs/LIMITATIONS.md`](docs/LIMITATIONS.md)).

---

## Project information

| | |
|---|---|
| Development status | Research prototype, active private development |
| Version | 0.3.0 ([`CHANGELOG.md`](CHANGELOG.md), tag `anax-v0.3.0`) |
| Evidence | [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md), [`docs/STATUS.md`](docs/STATUS.md) |
| Known limitations | [`docs/LIMITATIONS.md`](docs/LIMITATIONS.md) |
| Roadmap | [`ROADMAP.md`](ROADMAP.md) |
| Contributing | [`CONTRIBUTING.md`](CONTRIBUTING.md) |
| Security | [`SECURITY.md`](SECURITY.md) |
| Maintainer | Sayed Arman ([`MAINTAINERS.md`](MAINTAINERS.md)) |
| Reproducibility | [`docs/REPRODUCIBILITY.md`](docs/REPRODUCIBILITY.md) |

### Roadmap

Short version: extend equal-bytes evidence beyond in-language families, add a text
chunk baseline, unify branch identity across Mind Image and KV state, and reach external
reproduction. Details and status: [`ROADMAP.md`](ROADMAP.md).

### Known limitations

The 2 GiB claim is partially measured; several engine layers are not yet integrated; most
capability benchmarks are small probes; the learner line is closed as a negative. Read
[`docs/LIMITATIONS.md`](docs/LIMITATIONS.md) before trusting any claim.

### Contributing

Issues and pull requests are welcome from people with access. Read
[`CONTRIBUTING.md`](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Never
report a vulnerability in a public issue: [`SECURITY.md`](SECURITY.md).

### Acknowledgements

Anax stands on [llama.cpp/ggml](https://github.com/ggml-org/llama.cpp) for inference,
[MiniGrid](https://github.com/Farama-Foundation/Minigrid) for the environment, and the Rust
crates listed in [`docs/DEPENDENCIES.md`](docs/DEPENDENCIES.md). Prior art and the research
lineage are cited in [`paper/PAPER.md`](paper/PAPER.md).

### Developer and AI disclosure

Directed and designed by **Sayed Arman** (independent researcher,
`notsayedarman`). Implementation is substantially AI-assisted: coding and research agents
wrote much of the code, tests and documentation under that direction. The ideas, problem
framing, requirements and evaluation standards are the developer's; see
[`branding/BRAND.md`](branding/BRAND.md) and [`MAINTAINERS.md`](MAINTAINERS.md).

### License

[Apache-2.0](LICENSE). Copyright 2026 Sayed Arman. Third-party notices: [`NOTICE`](NOTICE)
and [`docs/DEPENDENCIES.md`](docs/DEPENDENCIES.md).
