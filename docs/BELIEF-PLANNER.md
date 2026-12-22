# Belief-space planner over the remembered map

> 2026-12-22 note: the "Proposed approximation" below (200 rollouts, depth 30, UCB) was
> never implemented. The code is flat rollout averaging with 60/20 defaults
> (`env_cmds.rs`, `spatial.rs::mcts_action`). Treat that section as design history.

Status: stage 1 killed; stage 2 (flat Monte Carlo action selection) implemented and
passing its kill criterion (0.422 / 0.422 / 0.722 vs 0.367 / 0.422 / 0.678).

Stage 1 (one-step information-gain action selection: descend the optimistic
distance field to the target, preferring moves that reveal unknown cells) was
implemented and measured on 30 episodes x 3 seeds at the environment step
budget: 2Dlhb 0.211, 1Q 0.233, Full 0.433, against 0.367 / 0.422 / 0.678. It
fails the kill criterion and was reverted. The full MCTS approximation is not
attempted on this evidence.
Owner: W6 (experience, creative and agent loops).

## Question

Can reasoning about *what is unknown* beat the hand-coded map policy on
multi-room ObstructedMaze (current 3 seeds x 30 episodes: 0.367 / 0.422 / 0.678)?

## Why now

All sampled multi-room failures are access gaps: the reachable region closes
(e.g. 2Dlhb seed 9 at step 54 of 576) inside rooms whose boundary doors are
locked and whose revealed keys do not match them. Random fallback fills the
remaining budget. A planner that values information could choose moves that
open the map instead of re-walking it.

## Model

State:
- `cell`: agent position (from `SpatialMemory`).
- `carried`: none, or a key color (read from the view each step).
- `opened`: bit set of locked doors opened so far (doors stay open).
- `revealed`: bit set of boxes toggled (contents are unknown until done).
- `belief`: the set of cells still unknown in `SpatialMemory`.

Transitions (on the remembered map):
- move to a passable neighbour; doors cost a toggle, locked doors need the
  matching carried key and set `opened`;
- pick up a key adjacent to the agent;
- toggle a box adjacent to the agent: `revealed`, contents unknown.

Reward model: +10 for reaching the mission target, +1 per newly known cell
(expected information gain), -1 per step.

## Why it cannot be solved exactly

The belief is a subset of 1024 cells, the box contents are latent, and the
state includes two bit sets. Exact POMDP value iteration is far out of reach
for a 5-minute episode. Any implementation is an approximation.

## Proposed approximation

Depth-limited Monte Carlo tree search with an information-gain bonus:
- 200 rollouts, depth 30, optimistic determinization (unknown cells assumed
  free, boxes assumed to hide the needed key);
- UCB over primitive actions;
- re-plan every step, execute the first action.

This reuses `SpatialMemory` queries (`cell`, `passable`, `path_to_where`) and
`xenarch-core::agent_loop` for execution.

## Kill criterion

If after implementation it does not beat 0.367 / 0.422 / 0.678 on 30 episodes
x 3 seeds at the environment step budget, close it as a negative and record it
in STATUS. A partial improvement on one env only counts if the other two do
not regress beyond their seed bands.

## Cost estimate

Half a session to a full session of implementation and debugging. Prior
probability of success judged low: both bounded planners tried so far scored
0.000 and no change, and five exploration variants were neutral.
