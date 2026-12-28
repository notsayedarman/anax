# Belief-space planner over the remembered map

Status: closed. Stage 1 was killed; stage 2 (flat Monte Carlo selection) shipped and remains
behind the policy's idle trigger. Rewritten 2026-12-22; the original design is in
`docs/DECISIONS.md`-era history.

## Question

Can reasoning about *what is unknown* beat the hand-coded map policy on multi-room
ObstructedMaze?

## What was built and measured

- **Stage 1 (information-gain descent): killed.** 0.211 / 0.233 / 0.433 against the
  heuristic's 0.367 / 0.422 / 0.678 (30 episodes x 3 seeds).
- **Stage 2 (flat Monte Carlo): shipped.** `SpatialMemory::mcts_action`: optimistic
  determinization, random rollouts, score = target progress plus newly revealed cells.
  It is **not** UCB tree search: no tree, no per-action refinement. It fires only after 20
  idle steps, with defaults of 60 rollouts and depth 20. `--rollouts 0` now disables the
  fallback entirely (heuristic-only arm); `anax map` logs per-episode stage rates
  (`found_key`, `opened_door`, `picked_target`) for both arms. The numbers below are
  historical binaries from 2026-12-18/19 — rerun both arms for a current comparison.
- Measured: **0.422 / 0.422 / 0.722** on 2Dlhb / 1Q / Full versus **0.367 / 0.422 / 0.678**
  for the default policy. A tuning sweep (60/120 rollouts, depth 20/30) found no setting
  without a regression, so the defaults stay.

## Why it cannot be exact

The belief is a subset of 1024 cells, the box contents are latent, and the state includes
two bit sets. Exact POMDP value iteration is far out of reach for a five-minute episode; any
implementation is an approximation.

## Kill criterion

If it does not beat 0.367 / 0.422 / 0.678 on 30 episodes x 3 seeds, close it as a negative.
The stage-2 numbers improve the average but include a per-seed regression; no per-setting
win exists. The line is closed at probe level, not as a demonstrated planner.

## Honest position

Failure analysis says the remaining multi-room failures are exploration/access gaps, not
churn loops. A stronger search over the remembered map is the plausible next step, and the
two attempts so far (A* over (cell, carried key); a bounded full-mechanics planner) changed
no episode.

## Artifacts

`reports/spatial-mcts-*`, `reports/spatial-mcts-tune-*`, `reports/spatial-failure-modes-*`,
`reports/frontier-gain*`.
