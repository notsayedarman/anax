# Learner design record

Direction: an agent that enters an environment with minimal prior knowledge, observes,
experiments, forms concepts and compounds verified knowledge. This is the research track
on top of Compact Mosaic, not a replacement for it.

## Constraints (from docs/NEEDS-ASSESSMENT.md)

- Home: Compact Mosaic repository. Compute: this laptop only (2 GiB VRAM, 15 GiB RAM).
- Plasticity: memory + programs; base weights frozen. "Training" means updating memory,
  tables, Q-values and methods - never gradients into the base model.
- Autonomy: full inside the sandbox; external or irreversible actions gated.
- Success: research paper plus a working agent. Horizon: weeks.
- Evaluation: learning-progress metrics and standard benchmarks.
- Models: local organs; the user's OpenAI-compatible API key is allowed for heavy reasoning.

## Architectural stack

| Layer | Purpose | Current state |
|---|---|---|
| Environment adapter | Any Gymnasium env behind one line protocol | MiniGrid adapter (`xenarch-env`) |
| Perception | Observation -> stable state descriptor | Object-centric descriptor added (nearest key/door/goal); still 0 DoorKey successes |
| World model | (state, action) -> next state, reward, uncertainty | Count table + k-NN + hybrid |
| Method memory | Compress transitions into executable rules | Mask induction: no gain yet |
| Policy learner | Act from value estimates | Tabular Q-learning (Empty-5x5 learns) |
| Metacognitive controller | Choose what to learn next | Implemented: windowed progress scheduler (L6) |
| Experiment manager | Hypothesis -> authorized experiment -> outcome | Planner + gate exist; record schema below |
| Consolidation | Promote verified experience, decay the rest | Image journal + chambers exist |
| Evaluation | Learning curves, transfer, compression | `LearningProgress`, bucket accuracy |

## Discovery-loop record (proposed schema)

```text
hypothesis v1
id <u64>
statement <one line, falsifiable>
contrast <alternative explanation>
prediction <what will be observed if true>
test <command or experiment descriptor>
authorization <sandbox | user-approved | refused>
outcome <observed result>
verdict <supported | contradicted | inconclusive>
evidence <artifact path or ledger facet id>
```

Claims enter shared memory only after a machine check and independent review (A16). The
epistemic ledger in `xenarch-core::chambers` already stores claims with evidence and keeps
contradictions side by side.

## Experiment queue (kill criteria included)

| ID | Question | Kill criterion |
|---|---|---|
| L1 | Does a memory-augmented state beat a flat observation hash? | No bucket-accuracy gain at equal steps (so far: no gain) |
| L2 | Does method memory beat the exact table? | **Killed 2026-12-18**: byte masks, structural masks, learned metric and slot descriptor all failed to beat exact (0.87) on held-out DoorKey episodes |
| L3 | Does Q-learning with curiosity solve DoorKey? | **Killed 2026-12-18**: 2000 episodes, 4 successes (0.002), return windows flat at 0.0 with isolated spikes - no rising trend |
| L4 | Does a multi-task family (DoorKey 5x5/6x6/8x8) reward compositional methods? | No transfer gain over exact |
| L5 | Does an object-centric slot descriptor beat raw region bytes for NN? | **Killed 2026-12-18**: no accuracy gain (0.844 vs 0.841) |
| L6 | Does the metacognitive controller improve learning progress per step? | Partial: runs, but improvement-greedy starves hard tasks (299/1 split) - a staleness revisit term is now implemented (`controller.rs`); round-robin comparison pending |

## Evaluation of "learning", not just accuracy

- Windowed mean return and its delta (`LearningProgress`).
- Bucket accuracy by prior experience (exposes aliasing, as measured).
- Coverage vs accuracy trade-off (NN vs exact).
- Transfer to held-out task families.
- MDL compression of methods vs raw transitions.

## Open decisions

1. Representation: object-centric slots vs region bytes (experiment L5 decides).
2. Whether to add the API-backed organ as the "planner" for hypothesis generation.
3. Consolidation policy: when a method is promoted from quarantine.
4. Reward shaping or options for DoorKey (L3).

## Honest position

The learner is a prototype. It learns on easy tasks (Empty-5x5), fails on harder ones
(DoorKey), and its method-memory schemes have not beaten exact matching. Linear function approximation also produced zero
successes on DoorKey, so the learner line is paused pending an object-centric representation
rather than continued by more variants of the same idea. Negative results
are recorded in `docs/MILESTONES.md`. The next claim must be earned by an experiment, not
asserted.
