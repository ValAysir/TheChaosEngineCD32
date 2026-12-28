use crate::tuning::{self, FLASH, RELOAD};
use crate::{Actor, Dir8, Map};

/// Who provides a player's `Input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Human,
    /// The computer: see `partner::think`.
    Partner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub body: Actor,
    pub health: u8,
    /// Ticks until the player can be hurt again.
    pub immune: u8,
    /// Ticks until the next shot is allowed.
    pub reload: u8,
    /// Whether the fire control was held on the last tick.
    pub firing: bool,
    /// Ticks left out of the game after losing all health; 0 while playing.
    pub out: u8,
    pub control: Control,
    /// Ticks a computer partner has been off the screen.
    pub away: u8,
}

impl Player {
    pub(crate) fn new(body: Actor, control: Control) -> Player {
        Player { body, health: tuning::PLAYER_HEALTH, immune: 0, reload: 0, firing: false, out: 0, control, away: 0 }
    }

    pub fn standing(&self) -> bool {
        self.out == 0
    }

    /// True for the first few ticks after a shot.
    pub fn flash(&self) -> bool {
        self.reload > RELOAD - FLASH
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        self.body.words().into_iter().chain([
            self.health.into(),
            self.immune.into(),
            self.reload.into(),
            self.firing.into(),
            self.out.into(),
            self.away.into(),
            i64::from(self.control == Control::Partner),
        ])
    }
}

/// A place next to someone: walked there, so it is never inside a wall.
pub(crate) fn beside(map: &Map, other: &Actor) -> Actor {
    let mut body = other.clone();
    body.walking_ticks = 0;
    for dir in [Dir8::E, Dir8::W, Dir8::S, Dir8::N] {
        body.walk(map, dir, tuning::BESIDE);
        if (body.x - other.x).abs().max((body.y - other.y).abs()) >= tuning::BESIDE / 2 {
            break;
        }
    }
    body
}
