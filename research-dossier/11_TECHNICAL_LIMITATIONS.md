# 11 - Technical limitations and weaknesses

Skeptical review, ordered by how much each weakness damages a defensible claim. Severity:
**critical** (invalidates a headline claim), **high** (materially weakens it), **medium**
(should be disclosed and fixed before submission), **low** (quality issue).

## Critical

### 1. The 2 GiB claim is only partially measured
- The eight-organ pool peaked at 1967 MiB of 2048 MiB (81 MiB headroom), and the 512 MiB
  reserve was declared infeasible and reduced to 64 MiB (`docs/DECISIONS.md` D11).
- The residency/budget table is not connected to real GPU allocations; `mib` is supplied by
  the caller, so the "enforced budget" is a policy check, not a memory guarantee.
- Generator alone: 1712 MiB. Full organ set with real transfers: not measured.
- Fix: budget-aware allocator wired to actual allocations; repeated full-set runs.

### 2. A descriptor-centring bug contaminates the world-model comparison
- `region_descriptor` samples the 3x3 patch around the **view centre** `(width/2, height/2)`,
  but MiniGrid places the agent at `(width/2, height-1)` facing up (`world_model.rs`,
  `region_descriptor`; confirmed against `spatial.rs`'s own documented geometry).
- The region descriptor produced the best hybrid accuracy (0.931) and the method-memory
  comparisons. Those numbers therefore measure a patch three cells ahead of the agent, not
  the agent's neighbourhood. The conclusion "methods do not beat exact" may survive, but the
  absolute numbers do not mean what the docs say.
- Related: `slot_descriptor` indexes `[y][x][c]` while every sibling uses `[x][y][c]`
  (transposed read; harmless only for symmetric views).
- Fix: centre on the agent, fix the index order, rerun the ablations.

## High

### 3. "Hierarchy" is arity indexing, and the project's own fair baseline refutes the stronger claim
- The hierarchical arm is a filter over the same flat `Vec`; a prebuilt arity index evaluates
  exactly the same count (6000 vs 6000) with statistically indistinguishable timing.
- The measured 2.53-4.53x ratios are a property of the arity partition, not of hierarchy.
- Fix: rename the claim to arity indexing, or implement a real hierarchical structure and
  beat the index at equal bytes.

### 4. Reproducibility depends on uncommitted and untracked code plus gitignored artifacts
- 19 modified files (938 insertions) are uncommitted, and several source files and apps are
  untracked (`crates/mosaic-env/src/rmax.rs`, `AGENTS.md`, `.opencode/`, `apps/gantry/`,
  `apps/portfolio/`, `docs/superpowers/`). The arity-index baseline, journal resynchronization
  and branch snapshot semantics are among the uncommitted changes.
- All raw reports are gitignored; the paper's numbers cannot be regenerated from a fresh clone.
- The equal-bytes datasets (`data/g2m-*.csv`) are gitignored and no generation script was found.
- Fix: commit the tree, tag the paper's numbers to a commit, publish a hashed report subset,
  and add dataset generation scripts.

### 5. The held-out verification gate is weaker than it sounds
- With 9 held-out rows (30-row datasets) `0.9` tolerates zero errors: it is an exact-fit gate.
- The held-out set is reused for every candidate of a group; there is no multiple-comparison
  correction and no fresh test set after adoption.
- Fix: larger splits, a third untouched test set, and a proper threshold ablation.

### 6. Benchmarks measure the frozen organ, not the invention
- 5-40 item probes, one machine, temperature 0 (deterministic, so "three runs" do not estimate
  variance), no stochastic repeats. MMLU 0.40 on 40 items has a standard error around 0.08.
- BBH is 1 of 27 subtasks; IFEval covers a subset; LongBench truncates context; SWE-bench is
  one instance.
- Fix: official sizes where feasible, confidence intervals, and a clear separation between
  "base organ capability" and "method-memory contribution".

### 7. The open-ended learner is a negative result and the project's own strongest hypothesis is unsupported
- Four method-memory schemes, linear Q, REINFORCE, options and R-max all failed to beat the
  exact table or learn DoorKey. The project closed the line.
- The R-max optimism theorem assumes explicit state identities; hashed aliased observations
  violate it.
- Fix: do not restart without a new state representation (inventory-aware, agent-relative).

## Medium

### 8. Non-cryptographic integrity
FNV-1a checksums and ledger hashes detect corruption, not tampering: anyone able to rewrite the file can recompute the chain. No signature or MAC. Documented, but it means "ledger" is provenance, not security.

### 9. KV exactness is an upstream property, and branching is not integrated
The bit-exact restore is llama.cpp's `llama_state_seq_*`; the Rust layer is a safe adapter. The block store is abstract bookkeeping not connected to an attention kernel or serving loop. COW clones the payload (no saved copy).

### 10. The spatial policy is 1,000+ lines of untested heuristics
`env_cmds.rs` `MapPolicy` has no unit tests; its evidence is benchmark reports that are gitignored. Failure analysis says the remaining multi-room failures are exploration/access gaps. The Monte Carlo selector fires only after 20 idle steps, uses flat rollouts (no UCB) with defaults 60/20, and its tuning sweep found regressions.

### 11. Belief-planner documentation overstates the implementation
`docs/BELIEF-PLANNER.md` describes 200 rollouts, depth 30, UCB and per-step re-planning. The code has 60/20 defaults, no tree and no UCB; the "stage 1 reverted" frontier-gain code remains behind a flag.

### 12. LLM feeding verifies on the rows it was shown
`feed --llm` asks the model for a method from the first 8 rows, then checks it on the same batch and commits at 0.9. There is no held-out set on that path, unlike local assimilation. The external endpoint also receives dataset rows: an egress consideration for confidential data.

### 13. Descriptor ablation conclusion depends on bug #2
"Memory descriptor gives no consistent gain" may still hold, but the comparison was against a mis-centred view descriptor. It must be rerun after the fix.

### 14. JEPA and senses are thin integrations
The JEPA encoder is a correct frozen ViT forward pass with no training objective. Senses are argv builders plus external runners. The vision check of the drawing organ is acknowledged unreliable at 256M.

### 15. GPU is slower than CPU on this hardware
Vulkan MX150: 21.7 prompt / 10.2 generation t/s vs CPU 61.81 / 21.32. GPU residency is a memory constraint, not a speed win. Correctly reported, but it limits any "performance" narrative.

## Low

### 16. Robustness gaps in parsing and bounds
- `SpatialMemory::decode` trusts the stored size (large allocation; `width*height` overflow can wrap before indexing) and does not bound-check the pose.
- Unchecked slice indexing in `region_descriptor`, `slot_descriptor`, `object_descriptor_for`, `options.rs`.
- `Rng` is documented as xorshift64* but has no multiply; seed 0 is remapped to 1; modulo bias.
- `MiniGrid` process driver has no timeout; a silent bridge blocks forever.
- Bridge maps truncation to `done`, so time-limit ends bootstrap as terminals.
- `clear()` does not reset pose/direction despite the "new episode" comment.

### 17. Compartments are a flat map with path-like keys
The "nested namespaces" are strings in a `BTreeMap`; the chamber taxonomy is enforced by construction helpers, not by a nested container type. Documented.

### 18. Clippy is not clean under `-D warnings`
Three warnings at audit time (`question_mark` in `journal.rs`, `type_complexity` in `spatial.rs`, `is_multiple_of` in the CLI), despite a commit message claiming lints were cleared. The uncommitted tree may have reintroduced them.

### 19. Paper and documentation drift
`docs/LEARNER-DESIGN.md` says the controller "needs a revisit term" while `controller.rs` already implements it. `docs/BELIEF-PLANNER.md` status contradicts the code (item 11). `paper/PAPER.md` says the related-work check is incomplete. MILESTONES numbers predate later reruns (e.g., multi-room 0.678 vs 0.722 after Monte Carlo).

### 20. Peripheral apps are unrelated to the research claim
`apps/companion` (Tauri 3D desktop companion), `apps/gantry` (browser UI for a forked Pi coding harness) and `apps/portfolio` (static research site) are separate products. They demonstrate breadth but should not be conflated with the research artifact. The companion spec (an anime fairy) is especially orthogonal to a research portfolio.

## What is not a weakness

- Negative results being published: that is a strength.
- The Mind Image being simple: simplicity with tests is appropriate.
- Using llama.cpp and frozen models: the project never claims to have trained them.
- Not being a "new paradigm": the paper's own novelty section says no ingredient is new.
