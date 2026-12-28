use crate::tuning::{BOX, STEP_TICKS};
use crate::{Dir8, Map};

/// A character. `x`, `y` is the sprite's top-left in map pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub x: i32,
    pub y: i32,
    pub height: u8,
    pub facing: Dir8,
    pub walking_ticks: u32,
}

impl Actor {
    pub(crate) fn new(map: &Map, start: (i32, i32)) -> Actor {
        let mut actor = Actor { x: start.0, y: start.1, height: 0, facing: Dir8::S, walking_ticks: 0 };
        let (cx, cy) = actor.centre();
        actor.height = map.at(cx, cy).map_or(0, |c| c.height);
        actor
    }

    /// With its box in line with a cell.
    pub(crate) fn on_cell(map: &Map, x: i32, y: i32) -> Actor {
        Actor::new(map, (x * 16 - BOX.0, y * 16 - BOX.1))
    }

    /// Which of the character's sprites to show.
    pub fn frame(&self, firing: bool) -> usize {
        let d = self.facing.index();
        match self.walking_ticks {
            _ if firing => 40 + d,
            0 => d,
            t => 8 + 4 * d + ((t - 1) / STEP_TICKS % 4) as usize,
        }
    }

    /// Centre of the collision box.
    pub fn centre(&self) -> (i32, i32) {
        (self.x + BOX.0 + BOX.2 / 2, self.y + BOX.1 + BOX.3 / 2)
    }

    /// The cell under its centre, and its height.
    pub(crate) fn cell(&self) -> (i32, i32, u8) {
        let (x, y) = self.centre();
        (x.div_euclid(16), y.div_euclid(16), self.height)
    }

    /// Each axis moves on its own, a pixel at a time, so walls can be slid along.
    pub(crate) fn walk(&mut self, map: &Map, dir: Dir8, pixels: i32) {
        self.walk_while(map, dir, pixels, |_, _| true);
    }

    /// As `walk`, but a pixel is only taken if `allowed` accepts the move from and to.
    pub(crate) fn walk_while(
        &mut self,
        map: &Map,
        dir: Dir8,
        pixels: i32,
        allowed: impl Fn((i32, i32), (i32, i32)) -> bool,
    ) {
        let (dx, dy) = dir.step();
        for _ in 0..pixels {
            for (dx, dy) in [(dx, 0), (0, dy)] {
                if allowed((self.x, self.y), (self.x + dx, self.y + dy)) {
                    self.nudge(map, dx, dy);
                }
            }
        }
    }

    /// Moves one pixel along one axis if the two leading corners allow it.
    fn nudge(&mut self, map: &Map, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        let (left, top) = (self.x + BOX.0 + dx, self.y + BOX.1 + dy);
        let (right, bottom) = (left + BOX.2 - 1, top + BOX.3 - 1);
        let corners = if dx > 0 {
            [(right, top), (right, bottom)]
        } else if dx < 0 {
            [(left, top), (left, bottom)]
        } else if dy > 0 {
            [(left, bottom), (right, bottom)]
        } else {
            [(left, top), (right, top)]
        };
        let (x, y) = (self.x + BOX.0, self.y + BOX.1);
        let now = [(x, y), (x + BOX.2 - 1, y), (x, y + BOX.3 - 1), (x + BOX.2 - 1, y + BOX.3 - 1)];
        let stairs = now.into_iter().any(|(px, py)| map.is_stairs(px, py));
        let mut height = self.height;
        for (px, py) in corners {
            match map.enter(px, py, self.height, stairs) {
                Some(h) if h != self.height => height = h,
                Some(_) => {}
                None => return,
            }
        }
        self.x += dx;
        self.y += dy;
        self.height = height;
    }

    pub(crate) fn words(&self) -> [i64; 5] {
        [self.x.into(), self.y.into(), self.height.into(), self.facing.index() as i64, self.walking_ticks.into()]
    }
}
