# Learner design record

Status: **the learner line is closed**. Rewritten 2026-12-22 from the 2026-12-18 design.

## Direction

An agent enters an environment with minimal prior knowledge, observes, experiments, forms
concepts and compounds verified knowledge. This is the research track on top of Anax, not a
replacement for it.

## Constraints (from the needs assessment)

- Home: the Anax repository. Compute: this laptop only (2 GiB VRAM, 15 GiB RAM).
- Plasticity: memory and programs; base weights frozen. "Training" means memory, tables,
  Q-values and methods - never gradients into the base model.
- Autonomy: full inside the sandbox; external or irreversible actions gated.
- Success: a research paper plus a working agent. Horizon: weeks.
- Evaluation: learning-progress metrics and standard benchmarks.
- Models: local organs; the user's OpenAI-compatible key allowed for heavy reasoning.

## The stack as built

| Layer | Purpose | State |
|---|---|---|
| Environment adapter | Any Gymnasium env behind one line protocol | MiniGrid adapter (`anax-env`) |
| Perception | Observation to stable descriptor | Object-centric descriptor; still 0 DoorKey successes |
| World model | (state, action) to next state, reward, uncertainty | Count table, k-NN, hybrid |
| Method memory | Compress transitions into executable rules | Mask induction: no gain |
| Policy learner | Act from value estimates | Tabular Q learns Empty-5x5; fails DoorKey |
| Metacognitive controller | Choose what to learn next | Implemented with a staleness revisit |
| Consolidation | Promote verified experience, decay the rest | Image journal and chambers only |
| Evaluation | Learning curves, transfer, compression | `LearningProgress`, bucket accuracy |

## Experiment queue

| ID | Question | Outcome |
|---|---|---|
| L1 | Does memory-augmented state beat a flat observation hash? | No bucket-accuracy gain; aliasing traded for lost repeats |
| L2 | Does method memory beat the exact table? | **Killed**: four schemes, 0.832-0.860 vs exact 0.874 |
| L3 | Does Q-learning with curiosity solve DoorKey? | **Killed**: 4 successes in 2000 episodes, flat windows |
| L4 | Does a multi-task family reward compositional methods? | No transfer gain over exact |
| L5 | Does an object-centric slot descriptor beat raw region bytes? | **Killed**: 0.844 vs 0.841 |
| L6 | Does the controller improve progress per step? | Partial: starvation bounded by a revisit term; round-robin baseline not run |

Also negative: linear Q, REINFORCE, options and R-max on DoorKey (0 successes at their
budgets).

## Evaluation of learning, not just accuracy

- Windowed mean return and its delta (`LearningProgress`).
- Bucket accuracy by prior experience (exposes aliasing).
- Coverage versus accuracy (k-NN versus exact).
- Transfer to held-out task families.
- MDL compression of methods versus raw transitions.

## Open decisions

1. Representation: object-centric slots with inventory, or a richer symbolic state. Both
   learners stalled without inventory awareness.
2. Whether the API-backed organ should generate hypotheses (only if egress is consented).
3. Consolidation policy: when a method is promoted from quarantine.
4. Reward shaping or options: both were tried and both were negative.

## Honest position

The learner is a prototype that learns on easy tasks and fails on harder ones; its
method-memory schemes never beat exact matching. Negative results are recorded in
`docs/BENCHMARKS.md` and `docs/STATUS.md`. A restart needs a new state representation, not
another variant of the same idea.
