# Glossary and naming register

A name is an interface. This file is the canonical vocabulary for Anax: one noun per
entity, one verb set per operation, banned aliases stated explicitly. It was written after
the CLI/daemon seam stabilized (2026-12-22), following the `system-naming` procedure.

Use it when adding or reviewing any public name. Local variables and loop temporaries are
out of scope (rule 10): they may stay short and contextual.

## Canonical entities

| Term | Means | Never |
|---|---|---|
| **Mind Image** | The versioned, checksummed, signed `.anax` file (legacy `.mosaic` still loads): identity, compartments, policy, ledger | Vault, Database, Snapshot, Store (as a synonym) |
| **Facet** | One typed record inside a compartment: id, kind, name, content, verified | Record, Item, Entry, Document |
| **Compartment** | A path-namespaced key holding facets, e.g. `methods/arity2` | Namespace, Bucket, Folder |
| **Chamber** | One of the ten canonical top-level compartments (`identity`, `methods` is not one: see `chambers.rs`) | Zone, Section |
| **Ledger** | The append-only BLAKE3 chain of records inside the image | Log, History, Journal |
| **Ledger record** | One chained entry: seq, op, detail, prev hash, hash | Entry, Row |
| **Method** | An executable expression or text pipeline stored as a verified Procedure/Skill facet | Rule, Program, Model, Algorithm |
| **Assimilation** | Dataset to candidate methods to held-out verification to commit or quarantine | Training, Learning (as synonyms) |
| **Branch** | A memory state (facet overlay) sharing the one canonical identity | Fork (as a noun), Clone, Copy |
| **KV branch** | Always qualified: a llama.cpp sequence plus version and snapshot | Branch (unqualified) |
| **Organ** | One hosted model or sense process | Model (unqualified), Component |
| **Engine** | The long-running daemon process that owns runtime state (project term, contracted below) | Server, Backend, Service, App |
| **Runtime** | The library and its in-process behavior; the whole product concept | Engine (as a synonym) |
| **Workspace** | The directory every user path is bounded to | Sandbox (as a synonym), Root |
| **Agent session** | A persisted chat transcript (`agent sessions`) | Conversation, Chat (as a type name) |
| **Environment session** | One live MiniGrid process plus its map (`runtime env`) | Env (unqualified) |
| **Residency** | Placement state of one object: Library, Host, Device, Mirrored, InTransfer | Memory (as a synonym) |
| **Replica** | Where an object's bytes live | Copy, Instance |

## Canonical verbs

| Verb set | Use for | Never |
|---|---|---|
| **load / save** | Local persistence of the image or config | read / write (for persistence) |
| **open / create** | Image lifecycle in the daemon | load (for lifecycle) |
| **admit / release** | VRAM and residency | allocate / free (at the API level) |
| **fork / snapshot / rollback / evict** | Branch lifecycle | clone / restore / delete |
| **commit / quarantine** | Adoption of an induced method | accept / reject |
| **feed** | Datasets into the image | ingest (reserved for boundary crossings) |
| **measure** | Resource sampling of a process tree | benchmark (a protocol, not a verb) |
| **route** | Query to an applicable method | dispatch, select |
| **ingest / emit** | Crossing a process or network boundary | read / send |

## Suffix contracts used here

| Suffix | Guarantee | Never |
|---|---|---|
| `Store` | Owns durable or cached state (`KvStore`, `BranchStore`) | Decide policy |
| `Policy` | Pure decision (`MapPolicy`) | Do I/O |
| `Adapter` | Foreign seam translation (`mosaic-kv` shim) | Leak foreign types inward |
| `Table` | State machine over named objects (`ResidencyTable`) |
| `Pool` | Reusable process/asset set (`SensePool`) |
| `Session` | Live stateful interaction (`EnvSession`) |
| `Snapshot` | Immutable point-in-time copy | Mutate in place |
| `Config` | Plain settings for its owner (`EngineConfig`, `JepaConfig`); qualify by owner when exported |

## Violation register

Rule numbers refer to the `system-naming` skill. Verified by reading the source.

| ID | Rule | Location | Problem | Proposed | Priority |
|---|---|---|---|---|---|
| N-01 | 2 | `anax-env/src/world_model.rs`: `Method`, `MethodMemory`; `anax-core/src/image.rs`: `Method` (the project's central concept) | One noun, two entities: a transition rule vs the stored executable method | `TransitionRule`, `TransitionRuleMemory` | P1 |
| N-02 | 2 | `assimilate::Outcome` vs `action::Outcome` | Two unrelated meanings in the same crate | `AdoptionOutcome` for assimilation | P1 |
| N-03 | 2, 10 | `world_model.rs`: `NnModel`, `NnDiscovery`, `NnPrediction`, `NnEntry` | Public API named by abbreviation only | `NearestNeighbor*` | P2 |
| N-04 | 1 | `daemon_state::App` | Catch-all; says nothing about responsibility | `Daemon` (owns config, state, subscribers) | P2 |
| N-05 | 1 | `daemon_state::State` | Generic; paired with N-04 | `RuntimeState` | P2 |
| N-06 | 4 | `daemon_*.rs` modules | The layer is repeated in every module name | `api/` submodules or keep with a glossary note | P3 |
| N-07 | 3, 4 | `*_cmds.rs` / `*_cmd.rs` | Mixed plural/singular, role-less suffix | `commands::image`, ... | P3 |
| N-08 | 1 | `procstat::Measured` | Names the fact that something was measured, not what | `ProcessMeasurement` | P3 |
| N-09 | 1 | `world_model::Discovery` | Names the activity, not the object it is | `DiscoveryRun` | P3 |
| N-10 | 13 | `image::Policy::keep_old_images` | "Old" records history, not what is kept | `keep_previous_images` | P3 |
| N-11 | 11 | `action::NeedsConfirmation` | Component named by what it lacks | `ConfirmationRequired` | P3 |
| N-12 | 13 | `decode_legacy`, `LEGACY_FORMAT_VERSION` | "Legacy" is history | Accepted: migration-only code with a stated contract | Info |
| N-13 | 1 | `EngineConfig`, `engine_cmd`, `anax engine` | "Engine" is a banned catch-all unless contracted | Accepted: glossary contract below | Info |
| N-14 | 10 | `config::Config` | Fine inside its module, ambiguous when imported | Import as `config::Config` or alias at the use site | Info |
| N-15 | 10 | `daemon_state::Event` | Generic but module-scoped | `DaemonEvent` if it is ever exported | Info |

## Project term contracts (overrides)

- **Engine**: the single long-running daemon process that owns the active image, branch
  overlay, environment session and residency table. It is a process, not a layer or a
  generic suffix. `EngineConfig` configures that process. Do not create `*Engine` names
  for other components.
- **Runtime**: the product concept and the in-process library behavior. Do not use it as a
  synonym for the daemon.
- **Legacy** (N-12): only in code that reads pre-format-3 images; it may never name a
  feature, a mode or a current type.

## Rename pass

Status: executed 2026-12-22 for N-01, N-02, N-03, N-04, N-05, N-08, N-09, N-10 and N-11,
as one behavior-free change verified by the full suite (312 tests) and clippy.
Canonical names now in the code: `TransitionRule` / `TransitionRuleMemory` (env),
`AdoptionOutcome` (assimilation), `NearestNeighbor*`, `DiscoveryRun`, `Daemon` /
`RuntimeState` (daemon context), `ProcessMeasurement`, `keep_previous_images`,
`ConfirmationRequired`.

N-06 and N-07 (layout) were executed 2026-12-22 as a second behavior-free change:

```
crates/anax-cli/src/
  engine/     mod.rs (socket server + dispatch), state.rs, image.rs,
              methods.rs, branch.rs, env.rs, sense.rs
  commands/   agent.rs, engine.rs, env.rs, feed.rs, image.rs, model.rs,
              plan.rs, runtime.rs, sense.rs
  config.rs  complete.rs  doctor.rs  procstat.rs  main.rs
```

The layer now lives in the path (`engine/`, `commands/`), and each file carries its job.
No register item remains open.

## Automated check

`scripts/naming_lint.sh` greps public declarations for the skill's banned words. It is a
floor, not a proof: it cannot judge whether a name describes its responsibility.
