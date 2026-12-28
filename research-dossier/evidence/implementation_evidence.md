# Implementation evidence

Claim -> code anchor -> test anchor -> audit verdict. Paths relative to the repository root.
"First-hand" means read by the principal investigator; "delegated" means read in full by the
environment-audit subagent (report: `05_CORE_MECHANISMS.md` neighbours this file's sources).

## Mind Image and durability

| Claim | Code | Tests | Verdict |
|---|---|---|---|
| Binary, versioned, checksummed image with bounded reads | `crates/mosaic-core/src/image.rs:1-494` | `image.rs:496-710` (round trip, truncation, corruption, forged ledger, duplicate compartment, oversized fields, retention) | Verified |
| Ledger is a hash chain | `image.rs:274-313` | `forged_ledger_detected` | Verified; FNV-1a is not cryptographic |
| Atomic save with read-only backup and policy retention | `image.rs:430-493` | `atomic_save_keeps_old_image_read_only`, `old_image_retention_follows_policy` | Verified |
| Journal replay ignores torn tails and prefers newer state | `journal.rs:1-160` | `journal.rs:201-313` (torn tail, bad checksum, corrupt middle, newer image wins, undecodable valid record is an error) | Verified |
| Chambers are canonical namespaces | `chambers.rs:14-78` | `chamber_paths_roundtrip` | Verified; they are path strings in a flat map |
| Claims keep contradiction side by side | `chambers.rs:143-286` | `contradictions_are_kept_not_averaged`, `claim_survives_image_reload_with_ledger` | Verified |
| Memory branches share identity, isolate writes, snapshot/rollback/evict | `branch.rs:17-168` | `branch.rs:170-307` (10 tests) | Verified; overlay maps are cloned, not structurally shared |

## KV memory

| Claim | Code | Tests | Verdict |
|---|---|---|---|
| Refcounted COW block store with exact spill/reload | `kv.rs:16-193` | `kv.rs:410-583` | Verified |
| Per-layer committed length and version counter | `kv.rs:279-408` | `committed_length_is_min_across_layers`, `version_advances_on_append_and_rollback` | Verified |
| llama.cpp state save/restore bit-exact | `mosaic-kv/src/lib.rs:126-155`, `shim.cpp:85-95` | `mosaic-kv/tests/kv_exact.rs` | Verified by execution with the real model (V4) |
| Forks diverge independently | `shim.cpp`, `lib.rs:143-155` | `two_forks_diverge_independently` | Verified by execution |

## Resource control

| Claim | Code | Tests | Verdict |
|---|---|---|---|
| VRAM admission with numbers, refusal changes nothing | `budget.rs:22-49`, `residency.rs:177-194` | `residency.rs:329-346`, `budget.rs:56-90` | Verified in logic; `mib` is caller-supplied, not measured |
| Explicit residency transitions, no implicit copy | `residency.rs:86-284` | `residency.rs:286-417` (7 tests) | Verified |
| Stale handles fail closed | `residency.rs:117-130,392-406` | `stale_handle_fails_closed` | Verified |
| At most one heavy sense engaged | `senses.rs:62-75` | `at_most_one_heavy_sense_engaged` | Verified (pool logic) |

## Acquisition and use

| Claim | Code | Tests | Verdict |
|---|---|---|---|
| Enumerative induction, MDL order, probe pruning, held-out gate | `assimilate.rs:318-455` | `assimilate.rs:530-728` (13 tests) | Verified |
| Commit/quarantine writes facets and ledger | `assimilate.rs:457-523` | `adoption_writes_verified_facets_and_ledger`, `duplicate_methods_are_not_stored_twice` | Verified |
| Deterministic routing by arity and verification | `routing.rs:25-71` | `routes_by_arity`, `unverified_methods_are_never_routed_to`, reload fingerprint | Verified |
| Hierarchy ablation is fair at equal bytes | `retrieval.rs:11-201` | `arity_index_matches_hierarchy_exactly` | Verified; the index matches the hierarchy exactly |
| Text induction and round-trip escaping | `text.rs:90-353` | `text.rs:355-463` (7 tests) | Verified |
| Experience re-induces and retires, never deletes | `experience.rs:47-124` | `feedback_refines_wrong_method_and_improves_metric`, `old_method_retired_not_deleted` | Verified as unit behavior; no CLI path |
| Reversibility gate and plan stop | `action.rs:30-44`, `agent.rs:83-122`, `planner.rs:60-122` | `action.rs:46-88`, `agent.rs:125-230`, `planner.rs:124-233` | Verified |
| Drawing organ renders verified methods | `draw.rs:18-147` | `draw.rs:149-204` | Verified |

## Models and perception

| Claim | Code | Tests | Verdict |
|---|---|---|---|
| Bounds-checked GGUF v3 reader, F32/F16 | `gguf.rs:101-304` | `gguf.rs:306-451` (overflow, deep arrays) | Verified |
| ViT-S/16 JEPA forward from GGUF metadata | `jepa.rs:109-270` | `jepa.rs:272-336` (skips without the model) | Implemented; deterministic on the real model when present |

## Environment (delegated full read)

| Claim | Code anchor | Tests | Verdict |
|---|---|---|---|
| Real MiniGrid process bridge | `mosaic-env/src/lib.rs:69-143`, `scripts/minigrid_bridge.py` | none for the process driver | Implemented; no integration test, no timeout |
| Allocentric bounded map, remembers off-view objects | `spatial.rs:27-159` | 25 spatial tests | Verified |
| BFS planning, frontier, gain frontier | `spatial.rs:163-211,417-526` | included above | Verified |
| Flat Monte Carlo action selection | `spatial.rs:218-413` | only "returns an action < 3" | Implemented; not UCB-MCTS as designed; only fires after 20 idle steps |
| Map encode/decode in the image | `spatial.rs:556-628` | round trip, rejects bad input | Verified; decode lacks bounds on size/pose |
| Descriptors (base/ext/all/occupancy) | `spatial.rs:634-741` | layout and rotation tests | Implemented; experimental |
| Exact/kNN/hybrid world models | `world_model.rs:12-731` | 34 tests | Implemented; experimental |
| Method memory by mask induction | `world_model.rs:797-995` | 10 tests | Implemented; documented negative |
| Region descriptor | `world_model.rs:736-753` | size/ignores-far/direction | **Bug**: samples the view centre, not the agent cell |
| Tabular/linear Q, REINFORCE, R-max | `qlearning.rs`, `policy_gradient.rs`, `rmax.rs` | 9 + 2 + 3 tests | Implemented; DoorKey results negative |
| Options | `options.rs` helpers only; execution in `env_cmds.rs` | 8 tests | Partial; doc promises more than the module implements |
| Metacognitive controller | `controller.rs:16-117` | 5 tests | Implemented; no round-robin baseline |

## CLI and controller

| Claim | Code anchor | Verdict |
|---|---|---|
| Command dispatch for all documented commands | `mosaic-cli/src/main.rs:11-45` | Verified |
| Image commands | `image_cmds.rs:6-101` | Verified first-hand |
| Assimilate/ask/draw/ablate/ablate-image/text | `image_cmds.rs:103-417` | Verified first-hand |
| Feed and progress server | `feed_cmd.rs:26-319` | Verified first-hand; loopback + Host allow-list; key via stdin |
| `feed --llm` verifies on the rows it was shown | `feed_cmd.rs:420-502` | Verified first-hand; no held-out split on this path |
| Env, discover, methods, learn, learn-options, learn-multi, map, map-image | `env_cmds.rs` (1,825 lines) | Delegated full read; `MapPolicy` has no unit tests; `map-image` save/load verified by execution |
| Plan command | `plan_cmd.rs` | Verified first-hand; lexical path sandbox, not symlink-aware |
| Sense command | `sense_cmd.rs` | Verified first-hand; argv builder + external runner |
| Model/GGUF/JEPA/measure commands | `model_cmds.rs` | Verified first-hand; measure attributes VRAM by process tree |
| Doctor/budget | `doctor.rs` | Verified first-hand |

## Summary

The Rust core is small, clean, zero-dependency and well tested (126 tests). The strongest
engineering is in `image.rs`, `journal.rs`, `kv.rs` and `residency.rs`; the weakest
validated area is the learning stack, where the project's own evidence is negative. The
main implementation risks are the descriptor-centring bug, the untested spatial policy, the
unbounded `SpatialMemory::decode`, and the gap between the residency table and real GPU
allocations.
