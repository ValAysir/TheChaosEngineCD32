use crate::tuning::BULLET_SPEED;
use crate::{Dir8, Map};

/// `x`, `y` is its centre in map pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bullet {
    pub x: i32,
    pub y: i32,
    pub dir: Dir8,
    /// Of the floor that the shooter stood on.
    pub height: u8,
    pub life: u8,
}

impl Bullet {
    /// Moves one tick; false once it has expired or hit something.
    pub(crate) fn advance(&mut self, map: &Map) -> bool {
        let (dx, dy) = self.dir.step();
        self.x += dx * BULLET_SPEED;
        self.y += dy * BULLET_SPEED;
        self.life -= 1;
        self.life > 0 && !map.stops_shot(self.x, self.y, self.height)
    }
}
