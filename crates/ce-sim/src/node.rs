use crate::tuning::{BOX, NODE_FOOT};
use crate::Map;
use ce_data::contents::Object;

/// `x`, `y` is its sprite's top-left; the sprite is 16x48.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub x: i32,
    pub y: i32,
    /// Of the ground it stands on.
    pub(crate) height: u8,
    /// Nobody can ever get down to it, so it is open to shots from above. Never changes.
    pub(crate) in_pit: bool,
    pub health: u8,
    pub(crate) event: u16,
    /// For whoever activates it.
    pub(crate) points: u16,
    /// Ticks since it was activated, up to 255.
    pub age: u8,
}

impl Node {
    pub(crate) fn new(map: &Map, object: &Object) -> Node {
        // One without strength still has to be shot.
        let health = object.health.max(1);
        let (x, y) = (i32::from(object.x), i32::from(object.y));
        let height = map.at(x + 8, y + NODE_FOOT + 7).map_or(0, |c| c.height);
        Node { x, y, height, in_pit: false, health, event: object.event.into(), points: object.points, age: 0 }
    }

    pub fn active(&self) -> bool {
        self.health == 0
    }

    /// Whether shots from this height go over it, as in the original.
    pub(crate) fn is_beyond(&self, height: u8) -> bool {
        self.height != height && !(self.in_pit && height > self.height)
    }

    pub(crate) fn is_hit(&self, px: i32, py: i32) -> bool {
        !self.active() && (0..16).contains(&(px - self.x)) && (4..48).contains(&(py - self.y))
    }

    /// The middle of its foot.
    pub(crate) fn centre(&self) -> (i32, i32) {
        (self.x + 8, self.y + NODE_FOOT + 7)
    }

    /// Whether someone with their sprite here would stand in its foot.
    pub(crate) fn blocks(&self, (x, y): (i32, i32)) -> bool {
        let (dx, dy) = (x + BOX.0 - self.x, y + BOX.1 - self.y - NODE_FOOT);
        !self.active() && dx.abs() < BOX.2 && dy.abs() < 14
    }

    /// Cells that its foot covers.
    pub(crate) fn cells(&self) -> impl Iterator<Item = (i32, i32)> + use<> {
        let (x, y) = (self.x, self.y + NODE_FOOT);
        let covered = [(x, y), (x + 15, y), (x, y + 13), (x + 15, y + 13)];
        let covered = if self.active() { Vec::new() } else { covered.to_vec() };
        covered.into_iter().map(|(x, y)| (x.div_euclid(16), y.div_euclid(16)))
    }

    /// How far its machinery has come up, for drawing: 0 to 3.
    pub fn raised(&self) -> usize {
        usize::from(self.age / 6).min(3)
    }

    pub(crate) fn words(&self) -> [i64; 2] {
        [self.health.into(), self.age.into()]
    }
}

/// A walk that does not go further into a node. One already inside may leave.
pub(crate) fn clear_of(nodes: &[Node], from: (i32, i32), to: (i32, i32)) -> bool {
    nodes.iter().all(|n| !n.blocks(to) || n.blocks(from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_maps::map;
    use crate::{Actor, Dir8};

    #[test]
    fn foot_lines_up_with_the_people_beside_it() {
        let object = Object { x: 96, y: 64, kind: 7, health: 2, ..Object::default() };
        let node = Node::new(&map(&["."]), &object);
        assert_eq!(node.centre(), (104, 105));
        let person = Actor { x: 88, y: 82, height: 0, facing: Dir8::N, walking_ticks: 0, wide: false };
        assert_eq!(person.centre(), node.centre());
        assert!(node.blocks((88, 82)) && !node.blocks((72, 82)) && !node.blocks((88, 96)));
        assert_eq!(Node { health: 0, age: 200, ..node }.raised(), 3);
    }
}
