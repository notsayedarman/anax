# Anax

A local, single-user, memory-centric AI runtime.

Anax keeps learned knowledge as **verified executable methods** in a versioned **Mind Image**
(a `.anax` file; legacy `.mosaic` images still load) and treats language and perception models as interchangeable organs around
it. It runs on one Linux machine, needs no cloud, and targets a 2 GiB GPU envelope with 8 GiB
of RAM.

The project was previously named Compact Mosaic. The Mind Image keeps its historical
`.mosaic` extension, `MOSAIC1` magic and `MOSAIC_*` environment variables are still read so
existing images and configurations keep working.

Status: research prototype, not a product. What is demonstrated, measured and refuted is
stated per claim in `docs/LIMITATIONS.md` and `docs/BENCHMARKS.md`.

## Quick start

Full installation guide (release binary, source installer, completions, uninstall):
`docs/INSTALL.md`.


```bash
# Build and test
cargo build --workspace
cargo test --workspace

# Or install into ~/.local/bin (no sudo), configure, and report readiness
scripts/install.sh
scripts/install.sh --completions   # also install shell completion

# Or take the released binary from GitHub (the repository is private)
gh release download anax-v0.3.0 --pattern anax --dir ~/.local/bin
chmod +x ~/.local/bin/anax

# Readiness report
anax doctor

# Mind Image lifecycle
anax image init /tmp/mind.anax
anax image show /tmp/mind.anax
anax image verify /tmp/mind.anax

# Assimilate a CSV (last column is the output), then answer from the image
anax assimilate --dataset rows.csv --image /tmp/mind.anax
anax ask --image /tmp/mind.anax --inputs 3,4
```

`rows.csv` is comma-separated numbers, one example per line, e.g. `3,4,7`.

## Interfaces

| Interface | Command |
|---|---|
| CLI | `anax --help` |
| Interactive shell (editing, history, completion) | `anax shell` |
| Terminal dashboard | `anax tui` |
| Engine daemon for stateful work (branches, env session, KV) | `anax engine start`, `anax runtime ...`, `anax engine stop` |
| Agent chat with gated tools | `anax agent chat "..."` |
| Shell completion | `anax completions bash` (also zsh, fish, powershell, elvish) |
| Recorded end-to-end demo | `scripts/demo_e2e.sh` |

The CLI is the primary interface. Stateless commands run in-process; stateful ones go through
the engine daemon over a local Unix socket (mode 0600, no network listener).

## Hardware target

2 GiB VRAM and 8 GiB RAM minimum. Development machine: Intel i7-8550U, 15 GiB RAM,
NVIDIA MX150 (2048 MiB), Omarchy Linux.

## Repository map

```
crates/anax-core   the engine library: Mind Image, journal, branches, KV store,
                   assimilation, routing, residency, budget, senses, gate, planner,
                   metrics, GGUF reader, JEPA encoder
crates/anax-env    MiniGrid bridge, spatial memory, world models, learners
crates/anax-kv     llama.cpp sequence-state adapter (C shim, opaque handles)
crates/anax-cli    the `anax` binary: Clap command tree, engine daemon, TUI, agent
scripts/           installers, demos, corpus generators, benchmark probes
experiments/       standalone probes (kvprobe)
docs/              architecture, glossary, decisions, benchmarks, limitations, status
paper/             the paper draft
presentation/      slide deck, PDF and recorded presentation video
```

## Documentation

Start at `docs/index.md`; it maps every document by type and audience. The most useful
entries:

- `docs/ARCHITECTURE.md` - how the runtime is put together.
- `docs/GLOSSARY.md` - the canonical vocabulary and naming rules.
- `docs/LIMITATIONS.md` - what is not true yet, honestly.
- `docs/BENCHMARKS.md` - every measured number and its caveats.
- `docs/DECISIONS.md` - the decision record (history included).
- `docs/REPRODUCIBILITY.md` - what a fresh clone reproduces.

## Compatibility notes

- Mind Images are `.anax` files; legacy `.mosaic` images still load. `MOSAIC1`, `MOSAIC_*` and the persisted mind id are unchanged.
- Linux only. The engine daemon uses a Unix domain socket.
- One user, one machine: no multi-tenancy or authentication beyond filesystem permissions.

## License and contact

Apache-2.0; see `LICENSE` and `NOTICE`.
Sayed Arman - sayedarman9064@gmail.com
