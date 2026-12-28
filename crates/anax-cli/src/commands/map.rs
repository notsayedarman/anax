//! Map-based navigation over the remembered MiniGrid map, and its
//! persistence in the Mind Image.
//!
//! The policy is a heuristic over `SpatialMemory`: frontier exploration, goal
//! planning, key/door/box handling and a flat Monte Carlo fallback. The pure
//! helpers are unit tested at the bottom over synthetic maps.

use crate::flag;

/// Memory-driven exploration and navigation: build a 2D map from views, plan
/// on it, and follow the path. No learning, no weights: the map is the policy.
pub(crate) fn map_cmd(args: &[String]) {
    use anax_core::agent_loop;
    use anax_env::{MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(200);
    let size: usize = flag(args, "--map-size")
        .and_then(|v| v.parse().ok())
        .unwrap_or(32);
    let seed: u64 = flag(args, "--seed")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0xC0FFEE);
    let show = args.iter().any(|a| a == "--show");
    let trace = args.iter().any(|a| a == "--trace");

    let mut env = MiniGridEnv(MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    }));
    let mut policy = MapPolicy::new(size, trace, Rng::new(seed));
    // `--rollouts 0` disables Monte Carlo: the heuristic-only arm.
    policy.rollouts = flag(args, "--rollouts")
        .and_then(|v| v.parse().ok())
        .unwrap_or(policy.rollouts);
    policy.depth = flag(args, "--depth")
        .and_then(|v| v.parse().ok())
        .unwrap_or(policy.depth);
    policy.frontier_gain = args.iter().any(|a| a == "--frontier-gain");
    let outcome = agent_loop::run(&mut env, &mut policy, episodes, max_steps, seed);
    env.0.close().ok();
    for (ep, (success, steps, known, seen, found_key, opened_door, picked_target)) in
        policy.log.iter().enumerate()
    {
        println!(
            "episode {ep}: success={success} steps={steps} known_cells={known} target_seen={seen} \
             found_key={found_key} opened_door={opened_door} picked_target={picked_target}"
        );
    }
    if show {
        render_map(&policy.mem);
    }
    let successes = outcome.iter().filter(|e| e.success).count();
    let total_steps: usize = outcome.iter().map(|e| e.steps).sum();
    let recorded = policy.log.len().max(1);
    let found_keys = policy.log.iter().filter(|e| e.4).count();
    let opened_doors = policy.log.iter().filter(|e| e.5).count();
    let picked_targets = policy.log.iter().filter(|e| e.6).count();
    println!(
        "episodes={episodes} successes={successes} success_rate={:.3} mean_steps={:.1} \
         found_key={found_keys} opened_door={opened_doors} picked_target={picked_targets} \
         found_key_rate={:.3} opened_door_rate={:.3} picked_target_rate={:.3} mcts={}",
        successes as f32 / episodes as f32,
        total_steps as f32 / episodes.max(1) as f32,
        found_keys as f32 / recorded as f32,
        opened_doors as f32 / recorded as f32,
        picked_targets as f32 / recorded as f32,
        if policy.rollouts > 0 { "on" } else { "off" },
    );
}

/// The MiniGrid bridge as a core loop environment.
struct MiniGridEnv(anax_env::MiniGrid);

impl anax_core::agent_loop::Environment for MiniGridEnv {
    type Observation = anax_env::Observation;
    type Action = u8;
    fn reset(&mut self, seed: u64) -> anax_env::Observation {
        self.0.reset(seed).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        })
    }
    fn step(&mut self, action: u8) -> anax_core::agent_loop::LoopStep<anax_env::Observation> {
        let step = self.0.step(action).unwrap_or_else(|e| {
            eprintln!("step: {e}");
            std::process::exit(1)
        });
        anax_core::agent_loop::LoopStep {
            observation: step.observation,
            reward: step.reward,
            done: step.done,
        }
    }
}

/// The 2D-map policy as a core loop policy: frontier exploration, goal
/// planning and key/door unblocking on the remembered map.
struct MapPolicy {
    mem: anax_env::spatial::SpatialMemory,
    rng: anax_env::Rng,
    size: usize,
    trace: bool,
    /// Monte Carlo budget: rollouts per step and rollout depth.
    rollouts: usize,
    depth: usize,
    /// Explore toward the frontier with the most unseen neighbours.
    frontier_gain: bool,
    /// Map to load at the next episode start (resume from the Mind Image).
    pending_start: Option<anax_env::spatial::SpatialMemory>,
    // Per-episode state, reset in `begin`.
    started: bool,
    matching: bool,
    start_y: isize,
    reference: Option<(u8, u8, (isize, isize))>,
    pre_steps: usize,
    idle: usize,
    last_known: usize,
    focus: Option<Focus>,
    door_focus: Option<(isize, isize)>,
    relocate: Option<(isize, isize)>,
    moved_balls: Vec<(isize, isize)>,
    moved_keys: Vec<(isize, isize)>,
    drop_pending: bool,
    drop_avoid: bool,
    pickup: Option<(u8, u8)>,
    saw_target: bool,
    steps: usize,
    // Stage milestones latched per episode (ObstructedMaze chain).
    found_key: bool,
    opened_door: bool,
    picked_target: bool,
    prev_locked_doors: Vec<(isize, isize)>,
    /// (success, steps, known cells, target seen, key found, door opened,
    /// target picked up) per finished episode.
    log: Vec<(bool, usize, usize, bool, bool, bool, bool)>,
}

impl MapPolicy {
    fn new(size: usize, trace: bool, rng: anax_env::Rng) -> Self {
        MapPolicy {
            mem: anax_env::spatial::SpatialMemory::new(size, size),
            rng,
            size,
            trace,
            rollouts: 60,
            depth: 20,
            frontier_gain: false,
            pending_start: None,
            started: false,
            matching: false,
            start_y: 0,
            reference: None,
            pre_steps: 0,
            idle: 0,
            last_known: 0,
            focus: None,
            door_focus: None,
            relocate: None,
            moved_balls: Vec::new(),
            moved_keys: Vec::new(),
            drop_pending: false,
            drop_avoid: false,
            pickup: None,
            saw_target: false,
            steps: 0,
            found_key: false,
            opened_door: false,
            picked_target: false,
            prev_locked_doors: Vec::new(),
            log: Vec::new(),
        }
    }

    /// Latch stage milestones from the current map + carried object. Called
    /// from `act` and from `record` on the terminal frame: a correct pickup
    /// ends the episode, so no later `act` would ever latch `picked_target`.
    fn latch_stages(&mut self, carried: Option<(u8, u8)>) {
        self.found_key |= stage_has_any_key(&self.mem);
        if stage_door_left_locked(&self.mem, &self.prev_locked_doors) {
            self.opened_door = true;
        }
        self.prev_locked_doors = stage_locked_doors(&self.mem);
        if stage_target_picked_up(self.pickup, carried) {
            self.picked_target = true;
        }
    }
}

impl anax_core::agent_loop::Policy<MiniGridEnv> for MapPolicy {
    fn begin(&mut self, _seed: u64) {
        use anax_env::spatial::SpatialMemory;
        self.mem = self
            .pending_start
            .take()
            .unwrap_or_else(|| SpatialMemory::new(self.size, self.size));
        self.started = false;
        self.matching = false;
        self.start_y = 0;
        self.reference = None;
        self.pre_steps = 0;
        self.idle = 0;
        self.last_known = 0;
        self.focus = None;
        self.door_focus = None;
        self.relocate = None;
        self.moved_balls.clear();
        self.moved_keys.clear();
        self.drop_pending = false;
        self.drop_avoid = false;
        self.pickup = None;
        self.saw_target = false;
        self.steps = 0;
        self.found_key = false;
        self.opened_door = false;
        self.picked_target = false;
        self.prev_locked_doors.clear();
    }

    fn act(&mut self, obs: &anax_env::Observation, _env: &MiniGridEnv) -> u8 {
        use anax_env::spatial::{
            MapCell, OBJ_BALL, OBJ_BOX, OBJ_DOOR, OBJ_EMPTY, OBJ_FLOOR, OBJ_GOAL, OBJ_KEY,
        };
        if !self.started {
            self.started = true;
            self.matching = obs.mission.contains("matching object");
            self.start_y = obs.pos.1 as isize;
            self.pickup = anax_env::options::mission_target(&obs.mission);
        }
        self.mem
            .observe(obs.direction, obs.pos, &obs.image, 7, 7, 3);
        if self.mem.known() == self.last_known {
            self.idle += 1;
        } else {
            self.idle = 0;
            self.last_known = self.mem.known();
        }
        // MiniGrid draws the carried object in the agent's own view cell:
        // the inventory is observed, not inferred from intended pickups.
        let carried = carried_from_view(&obs.image, 7, 7, 3);
        let carrying = carried.map(|(o, _)| o);
        let key_color = match carried {
            Some((OBJ_KEY, c)) => Some(c),
            _ => None,
        };
        // Stage milestones; locked-door snapshot must precede the refresh
        // inside, because `observe` overwrites cell state in place.
        self.latch_stages(carried);
        if self.matching && self.reference.is_none() {
            let mut best: Option<(u8, u8, (isize, isize), isize)> = None;
            for x in 0..self.mem.width() as isize {
                for y in 0..self.mem.height() as isize {
                    let c = self.mem.cell(x, y).unwrap();
                    if !matches!(c.obj, OBJ_KEY | OBJ_BALL) {
                        continue;
                    }
                    let d = (y - self.start_y).abs();
                    // The reference object sits one row from the start row;
                    // the split objects sit two rows away. Ignore the latter
                    // until the start room has been looked at.
                    if d != 1 {
                        continue;
                    }
                    if best.map(|(_, _, _, bd)| d < bd).unwrap_or(true) {
                        best = Some((c.obj, c.color, (x, y), d));
                    }
                }
            }
            self.reference = best.map(|(o, col, p, _)| (o, col, p));
        }
        let target = if self.mem.nearest_where(&|c| c.obj == OBJ_GOAL).is_some() {
            None
        } else {
            self.pickup
        };
        self.saw_target |= self
            .mem
            .nearest_where(&|c| match target {
                Some((o, col)) => c.obj == o && c.color == col,
                None => c.obj == OBJ_GOAL,
            })
            .is_some();
        let is_target = |c: MapCell| match target {
            Some((obj, color)) => c.obj == obj && c.color == color,
            None => c.obj == OBJ_GOAL,
        };
        let on_arrival = if target.is_some() { 3 } else { 2 };
        // Navigate to a cell next to a cell matching `pred`; on arrival
        // face it and act. Closed doors on the path are toggled by
        // next_action; only locked doors are ever targeted here.
        let go_adjacent = |mem: &anax_env::spatial::SpatialMemory,
                           pred: &dyn Fn(isize, isize, MapCell) -> bool,
                           on_arrival: u8|
         -> Option<u8> {
            let path = mem.path_to_adjacent_where(pred)?;
            Some(match path.first() {
                Some(&step) => mem.next_action(Some(step)),
                None => {
                    let (x, y) = mem.pos();
                    let target = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .map(|(dx, dy)| (x + dx, y + dy))
                        .find(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| pred(*nx, *ny, c)));
                    match target {
                        Some(t) => {
                            let (fx, fy) = anax_env::spatial::forward(mem.dir());
                            if (x + fx, y + fy) == t {
                                on_arrival
                            } else {
                                mem.next_action(Some(t))
                            }
                        }
                        None => 2,
                    }
                }
            })
        };
        if self.focus.map(|f| !f.alive(&self.mem)).unwrap_or(true) {
            self.focus = choose_focus(&self.mem, key_color, &self.moved_keys);
        }
        if self.relocate.is_none()
            && let Some(f) = self.focus
        {
            let blocked = f.obj == OBJ_DOOR
                || self
                    .mem
                    .path_to_adjacent_where(&|x, y, c| f.matches(x, y, c))
                    .is_none();
            if blocked {
                self.relocate = adjacent_ball(&self.mem, f.cell, &self.moved_balls);
            }
        }
        // What the chosen action would pick up, if it is a pickup.
        let mut want: Option<u8> = None;
        let mut why = "explore";
        let mut action = if self.matching && self.reference.is_none() && self.pre_steps < 150 {
            why = "memory-pre";
            self.pre_steps += 1;
            explore(&self.mem, &mut self.rng, self.frontier_gain)
        } else if self.matching {
            match self.reference {
                Some((o, col, rp)) => {
                    why = "match";
                    match go_adjacent(
                        &self.mem,
                        &|x, y, c| c.obj == o && c.color == col && (x, y) != rp,
                        2,
                    ) {
                        Some(a) => a,
                        None => explore(&self.mem, &mut self.rng, self.frontier_gain),
                    }
                }
                None => explore(&self.mem, &mut self.rng, self.frontier_gain),
            }
        } else if self.drop_pending {
            why = "drop";
            let spot = if carrying.is_none() {
                None
            } else if self.drop_avoid {
                drop_action_where(&self.mem, &|x, y, c| {
                    matches!(c.obj, OBJ_EMPTY | OBJ_FLOOR) && !adjacent_door(&self.mem, x, y)
                })
            } else {
                drop_action(&self.mem)
            };
            match spot {
                Some(4) => {
                    if carrying == Some(OBJ_KEY) {
                        let (fx, fy) = anax_env::spatial::forward(self.mem.dir());
                        if self.moved_keys.len() >= 16 {
                            self.moved_keys.remove(0);
                        }
                        self.moved_keys
                            .push((self.mem.pos().0 + fx, self.mem.pos().1 + fy));
                    }
                    self.drop_pending = false;
                    self.drop_avoid = false;
                    4
                }
                Some(a) => a,
                // Nothing to drop or nowhere to put it: stop trying and let
                // the policy move on (it was pressing forward forever).
                None => {
                    self.drop_pending = false;
                    self.drop_avoid = false;
                    explore(&self.mem, &mut self.rng, self.frontier_gain)
                }
            }
        } else if let Some(a) = go_adjacent(&self.mem, &|_, _, c| is_target(c), on_arrival) {
            why = "target";
            if a == 3 {
                want = target.map(|t| t.0);
            }
            a
        } else if self.relocate.is_some() {
            why = "relocate";
            if carrying.is_some() {
                self.drop_pending = true;
                drop_action(&self.mem).unwrap_or(2)
            } else {
                match go_adjacent(
                    &self.mem,
                    &|x, y, c| c.obj == OBJ_BALL && !self.moved_balls.contains(&(x, y)),
                    3,
                ) {
                    Some(a) => {
                        want = Some(OBJ_BALL);
                        a
                    }
                    None => {
                        self.relocate = None;
                        explore(&self.mem, &mut self.rng, self.frontier_gain)
                    }
                }
            }
        } else {
            match self.focus {
                Some(f) => {
                    why = "focus";
                    match go_adjacent(&self.mem, &|x, y, c| f.matches(x, y, c), f.on_arrival) {
                        Some(a) => {
                            if a == f.on_arrival {
                                self.focus = None;
                                if f.obj == OBJ_KEY {
                                    // Let the pickup go through the carry check:
                                    // pressing pickup while carrying another
                                    // object fails silently and loops forever.
                                    want = Some(OBJ_KEY);
                                }
                            }
                            a
                        }
                        None => {
                            // The subgoal is not reachable: expand the
                            // reachable component instead of wandering.
                            // Toggling a box can reveal a key; relocating a
                            // ball can reopen a passage. Locked doors are the
                            // only real boundary and need their key.
                            self.focus = None;
                            match go_adjacent(&self.mem, &|_, _, c| c.obj == OBJ_BOX, 5) {
                                Some(a) => a,
                                None => {
                                    match go_adjacent(&self.mem, &|_, _, c| c.obj == OBJ_BALL, 3) {
                                        Some(a) => {
                                            want = Some(OBJ_BALL);
                                            a
                                        }
                                        None => {
                                            explore(&self.mem, &mut self.rng, self.frontier_gain)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                None => match door_explore(&self.mem, &mut self.rng, &mut self.door_focus) {
                    Some(a) => {
                        why = "door-explore";
                        a
                    }
                    None => explore(&self.mem, &mut self.rng, self.frontier_gain),
                },
            }
        };
        if want.is_some() && action == 3 {
            if carrying.is_some() {
                self.drop_pending = true;
                action = drop_action(&self.mem).unwrap_or(action);
            } else if want == Some(OBJ_BALL) {
                if let Some(p) = self.relocate {
                    if self.moved_balls.len() >= 16 {
                        self.moved_balls.remove(0);
                    }
                    self.moved_balls.push(p);
                }
                self.relocate = None;
                self.drop_pending = true;
                self.drop_avoid = true;
            }
        }
        // Stuck with nothing new learned: let the Monte Carlo approximation
        // choose instead of a random action. `--rollouts 0` turns it off.
        if stage_mcts_active(self.rollouts, self.idle) {
            self.idle = 0;
            if let Some(a) = self.mem.mcts_action(
                &|_, _, c| is_target(c),
                key_color,
                &mut self.rng,
                self.rollouts,
                self.depth,
            ) {
                action = a;
                why = "mcts";
            }
        }
        if self.trace {
            let tgt_step = self
                .mem
                .path_to_adjacent_where(&|_, _, c| is_target(c))
                .and_then(|p| p.first().copied());
            let frontier = self.mem.path_to_frontier().and_then(|p| p.first().copied());
            let (fx, fy) = anax_env::spatial::forward(self.mem.dir());
            let front = self.mem.cell(self.mem.pos().0 + fx, self.mem.pos().1 + fy);
            eprintln!(
                "step={} idle={} pos={:?} dir={} target={target:?} key={key_color:?} carry={carrying:?} drop={} reloc={:?} tgt_step={tgt_step:?} frontier={frontier:?} focus={:?} front={front:?} want={want:?} why={why} action={action}",
                self.steps,
                self.idle,
                self.mem.pos(),
                self.mem.dir(),
                self.drop_pending,
                self.relocate,
                self.focus,
            );
        }
        action
    }

    fn record(&mut self, obs: &anax_env::Observation, action: u8, reward: f32, done: bool) {
        use anax_env::spatial::{OBJ_BALL, SpatialMemory};
        let _ = SpatialMemory::new(0, 0);
        self.steps += 1;
        if action == 2 {
            // Same check as before the loop refactor: the map's front cell at
            // the pre-step position. A ball there cannot be entered.
            let (fx, fy) = anax_env::spatial::forward(obs.direction);
            let front = (self.mem.pos().0 + fx, self.mem.pos().1 + fy);
            if self
                .mem
                .cell(front.0, front.1)
                .is_some_and(|c| c.obj == OBJ_BALL)
                && !self.moved_balls.contains(&front)
            {
                self.relocate = Some(front);
            }
        }
        if done {
            // The terminal frame is part of the episode: remember it too.
            self.mem
                .observe(obs.direction, obs.pos, &obs.image, 7, 7, 3);
            self.latch_stages(carried_from_view(&obs.image, 7, 7, 3));
            self.log.push((
                reward > 0.0,
                self.steps,
                self.mem.known(),
                self.saw_target,
                self.found_key,
                self.opened_door,
                self.picked_target,
            ));
        }
    }
}

/// Frontier-directed exploration: follow the path to the edge of the known
/// map, or step into a random unknown neighbour when already at the edge.
/// With `frontier_gain`, the target is the reachable frontier with the most
/// unseen neighbours instead of the nearest one.
fn explore(
    mem: &anax_env::spatial::SpatialMemory,
    rng: &mut anax_env::Rng,
    frontier_gain: bool,
) -> u8 {
    use anax_env::spatial::OBJ_UNSEEN;
    let path = if frontier_gain {
        mem.path_to_frontier_gain()
    } else {
        mem.path_to_frontier()
    };
    match path {
        Some(path) => match path.first() {
            Some(&step) => mem.next_action(Some(step)),
            None => {
                let (x, y) = mem.pos();
                let unknown: Vec<(isize, isize)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .filter(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| c.obj == OBJ_UNSEEN))
                    .collect();
                if unknown.is_empty() {
                    rng.below(7) as u8
                } else {
                    mem.next_action(Some(unknown[rng.below(unknown.len())]))
                }
            }
        },
        None => rng.below(7) as u8,
    }
}

/// Stage milestone: any key cell remembered in the map.
fn stage_has_any_key(mem: &anax_env::spatial::SpatialMemory) -> bool {
    use anax_env::spatial::OBJ_KEY;
    mem.nearest_where(&|c| c.obj == OBJ_KEY).is_some()
}

/// Every locked-door cell (state 2) currently remembered.
fn stage_locked_doors(mem: &anax_env::spatial::SpatialMemory) -> Vec<(isize, isize)> {
    use anax_env::spatial::OBJ_DOOR;
    let mut cells = Vec::new();
    for x in 0..mem.width() as isize {
        for y in 0..mem.height() as isize {
            if mem
                .cell(x, y)
                .is_some_and(|c| c.obj == OBJ_DOOR && c.state == 2)
            {
                cells.push((x, y));
            }
        }
    }
    cells
}

/// Stage milestone: a previously locked door no longer has state 2.
fn stage_door_left_locked(
    mem: &anax_env::spatial::SpatialMemory,
    prev_locked: &[(isize, isize)],
) -> bool {
    use anax_env::spatial::OBJ_DOOR;
    prev_locked.iter().any(|&(x, y)| {
        mem.cell(x, y)
            .is_some_and(|c| c.obj == OBJ_DOOR && c.state != 2)
    })
}

/// Stage milestone: the carried object is exactly the mission target.
fn stage_target_picked_up(pickup: Option<(u8, u8)>, carried: Option<(u8, u8)>) -> bool {
    pickup.is_some() && pickup == carried
}

/// Monte Carlo gate: `--rollouts 0` is the heuristic-only arm. Without the
/// rollouts check, `mcts_action` would still run one rollout per action.
fn stage_mcts_active(rollouts: usize, idle: usize) -> bool {
    rollouts > 0 && idle > 20
}

/// The object the agent carries, read from its own cell in the view. Empty and
/// unseen both mean nothing (MiniGrid draws the agent's cell as empty then).
fn carried_from_view(image: &[u8], vw: usize, vh: usize, channels: usize) -> Option<(u8, u8)> {
    let i = ((vw / 2) * vh + (vh - 1)) * channels;
    match image.get(i).copied().unwrap_or(0) {
        0 | 1 => None,
        obj => Some((obj, image.get(i + 1).copied().unwrap_or(0))),
    }
}

/// A ball cell adjacent to `cell`, if any: it can block passage there.
fn adjacent_ball(
    mem: &anax_env::spatial::SpatialMemory,
    cell: (isize, isize),
    moved: &[(isize, isize)],
) -> Option<(isize, isize)> {
    use anax_env::spatial::OBJ_BALL;
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .map(|(dx, dy)| (cell.0 + dx, cell.1 + dy))
        .find(|(x, y)| {
            mem.cell(*x, *y).is_some_and(|c| c.obj == OBJ_BALL) && !moved.contains(&(*x, *y))
        })
}

/// Prefer unexplored space behind a known unlocked door over a plain
/// frontier: in a rooms maze the nearest frontier is often inside the current
/// room, and crossing a door is what discovers a new room.
fn door_explore(
    mem: &anax_env::spatial::SpatialMemory,
    rng: &mut anax_env::Rng,
    focus: &mut Option<(isize, isize)>,
) -> Option<u8> {
    use anax_env::spatial::{OBJ_DOOR, OBJ_UNSEEN};
    // One door at a time: keep it until it is open, unreachable, or crossed.
    if !focus.is_some_and(|p| {
        mem.cell(p.0, p.1)
            .is_some_and(|c| c.obj == OBJ_DOOR && c.state <= 1)
    }) {
        *focus = None;
    }
    if focus.is_none() {
        *focus = mem
            .path_to_where(&|x, y, c| {
                c.obj == OBJ_DOOR
                    && c.state <= 1
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                        mem.cell(x + dx, y + dy)
                            .is_some_and(|n| n.obj == OBJ_UNSEEN)
                    })
            })
            .and_then(|p| p.last().copied());
    }
    let door = (*focus)?;
    match mem.path_to_where(&|x, y, _| (x, y) == door) {
        Some(path) => match path.first() {
            Some(&step) => Some(mem.next_action(Some(step))),
            None => {
                // Standing on the door: enter the unexplored side, then let
                // the next door be chosen.
                *focus = None;
                let (x, y) = mem.pos();
                let unknown: Vec<(isize, isize)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .filter(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| c.obj == OBJ_UNSEEN))
                    .collect();
                if unknown.is_empty() {
                    Some(rng.below(7) as u8)
                } else {
                    Some(mem.next_action(Some(unknown[rng.below(unknown.len())])))
                }
            }
        },
        None => {
            *focus = None;
            Some(rng.below(7) as u8)
        }
    }
}

/// Face a neighbour accepted by `ok` and drop the carried object there (4).
/// None when no neighbour is acceptable: the caller must not keep retrying.
fn drop_action_where(
    mem: &anax_env::spatial::SpatialMemory,
    ok: &dyn Fn(isize, isize, anax_env::spatial::MapCell) -> bool,
) -> Option<u8> {
    let (x, y) = mem.pos();
    let t = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .map(|(dx, dy)| (x + dx, y + dy))
        .find(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| ok(*nx, *ny, c)))?;
    let (fx, fy) = anax_env::spatial::forward(mem.dir());
    Some(if (x + fx, y + fy) == t {
        4
    } else {
        mem.next_action(Some(t))
    })
}

/// Face an empty neighbour and drop the carried object there (action 4).
fn drop_action(mem: &anax_env::spatial::SpatialMemory) -> Option<u8> {
    use anax_env::spatial::{OBJ_EMPTY, OBJ_FLOOR};
    drop_action_where(mem, &|_, _, c| matches!(c.obj, OBJ_EMPTY | OBJ_FLOOR))
}

/// A committed subgoal: keep navigating to one cell until it is reached or
/// no longer matches the map.
#[derive(Debug, Clone, Copy)]
struct Focus {
    obj: u8,
    color: u8,
    cell: (isize, isize),
    on_arrival: u8,
}

impl Focus {
    fn alive(self, mem: &anax_env::spatial::SpatialMemory) -> bool {
        use anax_env::spatial::OBJ_DOOR;
        mem.cell(self.cell.0, self.cell.1).is_some_and(|c| {
            c.obj == self.obj
                && (self.obj != OBJ_DOOR || c.state == 2)
                && (self.color == u8::MAX || c.color == self.color)
        })
    }

    fn matches(self, x: isize, y: isize, c: anax_env::spatial::MapCell) -> bool {
        (x, y) == self.cell && c.obj == self.obj && (self.color == u8::MAX || c.color == self.color)
    }
}

/// Next committed subgoal: the locked-door chain. Open the door when its key
/// is carried, else fetch that key, else open a box that may hide it.
fn choose_focus(
    mem: &anax_env::spatial::SpatialMemory,
    key_color: Option<u8>,
    moved_keys: &[(isize, isize)],
) -> Option<Focus> {
    use anax_env::spatial::{OBJ_BOX, OBJ_DOOR, OBJ_KEY};
    let color = locked_door(mem, key_color)?;
    if key_color == Some(color) {
        let cell = mem.nearest_where(&|c| c.obj == OBJ_DOOR && c.state == 2 && c.color == color)?;
        return Some(Focus {
            obj: OBJ_DOOR,
            color,
            cell,
            on_arrival: 5,
        });
    }
    if let Some(cell) = mem.nearest_where_xy(&|x, y, c| {
        c.obj == OBJ_KEY && c.color == color && !moved_keys.contains(&(x, y))
    }) {
        return Some(Focus {
            obj: OBJ_KEY,
            color,
            cell,
            on_arrival: 3,
        });
    }
    let cell = mem.nearest_where(&|c| c.obj == OBJ_BOX)?;
    Some(Focus {
        obj: OBJ_BOX,
        color: u8::MAX,
        cell,
        on_arrival: 5,
    })
}

/// Color of the locked door to pursue. A carried key wins; otherwise the
/// nearest door whose key is remembered; otherwise the nearest locked door.
/// Picking per step by raw distance flips between two doors and oscillates.
fn locked_door(mem: &anax_env::spatial::SpatialMemory, key_color: Option<u8>) -> Option<u8> {
    use anax_env::spatial::{OBJ_DOOR, OBJ_KEY};
    if let Some(k) = key_color
        && mem
            .nearest_where(&|c| c.obj == OBJ_DOOR && c.state == 2 && c.color == k)
            .is_some()
    {
        return Some(k);
    }
    let mut best: Option<(u8, isize)> = None;
    for x in 0..mem.width() as isize {
        for y in 0..mem.height() as isize {
            let c = mem.cell(x, y).unwrap();
            if c.obj != OBJ_DOOR || c.state != 2 {
                continue;
            }
            let has_key = mem
                .nearest_where(&|k| k.obj == OBJ_KEY && k.color == c.color)
                .is_some();
            let d =
                (x - mem.pos().0).abs() + (y - mem.pos().1).abs() + if has_key { 0 } else { 1000 };
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((c.color, d));
            }
        }
    }
    best.map(|(color, _)| color)
}

/// True when a door is one of the four neighbours of (x, y).
fn adjacent_door(mem: &anax_env::spatial::SpatialMemory, x: isize, y: isize) -> bool {
    use anax_env::spatial::OBJ_DOOR;
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .any(|(dx, dy)| mem.cell(x + dx, y + dy).is_some_and(|c| c.obj == OBJ_DOOR))
}

/// ASCII dump of the remembered map, cropped to the known region.
fn map_text(mem: &anax_env::spatial::SpatialMemory) -> String {
    use anax_env::spatial::{
        OBJ_BALL, OBJ_BOX, OBJ_DOOR, OBJ_EMPTY, OBJ_FLOOR, OBJ_GOAL, OBJ_KEY, OBJ_LAVA, OBJ_UNSEEN,
        OBJ_WALL,
    };
    let (mut min, mut max) = ((isize::MAX, isize::MAX), (isize::MIN, isize::MIN));
    for x in 0..mem.width() as isize {
        for y in 0..mem.height() as isize {
            if mem.cell(x, y).unwrap().obj != OBJ_UNSEEN {
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
        }
    }
    if min.0 > max.0 {
        return String::new();
    }
    let mut rows = Vec::new();
    for y in min.1..=max.1 {
        let row: String = (min.0..=max.0)
            .map(|x| {
                if (x, y) == mem.pos() {
                    return '@';
                }
                match mem.cell(x, y).unwrap().obj {
                    OBJ_UNSEEN => ' ',
                    OBJ_WALL => '#',
                    OBJ_DOOR => {
                        if mem.cell(x, y).unwrap().state == 0 {
                            'd'
                        } else {
                            'D'
                        }
                    }
                    OBJ_KEY => 'K',
                    OBJ_BOX => 'B',
                    OBJ_BALL => 'o',
                    OBJ_GOAL => 'G',
                    OBJ_LAVA => 'L',
                    OBJ_EMPTY | OBJ_FLOOR => '.',
                    _ => '?',
                }
            })
            .collect();
        rows.push(row);
    }
    rows.join("\n")
}

fn render_map(mem: &anax_env::spatial::SpatialMemory) {
    let text = map_text(mem);
    if !text.is_empty() {
        println!("{text}");
    }
}

/// Latest minigrid/map facet in a compartment, decoded.
fn load_map(image: &std::path::Path, compartment: &str) -> anax_env::spatial::SpatialMemory {
    use anax_core::image::MindImage;
    use anax_env::spatial::SpatialMemory;
    let img = MindImage::load(image).unwrap_or_else(|e| {
        eprintln!("load {}: {e}", image.display());
        std::process::exit(1)
    });
    let facet = img.compartments.get(compartment).and_then(|fs| {
        fs.iter()
            .filter(|f| f.name == "minigrid/map")
            .max_by_key(|f| f.id)
    });
    let facet = match facet {
        Some(f) => f,
        None => {
            eprintln!("no minigrid/map facet in compartment {compartment}");
            std::process::exit(1)
        }
    };
    SpatialMemory::decode(&facet.content).unwrap_or_else(|e| {
        eprintln!("decode map: {e}");
        std::process::exit(1)
    })
}

/// One comparable line for save/load equality checks.
fn map_signature(mem: &anax_env::spatial::SpatialMemory) -> String {
    use anax_env::spatial::OBJ_GOAL;
    format!(
        "map known_cells={} views={} dropped={} pos=({},{}) dir={} goal_path={:?} descriptor={:02x?}",
        mem.known(),
        mem.views(),
        mem.dropped(),
        mem.pos().0,
        mem.pos().1,
        mem.dir(),
        mem.path_to_object(OBJ_GOAL),
        mem.descriptor(mem.dir())
    )
}

/// Spatial compartment round trip: run one map episode, store the map as a
/// Mind Image facet, then reload it and print the same signature. The load
/// side needs no environment: the map alone is enough to plan again.
pub(crate) fn map_image_cmd(args: &[String]) {
    use anax_core::image::{Facet, FacetKind, MindImage};
    use anax_env::{MiniGrid, Rng};
    use std::path::Path;

    let image = match flag(args, "--image") {
        Some(p) => Path::new(p).to_path_buf(),
        None => {
            eprintln!(
                "usage: map-image save|load --image PATH [--compartment C] [--env-id ID] [--seed N] [--map-size N] [--max-steps N]"
            );
            std::process::exit(2);
        }
    };
    let compartment = flag(args, "--compartment").unwrap_or("spatial");
    match args.first().map(String::as_str) {
        Some("save") => {
            let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
            let seed: u64 = flag(args, "--seed")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0xC0FFEE);
            let size: usize = flag(args, "--map-size")
                .and_then(|v| v.parse().ok())
                .unwrap_or(32);
            let max_steps: usize = flag(args, "--max-steps")
                .and_then(|v| v.parse().ok())
                .unwrap_or(300);
            let mut env = MiniGridEnv(MiniGrid::launch(env_id).unwrap_or_else(|e| {
                eprintln!("launch {env_id}: {e}");
                std::process::exit(1)
            }));
            let mut policy = MapPolicy::new(size, false, Rng::new(seed));
            let outcome = anax_core::agent_loop::run(&mut env, &mut policy, 1, max_steps, seed);
            env.0.close().ok();
            let (success, steps) = (outcome[0].success, outcome[0].steps);
            let mem = &policy.mem;
            let mut img = if image.exists() {
                MindImage::load(&image).unwrap_or_else(|e| {
                    eprintln!("load {}: {e}", image.display());
                    std::process::exit(1)
                })
            } else {
                MindImage::new("compact-mosaic", 1)
            };
            let id = img.ledger.len() as u64 + 1;
            img.add_facet(
                compartment,
                Facet {
                    id,
                    kind: FacetKind::Belief,
                    name: "minigrid/map".into(),
                    content: mem.encode(),
                    verified: false,
                },
            );
            img.append_ledger(
                "spatial.save",
                format!(
                    "env={env_id} seed={seed} success={success} steps={steps} {}",
                    map_signature(mem)
                ),
            );
            img.save_atomic(&image).unwrap_or_else(|e| {
                eprintln!("save {}: {e}", image.display());
                std::process::exit(1)
            });
            println!(
                "saved minigrid/map to {} compartment={compartment}",
                image.display()
            );
            println!("{}", map_signature(mem));
        }
        Some("load") => {
            let mem = load_map(&image, compartment);
            println!(
                "loaded minigrid/map from {} compartment={compartment}",
                image.display()
            );
            println!("{}", map_signature(&mem));
        }
        Some("resume") => {
            // Load the persisted map, then keep acting from it in a fresh
            // process: the Mind Image is the agent's memory across restarts.
            let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
            let seed: u64 = flag(args, "--seed")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0xC0FFEE);
            let size: usize = flag(args, "--map-size")
                .and_then(|v| v.parse().ok())
                .unwrap_or(32);
            let max_steps: usize = flag(args, "--max-steps")
                .and_then(|v| v.parse().ok())
                .unwrap_or(300);
            let start = load_map(&image, compartment);
            let known_before = start.known();
            let mut env = MiniGridEnv(MiniGrid::launch(env_id).unwrap_or_else(|e| {
                eprintln!("launch {env_id}: {e}");
                std::process::exit(1)
            }));
            let mut policy = MapPolicy::new(size, false, Rng::new(seed));
            policy.pending_start = Some(start);
            let outcome = anax_core::agent_loop::run(&mut env, &mut policy, 1, max_steps, seed);
            env.0.close().ok();
            println!(
                "resumed known_before={known_before} success={} steps={} known_after={}",
                outcome[0].success,
                outcome[0].steps,
                policy.mem.known()
            );
        }
        _ => {
            eprintln!(
                "usage: map-image save|load --image PATH [--compartment C] [--env-id ID] [--seed N] [--map-size N] [--max-steps N]"
            );
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anax_env::Rng;
    use anax_env::spatial::{OBJ_BALL, OBJ_DOOR, OBJ_EMPTY, OBJ_GOAL, OBJ_KEY, SpatialMemory};

    /// A 7x7 view with every cell visible and empty.
    fn open_view() -> Vec<u8> {
        let mut img = vec![0u8; 7 * 7 * 3];
        for i in 0..49 {
            img[i * 3] = OBJ_EMPTY;
        }
        img
    }

    fn put(img: &mut [u8], x: usize, y: usize, obj: u8, color: u8, state: u8) {
        let i = (x * 7 + y) * 3;
        img[i] = obj;
        img[i + 1] = color;
        img[i + 2] = state;
    }

    fn observed() -> SpatialMemory {
        let mut mem = SpatialMemory::new(16, 16);
        mem.observe(0, (5, 5), &open_view(), 7, 7, 3);
        mem
    }

    #[test]
    fn explore_returns_a_primitive_action() {
        let mut rng = Rng::new(1);
        let mem = observed();
        assert!(explore(&mem, &mut rng, false) <= 6);
        assert!(explore(&mem, &mut rng, true) <= 6);
        // nothing known yet: still a legal action
        let blank = SpatialMemory::new(8, 8);
        assert!(explore(&blank, &mut rng, false) <= 6);
    }

    #[test]
    fn carried_object_is_read_from_the_agent_cell() {
        let mut view = open_view();
        let agent = ((7 / 2) * 7 + (7 - 1)) * 3;
        view[agent] = OBJ_KEY;
        view[agent + 1] = 2;
        assert_eq!(carried_from_view(&view, 7, 7, 3), Some((OBJ_KEY, 2)));
        assert_eq!(carried_from_view(&open_view(), 7, 7, 3), None);
    }

    #[test]
    fn focus_fetches_the_key_then_opens_the_door() {
        let mut mem = SpatialMemory::new(16, 16);
        let mut view = open_view();
        put(&mut view, 2, 2, OBJ_DOOR, 1, 2); // locked, color 1
        put(&mut view, 4, 4, OBJ_KEY, 1, 0); // its key
        mem.observe(0, (5, 5), &view, 7, 7, 3);

        assert_eq!(locked_door(&mem, None), Some(1));
        let focus = choose_focus(&mem, None, &[]).expect("key focus");
        assert_eq!(focus.obj, OBJ_KEY);
        let focus = choose_focus(&mem, Some(1), &[]).expect("door focus");
        assert_eq!(focus.obj, OBJ_DOOR);
    }

    #[test]
    fn drop_action_needs_a_known_empty_neighbour() {
        assert!(drop_action(&observed()).is_some());
        // a fresh map knows no passable neighbour
        assert_eq!(drop_action(&SpatialMemory::new(4, 4)), None);
    }

    #[test]
    fn adjacent_door_reads_the_map() {
        let mut mem = SpatialMemory::new(16, 16);
        let mut view = open_view();
        put(&mut view, 3, 5, OBJ_DOOR, 0, 0);
        mem.observe(0, (5, 5), &view, 7, 7, 3);
        let door = mem
            .nearest_where(&|c| c.obj == OBJ_DOOR)
            .expect("door remembered");
        assert!(adjacent_door(&mem, door.0 + 1, door.1));
        assert!(!adjacent_door(&mem, door.0 + 5, door.1));
    }

    #[test]
    fn map_text_marks_agent_and_goal() {
        let mut mem = SpatialMemory::new(16, 16);
        let mut view = open_view();
        put(&mut view, 5, 4, OBJ_GOAL, 0, 0);
        mem.observe(0, (5, 5), &view, 7, 7, 3);
        let text = map_text(&mem);
        assert!(text.contains('@'), "{text}");
        assert!(text.contains('G'), "{text}");
    }

    #[test]
    fn map_signature_survives_encode_decode() {
        let mem = observed();
        let signature = map_signature(&mem);
        assert!(signature.contains("known_cells="));
        let reloaded = SpatialMemory::decode(&mem.encode()).unwrap();
        assert_eq!(map_signature(&reloaded), signature);
    }

    #[test]
    fn stage_has_any_key_sees_remembered_key_only() {
        let mut mem = SpatialMemory::new(16, 16);
        let mut view = open_view();
        put(&mut view, 4, 4, OBJ_KEY, 1, 0);
        mem.observe(0, (5, 5), &view, 7, 7, 3);
        assert!(stage_has_any_key(&mem));
        assert!(!stage_has_any_key(&observed()));
    }

    #[test]
    fn stage_locked_door_transition_detects_unlock() {
        let mut mem = SpatialMemory::new(16, 16);
        let mut locked = open_view();
        put(&mut locked, 2, 2, OBJ_DOOR, 1, 2);
        mem.observe(0, (5, 5), &locked, 7, 7, 3);
        let prev = stage_locked_doors(&mem);
        assert_eq!(prev.len(), 1);
        assert!(!stage_door_left_locked(&mem, &prev));

        let mut open = open_view();
        put(&mut open, 2, 2, OBJ_DOOR, 1, 1);
        mem.observe(0, (5, 5), &open, 7, 7, 3);
        assert!(stage_door_left_locked(&mem, &prev));
        assert!(stage_locked_doors(&mem).is_empty());
    }

    #[test]
    fn stage_target_picked_up_requires_exact_carried_match() {
        // ObstructedMaze mission: "pick up the blue ball" -> (OBJ_BALL, 2).
        assert!(stage_target_picked_up(
            Some((OBJ_BALL, 2)),
            Some((OBJ_BALL, 2))
        ));
        assert!(!stage_target_picked_up(
            Some((OBJ_BALL, 2)),
            Some((OBJ_KEY, 2))
        ));
        assert!(!stage_target_picked_up(
            Some((OBJ_BALL, 2)),
            Some((OBJ_BALL, 0))
        ));
        assert!(!stage_target_picked_up(Some((OBJ_BALL, 2)), None));
        assert!(!stage_target_picked_up(None, Some((OBJ_BALL, 2))));
    }

    #[test]
    fn stage_latch_records_pickup_from_terminal_frame() {
        // Correct pickup ends the episode: `record` sees the carried target
        // before any further `act`, so latching must happen there too.
        let mut policy = MapPolicy::new(16, false, Rng::new(1));
        policy.pickup = Some((OBJ_BALL, 2));
        policy.latch_stages(Some((OBJ_BALL, 2)));
        assert!(policy.picked_target);
        assert!(!policy.found_key);
    }

    #[test]
    fn stage_zero_rollouts_disables_monte_carlo_gate() {
        assert!(!stage_mcts_active(0, 100));
        assert!(!stage_mcts_active(60, 20));
        assert!(stage_mcts_active(60, 21));
    }
}
