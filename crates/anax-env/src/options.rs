//! Options (macro-actions) for MiniGrid: temporally extended actions built
//! from the object-centric descriptor, with semi-MDP value updates.
//!
//! Primitive actions follow MiniGrid: 0 left, 1 right, 2 forward, 3 pickup,
//! 5 toggle. Options: go-to-key+pickup, go-to-door+open, go-to-goal.

/// Nearest-object view parsed from an object descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectView {
    pub direction: u8,
    pub key: Option<(i32, i32)>,
    pub door: Option<(i32, i32)>,
    pub door_state: u8,
    pub goal: Option<(i32, i32)>,
}

/// Parse the 10-byte object descriptor.
pub fn parse_objects(desc: &[u8]) -> Option<ObjectView> {
    if desc.len() != 10 {
        return None;
    }
    let pair = |i: usize| -> Option<(i32, i32)> {
        let (bx, by) = (desc[i], desc[i + 1]);
        if bx == 255 {
            None
        } else {
            Some((bx as i32 - 3, by as i32 - 3))
        }
    };
    Some(ObjectView {
        direction: desc[0],
        key: pair(1),
        door: pair(4),
        door_state: desc[6],
        goal: pair(7),
    })
}

/// Target object of a pickup mission, as (object id, color id).
///
/// MiniGrid missions read like "pick up the blue ball"; the accepted words
/// are the ones its object and color vocabularies use.
pub fn mission_target(mission: &str) -> Option<(u8, u8)> {
    let color = |w: &str| match w {
        "red" => Some(0),
        "green" => Some(1),
        "blue" => Some(2),
        "purple" => Some(3),
        "yellow" => Some(4),
        "grey" | "gray" => Some(5),
        _ => None,
    };
    let object = |w: &str| match w {
        "key" => Some(5),
        "ball" => Some(6),
        "box" => Some(7),
        _ => None,
    };
    let words: Vec<&str> = mission.split_whitespace().collect();
    words
        .windows(2)
        .find_map(|w| Some((object(w[1])?, color(w[0])?)))
}

/// One primitive action that reduces the offset (dx, dy) from the agent.
pub fn primitive_toward(direction: u8, dx: i32, dy: i32) -> u8 {
    // MiniGrid directions: 0 right (+x), 1 down (+y), 2 left (-x), 3 up (-y).
    let desired = if dx.abs() >= dy.abs() && dx != 0 {
        if dx > 0 { 0 } else { 2 }
    } else if dy > 0 {
        1
    } else if dy < 0 {
        3
    } else {
        direction
    };
    if direction == desired {
        2 // forward
    } else {
        let diff = (desired + 4 - direction) % 4;
        if diff == 1 { 1 } else { 0 } // right : left
    }
}

/// Primitive action toward a target in the egocentric view.
///
/// MiniGrid rotates the agent view so the agent is centred and faces "up":
/// `dx` is right, `dy` is backward (dy < 0 is forward). Actions: 0 left,
/// 1 right, 2 forward. The loop re-reads the view after every primitive step,
/// so a wrong guess self-corrects.
pub fn primitive_egocentric(dx: i32, dy: i32) -> u8 {
    let (right, forward) = (dx, -dy);
    if forward > 0 && forward >= right.abs() {
        2 // forward
    } else if right > 0 {
        1 // turn right
    } else {
        0 // turn left, or target behind: turn
    }
}

/// The option ids used by the learner.
pub const OPTIONS: usize = 4;
pub const GO_KEY: u8 = 0;
pub const GO_DOOR: u8 = 1;
pub const GO_GOAL: u8 = 2;
pub const WANDER: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    fn desc(
        key: Option<(u8, u8)>,
        door: Option<(u8, u8)>,
        door_state: u8,
        goal: Option<(u8, u8)>,
    ) -> Vec<u8> {
        let enc = |p: Option<(u8, u8)>| match p {
            Some((x, y)) => vec![x + 3, y + 3, 0],
            None => vec![255, 255, 0],
        };
        let mut d = vec![0u8];
        d.extend(enc(key));
        d.extend(enc(door));
        d[6] = door_state;
        d.extend(enc(goal));
        d
    }

    #[test]
    fn parses_offsets() {
        let v = parse_objects(&desc(Some((2, 0)), Some((1, 1)), 2, None)).unwrap();
        assert_eq!(v.key, Some((2, 0)));
        assert_eq!(v.door, Some((1, 1)));
        assert_eq!(v.door_state, 2);
        assert_eq!(v.goal, None);
        assert!(parse_objects(&[0u8; 3]).is_none());
    }

    #[test]
    fn parses_pickup_missions() {
        assert_eq!(mission_target("pick up the blue ball"), Some((6, 2)));
        assert_eq!(mission_target("pick up a red key"), Some((5, 0)));
        assert_eq!(mission_target("get the grey box"), Some((7, 5)));
        assert_eq!(mission_target("open the door"), None);
    }

    #[test]
    fn turns_to_face_then_moves() {
        // Facing right (0), target to the right: forward.
        assert_eq!(primitive_toward(0, 2, 0), 2);
        // Facing down (1), target to the right: one right turn reaches right? 0 = right,
        // diff = (0 + 4 - 1) % 4 = 3 -> left turn.
        assert_eq!(primitive_toward(1, 2, 0), 0);
        // Facing up (3), target to the right: diff = 1 -> right turn.
        assert_eq!(primitive_toward(3, 2, 0), 1);
        // Aligned on x, target below: turn toward down.
        assert_eq!(primitive_toward(0, 0, 3), 1);
    }
}

/// First step of a shortest 4-connected path from the agent to any cell
/// adjacent to `target`. The agent sits at `(width / 2, height - 1)` of the
/// MiniGrid view. Walls block; closed doors block. Returns the step offset,
/// or none when unreachable.
pub fn bfs_first_step(
    image: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    target: (i32, i32),
) -> Option<(i32, i32)> {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    let (cx, cy) = ((width / 2) as i32, height as i32 - 1);
    let passable = |x: i32, y: i32| -> bool {
        if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
            return false;
        }
        let i = ((x as usize) * height + y as usize) * channels;
        match image[i] {
            2 => false,                        // wall
            4 => image.get(i + 2) == Some(&0), // door: only when open
            _ => true,
        }
    };
    let goal = |x: i32, y: i32| (x - target.0).abs() + (y - target.1).abs() <= 1;

    let mut prev: BTreeMap<(i32, i32), (i32, i32)> = BTreeMap::new();
    let mut seen: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut queue: VecDeque<(i32, i32)> = VecDeque::new();
    seen.insert((cx, cy));
    queue.push_back((cx, cy));
    let mut found = None;
    while let Some((x, y)) = queue.pop_front() {
        if goal(x, y) {
            found = Some((x, y));
            break;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if !seen.contains(&(nx, ny)) && passable(nx, ny) {
                seen.insert((nx, ny));
                prev.insert((nx, ny), (x, y));
                queue.push_back((nx, ny));
            }
        }
    }
    let mut cur = found?;
    if cur == (cx, cy) {
        // Already next to the target: there is no path to rebuild, step toward it.
        return Some((target.0 - cx, target.1 - cy));
    }
    while let Some(&p) = prev.get(&cur) {
        if p == (cx, cy) {
            return Some((cur.0 - cx, cur.1 - cy));
        }
        cur = p;
    }
    None
}

#[cfg(test)]
mod bfs_tests {
    use super::*;

    fn open() -> Vec<u8> {
        let mut img = vec![0u8; 7 * 7 * 3];
        for i in 0..49 {
            img[i * 3] = 1; // empty
        }
        img
    }

    #[test]
    fn straight_line_first_step() {
        let img = open();
        // Agent at (3, 6): targets to the right and ahead.
        assert_eq!(bfs_first_step(&img, 7, 7, 3, (5, 6)), Some((1, 0)));
        assert_eq!(bfs_first_step(&img, 7, 7, 3, (3, 4)), Some((0, -1)));
    }

    #[test]
    fn adjacent_target_still_returns_a_step() {
        let img = open();
        // Adjacent targets have no path to rebuild; step toward them.
        assert_eq!(bfs_first_step(&img, 7, 7, 3, (4, 6)), Some((1, 0)));
        assert_eq!(bfs_first_step(&img, 7, 7, 3, (3, 5)), Some((0, -1)));
    }

    #[test]
    fn wall_forces_a_detour() {
        let mut img = open();
        for y in 1..7 {
            img[(4 * 7 + y) * 3] = 2; // vertical wall at x=4, open only at the top row
        }
        let first = bfs_first_step(&img, 7, 7, 3, (6, 6)).unwrap();
        assert_ne!(first, (1, 0), "must not walk into the wall");
        assert!(
            first == (0, -1) || first == (-1, 0),
            "detour goes up and around: {first:?}"
        );
    }

    #[test]
    fn closed_door_blocks_but_open_door_passes() {
        let mut img = open();
        for y in 0..7 {
            img[(5 * 7 + y) * 3] = 2; // wall at x=5 separates target (6,6)
        }
        let door = (5 * 7 + 6) * 3; // x=5, y=6: on the agent row, between it and the target
        img[door] = 4;
        img[door + 1] = 1;
        img[door + 2] = 1; // closed
        assert_eq!(bfs_first_step(&img, 7, 7, 3, (6, 6)), None);
        img[door + 2] = 0; // open
        assert_eq!(bfs_first_step(&img, 7, 7, 3, (6, 6)), Some((1, 0)));
    }
}

#[cfg(test)]
mod egocentric_tests {
    use super::*;

    #[test]
    fn forward_right_left_and_behind() {
        assert_eq!(primitive_egocentric(0, -2), 2);
        assert_eq!(primitive_egocentric(0, -1), 2);
        assert_eq!(primitive_egocentric(2, 0), 1);
        assert_eq!(primitive_egocentric(-2, 0), 0);
        assert_eq!(primitive_egocentric(0, 2), 0);
        assert_eq!(primitive_egocentric(1, -2), 2, "mostly ahead wins");
    }
}
