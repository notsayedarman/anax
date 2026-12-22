//! 2D spatial memory over grid views (M11): an allocentric map built from
//! egocentric MiniGrid views plus the agent pose.
//!
//! The map remembers objects after they leave the view and plans on what it
//! remembers (BFS to a goal or to the nearest unexplored frontier). It is the
//! memory counterpart of the view descriptors in `world_model`: those see one
//! frame, this one sees the episode.
//!
//! View geometry follows MiniGrid exactly: the view is the world sliced around
//! the agent, then rotated left `direction + 1` times, so the agent sits at
//! `(width / 2, height - 1)` and faces "up" in it. `view_offset` is that
//! transform inverted; tests pin it for every direction.

/// MiniGrid object ids used here.
pub const OBJ_UNSEEN: u8 = 0;
pub const OBJ_EMPTY: u8 = 1;
pub const OBJ_WALL: u8 = 2;
pub const OBJ_FLOOR: u8 = 3;
pub const OBJ_DOOR: u8 = 4;
pub const OBJ_KEY: u8 = 5;
pub const OBJ_BALL: u8 = 6;
pub const OBJ_BOX: u8 = 7;
pub const OBJ_GOAL: u8 = 8;
pub const OBJ_LAVA: u8 = 9;

/// One remembered grid cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MapCell {
    pub obj: u8,
    pub color: u8,
    pub state: u8,
    pub seen: u32,
}

/// Bounded, dense allocentric map. One record per cell; unknown cells keep
/// `obj == 0`. Bounded by construction: the grid is fixed at `new`, and both
/// dimensions are capped at [`MAX_DIM`] so a bad flag or a crafted image cannot
/// request an unbounded allocation.
#[derive(Debug, Clone)]
pub struct SpatialMemory {
    width: usize,
    height: usize,
    cells: Vec<MapCell>,
    pos: (isize, isize),
    dir: u8,
    views: u64,
    dropped: u64,
}

impl SpatialMemory {
    /// Hard bound on each map dimension (1 MiB cells at 1024 x 1024).
    pub const MAX_DIM: usize = 1024;

    pub fn new(width: usize, height: usize) -> Self {
        let width = width.clamp(1, Self::MAX_DIM);
        let height = height.clamp(1, Self::MAX_DIM);
        SpatialMemory {
            width,
            height,
            cells: vec![MapCell::default(); width * height],
            pos: (0, 0),
            dir: 0,
            views: 0,
            dropped: 0,
        }
    }

    /// Forget everything for a new episode, including pose and direction.
    pub fn clear(&mut self) {
        self.cells.fill(MapCell::default());
        self.pos = (0, 0);
        self.dir = 0;
        self.views = 0;
        self.dropped = 0;
    }

    pub fn views(&self) -> u64 {
        self.views
    }

    /// Cells seen outside the map bounds and therefore not stored.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn pos(&self) -> (isize, isize) {
        self.pos
    }

    pub fn dir(&self) -> u8 {
        self.dir
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Integrate one egocentric view observed at `pos` facing `direction`.
    /// `image` uses MiniGrid's flattened `[x][y][channel]` layout. Unseen cells
    /// (object 0) are skipped, and the agent's own cell is skipped because
    /// MiniGrid always draws it as empty.
    pub fn observe(
        &mut self,
        direction: u8,
        pos: (u8, u8),
        image: &[u8],
        vw: usize,
        vh: usize,
        channels: usize,
    ) {
        debug_assert_eq!(vw, vh, "MiniGrid views are square");
        self.dir = direction;
        self.pos = (pos.0 as isize, pos.1 as isize);
        self.views += 1;
        for vy in 0..vh {
            for vx in 0..vw {
                let i = (vx * vh + vy) * channels;
                let obj = image.get(i).copied().unwrap_or(0);
                if obj == OBJ_UNSEEN {
                    continue;
                }
                let (ox, oy) = view_offset(direction, vx, vy, vw);
                if ox == 0 && oy == 0 {
                    continue; // the agent's own cell: always drawn empty
                }
                let (gx, gy) = (self.pos.0 + ox, self.pos.1 + oy);
                if gx < 0 || gy < 0 || gx >= self.width as isize || gy >= self.height as isize {
                    self.dropped += 1;
                    continue;
                }
                let cell = &mut self.cells[gx as usize * self.height + gy as usize];
                cell.obj = obj;
                cell.color = image.get(i + 1).copied().unwrap_or(0);
                cell.state = image.get(i + 2).copied().unwrap_or(0);
                cell.seen = cell.seen.saturating_add(1);
            }
        }
    }

    pub fn cell(&self, x: isize, y: isize) -> Option<MapCell> {
        if x < 0 || y < 0 || x >= self.width as isize || y >= self.height as isize {
            return None;
        }
        Some(self.cells[x as usize * self.height + y as usize])
    }

    /// Cells ever observed.
    pub fn known(&self) -> usize {
        self.cells.iter().filter(|c| c.obj != OBJ_UNSEEN).count()
    }

    /// Can the agent stand here, as far as the map knows? Closed doors are
    /// passable because the policy toggles them; locked doors and lava are not
    /// (stepping on lava ends the episode with no reward).
    pub fn passable(&self, x: isize, y: isize) -> bool {
        match self.cell(x, y) {
            Some(c) => match c.obj {
                OBJ_EMPTY | OBJ_FLOOR | OBJ_GOAL => true,
                OBJ_DOOR => c.state <= 1,
                _ => false,
            },
            None => false,
        }
    }

    /// Shortest known path from the agent to the nearest passable cell holding
    /// `obj` (for example the goal). Empty when the agent already stands there.
    pub fn path_to_object(&self, obj: u8) -> Option<Vec<(isize, isize)>> {
        self.bfs(&|x, y| self.cell(x, y).is_some_and(|c| c.obj == obj))
    }

    /// Shortest known path to the nearest passable cell adjacent to `obj`
    /// (for objects the agent cannot stand on, such as a key).
    pub fn path_to_adjacent(&self, obj: u8) -> Option<Vec<(isize, isize)>> {
        self.path_to_adjacent_where(&|_, _, c| c.obj == obj)
    }

    /// Shortest known path to the nearest passable cell adjacent to a cell
    /// matching `pred` (predicate sees the cell and its coordinates).
    pub fn path_to_adjacent_where(
        &self,
        pred: &dyn Fn(isize, isize, MapCell) -> bool,
    ) -> Option<Vec<(isize, isize)>> {
        self.bfs(&|x, y| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                self.cell(x + dx, y + dy)
                    .is_some_and(|c| pred(x + dx, y + dy, c))
            })
        })
    }

    /// Nearest known cell matching `pred`, by Manhattan distance.
    pub fn nearest_where(&self, pred: &dyn Fn(MapCell) -> bool) -> Option<(isize, isize)> {
        self.nearest_where_xy(&|_, _, c| pred(c))
    }

    /// Nearest known cell matching `pred`, which also sees the coordinates.
    pub fn nearest_where_xy(
        &self,
        pred: &dyn Fn(isize, isize, MapCell) -> bool,
    ) -> Option<(isize, isize)> {
        let mut best: Option<((isize, isize), isize)> = None;
        for x in 0..self.width as isize {
            for y in 0..self.height as isize {
                let c = self.cells[x as usize * self.height + y as usize];
                if !pred(x, y, c) {
                    continue;
                }
                let d = (x - self.pos.0).abs() + (y - self.pos.1).abs();
                if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some(((x, y), d));
                }
            }
        }
        best.map(|(p, _)| p)
    }

    /// Flat Monte Carlo action choice over the remembered map. Each primitive
    /// action is followed by random rollouts in an optimistic determinization:
    /// unknown cells are free and reveal information, locked doors open with a
    /// matching carried key, balls are pushed and boxes revealed. The score is
    /// target progress plus expected information gain.
    pub fn mcts_action(
        &self,
        target: &dyn Fn(isize, isize, MapCell) -> bool,
        carried: Option<u8>,
        rng: &mut crate::Rng,
        rollouts: usize,
        depth: usize,
    ) -> Option<u8> {
        use std::collections::BTreeSet;
        let mut locks: Vec<(isize, isize, u8)> = Vec::new();
        let mut boxes: Vec<(isize, isize)> = Vec::new();
        let mut targets: Vec<(isize, isize)> = Vec::new();
        for x in 0..self.width as isize {
            for y in 0..self.height as isize {
                let c = self.cells[x as usize * self.height + y as usize];
                match c.obj {
                    OBJ_DOOR if c.state == 2 && locks.len() < 64 => locks.push((x, y, c.color)),
                    OBJ_BOX if boxes.len() < 64 => boxes.push((x, y)),
                    _ => {}
                }
                if c.obj != OBJ_UNSEEN && target(x, y, c) {
                    targets.push((x, y));
                }
            }
        }
        if targets.is_empty() {
            // The mission object is not known yet: explore instead, valuing
            // frontier cells as targets.
            for x in 0..self.width as isize {
                for y in 0..self.height as isize {
                    if self.passable(x, y)
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                            self.cell(x + dx, y + dy)
                                .is_some_and(|c| c.obj == OBJ_UNSEEN)
                        })
                    {
                        targets.push((x, y));
                    }
                }
            }
        }
        if targets.is_empty() {
            return None;
        }
        let goal = |x: isize, y: isize| {
            targets
                .iter()
                .any(|(tx, ty)| (x - tx).abs() + (y - ty).abs() <= 1)
        };
        let near = |x: isize, y: isize| {
            targets
                .iter()
                .map(|(tx, ty)| (x - tx).abs() + (y - ty).abs())
                .min()
                .unwrap_or(0) as f32
        };
        let lock_at = |p: (isize, isize)| locks.iter().position(|l| (l.0, l.1) == p);
        let box_at = |p: (isize, isize)| boxes.iter().position(|b| *b == p);
        // One rollout from (cell, dir, carried code, opened locks, revealed boxes).
        let rollout =
            |start: ((isize, isize), u8, u16, u64, u64), rng: &mut crate::Rng| -> f32 {
                let ((mut x, mut y), mut dir, mut carried, mut opened, mut revealed) = start;
                let mut gained: BTreeSet<(isize, isize)> = BTreeSet::new();
                let mut score = 0.0f32;
                for _ in 0..depth {
                    if goal(x, y) {
                        score += 10.0;
                        break;
                    }
                    match rng.below(7) as u8 {
                        0 => dir = (dir + 3) % 4,
                        1 => dir = (dir + 1) % 4,
                        2 => {
                            let (fx, fy) = forward(dir);
                            let n = (x + fx, y + fy);
                            let Some(c) = self.cell(n.0, n.1) else { continue };
                            match c.obj {
                                OBJ_UNSEEN => {} // optimistic: free to enter
                                OBJ_WALL => continue,
                                OBJ_DOOR => {
                                    if let Some(i) = lock_at(n) {
                                        let bit = 1u64 << i;
                                        if c.state == 2
                                            && opened & bit == 0
                                            && carried != c.color as u16 + 1
                                        {
                                            continue;
                                        }
                                        opened |= bit;
                                    }
                                }
                                OBJ_BALL => {
                                    let n2 = (n.0 + fx, n.1 + fy);
                                    if !self
                                        .cell(n2.0, n2.1)
                                        .is_some_and(|c2| c2.obj == OBJ_BALL)
                                    {
                                        // optimistic push
                                    } else {
                                        continue;
                                    }
                                }
                                OBJ_BOX => {
                                    if let Some(i) = box_at(n) {
                                        let bit = 1u64 << i;
                                        if revealed & bit == 0 {
                                            revealed |= bit;
                                            continue;
                                        }
                                    }
                                }
                                _ if !self.passable(n.0, n.1) => continue,
                                _ => {}
                            }
                            (x, y) = n;
                            for dx in -2..=2isize {
                                for dy in -2..=2isize {
                                    let q = (x + dx, y + dy);
                                    if !gained.contains(&q)
                                        && self.cell(q.0, q.1).is_some_and(|c| c.obj == OBJ_UNSEEN)
                                    {
                                        gained.insert(q);
                                        score += 1.0;
                                    }
                                }
                            }
                            score -= 0.2 * near(x, y);
                        }
                        3 => {
                            let (fx, fy) = forward(dir);
                            if let Some(c) = self.cell(x + fx, y + fy) {
                                if c.obj == OBJ_KEY && carried == 0 {
                                    carried = c.color as u16 + 1;
                                } else if c.obj == OBJ_BOX
                                    && let Some(i) = box_at((x + fx, y + fy))
                                {
                                    revealed |= 1u64 << i;
                                }
                            }
                        }
                        4 => carried = 0,
                        5 => {
                            let (fx, fy) = forward(dir);
                            let n = (x + fx, y + fy);
                            if let Some(c) = self.cell(n.0, n.1) {
                                if c.obj == OBJ_DOOR {
                                    if let Some(i) = lock_at(n) {
                                        let bit = 1u64 << i;
                                        if c.state == 2 && carried == c.color as u16 + 1 {
                                            opened |= bit;
                                        }
                                    }
                                } else if c.obj == OBJ_BOX
                                    && let Some(i) = box_at(n)
                                {
                                    revealed |= 1u64 << i;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                score
            };
        let start = (
            self.pos,
            self.dir,
            carried.map(|c| c as u16 + 1).unwrap_or(0),
            0u64,
            0u64,
        );
        let mut best = (0u8, f32::MIN);
        for a in 0..3u8 {
            let mut total = 0.0f32;
            for _ in 0..(rollouts / 3).max(1) {
                let mut sim = start;
                match a {
                    0 => sim.1 = (sim.1 + 3) % 4,
                    1 => sim.1 = (sim.1 + 1) % 4,
                    _ => {
                        let (fx, fy) = forward(sim.1);
                        let n = (sim.0.0 + fx, sim.0.1 + fy);
                        if self.cell(n.0, n.1).is_some_and(|c| c.obj == OBJ_WALL) {
                            continue;
                        }
                        sim.0 = n;
                    }
                }
                total += rollout(sim, rng);
            }
            if total > best.1 {
                best = (a, total);
            }
        }
        Some(best.0)
    }

    /// Shortest known path to the nearest cell matching `pred` (empty when
    /// the start itself matches).
    pub fn path_to_where(
        &self,
        pred: &dyn Fn(isize, isize, MapCell) -> bool,
    ) -> Option<Vec<(isize, isize)>> {
        self.bfs(&|x, y| self.cell(x, y).is_some_and(|c| pred(x, y, c)))
    }

    /// Shortest known path to the nearest passable cell that touches
    /// unexplored space, or to the agent itself when it is already at one.
    pub fn path_to_frontier(&self) -> Option<Vec<(isize, isize)>> {
        // The start may itself be unknown (nothing observed yet), so the
        // frontier predicate does not require passability; every other BFS
        // node is passable by construction.
        self.bfs(&|x, y| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                self.cell(x + dx, y + dy)
                    .is_some_and(|c| c.obj == OBJ_UNSEEN)
            })
        })
    }

    /// Pessimistic frontier controller: plan only over known passable cells
    /// (unknown is blocked), then choose the reachable frontier cell with the
    /// most unseen neighbours (information gain). Ties go to the shorter path.
    /// Replanning every step with this rule explores deliberately instead of
    /// wandering at the nearest edge.
    pub fn path_to_frontier_gain(&self) -> Option<Vec<(isize, isize)>> {
        use std::cmp::Reverse;
        use std::collections::{BTreeMap, VecDeque};
        let start = self.pos;
        let mut prev: BTreeMap<(isize, isize), (isize, isize)> = BTreeMap::new();
        let mut dist: BTreeMap<(isize, isize), usize> = BTreeMap::new();
        let mut queue: VecDeque<(isize, isize)> = VecDeque::new();
        dist.insert(start, 0);
        queue.push_back(start);
        while let Some((x, y)) = queue.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = (x + dx, y + dy);
                if !dist.contains_key(&n) && self.passable(n.0, n.1) {
                    dist.insert(n, dist[&(x, y)] + 1);
                    prev.insert(n, (x, y));
                    queue.push_back(n);
                }
            }
        }
        let gain = |x: isize, y: isize| -> usize {
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter(|(dx, dy)| {
                    self.cell(x + dx, y + dy)
                        .is_some_and(|c| c.obj == OBJ_UNSEEN)
                })
                .count()
        };
        // (information gain, shortest path) -> cell
        type FrontierChoice = ((usize, Reverse<usize>), (isize, isize));
        let mut best: Option<FrontierChoice> = None;
        for (&(x, y), &d) in &dist {
            let g = gain(x, y);
            if g == 0 {
                continue;
            }
            let key = (g, Reverse(d));
            if best.as_ref().is_none_or(|(k, _)| key > *k) {
                best = Some((key, (x, y)));
            }
        }
        let (_, cell) = best?;
        let mut cur = cell;
        let mut path = Vec::new();
        while cur != start {
            path.push(cur);
            cur = *prev.get(&cur)?;
        }
        path.reverse();
        Some(path)
    }

    /// 4-connected BFS over known passable cells. Returns the path excluding
    /// the start (empty when the start itself matches).
    fn bfs(&self, target: &dyn Fn(isize, isize) -> bool) -> Option<Vec<(isize, isize)>> {
        use std::collections::{BTreeMap, BTreeSet, VecDeque};
        let start = self.pos;
        let mut prev: BTreeMap<(isize, isize), (isize, isize)> = BTreeMap::new();
        let mut seen: BTreeSet<(isize, isize)> = BTreeSet::new();
        let mut queue: VecDeque<(isize, isize)> = VecDeque::new();
        seen.insert(start);
        queue.push_back(start);
        let mut found = None;
        while let Some((x, y)) = queue.pop_front() {
            if target(x, y) {
                found = Some((x, y));
                break;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = (x + dx, y + dy);
                if !seen.contains(&n) && self.passable(n.0, n.1) {
                    seen.insert(n);
                    prev.insert(n, (x, y));
                    queue.push_back(n);
                }
            }
        }
        let mut cur = found?;
        let mut path = Vec::new();
        while cur != start {
            path.push(cur);
            cur = *prev.get(&cur)?;
        }
        path.reverse();
        Some(path)
    }

    /// Next primitive action toward the adjacent `step` (first path cell):
    /// 0 left, 1 right, 2 forward, 5 toggle a closed door in front.
    pub fn next_action(&self, step: Option<(isize, isize)>) -> u8 {
        let Some((tx, ty)) = step else {
            return 2;
        };
        let (dx, dy) = (tx - self.pos.0, ty - self.pos.1);
        let desired = match (dx.signum(), dy.signum()) {
            (1, 0) => 0,
            (0, 1) => 1,
            (-1, 0) => 2,
            (0, -1) => 3,
            _ => self.dir,
        };
        if self.dir != desired {
            return if (self.dir + 1) % 4 == desired { 1 } else { 0 };
        }
        if let Some(c) = self.cell(tx, ty)
            && c.obj == OBJ_DOOR
            && c.state != 0
        {
            return 5;
        }
        2
    }

    /// Compact text form for storage in a Mind Image facet. Round-trips with
    /// `decode`.
    pub fn encode(&self) -> String {
        let mut s = format!(
            "spatial v1\nsize {} {}\npose {} {} {}\nmeta {} {}\n",
            self.width, self.height, self.pos.0, self.pos.1, self.dir, self.views, self.dropped
        );
        for x in 0..self.width {
            for y in 0..self.height {
                let c = self.cells[x * self.height + y];
                if c.obj != OBJ_UNSEEN {
                    s.push_str(&format!(
                        "cell {x} {y} {} {} {} {}\n",
                        c.obj, c.color, c.state, c.seen
                    ));
                }
            }
        }
        s
    }

    /// Parse the text form written by `encode`.
    pub fn decode(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some("spatial v1") {
            return Err("bad header".into());
        }
        let mut mem: Option<SpatialMemory> = None;
        let mut pose: Option<(isize, isize, u8)> = None;
        let mut meta = (0u64, 0u64);
        let mut cells: Vec<(usize, usize, MapCell)> = Vec::new();
        for line in lines {
            let p: Vec<&str> = line.split_whitespace().collect();
            let num = |s: &str| s.parse::<u64>().map_err(|_| format!("bad number: {line}"));
            match p.first().copied() {
                Some("size") if p.len() == 3 => {
                    let w = num(p[1])?;
                    let h = num(p[2])?;
                    if w == 0 || h == 0 || w > SpatialMemory::MAX_DIM as u64 || h > SpatialMemory::MAX_DIM as u64 {
                        return Err(format!(
                            "map size out of range: {w}x{h} (max {})",
                            SpatialMemory::MAX_DIM
                        ));
                    }
                    mem = Some(SpatialMemory::new(w as usize, h as usize));
                }
                Some("pose") if p.len() == 4 => {
                    let x = p[1].parse().map_err(|_| format!("bad pose: {line}"))?;
                    let y = p[2].parse().map_err(|_| format!("bad pose: {line}"))?;
                    let d = p[3].parse().map_err(|_| format!("bad pose: {line}"))?;
                    pose = Some((x, y, d));
                }
                Some("meta") if p.len() == 3 => meta = (num(p[1])?, num(p[2])?),
                Some("cell") if p.len() == 7 => cells.push((
                    num(p[1])? as usize,
                    num(p[2])? as usize,
                    MapCell {
                        obj: p[3].parse().map_err(|_| format!("bad cell: {line}"))?,
                        color: p[4].parse().map_err(|_| format!("bad cell: {line}"))?,
                        state: p[5].parse().map_err(|_| format!("bad cell: {line}"))?,
                        seen: p[6].parse().map_err(|_| format!("bad cell: {line}"))?,
                    },
                )),
                Some(_) => return Err(format!("unknown line: {line}")),
                None => {}
            }
        }
        let mut mem = mem.ok_or("missing size")?;
        let (x, y, d) = pose.ok_or("missing pose")?;
        if x < 0 || y < 0 || x >= mem.width as isize || y >= mem.height as isize {
            return Err(format!("pose out of bounds: {x},{y}"));
        }
        if d >= 4 {
            return Err(format!("bad direction: {d}"));
        }
        mem.pos = (x, y);
        mem.dir = d;
        mem.views = meta.0;
        mem.dropped = meta.1;
        for (cx, cy, cell) in cells {
            if cx >= mem.width || cy >= mem.height {
                return Err(format!("cell out of bounds: {cx},{cy}"));
            }
            if cell.obj > OBJ_LAVA {
                return Err(format!("unknown object id: {}", cell.obj));
            }
            if cell.obj == OBJ_DOOR && cell.state > 2 {
                return Err(format!("bad door state: {}", cell.state));
            }
            mem.cells[cx * mem.height + cy] = cell;
        }
        Ok(mem)
    }

    /// Descriptor from memory, same layout as `world_model::object_descriptor`:
    /// direction, then (right, backward, state) for the nearest remembered key,
    /// door and goal. Unlike the view descriptor it still reports objects that
    /// are out of sight. `descriptor_ext` adds ball and box.
    pub fn descriptor(&self, direction: u8) -> Vec<u8> {
        self.descriptor_for(direction, &DESCRIPTOR_OBJECTS)
    }

    /// Like `descriptor`, but also reports the nearest remembered ball and
    /// box: the objects a memory task can ask about beyond key/door/goal.
    pub fn descriptor_ext(&self, direction: u8) -> Vec<u8> {
        self.descriptor_for(direction, &DESCRIPTOR_OBJECTS_EXT)
    }

    /// Descriptor from memory listing every remembered object, not just the
    /// nearest per type: direction, then (object, color, right, backward,
    /// count) for each occupied agent-relative bucket, sorted so the order of
    /// discovery does not matter. Offsets are clipped to the 7x7 window.
    pub fn descriptor_all(&self, direction: u8) -> Vec<u8> {
        use std::collections::BTreeMap;
        let (fx, fy) = forward(direction);
        let (rx, ry) = (-fy, fx);
        let mut buckets: BTreeMap<[u8; 4], u32> = BTreeMap::new();
        for x in 0..self.width as isize {
            for y in 0..self.height as isize {
                let c = self.cells[x as usize * self.height + y as usize];
                if matches!(c.obj, OBJ_UNSEEN | OBJ_EMPTY | OBJ_FLOOR | OBJ_WALL) {
                    continue;
                }
                let (dx, dy) = (x - self.pos.0, y - self.pos.1);
                let right = dx * rx + dy * ry;
                let ahead = dx * fx + dy * fy;
                let key = [
                    c.obj,
                    c.color,
                    (right + 3).clamp(0, 6) as u8,
                    (-ahead + 3).clamp(0, 6) as u8,
                ];
                *buckets.entry(key).or_default() += 1;
            }
        }
        let mut out = vec![direction];
        for (k, count) in buckets {
            out.extend_from_slice(&k);
            out.push(count.min(255) as u8);
        }
        out
    }

    /// Fixed-length structural descriptor: direction plus a 5x5 egocentric
    /// occupancy grid (0 unknown, 1 passable, 2 blocked, 3 door) in the agent
    /// frame. Unlike the object-slot descriptors it encodes the geometry of
    /// the remembered world, not object identities.
    pub fn descriptor_occupancy(&self, direction: u8) -> Vec<u8> {
        let (fx, fy) = forward(direction);
        let (rx, ry) = (-fy, fx);
        let mut out = vec![direction];
        for ahead in -2..=2isize {
            for right in -2..=2isize {
                let x = self.pos.0 + fx * ahead + rx * right;
                let y = self.pos.1 + fy * ahead + ry * right;
                if (x, y) == self.pos {
                    out.push(1); // the agent stands here
                    continue;
                }
                out.push(match self.cell(x, y) {
                    None => 0,
                    Some(c) if c.obj == OBJ_UNSEEN => 0,
                    Some(c) if c.obj == OBJ_DOOR => 3,
                    Some(_) if self.passable(x, y) => 1,
                    Some(_) => 2,
                });
            }
        }
        out
    }

    fn descriptor_for(&self, direction: u8, targets: &[u8]) -> Vec<u8> {
        let (fx, fy) = forward(direction);
        let (rx, ry) = (-fy, fx);
        let mut out = vec![direction];
        for target in targets.iter().copied() {
            let mut best: Option<(isize, isize, u8)> = None;
            for x in 0..self.width as isize {
                for y in 0..self.height as isize {
                    let c = self.cells[x as usize * self.height + y as usize];
                    if c.obj != target {
                        continue;
                    }
                    let (dx, dy) = (x - self.pos.0, y - self.pos.1);
                    let d = dx.abs() + dy.abs();
                    if best
                        .map(|(bx, by, _)| d < bx.abs() + by.abs())
                        .unwrap_or(true)
                    {
                        best = Some((dx, dy, c.state));
                    }
                }
            }
            match best {
                Some((dx, dy, st)) => {
                    let right = dx * rx + dy * ry;
                    let ahead = dx * fx + dy * fy;
                    out.push((right + 3).clamp(0, 6) as u8);
                    out.push((-ahead + 3).clamp(0, 6) as u8);
                    out.push(if target == OBJ_DOOR { st } else { 0 });
                }
                None => out.extend([255u8, 255u8, 0u8]),
            }
        }
        out
    }
}

/// Objects the base memory descriptor reports, in slot order.
pub const DESCRIPTOR_OBJECTS: [u8; 3] = [OBJ_KEY, OBJ_DOOR, OBJ_GOAL];
/// Objects the extended memory descriptor reports, in slot order.
pub const DESCRIPTOR_OBJECTS_EXT: [u8; 5] = [OBJ_KEY, OBJ_DOOR, OBJ_GOAL, OBJ_BALL, OBJ_BOX];

/// Unit forward vector. MiniGrid directions: 0 right, 1 down, 2 left, 3 up.
pub fn forward(direction: u8) -> (isize, isize) {
    match direction % 4 {
        0 => (1, 0),
        1 => (0, 1),
        2 => (-1, 0),
        _ => (0, -1),
    }
}

/// Global offset of view cell `(vx, vy)` from the agent cell, for a square
/// `n x n` MiniGrid view. Inverse of slice + (direction + 1) left rotations.
pub fn view_offset(direction: u8, vx: usize, vy: usize, n: usize) -> (isize, isize) {
    let last = n as isize - 1;
    let (i, j) = match (direction + 1) % 4 {
        1 => (last - vy as isize, vx as isize),
        2 => (last - vx as isize, last - vy as isize),
        3 => (vy as isize, last - vx as isize),
        _ => (vx as isize, vy as isize),
    };
    let half = (n / 2) as isize;
    let (tx, ty) = match direction % 4 {
        0 => (0, -half),
        1 => (-half, 0),
        2 => (-last, -half),
        _ => (-half, -last),
    };
    (tx + i, ty + j)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_view() -> Vec<u8> {
        let mut img = vec![0u8; 7 * 7 * 3];
        for i in 0..49 {
            img[i * 3] = OBJ_EMPTY;
        }
        img
    }

    fn put(img: &mut [u8], vx: usize, vy: usize, obj: u8, state: u8) {
        let i = (vx * 7 + vy) * 3;
        img[i] = obj;
        img[i + 2] = state;
    }

    #[test]
    fn agent_cell_maps_to_zero_offset_for_every_direction() {
        // MiniGrid puts the agent at (n/2, n-1) facing up in the view.
        for dir in 0..4u8 {
            assert_eq!(view_offset(dir, 3, 6, 7), (0, 0), "dir {dir}");
        }
    }

    #[test]
    fn view_offsets_are_a_bijection() {
        for dir in 0..4u8 {
            let mut seen = std::collections::BTreeSet::new();
            for vx in 0..7 {
                for vy in 0..7 {
                    assert!(seen.insert(view_offset(dir, vx, vy, 7)), "dir {dir}");
                }
            }
            assert_eq!(seen.len(), 49);
        }
    }

    #[test]
    fn orientation_matches_a_live_minigrid_probe() {
        // Probe: agent at (1,1), goal at (3,3).
        // Facing right the goal is at view (5,4); facing down at view (1,4).
        assert_eq!(view_offset(0, 5, 4, 7), (2, 2));
        assert_eq!(view_offset(1, 1, 4, 7), (2, 2));
    }

    #[test]
    fn observes_into_global_coordinates() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        m.observe(0, (1, 1), &img, 7, 7, 3);
        assert_eq!(m.cell(3, 3).unwrap().obj, OBJ_GOAL);
        assert_eq!(m.cell(3, 3).unwrap().seen, 1);
        assert_eq!(m.pos(), (1, 1));
        assert_eq!(m.dir(), 0);
    }

    #[test]
    fn remembers_objects_after_they_leave_the_view() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        m.observe(0, (1, 1), &img, 7, 7, 3);
        // Turn around: the goal is now behind the agent and out of view.
        m.observe(2, (1, 1), &open_view(), 7, 7, 3);
        assert_eq!(m.cell(3, 3).unwrap().obj, OBJ_GOAL);
        assert_eq!(
            m.path_to_object(OBJ_GOAL),
            Some(vec![(2, 1), (3, 1), (3, 2), (3, 3)])
        );
    }

    #[test]
    fn walls_block_paths_until_a_detour_is_known() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 3, 5, OBJ_WALL, 0); // in front of the agent at (5,5)
        m.observe(0, (5, 5), &img, 7, 7, 3);
        let path = m.path_to_object(OBJ_GOAL);
        assert_eq!(path, None, "no goal known yet");
        // Put the goal in view, two cells beyond the wall column.
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        m.observe(0, (5, 5), &img, 7, 7, 3);
        let path = m
            .path_to_object(OBJ_GOAL)
            .expect("goal known and reachable");
        assert_ne!(path[0], (6, 5), "first step must not enter the wall");
        assert_eq!(
            path.last(),
            Some(&(7, 7)),
            "detours around and reaches the goal"
        );
    }

    #[test]
    fn mcts_action_is_bounded_and_needs_a_target() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        m.observe(0, (5, 5), &img, 7, 7, 3);
        let mut rng = crate::Rng::new(3);
        let target = |_: isize, _: isize, c: MapCell| c.obj == OBJ_GOAL;
        for _ in 0..5 {
            let a = m.mcts_action(&target, None, &mut rng, 30, 10).unwrap();
            assert!(a < 3, "only turn/move actions: {a}");
        }
        // Without a known mission target it explores: frontier cells are targets.
        let a = m.mcts_action(&|_, _, _| false, None, &mut rng, 30, 10).unwrap();
        assert!(a < 3);
    }

    #[test]
    fn lava_is_not_passable() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 3, 5, OBJ_LAVA, 0); // right in front of the agent at (5,5)
        m.observe(0, (5, 5), &img, 7, 7, 3);
        assert_eq!(m.cell(6, 5).unwrap().obj, OBJ_LAVA);
        assert!(
            !m.passable(6, 5),
            "a path must never route through lava"
        );
    }

    #[test]
    fn path_to_where_pins_one_cell() {
        let mut m = SpatialMemory::new(16, 16);
        m.observe(0, (5, 5), &open_view(), 7, 7, 3);
        let path = m
            .path_to_where(&|x, y, _| (x, y) == (8, 5))
            .expect("cell known");
        assert_eq!(path.first(), Some(&(6, 5)));
        assert_eq!(path.last(), Some(&(8, 5)));
        assert_eq!(
            m.path_to_where(&|x, y, _| (x, y) == (5, 5)),
            Some(vec![]),
            "start matches"
        );
    }

    #[test]
    fn frontier_is_the_edge_of_the_known_map() {
        let mut m = SpatialMemory::new(16, 16);
        assert_eq!(
            m.path_to_frontier(),
            Some(vec![]),
            "nothing known: the agent is the frontier"
        );
        m.observe(0, (5, 5), &open_view(), 7, 7, 3);
        let touches_unknown = |p: (isize, isize)| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| m.cell(p.0 + dx, p.1 + dy).unwrap().obj == OBJ_UNSEEN)
        };
        let path = m.path_to_frontier().expect("known region has an edge");
        // The agent is always at an edge of its own view along the facing axis,
        // so the frontier may be the start itself.
        match path.last() {
            None => assert!(touches_unknown(m.pos())),
            Some(&last) => assert!(
                touches_unknown(last),
                "frontier cell touches unexplored space"
            ),
        }
    }

    #[test]
    fn gain_frontier_prefers_more_unseen_neighbours() {
        let mut m = SpatialMemory::new(16, 16);
        m.observe(0, (5, 5), &open_view(), 7, 7, 3);
        m.observe(0, (11, 5), &open_view(), 7, 7, 3);
        let gain = |p: (isize, isize)| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter(|(dx, dy)| {
                    m.cell(p.0 + dx, p.1 + dy)
                        .is_some_and(|c| c.obj == OBJ_UNSEEN)
                })
                .count()
        };
        let path = m.path_to_frontier_gain().expect("known region has an edge");
        let end = path.last().copied().unwrap_or(m.pos());
        let mut best = 0;
        for x in 0..16 {
            for y in 0..16 {
                if m.passable(x, y) {
                    best = best.max(gain((x, y)));
                }
            }
        }
        assert!(best >= 2, "two overlapping views leave a ragged edge");
        assert_eq!(gain(end), best, "chosen frontier has maximum information gain");
    }

    #[test]
    fn next_action_turns_then_moves() {
        let mut m = SpatialMemory::new(16, 16);
        m.observe(0, (5, 5), &open_view(), 7, 7, 3); // facing right
        assert_eq!(m.next_action(Some((6, 5))), 2, "facing the target: forward");
        assert_eq!(m.next_action(Some((5, 4))), 0, "target up: left turn");
        assert_eq!(m.next_action(Some((5, 6))), 1, "target down: right turn");
        assert_eq!(m.next_action(None), 2, "no target: forward");
    }

    #[test]
    fn next_action_toggles_a_closed_door_in_front() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 3, 5, OBJ_DOOR, 1); // closed door right in front
        m.observe(0, (5, 5), &img, 7, 7, 3);
        assert_eq!(m.next_action(Some((6, 5))), 5);
        assert!(
            m.passable(6, 5),
            "closed doors are passable for the toggle policy"
        );
    }

    #[test]
    fn path_to_adjacent_stops_beside_a_non_passable_object() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 5, OBJ_KEY, 0); // key at global (2, 3) from (1,1) facing right
        m.observe(0, (1, 1), &img, 7, 7, 3);
        assert_eq!(m.cell(2, 3).unwrap().obj, OBJ_KEY);
        assert_eq!(m.path_to_object(OBJ_KEY), None, "cannot stand on a key");
        let path = m.path_to_adjacent(OBJ_KEY).expect("key is reachable");
        let end = *path.last().unwrap();
        assert_eq!(
            end.0.abs_diff(2) + end.1.abs_diff(3),
            1,
            "ends next to the key"
        );
    }

    #[test]
    fn nearest_where_xy_filters_by_coordinate() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 5, OBJ_KEY, 0); // global (2, 3)
        put(&mut img, 4, 4, OBJ_KEY, 0); // global (3, 2)
        m.observe(0, (1, 1), &img, 7, 7, 3);
        assert_eq!(
            m.nearest_where_xy(&|x, y, c| c.obj == OBJ_KEY && (x, y) != (2, 3)),
            Some((3, 2))
        );
        assert_eq!(m.nearest_where_xy(&|_, _, _| false), None);
    }

    #[test]
    fn nearest_where_respects_the_predicate() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 5, OBJ_KEY, 0); // global (2, 3)
        put(&mut img, 6, 6, OBJ_DOOR, 2); // global (1, 4)
        m.observe(0, (1, 1), &img, 7, 7, 3);
        assert_eq!(m.nearest_where(&|c| c.obj == OBJ_KEY), Some((2, 3)));
        assert_eq!(
            m.nearest_where(&|c| c.obj == OBJ_DOOR && c.state == 2),
            Some((1, 4))
        );
        assert_eq!(m.nearest_where(&|c| c.obj == OBJ_GOAL), None);
    }

    #[test]
    fn path_to_adjacent_where_filters_by_state() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 4, 5, OBJ_DOOR, 0); // open door, global (2, 2)
        put(&mut img, 5, 4, OBJ_DOOR, 2); // locked door, global (3, 3)
        m.observe(0, (1, 1), &img, 7, 7, 3);
        let locked = m
            .path_to_adjacent_where(&|_, _, c| c.obj == OBJ_DOOR && c.state == 2)
            .expect("locked door reachable");
        let end = *locked.last().unwrap();
        assert_eq!(end.0.abs_diff(3) + end.1.abs_diff(3), 1);
    }

    #[test]
    fn descriptor_reports_remembered_objects_in_agent_frame() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        m.observe(0, (1, 1), &img, 7, 7, 3);
        // Facing right: goal is 2 right and 2 ahead of the agent.
        let d = m.descriptor(0);
        assert_eq!(d.len(), 10);
        assert_eq!(&d[7..10], &[5, 1, 0]);
        assert_eq!(&d[1..4], &[255, 255, 0], "no key remembered");
        // Facing up: the same remembered goal is now 2 right, 2 behind.
        let d = m.descriptor(3);
        assert_eq!(&d[7..10], &[5, 5, 0]);
    }

    #[test]
    fn extended_descriptor_reports_ball_and_box() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0); // global (3, 3)
        put(&mut img, 5, 5, OBJ_BALL, 0); // global (2, 3)
        put(&mut img, 6, 6, OBJ_BOX, 0); // global (1, 4)
        m.observe(0, (1, 1), &img, 7, 7, 3);
        let base = m.descriptor(0);
        assert_eq!(base.len(), 10, "base layout unchanged");
        let ext = m.descriptor_ext(0);
        assert_eq!(ext.len(), 16);
        assert_eq!(&ext[..10], &base[..], "first slots identical");
        assert_eq!(&ext[10..13], &[5, 2, 0], "ball: right 2, ahead 1");
        assert_eq!(&ext[13..16], &[6, 3, 0], "box: right 3, ahead 0");
    }

    #[test]
    fn descriptor_all_lists_every_remembered_object() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0); // global (3, 3)
        put(&mut img, 5, 5, OBJ_BALL, 0); // global (2, 3)
        put(&mut img, 6, 6, OBJ_BOX, 0); // global (1, 4)
        m.observe(0, (1, 1), &img, 7, 7, 3);
        // Facing right, sorted by (object, color, right, backward):
        let d = m.descriptor_all(0);
        assert_eq!(d[0], 0);
        assert_eq!(
            &d[1..],
            &[
                6, 0, 5, 2, 1, // ball at (2,3): right 2, backward -1
                7, 0, 6, 3, 1, // box at (1,4): right 3, backward -3
                8, 0, 5, 1, 1, // goal at (3,3): right 2, backward -2
            ]
        );
        // Turning around keeps the same objects and count.
        let d2 = m.descriptor_all(2);
        assert_eq!(d2.len(), d.len());
        // Walls and empty cells are never listed.
        assert!(
            !(1..d.len())
                .step_by(5)
                .any(|i| matches!(d[i], OBJ_WALL | OBJ_EMPTY | OBJ_FLOOR))
        );
    }

    #[test]
    fn descriptor_all_survives_the_object_leaving_the_view() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        m.observe(0, (1, 1), &img, 7, 7, 3);
        m.observe(2, (1, 1), &open_view(), 7, 7, 3); // goal now behind
        let d = m.descriptor_all(2);
        assert!(
            d.windows(5).any(|w| w[0] == OBJ_GOAL),
            "goal still listed: {d:?}"
        );
    }

    #[test]
    fn occupancy_descriptor_rotates_with_the_agent() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 3, 5, OBJ_WALL, 0); // global (6, 5): wall right in front
        m.observe(0, (5, 5), &img, 7, 7, 3);
        let d = m.descriptor_occupancy(0);
        assert_eq!(d.len(), 26);
        assert_eq!(d[0], 0);
        // Index of (ahead=1, right=0): row 3 (ahead 1 -> second row), col 2.
        let idx = |ahead: isize, right: isize| 1 + ((ahead + 2) * 5 + (right + 2)) as usize;
        assert_eq!(d[idx(1, 0)], 2, "wall ahead");
        assert_eq!(
            d[idx(0, 0)],
            1,
            "own cell is known passable in front of the map? agent cell"
        );
        assert_eq!(d[idx(0, 1)], 1, "right is open");
        // Facing up, the same wall is to the right at the same row.
        let d = m.descriptor_occupancy(3);
        assert_eq!(d[idx(0, 1)], 2, "wall on the right when facing up");
    }

    #[test]
    fn encode_decode_round_trips_the_map() {
        let mut m = SpatialMemory::new(16, 16);
        let mut img = open_view();
        put(&mut img, 5, 4, OBJ_GOAL, 0);
        put(&mut img, 3, 5, OBJ_WALL, 0);
        m.observe(0, (5, 5), &img, 7, 7, 3);
        let text = m.encode();
        let r = SpatialMemory::decode(&text).unwrap();
        assert_eq!(r.width(), m.width());
        assert_eq!(r.height(), m.height());
        assert_eq!(r.pos(), m.pos());
        assert_eq!(r.dir(), m.dir());
        assert_eq!(r.views(), m.views());
        assert_eq!(r.known(), m.known());
        assert_eq!(r.path_to_object(OBJ_GOAL), m.path_to_object(OBJ_GOAL));
        assert_eq!(r.descriptor(0), m.descriptor(0));
        for x in 0..16 {
            for y in 0..16 {
                assert_eq!(r.cell(x, y), m.cell(x, y));
            }
        }
        // Reload is idempotent.
        assert_eq!(r.encode(), text);
    }

    #[test]
    fn decode_rejects_bad_input() {
        assert!(SpatialMemory::decode("nope").is_err());
        assert!(SpatialMemory::decode("spatial v1\npose 0 0 0\n").is_err());
        let bad_cell = "spatial v1\nsize 2 2\npose 0 0 0\nmeta 0 0\ncell 9 9 1 0 0 1\n";
        assert!(SpatialMemory::decode(bad_cell).is_err());
    }

    #[test]
    fn map_is_bounded_and_reports_dropped_cells() {
        let mut m = SpatialMemory::new(4, 4);
        m.observe(0, (0, 0), &open_view(), 7, 7, 3);
        // The 4x4 map is filled except the agent's own cell, which MiniGrid
        // draws empty and the map deliberately skips.
        assert_eq!(m.known(), 15);
        assert!(m.dropped() > 0);
        m.clear();
        assert_eq!(m.known(), 0);
        assert_eq!(m.views(), 0);
    }
}

#[cfg(test)]
mod hardening_tests {
    use super::*;

    #[test]
    fn dimensions_are_capped() {
        let m = SpatialMemory::new(usize::MAX, usize::MAX);
        assert_eq!(
            (m.width(), m.height()),
            (SpatialMemory::MAX_DIM, SpatialMemory::MAX_DIM)
        );
        let m = SpatialMemory::new(0, 0);
        assert_eq!((m.width(), m.height()), (1, 1));
    }

    #[test]
    fn decode_rejects_oversized_size_bad_pose_and_unknown_objects() {
        assert!(SpatialMemory::decode("spatial v1\nsize 0 4\npose 0 0 0\n").is_err());
        assert!(SpatialMemory::decode("spatial v1\nsize 999999 4\npose 0 0 0\n").is_err());
        assert!(SpatialMemory::decode("spatial v1\nsize 4 4\npose 9 0 0\n").is_err());
        assert!(SpatialMemory::decode("spatial v1\nsize 4 4\npose 0 0 7\n").is_err());
        assert!(
            SpatialMemory::decode("spatial v1\nsize 4 4\npose 0 0 0\nmeta 0 0\ncell 0 0 200 0 0 1\n")
                .is_err()
        );
        assert!(
            SpatialMemory::decode("spatial v1\nsize 4 4\npose 0 0 0\nmeta 0 0\ncell 0 0 4 0 9 1\n")
                .is_err()
        );
        assert!(SpatialMemory::decode("spatial v1\nsize 4 4\npose 0 0 0\nmeta 0 0\n").is_ok());
    }

    #[test]
    fn clear_resets_pose_and_direction() {
        let mut m = SpatialMemory::new(8, 8);
        m.observe(1, (3, 4), &[1u8; 7 * 7 * 3], 7, 7, 3);
        assert_eq!((m.pos(), m.dir()), ((3, 4), 1));
        m.clear();
        assert_eq!((m.pos(), m.dir()), ((0, 0), 0));
        assert_eq!(m.known(), 0);
    }
}

#[cfg(test)]
mod fuzz_lite {
    use super::*;

    fn lcg() -> impl FnMut() -> u64 {
        let mut seed = 0xC0FFEE123456789u64;
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }
    }

    #[test]
    fn random_and_tampered_text_never_panics() {
        let mut next = lcg();
        let alphabet = [' ', '\n', '0', '1', '9', 'a', '-', '.'];
        for _ in 0..3000 {
            let len = (next() % 240) as usize;
            let text: String = (0..len)
                .map(|_| alphabet[(next() as usize) % alphabet.len()])
                .collect();
            let _ = SpatialMemory::decode(&text);
        }
        let mut mem = SpatialMemory::new(8, 8);
        mem.observe(0, (3, 3), &[1u8; 7 * 7 * 3], 7, 7, 3);
        let base = mem.encode();
        for _ in 0..1000 {
            let mut text = base.clone();
            match next() % 3 {
                0 => text.push_str(&format!("\ncell {} {} 1 0 0 1", next() % 20, next() % 20)),
                1 => text.push_str(&format!("\npose {} {} {}", next() % 20, next() % 20, next() % 8)),
                _ => {
                    let i = (next() as usize) % text.len();
                    text.replace_range(i..i + 1, "9");
                }
            }
            let _ = SpatialMemory::decode(&text);
        }
    }
}
