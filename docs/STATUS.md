# Status

Date: 2026-12-18. Repository: https://github.com/notsayedarman/compact-mosaic (private).

**The whole goal is not claimed as met.** This page is the single place that says what
is proven, what is a probe, what is closed as a negative, and what is still open.

## Test state

`cargo test --workspace` (2026-12-19): 216 tests pass: 120 core + 87 env + 2 KV adapter + 7 CLI.

> 2026-12-22 correction: the suite is now 290 tests (50 CLI, 141 core, 97 env, 2 KV). The
> count above is historical.

## Acceptance criteria

| AC | Criterion | State | Evidence |
|---|---|---|---|
| AC1 | Named dataset yields verified methods | met for numeric and text datasets | `assimilate` / `assimilate-text` + Ledger entries |
| AC2 | Answer with source removed | met | `ask` -> 12 and `apply-text` -> 42! after sources moved away |
| AC3 | Reload gives identical identity and routing | met at fingerprint level | `image verify` PASS with routing fingerprint |
| AC4 | Runs at 2 GiB VRAM, budget enforced, no OOM | met for the eight-organ pool: peak 1967 MiB, one measured run; the full organ set is not measured (`docs/LIMITATIONS.md`) | `reports/vram-pooled-20261218-115843`; reserve policy D11 |
| AC5 | Experience changes methods and improves a metric | met | before 0.00 -> after 1.00 |
| AC6 | Creative output from adopted knowledge | partial | drawing organ from stored methods; vision check weak |
| AC7 | All 15 benchmarks reported with status | met: all 15 reported; 10 rows have three-run spreads | `docs/BENCHMARKS.md` |
| AC8 | No superpower regression | tests shown above | - |
| AC9 | Paper has claim, ablation, limits | met at draft level: C1 with refutation table, ablation statuses, limits, threats to validity, PDF | `paper/PAPER.md`, `paper/PAPER.pdf` |
| AC10 | Apache-2.0, documented, working demo | met | LICENSE, NOTICE, docs, `scripts/demo.sh` |

## What is proven

- Mind Image: binary, checksummed, journaled, chained ledger, chambers, claims with evidence.
- Assimilation with held-out verification, commit or quarantine, for numeric expressions and
  text transforms; answers after source removal.
- One canonical identity across memory branches; deterministic routing with a reload
  fingerprint.
- KV branching exactness: block store plus a Rust adapter over llama.cpp state restore,
  bit-exact logits across clone, fresh context and file reload; forks diverge independently.
- Eight-organ pool under 2 GiB VRAM (1967 MiB), all processes exit 0.
- Hierarchy vs flat: 2.55x fewer evaluations at equal bytes, identical across runs, scaling
  to 4.53x with eight compartments. A plain arity index built once matches the hierarchical
  evaluation count exactly (800 methods: 6000 vs 6000), so the gain is the arity partition,
  not hierarchy (`reports/ablate-fair-20261219-*`).
- Spatial compartment: a MiniGrid 2D map saved as a Belief facet in the Mind Image and
  reloaded with identical cells, pose, descriptor and goal path (`map-image save|load`),
  ledger OK, `image verify` PASS.
- Spatial memory in a live loop: a fresh process loads the saved map and the agent resumes
  from it (`map-image resume`), reproducing the fresh outcome on every seed and saving 2-4
  steps on successful episodes (`reports/spatial-resume-20261218-203616`).
- Agent loop in the core: `xenarch-core::agent_loop` drives any Environment + Policy pair
  (observe, act, record); the MiniGrid bridge is an Environment and the 2D-map policy a
  Policy, and the 30x3 multi-room sweep reproduces the pre-refactor numbers per seed
  (`reports/spatial-core-loop-20261218-224712`).

## Probes (one run, small sample, no final claim)

- Capability numbers: MMLU 0.40, HellaSwag 0.50, PIQA 0.475, ARC 0.725, GSM8K 0.65,
  HumanEval 0.60, BBH 0.55 (one subtask), IFEval 0.167 strict, LoCoMo F1 0.0, ARC-AGI 0.0,
  LongBench F1 0.0049.
- Timing ratios of the hierarchy ablation.
- 2D spatial memory, three seeds x ten episodes per env (`reports/spatial-memory-20261218-185556`,
  after fixing the view descriptor to be agent-relative): map navigation 1.000 success on
  Empty-5x5, DoorKey-5x5, MultiRoom-N2-S4, DoorKey-8x8 and LockedRoom (saturated: short
  episodes, easy rewards). Descriptor ablation at equal 10 bytes, NN accuracy, mean of three
  seeds, memory vs object view: Empty 0.575 vs 0.625, DoorKey-5x5 0.591 vs 0.525, MultiRoom
  0.430 vs 0.478, DoorKey-8x8 0.369 vs 0.478, LockedRoom 0.551 vs 0.403. Memory wins 2 of 5:
  no consistent gain.
- ObstructedMaze, three seeds x thirty episodes at the environment's own step budget (latest:
  `reports/spatial-mcts-20261219-112444`): map navigation 1.000 on 1Dl and 1Dlh; 0.422 on 2Dlhb-v1, 0.422 on 1Q-v1,
  0.722 on Full-v1. Monte Carlo action selection (optimistic determinization with
  information gain, fired when nothing new has been learned for 20 steps) passed its kill
  criterion from `docs/BELIEF-PLANNER.md`. A parameter sweep (rollouts 60/120, depth
  20/30, `reports/spatial-mcts-tune-20261219-113857`) found no setting without a regression: (120,20) was 0.400 / 0.478 /
  0.733, so the default stays. Earlier traced churn fixes and committed door
  exploration took the same numbers up from 0.122 / 0.344. Many variants were negative and
  reverted; the full record is in this section and in the report directories.
- Failure classification at the environment step budget, 90 episodes per env
  (`reports/spatial-failure-modes-budget-20261218-212154`): every failed multi-room episode
  is an exploration gap (the mission target was never seen); execution gaps are zero
  (2Dlhb 27 successes, 1Q 31, Full 11). Least-visited frontier
  weighting to address it changed nothing (0.300 / 0.300 / 0.089 vs 0.300 / 0.311 / 0.089,
  `reports/spatial-fresh-frontier-20261218-211019`) and was reverted. Finishing the current
  room before crossing a door did not help either (0.300 / 0.311 / 0.078,
  `reports/spatial-room-explore-20261218-211358`) and was reverted.
- Partial-observability check, three seeds x ten episodes (`reports/spatial-memory-20261218-194230`):
  on MiniGrid-MemoryS13 and MemoryS17Random the map policy solves the matching task at
  1.000 (remember the object one row from the start row, then head for its match at the far
  end; it was 0.033 and 0.133 before the matching mode). Memory vs object descriptor NN
  accuracy: MemoryS13 0.502 vs 0.494, MemoryS17Random 0.496 vs 0.580. Memory wins 3 of 7
  envs in total: still no consistent gain. The base descriptor's object vocabulary is
  key/door/goal only, so it cannot represent the remembered ball the task needs by design.
- Extended descriptor (ball and box slots, 16 bytes), three seeds x ten episodes, six envs
  (`reports/spatial-memory-20261218-194526`): on the five envs without balls or boxes the
  extended descriptor is byte-identical to the base one; on MemoryS13 memory5 0.422 vs
  object5 0.475 is worse. Memory wins 2 of 6 here vs 3 of 6 for the base pair: the extension
  does not fix the negative.
- All-object descriptor (`memory-all`): wins 1 of 7 envs. Occupancy descriptor (5x5
  egocentric structural grid from memory, `memory-occ`): loses to the region view descriptor
  on all 7 envs (`reports/spatial-memory-20261218-230706`). Four descriptor designs, no
  consistent gain in any.
- All-object descriptor (`memory-all`: every remembered object in sorted agent-relative
  buckets), three seeds x ten episodes, seven envs
  (`reports/spatial-memory-20261218-203153`): wins against the view descriptor on 1 of 7
  envs (the nearest-per-type memory wins 3 of 7) and falls to 0.171 on LockedRoom from
  0.551. Listing every object hurts: the descriptor gets longer and more states fall
  inside the same Hamming radius.
- Pessimistic gain-based frontier (`--frontier-gain`), 30 episodes x 3 seeds per arm,
  ObstructedMaze (`reports/frontier-gain30-20261219-*`): success 0.300 vs 0.256 default on
  2Dlhb-v1, 0.256 vs 0.233 on 1Q-v1, 0.344 vs 0.344 on Full-v1; one 1Q seed regressed
  (0.167 vs 0.267). Improves 2 of 3 envs on average; not a kill, not a final claim. Default
  unchanged.

## Closed as negatives (documented, not hidden)

- Method memory never beat the exact transition table (four schemes: byte masks,
  structural masks, learned metric, slot descriptor).
- DoorKey Q-learning: 4 successes in 2000 episodes; L3 closed.
- Linear function approximation on DoorKey: no successes in 300 or 1000 episodes.
- Object-centric descriptor (nearest key/door/goal offsets) with tabular Q: 356 states
  learned, still 0 successes in 300 episodes (1000 episodes: all windows 0.0). Measured with
  the old centre-relative descriptor; the geometry is fixed now, the result is not rerun.
- Potential-based reward shaping: 1 success in 500 episodes at both shaping 0.5 and 2.0
  (0.002); no sustained learning.
- Options learner (go-to-key/door/goal macro-actions): 0 successes in 300 DoorKey episodes.
  A ground-truth check found the view is egocentric and rotated and that images are indexed
  [x][y] (both fixed); the descriptor and BFS origin are now agent-relative too. The learner
  line is stopped.
- Learned policy conditioned on the 2D map (`learn --descriptor memory`, tabular Q, 200
  episodes x 3 seeds on ObstructedMaze-1Dl): 0 successes, every return window 0.0. The object
  view descriptor gives the same zeros. No evidence the map helps a tabular learner. Map
  distance as a shaping potential (`--shaping map`) also gives 0 successes, including 1000
  episodes on one seed. Linear function approximation over the same map and object
  descriptors: 0 successes in 1000 episodes x 3 seeds each. REINFORCE with a softmax
  linear policy over the map descriptor plus map shaping: 0 successes in 300 episodes x 3
  seeds and in 1000 episodes on one seed.
- A* planner over (cell, carried key) driving the subgoal choice: 0.000 on 2Dlhb-v1, 1Q-v1 and
  Full-v1 (10 episodes x 3 seeds each), below the heuristic policy's 0.533 / 0.433 / 0.100.
  Reverted. The optimistic plan (doors assumed to stay open, balls and boxes unmodelled)
  leads the executor into routes it cannot follow.
- Bounded full-mechanics planner (doors exact with matching key, pushed balls, toggled
  boxes) consulted only when the policy stalls: 0.533 / 0.433 / 0.100, identical to the
  heuristic on 10 episodes x 3 seeds. Reverted: the stall path did not change any episode.
- SWE-bench Verified model patch: 0/1 resolved (gold harness: 1/1).
- R-max learner over the exact transition model with optimistic value iteration: 0
  successes in 300 episodes x 3 seeds on DoorKey-5x5
  (`reports/learner-rmax-20261219-174648`). Kill criterion met; learner line closed.

## Open

- Paper from probe-only draft to final.
- Multi-seed coverage beyond the deterministic repeats.
- The learner: no working alternative to exact memory yet.
- Multi-room map-policy failures are access gaps, not churn loops (sampled seeds: flat random
  action spread with no frontier and no reachable subgoal, reports/spatial-failure-class-20261218-221948).
  A box-toggling last resort did not change them. A further local fix would need a stronger
  search over the remembered map, which the planner attempts did not deliver.
