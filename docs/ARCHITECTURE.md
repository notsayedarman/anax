# Architecture

Status: M11. The shape below is from M1; the module inventory lives in
`crates/xenarch-core/src/lib.rs`.

## Shape

```
User
  |
  v
Controller (CLI + engine daemon)             crates/xenarch-cli
  |
  v
Runtime (Rust core)                          crates/xenarch-core
  |-- loads Mind Image (.mosaic)
  |-- hosts organ models
  |-- enforces VRAM budget
  v
Organs: generator, embedding, decision, classification, JEPA, verifier, senses
```

Tiers: Working Memory in VRAM, working set in RAM, library on SSD, external storage on demand.

## Mind Image (`.mosaic`) - M2

A binary, inspectable, versioned container holding:
- Identity (one canonical self, versioned)
- Compartments: nested namespaces
- Facets: Skill, Belief, Policy, Procedure (plus provenance)
- Index, adapters, policy, evidence, references
- Ledger: provenance and checks

Live state stays in RAM. Save on idle: write a new image, swap atomically, keep `.mosaic.old`
read-only. Old-image retention is policy.

Treat the image as a model file: versioned, checksummed, reloadable.

## Shared contracts - M2

Four interfaces every workstream uses. Exact schemas land with the M2 implementation.

- **Facet schema**: id, kind (Skill/Belief/Policy/Procedure), compartment path, content,
  provenance handle, verification state (pending/verified/quarantined), generation.
- **Ledger record**: operation, actor, timestamp, inputs, checks, result, prior record hash.
  Append-only.
- **Residency API**: admit/settle/evict a named object against a tier and the VRAM budget.
  Admission refuses with numbers rather than silently degrading.
- **Benchmark record**: benchmark, protocol (tokenization, splits, decoding, hardware),
  numbers, baselines, seed, command or artifact that produced it.

## Identity and branching - M2/M6

One canonical self. Memory branches are states of memory, never a second self: fork,
snapshot, rollback, copy-on-write, eviction, spill. Reload must reproduce identical identity
and routing.

## Organs and placement - M1/M2/M5

Organ slate and tiers: `docs/DECISIONS.md` D4. Placement is admitted against the VRAM budget
table (`xenarch-core::budget`). At most one heavy sense is hot at 2 GiB.

## Measurement - M1

Six clocks per action: observation, transport, inference, dispatch, response, feedback
(`xenarch-core::metrics`). Every benchmark writes its protocol next to its numbers.

## Control - M1+

`xenarch` (the CLI is the primary interface):
- `doctor`, `diagnostics`, `budget`: readiness, combined report, VRAM admission.
- `init`, `config`: persisted CLI configuration.
- `image`, `assimilate`, `assimilate-text`, `apply-text`, `ask`, `draw`, `ablate`,
  `ablate-image`, `sense`, `plan`, `agent`, `model`, `gguf`, `jepa`, `measure`, `feed`:
  implemented models, senses, plans and measurements.
- `env`, `discover`, `methods`, `learn`, `learn-options`, `learn-multi`, `map`,
  `map-image`: MiniGrid environment and spatial memory.

Stateful operations run in the engine daemon (`xenarch engine start|stop|status`), reached
over a Unix socket (mode 0600): `runtime branch`, `runtime resource`, `runtime env` and
`runtime map-image`. There is no network listener and no browser surface. Egress is only to
the user-configured OpenAI-compatible endpoint, recorded per A13.

## Repository layout

```
crates/xenarch-core    library: image, assimilation, routing, retrieval, KV, residency,
                      budget, metrics (module list in src/lib.rs)
crates/xenarch-cli     the `xenarch` binary: CLI command tree plus the Unix-socket engine
                      daemon for stateful operations
crates/xenarch-env     MiniGrid bridge, learners, world models
crates/xenarch-kv      FFI adapter over llama.cpp sequence state (C shim)
scripts/              benchmark and data scripts
models/               local weights (gitignored)
tools/                local toolchains such as llama.cpp (gitignored)
data/                 local datasets (gitignored)
reports/              raw runs and protocols (gitignored)
```
