use crate::{tuning, Few};
use ce_data::shop::{Ability, Growth};
use ce_data::weapons::Volley;

/// What one character carries from level to level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Member {
    /// The most stamina this character can have.
    pub stamina: u8,
    /// Counting the one being played.
    pub lives: u8,
    pub special: u8,
    pub score: u32,
    /// Weapon power-ups collected or bought.
    pub power: u8,
    /// How far everything else can be raised.
    pub skill: u8,
    pub speed: u8,
    pub wisdom: u8,
    /// Which of the character's abilities it has: a bit for each, in the kit's order.
    pub owned: u8,
    /// The one ready to use, in the same order.
    pub chosen: u8,
    /// Its share of the treasure so far.
    pub money: u32,
}

/// How hard the game is made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Difficulty {
    /// Nobody loses a life, and monsters and their shots are slower.
    Easy,
    #[default]
    Normal,
    /// There are more monsters.
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn easy(self) -> bool {
        self == Difficulty::Easy
    }

    pub fn hard(self) -> bool {
        self == Difficulty::Hard
    }
}

/// The characters, and the treasure they share until the level is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Party {
    /// Of the game that they play, from its first level to the last.
    pub difficulty: Difficulty,
    pub members: Few<Member>,
    pub treasure: u32,
}

/// What a character is like: this never changes in play.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Kit {
    /// At the start.
    pub stamina: u8,
    /// The most of everything, by skill.
    pub growth: Vec<Growth>,
    /// Those it can have; it starts with the first.
    pub abilities: Vec<Ability>,
    /// What it fires, by power.
    pub weapon: Vec<Volley>,
}

impl Kit {
    /// The character at the start of the game.
    pub fn member(&self, lives: u8) -> Member {
        let first = self.first();
        Member { stamina: self.stamina, speed: first.speed, wisdom: first.wisdom, owned: 1, ..Member::plain(self.stamina, lives) }
    }

    fn first(&self) -> Growth {
        self.growth.first().copied().unwrap_or(Growth { power: 0, abilities: 1, stamina: self.stamina, speed: tuning::SPEED, wisdom: tuning::WISDOM })
    }

    /// The most that this skill allows.
    pub fn limits(&self, skill: u8) -> Growth {
        self.growth.get(usize::from(skill)).or(self.growth.last()).copied().unwrap_or(self.first())
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> + '_ {
        let weapon = self.weapon.iter().flat_map(|v| [v.shots, v.damage, v.image]);
        weapon.chain(self.abilities.iter().map(|&a| a as u8)).map(i64::from)
    }
}

impl Member {
    pub(crate) fn plain(stamina: u8, lives: u8) -> Member {
        Member {
            stamina,
            lives,
            special: 0,
            score: 0,
            power: 0,
            skill: 0,
            speed: tuning::SPEED,
            wisdom: tuning::WISDOM,
            owned: 0,
            chosen: 0,
            money: 0,
        }
    }

    pub fn owns(&self, n: usize) -> bool {
        n < 8 && self.owned >> n & 1 == 1
    }

    /// The same history with another character: what was added stays added.
    pub(crate) fn turned(&self, from: &Kit, to: &Kit) -> Member {
        let (was, is) = (from.first(), to.first());
        let moved = |now: u8, was: u8, is: u8, most: u8| (now + is).saturating_sub(was).clamp(1, most);
        Member {
            stamina: moved(self.stamina, from.stamina, to.stamina, 200),
            speed: moved(self.speed, was.speed, is.speed, tuning::MOST_SPEED),
            wisdom: moved(self.wisdom, was.wisdom, is.wisdom, tuning::MOST_WISDOM),
            ..*self
        }
    }

    pub(crate) fn words(self) -> [i64; 11] {
        let small = [self.stamina, self.lives, self.special, self.power, self.skill, self.speed, self.wisdom, self.owned, self.chosen];
        let mut all = [0; 11];
        for (word, value) in all.iter_mut().zip(small.map(i64::from).into_iter().chain([self.score.into(), self.money.into()])) {
            *word = value;
        }
        all
    }
}

impl Party {
    pub fn new(stamina: impl Into<Few<u8>>, lives: u8) -> Party {
        Party { members: stamina.into().map(|stamina| Member::plain(stamina, lives)), treasure: 0, difficulty: Difficulty::Normal }
    }

    pub fn of<'a>(kits: impl Into<Few<&'a Kit>>, lives: u8) -> Party {
        Party { members: kits.into().map(|kit| kit.member(lives)), treasure: 0, difficulty: Difficulty::Normal }
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        let members = self.members;
        (0..members.len()).flat_map(move |i| members[i].words()).chain([self.treasure.into(), self.difficulty as i64])
    }
}

impl Default for Party {
    fn default() -> Party {
        Party::new([tuning::STAMINA; 2], tuning::LIVES)
    }
}
