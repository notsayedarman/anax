# 17 - Development roadmap

Goal: move from the current state to a credible, honest research submission and a strong
college portfolio, without inflating claims. Ordered by scientific value per week of work.

## Phase 0 - Freeze the evidence (1-2 days)

1. Commit the 19 modified files; tag the resulting commit `paper-probes-v1`.
2. Fix clippy under `-D warnings`; run `cargo test --workspace` on the tag (226 tests now).
3. Pin: Rust toolchain, llama.cpp commit, GGUF file hashes, Python package versions.
4. Publish a hashed subset of `reports/` (or regenerate the tables from scripts).
5. Correct the documentation drift: `BELIEF-PLANNER.md`, `LEARNER-DESIGN.md`, MILESTONES
   numbers that were superseded.

Exit criterion: a fresh clone can reproduce at least the arithmetic and text source-removal
demos and the `ablate` counts.

## Phase 1 - Fix validity bugs, then rerun the affected ablations (3-5 days)

1. Centre `region_descriptor` on the agent `(width/2, height-1)`; fix `slot_descriptor` to
   `[x][y][c]`.
2. Harden `SpatialMemory::decode` (bound the size by a maximum, checked multiply,
   pose bounds) and the unchecked image indexing.
3. Rerun the DoorKey world-model ablations (exact, NN, hybrid, method memory) with the fixed
   descriptor; record whether the "no method-memory gain" conclusion survives.
4. Rerun the descriptor ablation for spatial memory with the same fix.

Exit criterion: the documented conclusion is either confirmed on corrected code or revised.

## Phase 2 - The one experiment worth publishing (1-2 weeks)

Extend E3 (method vs raw memory at equal bytes):

- Function families: in-language (linear, product, affine) and out-of-language (modulo,
  piecewise, trigonometric, noisy, classification-like).
- Arms: induced method; raw exact + 1-NN; linear model; depth-2 tree; vector index.
- 5 seeds, 100-row train, 100-row independent query, per family.
- Byte accounting from serialized artifacts, not `size_of`.
- Primary metric: held-out exact accuracy at equal bytes and bytes-to-0.9.
- Pre-register the kill criterion: if raw arms match the method on a majority of
  out-of-language families, the claim is closed.

Then extend E2 with a genuine trie and a skewed arity distribution to close the
"hierarchy vs index" question with a clean negative.

Exit criterion: a 4-6 page workshop-style paper with 3 seeds, a fair baseline, a clear
negative, and no claim beyond the data.

## Phase 3 - Hardening for the systems claim (1-2 weeks, optional)

Only if the submission emphasizes durability/branching:

- E5 fault injection across the journal/save protocol (the strongest missing evidence).
- E6 KV battery across prompts, contexts and rollback.
- E7 repeated VRAM envelope runs with recorded protocol.
- A unified branch identity prototype (facet + KV) with a baseline comparison against a
  prefix-cache server and an experiment tracker; otherwise do not claim it.

## Phase 4 - External review and release (1 week)

1. Run the peer-review-simulator or a human critic on the draft; fix the top five objections.
2. Post an arXiv preprint with a one-claim abstract and the negative results included.
3. Update `apps/portfolio` with the sanitized presentation (`15_EXTERNAL_DISCLOSURE.md`).
4. Do not submit to a venue until the equal-bytes result survives out-of-language families.

## What to drop or park

- The learner track: closed by its own kill criteria. Do not restart without a new state
  representation.
- The "mind" framing in external material: it invites skepticism and implies cognitive
  claims the evidence does not support.
- The 3D companion app as a research object: it is a separate product and dilutes the story.
- Multi-room MCTS tuning: diminishing returns until the exploration gap is addressed.

## What the developer must learn to defend the implementation independently

Ranked by how likely a reviewer is to probe it:

1. **Rust ownership, borrow checking and FFI safety** - why the KV adapter is `unsafe` at
   the boundary, what invariants the shim keeps, why `KvBranch` is not `Clone`.
2. **Program synthesis basics** - MDL, enumeration order, equivalence pruning, why the
   search is exponential and what bounds it.
3. **Statistics for small samples** - confidence intervals, the difference between
   deterministic repeats and independent seeds, multiple comparisons, why 40-item probes
   are weak.
4. **llama.cpp internals** - KV cache layout, `n_seq_max`, sequence state serialization,
   what "bit-exact" does and does not mean.
5. **MiniGrid mechanics** - egocentric rotated views, `[x][y][c]` indexing, partial
   observability, the step budget.
6. **Experiment design** - pre-registration, kill criteria, interleaved A/B, artifact
   protocols.
7. **Writing and presenting** - a 5-minute explanation at three levels, and a live demo that
   does not depend on the network.

A practical test: rebuild one module from scratch (e.g., the journal or the assimilation
split) and explain each design choice without notes.

## Milestone summary

| Week | Deliverable | Gate |
|---|---|---|
| 0 | Frozen tagged tree, reproducible demos | fresh-clone demo works |
| 1 | Corrected descriptors, rerun ablations | documented conclusion survives or is revised |
| 2-3 | Equal-bytes study across families | method beats raw arms out-of-language, or claim closed |
| 4 | Workshop-style draft + preprint | external reviewer finds no unsupported claim |
| 5 | Sanitized portfolio update | no proprietary mechanism disclosed |

## Risk register

| Risk | Likelihood | Mitigation |
|---|---|---|
| Equal-bytes advantage vanishes out of language | medium-high | pre-register the kill; the negative is still publishable |
| No time for 3 seeds | medium | shrink to two families, report spread honestly |
| Reviewer calls it "engineering, not research" | high | lead with the measurement question, not the mind |
| Reproducibility fails on a fresh machine | medium | pin toolchains now |
| Scope creep into the learner/apps | high | park them explicitly |
