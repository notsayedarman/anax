# 05 - Core mechanisms

Each entry states what is implemented, where, its evidence status, and its measured
behaviour. Status tags: **verified** (implementation + tests + reproduced), **implemented**
(code + tests, not independently reproduced), **experimental** (runs, evidence is a probe),
**negative** (tested, did not work), **open** (not finished).

## Knowledge substrate

### 1. Mind Image container - verified
`image.rs`. Binary little-endian format `MOSAIC1`, version 1; identity, policy, compartment
map, ledger, FNV-1a checksum. Bounds on every length/count; rejects bad magic, truncation,
UTF-8 errors, unknown facet kinds, non-canonical verified bytes, duplicate compartments,
trailing bytes, broken ledger chain. Save is atomic with backup rotation and read-only
sealing. Tests: round trip, reload identity, forged ledger, corruption, retention policy,
oversized fields.

### 2. Journal durability - verified
`journal.rs`. Record `MJRN | len | checksum | payload(image)`. Append + fsync before the image
swap; truncate after. Replay resynchronizes on magic after torn/corrupt records and keeps the
newest decodable one; a valid-checksum but undecodable record is an integrity error. Open
prefers the journal record only when its identity version is newer than the image's.

### 3. Chamber taxonomy and epistemic ledger - verified
`chambers.rs`. Ten canonical top-level namespaces (`identity, semantic, episodic,
procedural, skills, meta, audit, quarantine, scratch, epistemic`) enforced by path
construction. `Claim { statement, status in {proposed, supported, contradicted,
quarantined}, evidence[] }`, evidence has kind `{test, benchmark, execution, source, human}`
and polarity. Claims round-trip through Belief facets; contradictory claims are stored side
by side; adoption writes a ledger record. The ledger is a record, not a solver: no inference
or truth maintenance over claims is implemented.

### 4. Memory branches - verified
`branch.rs`. `BranchStore` over one base image; branches share the base identity. Fork
materializes ancestor overlays (snapshot semantics), writes append to the overlay, snapshot
makes a branch read-only, rollback restores the fork-time overlay, eviction refuses while a
child names the branch as parent. It is facet-level COW by convention; the maps are cloned,
not shared structurally.

### 5. KV block store and layered branch - verified
`kv.rs`. Reference-counted immutable blocks, fork/COW/eviction/spill/reload with checksummed
serialization, per-layer branches with `committed_len = min layer length`, version counter
advanced on append and rollback. This is bookkeeping over abstract blocks: it is not wired
into a serving loop or an attention kernel (documented limitation).

### 6. llama.cpp KV adapter - verified with the real model
`crates/mosaic-kv` (Rust) + `shim.cpp` (C) + `kv_exact.rs` integration tests. Opaque handles
only; `llama_state_seq_get/set_data` per sequence. During this audit `cargo test --workspace`
ran the two integration tests against the local granite GGUF: restored state reproduced the
next-token logits bit-for-bit, and two forks from one snapshot diverged independently. State
size is 58.1 MB at 512-token context (project measurement).

## Acquisition

### 7. Numeric assimilation - verified
`assimilate.rs`. Per-arity grouping, interleaved 70/30 split, bounded enumerative synthesis
smallest-first over `+ - * /` with constants drawn from the data, probe-signature pruning,
held-out verification at 0.9, commit to `methods/arityN` or quarantine. First-hand
reproduction in this audit: 30 rows of `a + b` -> `(add v0 v1)`, held-out 1.0; `ask 3,9` ->
`12`; after deleting the CSV the same answer came from the image alone.

### 8. Text assimilation - verified
`text.rs`. Nine primitive string operations, data-derived operands from common
prefixes/suffixes, BFS over program length, behavioural dedupe, same split and threshold.
First-hand: 12 rows `item-N -> N!` produced `strip_prefix[item-] | add_suffix[!]`; source
removed; `apply-text item-42` -> `42!`.

### 9. Experience learning - implemented
`experience.rs`. Contradictory feedback: measure the current method on held-out feedback,
re-induce, require held-out >= 0.9, commit the replacement, retire (unverify) the old facet,
ledger before/after. Unit test shows 0.00 -> 1.00. There is no CLI command for this loop and
the "before 0.00 -> after 1.00" claim rests on the unit test and the milestone log, not on a
saved report artifact.

## Use and control

### 10. Routing and the hierarchy ablation - verified
`routing.rs`, `retrieval.rs`. First verified procedure in stable image order with exact
arity. The ablation compares flat scan, arity filter and a prebuilt arity index over the
same methods, interleaved, medians. Measured (800 methods, 300 queries, 4 arities):
flat 15180 vs hierarchical 6000 evaluations, ratio 2.530 in three runs; index 6000 exactly.
The advantage is the arity partition; explicit indexing matches it, and timing is within
noise.

### 11. Sense pool - verified (process level)
`senses.rs`. Configured runners with argv construction per sense; engaging a heavy sense
evicts the previous one. Actual model quality and pooling behaviour are measured by the
`vram_pooled.sh` scripts, not by this module.

### 12. Reversibility gate, tool registry, planner - verified
`action.rs`, `agent.rs`, `planner.rs`. Tools declare read/reversible/irreversible; dry runs
execute nothing; irreversible requires explicit confirmation; plans stop at the first
refusal. The planner builds a GBNF grammar from registry names, parses `tool|input` lines,
validates names, and executes through the gate. Unit tests assert each property.

### 13. Agent loop - verified
`agent_loop.rs`. Generic `Environment` + `Policy` loop (reset, act, step, record), success =
positive terminal reward. It is the shared driver for the MiniGrid map policy and the
corridor test.

## Perception and models

### 14. GGUF reader - verified
`gguf.rs`. Bounds-checked GGUF v3 parser for metadata and tensor table, F32/F16 payloads
only, exact f16->f32, depth cap on nested arrays, checked dimension products.

### 15. JEPA encoder - implemented
`jepa.rs`. Full ViT-S/16 forward pass reading its configuration and tensors from the GGUF
metadata; deterministic on a real model in the test when the file exists. Frozen inference
only: no training objective.

### 16. Drawing organ - implemented
`draw.rs`. Verified methods rendered to SVG (curves for arity 1, heatmaps for arity 2,
formula cards otherwise). The vision check of the drawing is acknowledged as unreliable.

## Environment and learning

### 17. MiniGrid bridge and spatial memory - verified/experimental
`mosaic-env::lib` spawns `uv run ... scripts/minigrid_bridge.py`; the protocol is
`reset <seed>` / `step <action>` / `close` in, `OBS ...` out. `spatial.rs` builds a bounded
dense allocentric map from egocentric 7x7 views plus pose, keeps objects after they leave
the view, plans with BFS, explores frontiers, and persists as `spatial v1` text inside a
Belief facet. Measured: single-room navigation 1.000; multi-room ObstructedMaze 0.367 /
0.422 / 0.678 (default) and 0.422 / 0.422 / 0.722 with flat Monte Carlo selection.

### 18. World models - experimental
`world_model.rs`. Count-based exact table over hashed observations with confidence and
bucket accuracy; bounded k-NN over byte descriptors; hybrid exact-then-NN; method memory
induced from groups whose descriptor positions agree; learned position weights. Measured on
DoorKey: exact 0.874, kNN 0.841, hybrid with region descriptor 0.931, method memory
0.832-0.860 - no method-memory gain over exact, and the wins come from the region
descriptor, not from methods.

### 19. Learners and metacognition - mostly negative
`qlearning.rs`, `rmax.rs`, `options.rs`, `policy_gradient.rs`, `controller.rs`. Tabular Q
learns Empty-5x5 (0.024 -> 0.473 return, 150/300 successes) and fails DoorKey (0/300; with
curiosity 4/2000). Linear Q, REINFORCE, options and R-max all fail on DoorKey. The
controller schedules tasks by improvement with a staleness revisit; it starved the hard
task before the fix (299/1) and bounded it after (294/6). The learner line is closed by the
project itself on kill criteria.

### 20. Metrics - verified
`metrics.rs`. Six clocks (observation, transport, inference, dispatch, response, feedback),
RSS and VRAM fields, JSON with escaping. Only the record type exists; the project states the
harness that fills it for every action is open.
