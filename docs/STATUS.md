# Status

Date: 2026-12-18. Repository: https://github.com/notsayedarman/compact-mosaic (private).

**The whole goal is not claimed as met.** This page is the single place that says what
is proven, what is a probe, what is closed as a negative, and what is still open.

## Test state

`cargo test --workspace`: 105 core + 77 env + 2 KV adapter tests pass.

## Acceptance criteria

| AC | Criterion | State | Evidence |
|---|---|---|---|
| AC1 | Named dataset yields verified methods | met for numeric and text datasets | `assimilate` / `assimilate-text` + Ledger entries |
| AC2 | Answer with source removed | met | `ask` -> 12 and `apply-text` -> 42! after sources moved away |
| AC3 | Reload gives identical identity and routing | met at fingerprint level | `image verify` PASS with routing fingerprint |
| AC4 | Runs at 2 GiB VRAM, budget enforced, no OOM | met: eight-organ pool peak 1967 MiB | `reports/vram-pooled-20261218-115843`; reserve policy D11 |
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
  to 4.53x with eight compartments.
- Spatial compartment: a MiniGrid 2D map saved as a Belief facet in the Mind Image and
  reloaded with identical cells, pose, descriptor and goal path (`map-image save|load`),
  ledger OK, `image verify` PASS.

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
- ObstructedMaze, three seeds x ten episodes (`reports/spatial-memory-20261218-191051`): map
  navigation 1.000 on 1Dl and 1Dlh (mission-target pickup, box toggle, drop before pickup);
  0.000 on 2Dlhb-v1, 1Q-v1 and Full-v1, where balls obstruct doors and rooms must be
  sequenced. The policy solves every single-room variant tried and none of the multi-room
  ones. Memory vs object descriptor accuracy on these five: memory wins only Full
  (0.496 vs 0.403), so still no consistent gain.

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
- SWE-bench Verified model patch: 0/1 resolved (gold harness: 1/1).

## Open

- Paper from probe-only draft to final.
- Multi-seed coverage beyond the deterministic repeats.
- The learner: no working alternative to exact memory yet.
