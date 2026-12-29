//! Between two levels: the treasure is shared out, the fallen are bought back, and there is a
//! shop after every second level. Driven by the same inputs as a level, tick by tick.

mod shop;
#[cfg(test)]
mod tests;

use crate::{tuning, Control, Dir8, Few, Input, Kit, Member, Party, World};
use ce_data::shop::Prices;
pub use shop::{Item, Refusal};

/// The shortest time for which the bonus shows, and how long an answer stays in the shop.
const BONUS_TICKS: u16 = 50;
const SAID_TICKS: u16 = 75;
/// Ticks before a new screen listens to anything but directions.
const SETTLE: u16 = 20;
/// Holding a direction moves on after this long, then this often.
const REPEAT: (u16, u16) = (18, 7);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Bonus,
    /// This one has no life left.
    Revive(usize),
    /// This one's things are bought.
    Shop(usize),
    Done,
}

#[derive(Debug, Clone, Hash)]
pub struct Interlude {
    party: Party,
    kits: Vec<Kit>,
    controls: Few<Control>,
    prices: Prices,
    /// The treasure of the level, and what each got of it.
    treasure: u32,
    shares: Few<u32>,
    made: Few<u32>,
    /// By `Deed`: what each did, and what there was.
    tally: Few<[u16; 6]>,
    to_do: [u16; 6],
    has_shop: bool,
    phase: Phase,
    /// In this phase.
    ticks: u16,
    cursor: Item,
    /// The answer so far about buying a life.
    yes: bool,
    /// What the shop says about the last thing tried, and for how long.
    said: Option<(Item, Result<(), Refusal>)>,
    said_ticks: u16,
    /// Each player's controls on the last tick, and for how long they have held one direction.
    last: Few<Keys>,
    holding: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Keys {
    walk: Option<Dir8>,
    fire: bool,
    special: bool,
}

impl Keys {
    fn of(input: &Input) -> Keys {
        // Either stick will do.
        Keys { walk: input.walk.or(input.aim), fire: input.fire, special: input.special }
    }
}

/// Whether the shop is open after this level.
pub fn shop_after(letter: char) -> bool {
    (letter as u32).wrapping_sub('A' as u32) % 2 == 1
}

/// Shares out so that nothing is lost: by what each did if only people play, else equally.
fn split(treasure: u32, made: Few<u32>, people: bool) -> Few<u32> {
    let all: u64 = made.iter().map(|&m| u64::from(m)).sum();
    let count = made.len() as u32;
    if !people || all == 0 {
        return Few::from_fn(made.len(), |i| treasure / count + u32::from((i as u32) < treasure % count));
    }
    let mut shares = made.map(|m| (u64::from(treasure) * u64::from(m) / all) as u32);
    let last = shares.len() - 1;
    shares[last] = treasure - shares[..last].iter().sum::<u32>();
    shares
}

impl Interlude {
    /// After a level that has been finished.
    pub fn after(world: &World, letter: char, prices: Prices) -> Interlude {
        let control = |i: usize| world.players.get(i).map_or(Control::Partner, |p| p.control);
        let party = world.leave_with();
        let count = party.members.len();
        let made = Few::from_fn(count, |i| party.members[i].score.saturating_sub(world.brought.members[i].score));
        let kits = (0..count).map(|i| world.kits.get(i).cloned().unwrap_or_default()).collect();
        let mut it = Interlude::new(party, made, kits, Few::from_fn(count, control), shop_after(letter), prices);
        it.tally = Few::from_fn(count, |i| world.players.get(i).map_or([0; 6], |p| p.tally));
        it.to_do = world.to_do();
        it
    }

    fn new(mut party: Party, made: Few<u32>, kits: Vec<Kit>, controls: Few<Control>, has_shop: bool, prices: Prices) -> Interlude {
        let found = std::mem::take(&mut party.treasure);
        // Each of three is to get what they would in a game of two.
        let (more, than) = tuning::MONEY_FOR_THREE;
        let treasure = if made.len() > 2 { found.saturating_mul(more) / than } else { found };
        let shares = split(treasure, made, controls.iter().all(|&c| c == Control::Human));
        for (member, &share) in party.members.iter_mut().zip(shares.iter()) {
            member.money = member.money.saturating_add(share);
        }
        // Nothing that is held as the level ends counts here.
        let held = Keys { walk: None, fire: true, special: true };
        Interlude {
            party,
            kits,
            controls,
            prices,
            treasure,
            shares,
            made,
            tally: made.map(|_| [0; 6]),
            to_do: [0; 6],
            has_shop,
            phase: Phase::Bonus,
            ticks: 0,
            cursor: Item::Skill,
            yes: true,
            said: None,
            said_ticks: 0,
            last: made.map(|_| held),
            holding: 0,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn done(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Everyone as they go on to the next level.
    pub fn party(&self) -> Party {
        self.party
    }

    pub fn treasure(&self) -> u32 {
        self.treasure
    }

    /// What each got of the treasure, and the points that each made.
    pub fn shares(&self) -> Few<u32> {
        self.shares
    }

    pub fn made(&self) -> Few<u32> {
        self.made
    }

    /// What each did, by `Deed`, and how much of that there was on the level.
    pub fn tally(&self) -> (Few<[u16; 6]>, [u16; 6]) {
        (self.tally, self.to_do)
    }

    /// Whether a life is about to be bought.
    pub fn yes(&self) -> bool {
        self.yes
    }

    pub fn ticks(&self) -> u16 {
        self.ticks
    }

    pub fn cursor(&self) -> Item {
        self.cursor
    }

    /// What became of the last thing tried, for as long as that shows.
    pub fn said(&self) -> Option<(Item, Result<(), Refusal>)> {
        self.said
    }

    pub fn kit(&self, i: usize) -> &Kit {
        &self.kits[i]
    }

    /// How many characters there are.
    pub fn count(&self) -> usize {
        self.controls.len()
    }

    fn many_people(&self) -> bool {
        self.controls.iter().filter(|&&c| c == Control::Human).count() > 1
    }

    /// Someone joins or leaves. Whoever remains can always go on.
    pub fn set_control(&mut self, i: usize, control: Control) {
        if let Some(c) = self.controls.get_mut(i) {
            *c = control;
        }
        // Whatever they were holding does not count.
        self.last = self.controls.map(|_| Keys { walk: None, fire: true, special: true });
    }

    /// The player whose controls count for character `i`.
    pub fn driver(&self, i: usize) -> usize {
        let person = |&i: &usize| self.controls[i] == Control::Human;
        Some(i).filter(person).or_else(|| (0..self.count()).find(person)).unwrap_or(i)
    }

    pub fn step(&mut self, inputs: &[Input]) {
        self.ticks = self.ticks.saturating_add(1);
        self.said_ticks = self.said_ticks.saturating_sub(1);
        if self.said_ticks == 0 {
            self.said = None;
        }
        let keys: Few<Keys> = Few::from_fn(self.count(), |i| Keys::of(&inputs.get(i).copied().unwrap_or_default()));
        let last = std::mem::replace(&mut self.last, keys);
        let ready = self.ticks > SETTLE;
        let fire = |i: usize| ready && keys[i].fire && !last[i].fire;
        let special = |i: usize| ready && keys[i].special && !last[i].special;
        let controls = self.controls;
        let people = || (0..controls.len()).filter(move |&i| controls[i] == Control::Human);
        let anyone = |pressed: &dyn Fn(usize) -> bool| people().any(pressed);
        match self.phase {
            Phase::Bonus if self.ticks >= BONUS_TICKS && anyone(&fire) => self.to_revival(0),
            Phase::Revive(i) => {
                let turned = |dir: Dir8| dir.step().0;
                let moved = people().filter_map(|i| keys[i].walk.map(turned)).find(|&dx| dx != 0);
                let (yes, no) = (anyone(&fire), anyone(&special));
                let refuse = self.may_refuse(i);
                self.yes = self.can_revive(i) && (!refuse || moved.map_or(self.yes, |dx| dx < 0));
                if yes || no && refuse {
                    if yes && self.yes {
                        self.revive(i);
                    }
                    self.to_revival(i + 1);
                }
            }
            Phase::Shop(i) => {
                let d = self.driver(i);
                self.holding = if keys[d].walk == last[d].walk { self.holding.saturating_add(1) } else { 0 };
                let again = self.holding >= REPEAT.0 && (self.holding - REPEAT.0) % REPEAT.1 == 0;
                if let Some(dir) = keys[d].walk.filter(|_| self.holding == 0 || again) {
                    self.cursor = self.cursor.next(dir, self.kits[i].abilities.len());
                }
                if special(d) || fire(d) && self.cursor == Item::Exit {
                    self.to_shop(i + 1);
                } else if fire(d) {
                    let result = self.buy(i, self.cursor);
                    self.said = Some((self.cursor, result));
                    self.said_ticks = SAID_TICKS;
                }
            }
            Phase::Bonus | Phase::Done => {}
        }
    }

    fn go(&mut self, phase: Phase) {
        self.phase = phase;
        (self.ticks, self.holding, self.said, self.cursor) = (0, 0, None, Item::Skill);
    }

    /// Asks about the next one without a life, from `from` on, as long as somebody has one.
    fn to_revival(&mut self, from: usize) {
        let members = self.party.members;
        let lost = (from..members.len()).find(|&i| members[i].lives == 0);
        match lost.filter(|_| members.iter().any(|m| m.lives > 0)) {
            Some(i) => {
                self.go(Phase::Revive(i));
                self.yes = self.can_revive(i);
            }
            None => self.to_shop(0),
        }
    }

    /// The shop for character `i` or whoever is next; those without a life have no use for it.
    fn to_shop(&mut self, i: usize) {
        let next = (i..self.count()).find(|&i| self.has_shop && self.party.members[i].lives > 0);
        self.go(next.map_or(Phase::Done, Phase::Shop));
    }

    /// With one person playing, there is no choice.
    pub fn may_refuse(&self, i: usize) -> bool {
        self.many_people() || !self.can_revive(i)
    }

    pub fn can_revive(&self, _i: usize) -> bool {
        let all = self.party.members.iter().fold(0u32, |sum, m| sum.saturating_add(m.money));
        all >= self.prices.life.into()
    }

    /// Who pays for character `i`, after what he has himself: of those who go on, whoever has most.
    pub fn payer(&self, i: usize) -> Option<usize> {
        let m = |n: usize| &self.party.members[n];
        (0..self.count()).filter(|&n| n != i).max_by_key(|&n| (m(n).lives > 0, m(n).money, self.count() - n))
    }

    pub fn life_price(&self) -> u16 {
        self.prices.life
    }

    /// Buys a life with their own money first, then with that of whoever pays, then with anybody's.
    fn revive(&mut self, i: usize) {
        if !self.can_revive(i) {
            return;
        }
        let price = u32::from(self.prices.life);
        let own = self.party.members[i].money.min(price);
        self.party.members[i].money -= own;
        let mut open = price - own;
        let last = (0..self.count()).filter(|&n| Some(n) != self.payer(i));
        for n in self.payer(i).into_iter().chain(last).collect::<Vec<_>>() {
            let part = self.party.members[n].money.min(open);
            self.party.members[n].money -= part;
            open -= part;
        }
        self.party.members[i].lives = 1;
    }

    pub fn member(&self, i: usize) -> &Member {
        &self.party.members[i]
    }
}
