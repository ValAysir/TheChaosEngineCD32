use crate::tuning::{BOX, ROUND_CORNERS, STEP_TICKS, WIDE};
use crate::{Dir8, Map};

/// A character. `x`, `y` is the sprite's top-left in map pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub x: i32,
    pub y: i32,
    pub height: u8,
    pub facing: Dir8,
    pub walking_ticks: u32,
    /// Players are two cells wide to the scenery, all others one. Never changes.
    pub(crate) wide: bool,
}

impl Actor {
    pub(crate) fn new(map: &Map, start: (i32, i32)) -> Actor {
        let mut actor = Actor { x: start.0, y: start.1, height: 0, facing: Dir8::S, walking_ticks: 0, wide: false };
        let (cx, cy) = actor.centre();
        actor.height = map.at(cx, cy).map_or(0, |c| c.height);
        actor
    }

    pub(crate) fn player(map: &Map, start: (i32, i32)) -> Actor {
        Actor { wide: true, ..Actor::new(map, start) }
    }

    /// One like it with its box in line with a cell; a wide one covers the next cell too.
    pub(crate) fn on_cell(&self, map: &Map, x: i32, y: i32) -> Actor {
        let (left, _) = self.breadth();
        // A player's box is in the middle of its two cells.
        let left = if self.wide { 0 } else { left };
        Actor { wide: self.wide, facing: self.facing, ..Actor::new(map, (x * 16 - left, y * 16 - BOX.1)) }
    }

    /// Left and width of its box where it meets the scenery, from its `x`.
    pub(crate) fn breadth(&self) -> (i32, i32) {
        if self.wide { WIDE } else { (BOX.0, BOX.2) }
    }

    /// Columns to look at to see every cell that its box covers.
    pub(crate) fn columns(&self) -> [i32; 3] {
        let (left, width) = self.breadth();
        [0, width / 2, width - 1].map(|n| self.x + left + n)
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

    /// The cell under its centre, and its height; for a wide one the left of the two that it
    /// covers most.
    pub(crate) fn cell(&self) -> (i32, i32, u8) {
        let (x, y) = self.centre();
        let x = if self.wide { x - 8 } else { x };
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

    /// Moves one pixel along one axis if its leading edge allows it.
    pub(crate) fn nudge(&mut self, map: &Map, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        let ([left, middle, right], top) = (self.columns(), self.y + BOX.1);
        let bottom = top + BOX.3 - 1;
        let edge = match (dx, dy) {
            (1, _) => [(right + dx, top), (right + dx, bottom), (right + dx, bottom)],
            (-1, _) => [(left + dx, top), (left + dx, bottom), (left + dx, bottom)],
            (_, 1) => [left, middle, right].map(|x| (x, bottom + dy)),
            _ => [left, middle, right].map(|x| (x, top + dy)),
        };
        // As in the original, players step from stairs to floor of any height only up or down them.
        let stairs = match (self.wide, dy) {
            (true, 0) => false,
            (true, _) => map.is_stairs(middle, if dy < 0 { top } else { bottom }),
            _ => [left, middle, right].into_iter().any(|x| map.is_stairs(x, top) || map.is_stairs(x, bottom)),
        };
        let (mut height, mut floor) = (self.height, None);
        for (px, py) in edge {
            match map.enter(px, py, self.height, stairs) {
                // Half on stairs and half beside them, a player stays on the floor.
                Some(h) if self.wide && !map.is_stairs(px, py) => floor = Some(h),
                Some(h) if h != self.height => height = h,
                Some(_) => {}
                None => return,
            }
        }
        self.x += dx;
        self.y += dy;
        self.height = floor.unwrap_or(height);
    }

    /// Which way to edge past the corner that someone walking straight in this direction is
    /// caught on; nothing if there is no way on close by.
    pub(crate) fn round_corner(&self, map: &Map, dir: Dir8) -> Option<Dir8> {
        let (dx, dy) = dir.step();
        if dx != 0 && dy != 0 {
            return None;
        }
        let goes = |body: &mut Actor, (dx, dy): (i32, i32)| {
            let was = (body.x, body.y);
            body.nudge(map, dx, dy);
            was != (body.x, body.y)
        };
        let sides = if dx == 0 { [Dir8::W, Dir8::E] } else { [Dir8::N, Dir8::S] };
        let far = |side: &Dir8| {
            let mut body = self.clone();
            (1..=ROUND_CORNERS).find_map(|n| {
                if !goes(&mut body, side.step()) {
                    return Some(None);
                }
                goes(&mut body.clone(), (dx, dy)).then_some(Some(n))
            })
        };
        if goes(&mut self.clone(), (dx, dy)) {
            return None;
        }
        sides.into_iter().filter_map(|side| Some((far(&side)??, side))).min_by_key(|&(n, _)| n).map(|(_, side)| side)
    }

    pub(crate) fn words(&self) -> [i64; 5] {
        [self.x.into(), self.y.into(), self.height.into(), self.facing.index() as i64, self.walking_ticks.into()]
    }
}
