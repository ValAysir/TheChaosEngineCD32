use crate::tuning::{BOX, MONSTER_HEALTH, MONSTER_SPEED, STEP_TICKS, WAKE_DISTANCE};
use crate::{Actor, Dir8, Map};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monster {
    pub body: Actor,
    pub health: u8,
    /// Set once the player has come near.
    pub awake: bool,
    /// Raised when it dies; 0 for none.
    pub(crate) event: u16,
}

impl Monster {
    pub(crate) fn new(map: &Map, x: i32, y: i32) -> Monster {
        Monster { body: Actor::new(map, (x, y)), health: MONSTER_HEALTH, awake: false, event: 0 }
    }

    /// Wakes when the player is near, then heads straight for them.
    pub(crate) fn advance(&mut self, map: &Map, player: &Actor) {
        let (px, py) = player.centre();
        let (x, y) = self.body.centre();
        let (dx, dy) = (px - x, py - y);
        self.awake |= dx * dx + dy * dy <= WAKE_DISTANCE * WAKE_DISTANCE;
        match Dir8::toward(dx, dy).filter(|_| self.awake) {
            Some(dir) => {
                self.body.facing = dir;
                self.body.walk(map, dir, MONSTER_SPEED);
                self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
            }
            None => self.body.walking_ticks = 0,
        }
    }

    /// Whether a bullet at this map pixel strikes it; taller than the collision box.
    pub(crate) fn is_hit(&self, px: i32, py: i32) -> bool {
        let (x, y) = (px - self.body.x, py - self.body.y);
        (BOX.0..BOX.0 + BOX.2).contains(&x) && (4..BOX.1 + BOX.3).contains(&y)
    }

    pub(crate) fn touches(&self, other: &Actor) -> bool {
        (self.body.x - other.x).abs() < BOX.2 && (self.body.y - other.y).abs() < BOX.3
    }

    /// Which of the monster's walking sprites to show.
    pub fn frame(&self) -> usize {
        4 * self.body.facing.index() + (self.body.walking_ticks / STEP_TICKS % 4) as usize
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        self.body.words().into_iter().chain([self.health.into(), self.awake.into()])
    }
}
