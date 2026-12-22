# Anax

A portable, versioned mind: a fixed Runtime loads a Mind Image (`.mosaic`), hosts multiple
organ models on local GPU and CPU, assimilates datasets into verified methods, and grows by
memory. The project was previously named Compact Mosaic; the Mind Image keeps its historical
`.mosaic` name so existing images keep working.

Status: experimental research prototype. The browser control surface was removed on
2026-12-22; the CLI is the primary interface. See `GOAL.md` for the contract,
`docs/ARCHITECTURE.md`, `docs/DECISIONS.md`, `docs/LIMITATIONS.md`, `docs/BENCHMARKS.md` and
the internal `research-dossier/` audit.

## Hardware target

2 GiB VRAM, 8 GiB RAM minimum. Development machine: Intel i7-8550U, 15 GiB RAM,
NVIDIA MX150 (2048 MiB), Omarchy Linux.

## Build and test

```bash
cargo build --workspace
cargo test --workspace
```

The workspace needs a local llama.cpp build for `anax-kv` (see `docs/SETUP.md`).

## CLI

The binary is `anax` (package `anax-cli`).

```bash
# Readiness report: OS, CPU, RAM, GPU, models, runner.
cargo run -p anax-cli -- doctor

# Or build once and use the binary.
cargo build -p anax-cli
./target/debug/anax doctor
./target/debug/anax diagnostics --json

# VRAM admission against the 2048 MiB budget with the 64 MiB default reserve.
anax budget --required-mib 1200 --reserve-mib 64

# Mind Image: create, inspect, reload-verify.
anax image init /tmp/mind.mosaic
anax image show /tmp/mind.mosaic
anax image verify /tmp/mind.mosaic

# Signed integrity: generate a key, sign, and verify against the trusted key.
anax image keygen                       # <config>/keys/mind.key, mind.pub
anax image sign /tmp/mind.mosaic
anax image verify /tmp/mind.mosaic --pubkey "$(cat ~/.config/anax/keys/mind.pub)"
anax config set trusted_pubkey "$(cat ~/.config/anax/keys/mind.pub)"  # engine open enforces it

# Assimilate a CSV (last column is the output) into the image, then answer.
anax assimilate --dataset rows.csv --image /tmp/mind.mosaic
anax ask --image /tmp/mind.mosaic --inputs 3,4

# Draw verified methods as SVG (drawing organ).
anax draw --image /tmp/mind.mosaic --out drawing.svg

# RQ2 ablation: arity-partitioned vs flat method lookup, with a fair index arm.
cargo run --release -p anax-cli -- ablate --methods 400 --queries 200 --repeats 20
```

### Engine daemon (stateful commands)

Stateless commands open the image in-process. Operations that need state across
invocations (memory branches, an environment session, VRAM residency) run in a local engine
daemon over a Unix socket (mode 0600, no network port):

```bash
anax engine start
anax engine status
anax runtime branch list
anax runtime resource show
anax runtime env open --env-id MiniGrid-Empty-5x5-v0
anax runtime env step 2
anax runtime env close
anax engine stop
```

`anax logs --follow` tails the engine log. `anax config show|get|set` manages the
persisted CLI configuration.

The `runtime` group mirrors every engine endpoint, so the daemon is fully controllable
without raw requests:

```bash
anax runtime --start image create mind.mosaic   # start the engine if needed
anax runtime method assimilate rows.csv
anax runtime method ask 3,9
anax runtime image methods
anax runtime sense text "Say hello"
anax shell                                       # interactive; one command per line
```

Agent chat, events and feedback learning are also CLI-native:

```bash
anax agent chat "Read /api/health and summarize it" --yes   # tool-calling chat
anax agent sessions list                                   # JSONL sessions
anax events                                               # follow engine events
anax experience --image mind.mosaic --feedback feedback.csv
scripts/demo_e2e.sh                                  # recorded end-to-end demo artifact
```

The agent uses an OpenAI-compatible endpoint (`agent_base_url`, `agent_model`,
`agent_api_key_env`; `anax config set ...`). Irreversible tools always ask; `--yes` only
covers reversible ones; `--dry-run` executes nothing.

## Presentation

`presentation/anax.html` is a self-contained slide deck: no CDN, no build step, arrow
keys navigate, and the print stylesheet exports one slide per page.
`presentation/anax.pdf` is the 14-page render.

`presentation/anax-presentation.mp4` is a 93 s, 1920x1080 presentation video built with
HyperFrames from `presentation/video/` (nine scenes, a quiet synthesized ambient bed). The
editable project is committed; `.hyperframes/` and `renders/` are ignored.

## Senses (local tooling, gitignored)

- Generator: llama.cpp + a GGUF model in `models/`.
- Vision: `llama-mtmd-cli` + SmolVLM-256M and its mmproj.
- Hearing: whisper.cpp + a multilingual whisper model.
- Speech: `llama-tts` + Kokoro-82M GGUF.

Each sense runs as a separate pooled process; at most one heavy sense is hot at a time.

## Compatibility notes

- The Mind Image format keeps `.mosaic`, the `MOSAIC1` magic, `MOSAIC_*` environment
  variables and the persisted mind id, so images and configs from before the rename load
  unchanged.
- Linux only. The engine daemon uses a Unix domain socket.

## License

Apache-2.0. See `LICENSE` and `NOTICE`.

## Contact

Sayed Arman - sayedarman9064@gmail.com - for questions, collaboration or use of the
benchmarks.
