//! What made a noise in the last step. Only that it did: how it sounds is up to whoever listens.

use crate::World;
use ce_data::shop::Ability;

/// More at once could not be told apart.
const MOST: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noise {
    /// A monster fires a shot of this type.
    Shot(u8),
    /// A shot hits a monster.
    Struck,
    /// Something is destroyed or goes off.
    Small,
    Middle,
    Large,
    /// A node starts up; and that opens a way out.
    Node,
    Exits,
    Coin,
    /// Something comes out of a den.
    Spawn,
    /// What a level's own scenery makes, by its number in the table of effects.
    Table(u8),
    /// Which pickup, counted from the first pickup tile.
    Pickup(u8),
    Ability(Ability),
    /// Dynamite begins to burn.
    Fuse,
    /// This player is hurt, or falls.
    Hurt(usize),
    Down(usize),
    /// Nobody can go on.
    Over,
    /// A level begins, with more than one character or with only one.
    Begin { all: bool },
    /// Out of the level; and out of its whole world.
    LevelDone,
    WorldDone,
}

impl World {
    /// Those of the last step.
    pub fn noises(&self) -> &[Noise] {
        &self.noises
    }

    pub(crate) fn noise(&mut self, noise: Noise) {
        // The same twice in one step is only louder.
        if self.noises.len() < MOST && !self.noises.contains(&noise) {
            self.noises.push(noise);
        }
    }
}
