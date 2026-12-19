# Architecture

Status: M11. The shape below is from M1 and still accurate; modules added since are listed
in `crates/mosaic-core/src/lib.rs`.

## Shape

```
User
  |
  v
Controller (CLI + loopback HTTP server)       crates/mosaic-cli
  |
  v
Runtime (Rust core)                          crates/mosaic-core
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
table (`mosaic-core::budget`). At most one heavy sense is hot at 2 GiB.

## Measurement - M1

Six clocks per action: observation, transport, inference, dispatch, response, feedback
(`mosaic-core::metrics`). Every benchmark writes its protocol next to its numbers.

## Control - M1+

`mosaic-cli`:
- `doctor`: readiness report in plain language, with the fix for each missing piece.
- `budget --required-mib N [--reserve-mib M]`: VRAM admission check.
- later: `assimilate`, `ask`, `branch`, `serve`.

The server binds loopback only. Egress only to the user-configured OpenAI-compatible
endpoint, recorded per A13.

## Repository layout

```
crates/mosaic-core    library: budget, metrics, (later) image, facets, ledger, residency
crates/mosaic-cli     local CLI and controller
scripts/              benchmark and data scripts
models/               local weights (gitignored)
tools/                local toolchains such as llama.cpp (gitignored)
data/                 local datasets (gitignored)
reports/              raw runs and protocols (gitignored)
```
