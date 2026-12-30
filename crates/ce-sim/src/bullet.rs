use crate::tuning::{BOX, GUN, LOB_REACH};
use crate::{Actor, Dir8, Map};

/// Fractions of a pixel that speeds are given in.
pub(crate) const FINE: i32 = 256;

/// Which pictures show a shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pictures {
    /// 8x8.
    Small,
    /// 16x16, among the bursts.
    Large,
    /// Of the gun emplacement: three for each direction.
    Shell,
    /// Of the monster of this kind.
    Monster(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub from: Pictures,
    pub first: u8,
    /// Pictures shown in turn.
    pub frames: u8,
    /// Whether there is one for each direction instead, clockwise from up.
    pub turns: bool,
    /// Pictures that follow behind, this many pixels apart.
    pub tail: [Option<u8>; 4],
    pub gap: u8,
}

impl Look {
    pub(crate) const fn new(from: Pictures, first: u8, frames: u8) -> Look {
        Look { from, first, frames, turns: false, tail: [None; 4], gap: 0 }
    }

    pub(crate) const fn turning(from: Pictures, first: u8) -> Look {
        Look { turns: true, ..Look::new(from, first, 1) }
    }
}

/// `x`, `y` is its centre in map pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bullet {
    pub x: i32,
    pub y: i32,
    /// Its place inside that pixel, and what it moves each tick.
    pub(crate) rest: (i32, i32),
    pub(crate) speed: (i32, i32),
    pub dir: Dir8,
    /// Of the floor that the shooter stood on.
    pub height: u8,
    pub life: u8,
    /// Ticks since it was fired.
    pub age: u8,
    /// The player who fired it; `None` for a monster.
    pub by: Option<usize>,
    pub damage: u8,
    pub look: Look,
    pub(crate) pierces: bool,
    /// Monsters that it has gone through.
    pub(crate) through: Vec<u32>,
    /// It began inside a wall and has not come out yet.
    pub(crate) inside: bool,
    /// Thrown over everything, for this many ticks in all; harmless until it lands.
    pub(crate) lob: Option<u8>,
    /// Flies above the scenery.
    pub(crate) over: bool,
    /// From something that was thrown: it hits nodes however high they stand. Never changes.
    pub(crate) dropped: bool,
}

impl Bullet {
    /// Moves one tick; false once it has expired or hit something.
    pub(crate) fn advance(&mut self, map: &Map) -> bool {
        let along = |at: i32, rest: i32, speed: i32| {
            let sum = rest + speed;
            (at + sum.div_euclid(FINE), sum.rem_euclid(FINE))
        };
        (self.x, self.rest.0) = along(self.x, self.rest.0, self.speed.0);
        (self.y, self.rest.1) = along(self.y, self.rest.1, self.speed.1);
        self.life = self.life.saturating_sub(1);
        self.age = self.age.saturating_add(1);
        if self.lob.is_some() {
            return self.life > 0;
        }
        let stopped = !self.over && map.stops_shot(self.x, self.y, self.height);
        self.inside &= stopped;
        self.life > 0 && (!stopped || self.inside)
    }

    /// How high it is drawn above its place on the floor.
    pub fn rise(&self) -> i32 {
        let held = if self.by.is_some() && !self.over { GUN } else { 0 };
        self.lob.map_or(held, |all| {
            let (t, all) = (i32::from(self.age), i32::from(all).max(1));
            (t * (all - t) * 160 / (all * all)).max(0)
        })
    }

    /// Whether it strikes a person here.
    pub(crate) fn meets(&self, person: &Actor) -> bool {
        let (dx, dy) = (self.x - person.x, self.y - person.y);
        match self.lob {
            Some(_) => {
                let (cx, cy) = person.centre();
                (self.x - cx).abs() <= LOB_REACH && (self.y - cy).abs() <= LOB_REACH
            }
            None => (BOX.0..BOX.0 + BOX.2).contains(&dx) && (6..BOX.1 + BOX.3).contains(&dy),
        }
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> + '_ {
        let (rest, speed) = (self.rest, self.speed);
        [self.x, self.y, rest.0, rest.1, speed.0, speed.1, self.height.into(), self.life.into(), self.age.into()]
            .into_iter()
            .map(i64::from)
            .chain([self.by.map_or(-1, |i| i as i64), self.damage.into(), self.look.first.into(), self.inside.into()])
            .chain([self.lob.map_or(-1, i64::from), self.pierces.into(), self.over.into(), self.dir.index() as i64])
            .chain(self.through.iter().map(|&i| i.into()))
    }
}
