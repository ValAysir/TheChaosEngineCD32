//! What can be bought, for how much and by whom.

use super::Interlude;
use crate::{tuning, Control, Dir8};
use ce_data::shop::SKILLS;

/// Skill rises only when the rest has reached this much of what it allows, in percent.
const READY: u32 = 85;
/// Points of stamina that are sold at once.
const STAMINA: u8 = 5;

/// Everything on the screen that can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    Life,
    Skill,
    Stamina,
    Speed,
    Wisdom,
    /// As much of all these as there is money for.
    All,
    WeaponPower,
    SpecialPower,
    /// By its place in the kit.
    Ability(u8),
    Exit,
}

/// Why something is not sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refusal {
    Money,
    /// There is no more of it at all.
    Most,
    /// More skill is needed first.
    Skill,
    /// Everything else has to be raised before skill.
    NotReady,
    /// It is only for characters that the computer plays.
    Computer,
}

/// Those at the left, from the top.
const COLUMN: [Item; 7] = [Item::Life, Item::Skill, Item::Stamina, Item::Speed, Item::Wisdom, Item::All, Item::SpecialPower];

impl Item {
    /// What is next to it that way; `abilities` is how many the character could have.
    pub(super) fn next(self, dir: Dir8, abilities: usize) -> Item {
        let (dx, dy) = dir.step();
        let row = |at: usize| COLUMN[at.min(COLUMN.len() - 1)];
        let last = Item::Ability(abilities.saturating_sub(1) as u8);
        if let Some(at) = COLUMN.iter().position(|&i| i == self) {
            return match (dx, dy) {
                (_, 1) => row(at + 1),
                (_, -1) => row(at.saturating_sub(1)),
                (1, _) => match self {
                    Item::SpecialPower if abilities > 0 => Item::Ability(0),
                    Item::SpecialPower => Item::Exit,
                    _ => Item::WeaponPower,
                },
                _ => self,
            };
        }
        match (self, dx, dy) {
            (Item::WeaponPower, _, -1) => Item::Wisdom,
            (Item::WeaponPower, _, 1) if abilities > 0 => Item::Ability(0),
            (Item::WeaponPower, _, 1) => Item::SpecialPower,
            (Item::WeaponPower, -1, _) => Item::All,
            (Item::WeaponPower, 1, _) => Item::Exit,
            (Item::Exit, _, 1) if abilities > 0 => last,
            (Item::Exit, _, -1) => Item::Wisdom,
            (Item::Exit, -1, _) => Item::WeaponPower,
            (Item::Ability(n), 0, -1) => if n < 2 { Item::WeaponPower } else { Item::Exit },
            (Item::Ability(0), -1, _) => Item::SpecialPower,
            (Item::Ability(n), -1, _) => Item::Ability(n - 1),
            (Item::Ability(n), 1, _) => if usize::from(n) + 1 < abilities { Item::Ability(n + 1) } else { Item::Exit },
            _ => self,
        }
    }
}

impl Interlude {
    /// What one of these costs; nothing for the levers.
    pub fn price(&self, i: usize, item: Item) -> Option<u16> {
        let p = &self.prices;
        Some(match item {
            Item::Life => p.life,
            Item::Skill => p.skill,
            Item::Stamina => p.stamina,
            Item::Speed => p.speed,
            Item::Wisdom => p.wisdom,
            Item::WeaponPower => p.weapon,
            Item::SpecialPower => p.special,
            Item::Ability(n) => p.abilities[self.kits[i].abilities.get(usize::from(n))?.index()],
            Item::All | Item::Exit => return None,
        })
    }

    /// Whether character `i` could have one of these now.
    pub fn check(&self, i: usize, item: Item) -> Result<(), Refusal> {
        let (m, limits) = (&self.party.members[i], self.kits[i].limits(self.party.members[i].skill));
        let top = self.kits[i].limits(u8::MAX);
        let room = |has: u8, limit: u8, most: u8| match has {
            _ if has < limit => Ok(()),
            _ if has < most => Err(Refusal::Skill),
            _ => Err(Refusal::Most),
        };
        match item {
            // Nobody loses one.
            Item::Life if self.party.difficulty.easy() => Err(Refusal::Most),
            Item::Life if m.lives >= tuning::MOST_LIVES => Err(Refusal::Most),
            Item::Skill if usize::from(m.skill) + 1 >= SKILLS => Err(Refusal::Most),
            Item::Skill if !self.ready_for_skill(i) => Err(Refusal::NotReady),
            Item::Stamina => room(m.stamina, limits.stamina, top.stamina),
            Item::Speed => room(m.speed, limits.speed, top.speed),
            Item::Wisdom if self.controls[i] == Control::Human => Err(Refusal::Computer),
            Item::Wisdom => room(m.wisdom, limits.wisdom, top.wisdom),
            Item::WeaponPower => room(m.power, limits.power, top.power),
            Item::SpecialPower if m.special >= tuning::MOST_SPECIAL => Err(Refusal::Most),
            Item::Ability(n) if m.owns(n.into()) || usize::from(n) >= self.kits[i].abilities.len() => Err(Refusal::Most),
            Item::Ability(_) => room(self.owned(i), limits.abilities, u8::MAX),
            _ => Ok(()),
        }?;
        let price = self.price(i, item).unwrap_or(0);
        if m.money < price.into() { Err(Refusal::Money) } else { Ok(()) }
    }

    /// How many abilities character `i` has.
    fn owned(&self, i: usize) -> u8 {
        (0..self.kits[i].abilities.len()).filter(|&n| self.party.members[i].owns(n)).count() as u8
    }

    /// Whether everything else is close enough to what this skill allows.
    fn ready_for_skill(&self, i: usize) -> bool {
        let (m, limits) = (&self.party.members[i], self.kits[i].limits(self.party.members[i].skill));
        let mut all = vec![
            (m.stamina, limits.stamina),
            (m.speed, limits.speed),
            (self.owned(i), limits.abilities),
            (m.power, limits.power),
        ];
        if self.controls[i] == Control::Partner {
            all.push((m.wisdom, limits.wisdom));
        }
        let part = |(has, most): (u8, u8)| if most == 0 { 100 } else { (u32::from(has) * 100 / u32::from(most)).min(100) };
        let count = all.len() as u32;
        all.into_iter().map(part).sum::<u32>() >= READY * count
    }

    pub(super) fn buy(&mut self, i: usize, item: Item) -> Result<(), Refusal> {
        if item == Item::All {
            return self.buy_all(i);
        }
        self.check(i, item)?;
        let price = self.price(i, item).unwrap_or(0);
        let limits = self.kits[i].limits(self.party.members[i].skill);
        let m = &mut self.party.members[i];
        match item {
            Item::Life => m.lives += 1,
            Item::Skill => m.skill += 1,
            Item::Stamina => m.stamina = m.stamina.saturating_add(STAMINA).min(limits.stamina),
            Item::Speed => m.speed += 1,
            Item::Wisdom => m.wisdom += 1,
            Item::WeaponPower => m.power += 1,
            Item::SpecialPower => m.special += 1,
            Item::Ability(n) => m.owned |= 1 << n,
            Item::All | Item::Exit => {}
        }
        m.money -= u32::from(price);
        Ok(())
    }

    /// One of each in turn, for as long as anything can be bought.
    fn buy_all(&mut self, i: usize) -> Result<(), Refusal> {
        let attributes = [Item::Skill, Item::Speed, Item::Stamina, Item::WeaponPower, Item::Wisdom];
        let mut result = Err(Refusal::Money);
        while attributes.iter().filter(|&&item| self.buy(i, item).is_ok()).count() > 0 {
            result = Ok(());
        }
        if result.is_err() && !attributes.iter().any(|&item| self.check(i, item) == Err(Refusal::Money)) {
            return Err(Refusal::Most);
        }
        result
    }
}
