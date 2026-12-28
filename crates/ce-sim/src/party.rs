use crate::tuning;

/// What one character carries from level to level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// The most stamina this character can have.
    pub stamina: u8,
    /// Counting the one being played.
    pub lives: u8,
    pub special: u8,
    pub score: u32,
    /// Weapon power-ups collected.
    pub power: u8,
}

/// Both characters, and the treasure they share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Party {
    pub members: [Member; 2],
    pub treasure: u32,
}

impl Party {
    pub fn new(stamina: [u8; 2], lives: u8) -> Party {
        Party { members: stamina.map(|stamina| Member { stamina, lives, special: 0, score: 0, power: 0 }), treasure: 0 }
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        let members = self.members.into_iter();
        let words = |m: Member| [m.stamina.into(), m.lives.into(), m.special.into(), i64::from(m.score), m.power.into()];
        members.flat_map(words).chain([self.treasure.into()])
    }
}

impl Default for Party {
    fn default() -> Party {
        Party::new([tuning::STAMINA; 2], tuning::LIVES)
    }
}
