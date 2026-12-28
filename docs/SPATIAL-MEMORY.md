# 2D Spatial Memory

Feature note for the Anax mind: what the spatial memory does, what has been measured,
and what has not. Numbers are probes; artifacts are under `reports/spatial-*`.

## What it does

`anax_env::spatial::SpatialMemory` is a bounded allocentric map. It turns egocentric
MiniGrid views (7x7, agent at bottom-centre facing "up") plus the agent pose into a
persistent world grid: object, colour, door state and a visit count per cell. Objects stay
remembered after they leave the view. Dimensions are capped (1024 per side) and decoded maps
are validated.

On top of the map:

- `path_to_object`, `path_to_adjacent_where`, `path_to_frontier`: BFS planning on what is
  known.
- `descriptor`, `descriptor_ext`, `descriptor_all`, `descriptor_occupancy`: compact state
  keys in the agent frame.
- `encode` / `decode`: text form stored in the Mind Image.
- `mcts_action`: a flat Monte Carlo selector over the remembered map.

## How it is used

- `anax map`: frontier exploration, goal navigation, matching-key door opening, box
  toggling, ball relocation, mission-target pickup, matching-memory tasks. Per episode it
  logs stage milestones (`found_key`, `opened_door`, `picked_target`) and aggregate rates;
  `--rollouts 0` disables the Monte Carlo idle fallback (heuristic-only arm).
- `anax map-image save|load|resume` and `anax runtime map-image`: the map persists as a
  Belief facet and resumes in a fresh process.
- `anax discover --descriptor memory|memory5|memory-all|memory-occ`: descriptor ablation
  against the equal-length view descriptor.
- `anax learn --descriptor memory --shaping map`: the map as a Q state key or a shaping
  potential.

## Measured (probes, three seeds unless noted)

| Task | Result |
|---|---|
| Empty, DoorKey-5x5/8x8, MultiRoom, LockedRoom, ObstructedMaze-1Dl/1Dlh, MemoryS13/S17Random | navigation 1.000 |
| ObstructedMaze 2Dlhb / 1Q / Full (30 episodes x 3 seeds) | 0.367 / 0.422 / 0.678 (default); 0.422 / 0.422 / 0.722 with Monte Carlo |
| Mind Image save/reload | identical cells, pose, descriptor, goal path; `image verify` PASS |
| Cross-process resume | same outcome, 2-4 fewer steps on successful episodes |
| Descriptor vs equal-length view descriptor (4 designs) | no consistent gain in any |
| Learners over the map (tabular Q, linear Q, REINFORCE) | 0 successes each |

Note (2026-12-22): the region and slot descriptors sampled the view centre instead of the
agent cell, and the slot descriptor used transposed indexing. Both are fixed and covered by
regression tests, and the numbers above are retired. The world-model ablation was rerun on
2026-12-23: exact 0.9166, method memory 0.8613, k-NN 0.847 (`docs/BENCHMARKS.md`) - method
memory still does not beat exact. The spatial descriptor sweep was also rerun
(`reports/spatial-memory-20261223-120950`): navigation 1.000 and memory beats the object
descriptor in 1 of 3 environments, so the 'no consistent gain' conclusion is reproduced.

## Reproduce

```bash
anax map --env-id MiniGrid-LockedRoom-v0 --episodes 5 --show
# ObstructedMaze stage rates, Monte Carlo on vs heuristic-only:
anax map --env-id MiniGrid-ObstructedMaze-Full-v1 --seed 1 --episodes 30 --max-steps 5000
anax map --env-id MiniGrid-ObstructedMaze-Full-v1 --seed 1 --episodes 30 --max-steps 5000 --rollouts 0
anax map-image save --image /tmp/mind.mosaic --env-id MiniGrid-LockedRoom-v0
anax map-image resume --image /tmp/mind.mosaic --env-id MiniGrid-LockedRoom-v0
uv run --python 3.12 python scripts/spatial_memory_sweep.py MiniGrid-MemoryS13-v0
cargo test -p anax-env
```

## Limits

- The map is per-episode working memory; persistence is checkpointing, not lifelong
  learning.
- Multi-room mazes are partially solved (0.37-0.72), not solved.
- The memory descriptor does not beat the view descriptor as a prediction state in any
  tested design; the evidence says the map helps navigation, not representation.
- Exact planning over full mechanics is intractable here, which is why the policy is
  heuristic.
