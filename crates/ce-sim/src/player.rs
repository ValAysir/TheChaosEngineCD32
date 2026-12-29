use crate::tuning::{self, FLASH, RELOAD};
use crate::{Actor, Dir8, Map, Member};

/// What the bonus screen counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Treasure,
    Node,
    Key,
    Token,
    Kill,
    /// Any other pickup.
    Pickup,
}

/// Who provides a player's `Input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Human,
    /// The computer: see `partner::think`.
    Partner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub body: Actor,
    pub health: u8,
    /// As much health as this character can have.
    pub most: u8,
    /// Counting the one being played; none once the last has been lost.
    pub lives: u8,
    pub special: u8,
    pub score: u32,
    /// Weapon power-ups collected.
    pub power: u8,
    pub skill: u8,
    pub speed: u8,
    pub wisdom: u8,
    /// Abilities, as in `Member`.
    pub owned: u8,
    pub chosen: u8,
    pub money: u32,
    /// The part of a pixel left over from the last step.
    pub(crate) stride: u8,
    /// Ticks for which the computer has wanted to shoot.
    pub(crate) alert: u8,
    /// Ticks until the computer uses an ability of its own accord again.
    pub(crate) rested: u8,
    /// What they did on this level, by `Deed`.
    pub(crate) tally: [u16; 6],
    /// Controls that were held on the last tick: ability, next.
    pub(crate) held: [bool; 2],
    /// Whose ability this person has ready instead of their own, and which of his.
    pub(crate) borrowed: Option<(u8, u8)>,
    /// Ticks for which it still shows that they were hurt.
    pub hurt: u8,
    /// Ticks until the player can be hurt again.
    pub immune: u8,
    /// Ticks until the next shot is allowed.
    pub reload: u8,
    /// Whether the fire control was held on the last tick.
    pub firing: bool,
    /// Has fallen, and waits to come back.
    pub out: bool,
    pub control: Control,
    /// Ticks a computer partner has been off the screen.
    pub away: u8,
}

impl Player {
    pub(crate) fn new(body: Actor, control: Control, member: Member) -> Player {
        Player {
            body,
            health: member.stamina,
            most: member.stamina,
            lives: member.lives,
            special: member.special,
            score: member.score,
            power: member.power,
            skill: member.skill,
            speed: member.speed,
            wisdom: member.wisdom,
            owned: member.owned,
            chosen: member.chosen,
            money: member.money,
            stride: 0,
            alert: 0,
            rested: 0,
            tally: [0; 6],
            held: [true; 2],
            borrowed: None,
            hurt: 0,
            immune: 0,
            reload: 0,
            firing: false,
            out: member.lives == 0,
            control,
            away: 0,
        }
    }

    pub(crate) fn member(&self) -> Member {
        Member {
            stamina: self.most,
            lives: self.lives,
            special: self.special,
            score: self.score,
            power: self.power,
            skill: self.skill,
            speed: self.speed,
            wisdom: self.wisdom,
            owned: self.owned,
            chosen: self.chosen,
            money: self.money,
        }
    }

    /// Back in the game at this place, with everything but health as it was.
    pub(crate) fn back_at(&self, body: Actor) -> Player {
        Player { immune: tuning::RETURN_GRACE, tally: self.tally, borrowed: self.borrowed, ..Player::new(body, self.control, self.member()) }
    }

    pub fn standing(&self) -> bool {
        !self.out
    }

    /// True for the first few ticks after a shot.
    pub fn flash(&self) -> bool {
        self.reload > RELOAD - FLASH
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        self.body.words().into_iter().chain(self.member().words()).chain([
            self.health.into(),
            self.immune.into(),
            self.reload.into(),
            self.firing.into(),
            self.out.into(),
            self.away.into(),
            self.stride.into(),
            self.alert.into(),
            self.rested.into(),
            i64::from(self.held[0]) + 2 * i64::from(self.held[1]) + self.borrowed.map_or(0, |(from, n)| 4 + 8 * i64::from(from) + 64 * i64::from(n)),
            self.hurt.into(),
            i64::from(self.control == Control::Partner),
        ]).chain(self.tally.map(i64::from))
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
