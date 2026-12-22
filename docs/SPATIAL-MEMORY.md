# 2D Spatial Memory

Feature note for the Compact Mosaic mind: what the spatial memory does, what is
measured, and what is not.

## What it does

`xenarch_env::spatial::SpatialMemory` is a bounded allocentric map. It turns
egocentric MiniGrid views (7x7, agent at bottom-centre facing "up") plus the
agent pose into a persistent world grid: object, colour, door state and a visit
count per cell. Objects stay remembered after they leave the view.

On top of the map:

- `path_to_object` / `path_to_adjacent_where` / `path_to_frontier`: BFS planning
  on what is known.
- `descriptor` / `descriptor_ext` / `descriptor_all`: compact state keys
  (nearest per type, with ball/box slots, or all objects in buckets).
- `encode` / `decode`: text form stored in the Mind Image.

## How it is used

- `xenarch map`: frontier exploration, goal navigation, matching-key door
  opening, box toggling, ball relocation, mission-target pickup, object-matching
  memory tasks.
- `map-image save|load|resume`: the map lives in a `.mosaic` Mind Image as a
  Belief facet and is resumed by a fresh process.
- `discover --descriptor memory|memory5|memory-all`: descriptor ablation
  against the equal-length object view descriptor.
- `learn --descriptor memory --shaping map`: the map as a Q-learning state key
  or as a shaping potential.

## Measured (probes, three seeds unless noted)

| task | result |
|---|---|
| Empty, DoorKey-5x5/8x8, MultiRoom, LockedRoom, ObstructedMaze-1Dl/1Dlh, MemoryS13/S17Random | navigation 1.000 |
| ObstructedMaze-2Dlhb / 1Q / Full (30 episodes x 3 seeds, env step budget) | 0.367 / 0.422 / 0.678 |
| Mind Image save/reload | identical cells, pose, descriptor, goal path; `image verify` PASS |
| Cross-process resume | same outcome, 2-4 fewer steps on successful episodes |
| Core agent loop | `xenarch-core::agent_loop` drives the map policy; behavior-preserving |
| Descriptor vs view descriptor (4 designs) | no consistent gain in any |
| Learners (tabular Q, linear Q, REINFORCE) | 0 successes each |

## Reproduce

```
cargo run -p xenarch-cli -- map --env-id MiniGrid-LockedRoom-v0 --episodes 5 --show
cargo run -p xenarch-cli -- map-image save --image /tmp/mind.mosaic --env-id MiniGrid-LockedRoom-v0
cargo run -p xenarch-cli -- map-image resume --image /tmp/mind.mosaic --env-id MiniGrid-LockedRoom-v0
uv run --python 3.12 python scripts/spatial_memory_sweep.py MiniGrid-MemoryS13-v0
cargo test -p xenarch-env
```

## Limits

- The map is per-episode working memory; persistence is checkpointing, not
  lifelong learning.
- Multi-room mazes are partially solved (0.37-0.68), not solved.
- The memory descriptor does not beat the view descriptor as a prediction
  state; the evidence says the map helps navigation, not representation.
- Exact planning over full mechanics is intractable here (state space about
  70M plus unknown box contents), which is why the policy is heuristic.
