# Architecture

How the Anax runtime is put together. Names are defined in `docs/GLOSSARY.md`; the history
behind the choices is in `docs/DECISIONS.md`.

## Shape

```
user
  |
  v
anax CLI (Clap)          crates/anax-cli
  |  direct calls
  +------------------------------> engine library        crates/anax-core
  |  stateful calls                      |
  |                                     +--> Mind Image store, journal, branches, KV
  v                                     +--> assimilation, routing, retrieval
engine daemon                           +--> residency, budget, senses, gate, planner
(Unix socket, JSON lines)               +--> metrics, GGUF reader, JEPA encoder
  |
  +--> llama.cpp / ggml (C++, vendored)  inference and GPU backends
  +--> MiniGrid child process (Python)   environment bridge
  +--> organ runners                    whisper.cpp, llama-mtmd-cli, llama-tts, llama-server
```

One user, one machine, one process tree. No network listener: the daemon's socket is a
filesystem object with mode 0600. The CLI is the only client.

## Crates

| Crate | Responsibility | Forbidden |
|---|---|---|
| `anax-core` | Engine library: image, journal, branches, KV bookkeeping, assimilation, routing, residency, budget, senses, gate, planner, metrics, GGUF, JEPA, drawing | Know about MiniGrid or terminal output |
| `anax-env` | MiniGrid line-protocol bridge, allocentric spatial memory, world models, learners, options, controller | Own persistent storage |
| `anax-kv` | The only FFI seam: llama.cpp sequence state behind a C shim, opaque handles, branch manager | Leak llama types into Rust |
| `anax-cli` | The `anax` binary: command tree, engine daemon, TUI, agent, shell | Re-implement engine logic in the UI layer |

Dependency edges: `anax-cli -> {anax-core, anax-env, anax-kv(optional)}`; the other crates
depend on nothing internal. The engine crates have no external dependencies except
`blake3` and `ed25519-dalek` in `anax-core` (recorded in `docs/DECISIONS.md` D19/D22).

## Mind Image

The Mind Image is the durable artifact: an `.anax` file (legacy `.mosaic` images still load) treated like a model file.

```
magic MOSAIC1 | version | identity (mind id, version) | policy
compartments: path -> [facet {id, kind, name, content, verified}]
ledger: chained records {seq, op, detail, prev hash, hash}
signed: flag, optional Ed25519 public key + signature
checksum: 32-byte BLAKE3 over everything above
```

- **Durability:** `save_atomic` writes a temp file, fsyncs, rotates the previous image to a
  read-only backup by policy, renames once, then fsyncs the directory. `journal.rs` adds a
  write-ahead record for crash replay; a torn tail is ignored.
- **Integrity:** BLAKE3 checksum and ledger chain; format 3 can carry an Ed25519 signature
  over the content digest and ledger head. Formats 1 and 2 still load. This is tamper
  evidence only when a trusted key is configured: the image is not secret and an attacker
  who rewrites it can re-sign with their own key unless trust is pinned.
- **Branches:** a branch is an overlay of facets over one immutable base; every branch
  shares the base's canonical identity. Snapshot makes a branch read-only, rollback
  restores the fork-time overlay, eviction refuses while a child names it. When a KV context is open (the optional
  `kv` feature), one branch name spans both halves: fork, snapshot, rollback and evict
  are mirrored into the KV sequence of the same name, and `anax runtime branch list`
  reports `kv: true` per branch. The two halves live in memory; a failure between them is
  reported, not silently repaired.

## Engine daemon

`anax engine start` spawns `anax engine run`, which owns:

```
Daemon { config, state: Mutex<RuntimeState>, subscribers }
RuntimeState { image_path, BranchStore, active branch, branch_seq,
               VramBudget, ResidencyTable, env session, organ peaks, optional KV }
```

The protocol is one JSON object per line over the Unix socket:

```
request   {"method":"GET"|"POST","path":"/api/...","body":<json>}
response  {"status":<u16>,"body":<json>}
```

Handlers live in `engine/{image,methods,branch,env,sense,kv}.rs`; the transport and route
table are in `engine/mod.rs`. A `GET /api/events` request becomes a long-lived event stream.
The daemon's state is in memory: stopping it discards branches and environment sessions,
while the Mind Image on disk persists.

## Resource accounting

- `VramBudget { total_mib, reserve_mib }` refuses admission with numbers.
- `ResidencyTable` is an explicit state machine per object (Library, Host, Device,
  Mirrored, InTransfer) with generation-checked handles.
- Admission is checked against the policy budget and the device's actually free memory.
- Organ processes the daemon runs are measured (peak RSS, peak VRAM, wall time) by the same
  sampler as `anax measure`; measured VRAM peaks gate the next run.
- With the optional `kv` feature, the daemon hosts one llama.cpp context and attributes the
  model and context allocations that llama.cpp reports.

## Inference boundary

llama.cpp is vendored and pinned under `tools/llama.cpp` (gitignored). Rust never mirrors a
llama struct: `anax-kv/shim.cpp` keeps `llama.h` types on the C++ side. GGUF files are read
by `anax-core` for metadata and F32/F16 tensors (the JEPA encoder), while text generation
and senses run the llama.cpp binaries as child processes.

## Generator pipeline

The language faculty is one organ made of several components (`anax-core::generator`), most
of them code:

```
Generator
├── RuleRouter        [code]      answer from stored methods (memory tier)
├── Deliberation      [code]      effort policy + stop rule (control)
├── Planner           [model]     typed plan over the tool registry (latent)
├── Synthesizer       [code]      induce + verify (search) - assimilate.rs, text.rs
├── Executor          [code]      run through the reversibility gate (action.rs, agent.rs)
├── Judge             [ladder]    held-out -> execution -> counter-evidence -> model
├── Explainer         [model]     the only free-form language job (latent)
└── Trace             [data]      one ledger facet per decision
```

Reasoning is a property of the loop, not a component: latent in the model roles, search in
the synthesizer and the environment learners, verification in the judge, memory in the
router, control in the deliberation policy. A learned head earns its place only by beating
the cheaper tier (the consilience readout did not, and was removed).

The contracts and the code tiers are implemented and tested in core; the CLI currently
binds the model roles through its existing `plan`/`agent`/`sense` commands.

## Environment and learning

`anax-env` spawns `scripts/minigrid_bridge.py` (Python, `uv`) and speaks a tab-separated line
protocol. On top of it: a bounded allocentric map built from egocentric views, BFS planning,
frontier exploration, descriptors, and a flat Monte Carlo selector; count-based, k-NN and
hybrid world models; tabular Q, linear Q, REINFORCE, R-max and options learners with a
metacognitive controller. The learner line is a documented negative result
(`docs/LIMITATIONS.md`).

## Measurement

Every benchmark writes `protocol.txt` next to its raw rows under `reports/<name>-<timestamp>/`.
`docs/BENCHMARKS.md` carries the numbers and caveats; `docs/report-hashes.sha256` fingerprints
the artifacts. `anax measure -- COMMAND` reports wall time, peak RSS and peak VRAM of a
command's process tree.

## Where to change what

| Change | Start in |
|---|---|
| Image format, durability, signing | `anax-core/src/image.rs`, `journal.rs` |
| Method induction and verification | `anax-core/src/assimilate.rs`, `text.rs` |
| Routing and lookup | `anax-core/src/routing.rs`, `retrieval.rs` |
| Branches, residency, budget | `anax-core/src/branch.rs`, `residency.rs`, `budget.rs` |
| KV state and branches | `anax-kv/src/branching.rs`, `shim.cpp` |
| Runtime API | `anax-cli/src/engine/` |
| CLI commands | `anax-cli/src/commands/` |
| Environment and learners | `anax-env/src/` |
| Naming rules | `docs/GLOSSARY.md` |
