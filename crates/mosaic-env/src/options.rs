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
        if bx == 255 { None } else { Some((bx as i32 - 3, by as i32 - 3)) }
    };
    Some(ObjectView { direction: desc[0], key: pair(1), door: pair(4), door_state: desc[6], goal: pair(7) })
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

/// The option ids used by the learner.
pub const OPTIONS: usize = 4;
pub const GO_KEY: u8 = 0;
pub const GO_DOOR: u8 = 1;
pub const GO_GOAL: u8 = 2;
pub const WANDER: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    fn desc(key: Option<(u8, u8)>, door: Option<(u8, u8)>, door_state: u8, goal: Option<(u8, u8)>) -> Vec<u8> {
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
