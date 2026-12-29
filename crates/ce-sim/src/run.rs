//! A whole run through the game, from hiring to the last level, as one state. Two programs that
//! put the same presses in, tick by tick, have the same run: online play rests on that.

use crate::menu::{Choice, Line, List};
use crate::orders::{Orders, Pad};
use crate::{partner, tuning, Control, Dir8, Few, Hire, Input, Interlude, Kit, Noise, Party, World};
use ce_data::contents::Exit;
use ce_data::shop::Prices;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// How long "GET READY" stays at least, so that nobody who hammers a button misses it.
const READY_TICKS: u32 = 15;
/// From the end of the last life to the question what now; and the explosions after the last boss.
const LOST_TICKS: u32 = 50;
const WON_TICKS: u32 = 150;
/// Two people who both press pause mean the same.
const TOGETHER: u32 = 25;
/// Ticks after an order in which another one is for the same character.
const STAYS: u8 = 100;
/// Money for each on skipping a level.
const GIFT: u32 = 500;
/// Lines of the pause menu.
pub const RESUME: &str = "RESUME";
pub const AGAIN: &str = "TRY AGAIN";
pub const RESTART: &str = "RESTART LEVEL";
pub const LEAVE: &str = "MAIN MENU";
const LAST: char = 'P';

/// Everything that one player does in one tick. The buttons in the second half count when pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Press {
    pub input: Input,
    /// The button for the computer's ability.
    pub ask: bool,
    /// Chooses in lists.
    pub confirm: bool,
    pub pause: bool,
    /// One step back in hiring.
    pub undo: bool,
    /// This person is not there any more.
    pub gone: bool,
    /// Or there again, beside somebody at the same machine who has played on.
    pub back: bool,
}

/// How a level begins. This is what is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Start {
    pub level: char,
    pub entrance: u8,
    pub characters: Few<usize>,
    pub party: Party,
}

/// What never changes in play.
#[derive(Debug, Clone)]
pub struct Stock {
    pub kits: [Kit; 6],
    pub prices: Prices,
    pub lives: u8,
}

/// Where levels come from. The same start must always give the same world.
pub trait Levels {
    /// With all the characters on it, all but the first as the computer's; `None` if it cannot be read.
    fn world(&self, start: &Start) -> Option<World>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum End {
    /// Back from hiring, or out by the pause menu.
    Left,
    Won,
    /// A level could not be read.
    Broken,
}

#[derive(Debug, Clone)]
pub struct Play {
    /// How this level began.
    pub start: Start,
    pub world: World,
    /// The screens after a level, and where that led.
    pub between: Option<(Interlude, Exit)>,
    /// The level shows, but "GET READY" holds everything up until somebody presses a button.
    pub waits: bool,
    /// For how long.
    waited: u32,
    /// Whether this level was reached by playing, so that it ought to be saved.
    pub fresh: bool,
    pub pause: Option<List>,
    /// Who asked for the pause, and how long ago.
    paused_by: Option<usize>,
    paused: u32,
    /// Ticks since it was all over, one way or the other.
    over: u32,
    /// What people have told the computer: one for each who can, or one for whoever is alone.
    orders: Vec<Orders>,
    order: Input,
    /// By player.
    pads: Vec<Pad>,
    /// Which of the computer's characters does it.
    ordered: Option<usize>,
    /// Ticks for which he stays the one, whoever comes nearer.
    stays: u8,
    /// Buttons of all players, and the one for the computer, that were held as a menu closed:
    /// they count again once they have been let go.
    muted: Vec<bool>,
}

#[derive(Debug, Clone)]
pub enum Stage {
    Hire(Hire),
    Play(Box<Play>),
    Over(End),
}

#[derive(Debug, Clone)]
pub struct Run {
    stage: Stage,
    controls: Few<Control>,
    /// Whether they sit at different machines: one can leave without the other.
    apart: bool,
    /// At which machine each of them sits, if so.
    homes: Few<u8>,
    /// How many times a level has begun.
    begun: u32,
    stock: Arc<Stock>,
    /// Of the last step.
    noises: Vec<Noise>,
}

impl Play {
    /// Which of the computer's characters does what people tell it.
    pub fn ordered(&self) -> Option<usize> {
        self.ordered
    }

    fn resume(&mut self) {
        (self.pause, self.order) = (None, Input::default());
        self.muted.fill(true);
        self.orders.fill(Orders::default());
    }

    fn mute(&mut self, inputs: &mut [Input], asks: &mut [bool]) {
        for (input, muted) in inputs.iter_mut().zip(&mut self.muted) {
            *muted &= input.fire || input.special || input.switch || input.pad.is_some();
            if *muted {
                *input = Input { fire: false, special: false, switch: false, pad: None, ..*input };
            }
        }
        if let Some(muted) = self.muted.last_mut() {
            *muted &= asks.iter().any(|&a| a);
            asks.iter_mut().for_each(|a| *a &= !*muted);
        }
    }

    fn stop(&mut self) {
        if self.world.won() || self.pause.is_some() {
            return;
        }
        let over = self.world.game_over();
        let lines = if over {
            vec![Line::new(AGAIN).with("FROM THE START OF THIS LEVEL"), Line::new(LEAVE)]
        } else {
            vec![Line::new(RESUME), Line::new(RESTART).open(self.between.is_none()), Line::new(LEAVE)]
        };
        (self.paused, self.paused_by) = (0, None);
        self.pause = Some(List::new(lines).after(if over { 25 } else { 8 }));
    }
}

/// Any person may answer a menu.
pub fn any_of(inputs: &[Input]) -> Input {
    inputs.iter().fold(Input::default(), |a, b| Input {
        walk: a.walk.or(b.steered().walk),
        aim: a.aim.or(b.aim),
        fire: a.fire || b.fire,
        special: a.special || b.special,
        ..Input::default()
    })
}

/// Four levels to a world.
fn world_of(letter: char) -> u32 {
    (letter as u32).saturating_sub('A' as u32) / 4
}

/// What is heard on the way from one level to another.
fn farewell(from: char, to: char) -> Noise {
    if world_of(from) == world_of(to) { Noise::LevelDone } else { Noise::WorldDone }
}

impl Run {
    /// From choosing the characters on.
    pub fn hire(controls: impl Into<Few<Control>>, apart: bool, stock: Arc<Stock>) -> Run {
        let controls = controls.into();
        let homes = Few::from_fn(controls.len(), |i| i as u8);
        Run { stage: Stage::Hire(Hire::new(controls)), controls, apart, homes, begun: 0, stock, noises: Vec::new() }
    }

    /// Going on with a level. There is a control for each of its characters.
    pub fn resume(start: Start, controls: impl Into<Few<Control>>, apart: bool, stock: Arc<Stock>, levels: &dyn Levels) -> Run {
        let mut run = Run::hire(controls, apart, stock);
        run.enter(start, false, levels);
        run
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    #[cfg(test)]
    pub(crate) fn stage_mut(&mut self) -> &mut Stage {
        &mut self.stage
    }

    pub fn play(&self) -> Option<&Play> {
        if let Stage::Play(play) = &self.stage { Some(play) } else { None }
    }

    fn play_mut(&mut self) -> Option<&mut Play> {
        if let Stage::Play(play) = &mut self.stage { Some(play) } else { None }
    }

    pub fn controls(&self) -> Few<Control> {
        self.controls
    }

    pub fn begun(&self) -> u32 {
        self.begun
    }

    pub fn noises(&self) -> &[Noise] {
        &self.noises
    }

    /// Someone joins or leaves.
    pub fn set_control(&mut self, i: usize, control: Control) {
        let Some(own) = self.controls.get_mut(i) else {
            return;
        };
        *own = control;
        match &mut self.stage {
            Stage::Hire(hire) => hire.set_control(i, control),
            Stage::Play(play) => {
                play.world.set_control(i, control);
                (play.order, play.ordered) = Default::default();
                play.orders.fill(Orders::default());
                if let Some((it, _)) = &mut play.between {
                    it.set_control(i, control);
                }
            }
            Stage::Over(_) => {}
        }
    }

    /// Some of those who play apart sit together. The computer's characters are at nobody's.
    pub fn at_homes(mut self, homes: impl Into<Few<u8>>) -> Run {
        self.homes = homes.into();
        self
    }

    /// From now on everybody left sits at this machine.
    pub fn at_one_machine(&mut self) {
        self.apart = false;
    }

    fn at_one(&self, a: usize, b: usize) -> bool {
        !self.apart || self.homes.get(a) == self.homes.get(b)
    }

    fn is_person(&self, i: usize) -> bool {
        self.controls.get(i) == Some(&Control::Human)
    }

    /// Whether the computer has a character, so that there is somebody to give orders to.
    fn has_computer(&self) -> bool {
        self.controls.contains(&Control::Partner)
    }

    /// Stops it, or goes on after that.
    pub fn pause(&mut self) {
        if let Some(play) = self.play_mut() {
            if play.pause.is_none() {
                play.stop();
            } else if !play.world.game_over() {
                // There is nothing to go back to once it is over.
                play.resume();
            }
        }
    }

    /// Stops it if it goes on.
    pub fn stop(&mut self) {
        if let Some(play) = self.play_mut() {
            play.stop();
        }
    }

    /// One step back in hiring.
    pub fn undo(&mut self) {
        if let Stage::Hire(hire) = &mut self.stage {
            hire.undo();
        }
    }

    /// For testing: this level is over, as if the way out had been taken.
    /// Gives what is heard then.
    pub fn finish(&mut self) -> Option<Noise> {
        let prices = self.stock.prices;
        if let Some(play) = self.play_mut() {
            let playing = play.between.is_none() && play.pause.is_none() && !play.world.game_over() && !play.world.won();
            if playing && play.start.level < LAST {
                let exit = Exit { level: (play.start.level as u8 + 1) as char, entrance: 0 };
                play.between = Some((Interlude::after(&play.world, play.start.level, prices), exit));
                return Some(farewell(play.start.level, exit.level));
            }
        }
        None
    }

    /// For testing: the game is won or lost.
    pub fn end(&mut self, won: bool) {
        if let Some(play) = self.play_mut() {
            play.world.end(won);
        }
    }

    /// For testing: another level, with a gift.
    pub fn skip(&mut self, steps: i32, levels: &dyn Levels) {
        let Some(play) = self.play_mut() else {
            return;
        };
        let level = (b'A' + (i32::from(play.start.level as u8 - b'A') + steps).rem_euclid(16) as u8) as char;
        let mut party = play.between.take().map_or_else(|| play.world.leave_with(), |(it, _)| it.party());
        for member in party.members.iter_mut() {
            member.lives = member.lives.max(1);
            if steps > 0 {
                member.money = member.money.saturating_add(GIFT);
                member.special = tuning::MOST_SPECIAL;
            }
        }
        let characters = play.start.characters;
        self.enter(Start { level, entrance: 0, characters, party }, false, levels);
    }

    fn enter(&mut self, start: Start, fresh: bool, levels: &dyn Levels) {
        let Some(mut world) = levels.world(&start) else {
            self.stage = Stage::Over(End::Broken);
            return;
        };
        for (i, &control) in self.controls.iter().enumerate() {
            world.set_control(i, control);
        }
        self.begun += 1;
        let count = self.controls.len();
        self.stage = Stage::Play(Box::new(Play {
            start,
            world,
            between: None,
            waits: true,
            waited: 0,
            fresh,
            pause: None,
            paused_by: None,
            paused: 0,
            over: 0,
            orders: vec![Orders::default(); if count > 2 { count } else { 1 }],
            order: Input::default(),
            pads: vec![Pad::default(); count],
            ordered: None,
            stays: 0,
            muted: vec![true; count + 1],
        }));
    }

    /// One press for each character; missing ones do nothing.
    pub fn step(&mut self, presses: &[Press], levels: &dyn Levels) {
        self.noises.clear();
        for (i, press) in presses.iter().enumerate() {
            if press.gone && self.is_person(i) {
                self.set_control(i, Control::Partner);
            } else if press.back && !press.gone && i < self.controls.len() && !self.is_person(i)
                && (0..self.controls.len()).any(|j| self.is_person(j) && self.at_one(i, j))
            {
                self.set_control(i, Control::Human);
            }
        }
        // Whoever has gone does nothing any more.
        let presses: Few<Press> = Few::from_fn(self.controls.len(), |i| {
            presses.get(i).copied().filter(|_| self.controls[i] == Control::Human).unwrap_or_default()
        });
        let inputs = presses.map(|p| p.input);
        match &mut self.stage {
            Stage::Hire(hire) => {
                let driver = hire.driver();
                if presses[driver].undo {
                    hire.undo();
                }
                let mut inputs = inputs.map(Input::steered);
                inputs[driver].fire |= presses[driver].confirm;
                hire.step(&inputs);
                if let Some(characters) = hire.chosen() {
                    let party = Party::of(characters.map(|c| &self.stock.kits[c]), self.stock.lives);
                    self.enter(Start { level: 'A', entrance: 0, characters, party }, true, levels);
                } else if hire.back() {
                    self.stage = Stage::Over(End::Left);
                }
            }
            Stage::Play(play) => {
                if let Some(who) = presses.iter().position(|p| p.pause) {
                    let mine = play.paused_by.is_none_or(|by| by == who);
                    if play.pause.is_none() || mine || play.paused > TOGETHER {
                        self.pause();
                        if let Some(play) = self.play_mut() {
                            play.paused_by = play.pause.as_ref().map(|_| who);
                        }
                    }
                }
                self.play_on(inputs, &presses, levels);
            }
            Stage::Over(_) => {}
        }
    }

    fn play_on(&mut self, mut inputs: Few<Input>, presses: &[Press], levels: &dyn Levels) {
        let (controls, listens) = (self.controls, self.has_computer());
        let people = || (0..controls.len()).filter(|&i| controls[i] == Control::Human);
        let prices = self.stock.prices;
        let Stage::Play(play) = &mut self.stage else {
            return;
        };
        if play.pause.is_some() {
            return self.menu(&inputs, presses);
        }
        let mut asks: Few<bool> = Few::from_fn(controls.len(), |i| listens && presses[i].ask);
        play.mute(&mut inputs, &mut asks);
        if listens {
            let mut order = Input { switch: false, back: false, ..play.order };
            for i in people() {
                let mut own = Input::default();
                let orders = if play.orders.len() > 1 { i } else { 0 };
                play.orders[orders].read(asks[i], &mut inputs[i], &mut own);
                (order.special, order.switch) = (order.special || own.special, order.switch || own.switch);
            }
            play.order = order;
        }
        for i in people() {
            // Left and right are for one's own abilities, up and down for the computer's.
            let way = play.pads[i].pressed(inputs[i].pad);
            inputs[i].switch |= way == Some(Dir8::E);
            inputs[i].back |= way == Some(Dir8::W);
            play.order.switch |= listens && way == Some(Dir8::S);
            play.order.back |= listens && way == Some(Dir8::N);
        }
        if let Some((it, exit)) = &mut play.between {
            play.order = Input::default();
            it.step(&inputs.map(Input::steered));
            if it.done() {
                let start = Start { level: exit.level, entrance: exit.entrance as u8, characters: play.start.characters, party: it.party() };
                self.enter(start, true, levels);
            }
            return;
        }
        if play.waits {
            play.waited = play.waited.saturating_add(1);
            play.order = Input::default();
            let pressed = |i: usize| inputs[i].fire || inputs[i].special || inputs[i].switch || asks[i] || presses[i].confirm;
            if play.waited > READY_TICKS && people().any(pressed) {
                play.waits = false;
                // That press does nothing else.
                play.muted.fill(true);
                let up = play.world.players().iter().filter(|p| p.standing()).count();
                self.noises.push(Noise::Begin { all: up > 1 });
            }
            return;
        }
        if play.world.game_over() || play.world.won() {
            // Explosions still come to an end.
            play.world.step(&[]);
            play.over += 1;
            if play.world.won() && play.over >= WON_TICKS {
                self.stage = Stage::Over(End::Won);
            } else if play.over == LOST_TICKS && play.world.game_over() {
                play.stop();
            }
            return;
        }
        // An order goes to one of them, and so does the next one if it comes soon.
        let busy = play.order.special || play.order.switch || play.order.back || asks.iter().any(|&a| a);
        play.stays = if busy { STAYS } else { play.stays.saturating_sub(1) };
        if play.stays == 0 || !play.ordered.is_some_and(|i| play.world.obeys(i)) {
            play.ordered = play.world.ordered(people().next().unwrap_or(0));
        }
        for i in (0..controls.len()).filter(|&i| controls[i] == Control::Partner) {
            inputs[i] = partner::think(&play.world, i);
            if play.ordered.is_none_or(|o| o == i) {
                partner::obey(&play.world, i, &mut inputs[i], &mut play.order);
            }
        }
        play.world.step(&inputs);
        self.noises.extend(play.world.noises());
        if let Some(exit) = play.world.finished() {
            self.noises.push(farewell(play.start.level, exit.level));
            play.between = Some((Interlude::after(&play.world, play.start.level, prices), exit));
        }
    }

    fn menu(&mut self, inputs: &[Input], presses: &[Press]) {
        // Whoever sits beside him goes with him.
        let stays = |who: usize| (0..self.controls.len()).any(|i| self.is_person(i) && !self.at_one(i, who));
        let stays: Few<bool> = Few::from_fn(self.controls.len(), stays);
        let Stage::Play(play) = &mut self.stage else {
            return;
        };
        let Some(list) = &mut play.pause else {
            return;
        };
        play.order = Input::default();
        play.paused = play.paused.saturating_add(1);
        let confirmed = presses.iter().position(|p| p.confirm);
        match list.step(&any_of(inputs)).or(list.confirm().filter(|_| confirmed.is_some())) {
            Some(Choice::Pick(n)) => {
                let line = list.lines[n].text.as_str();
                let (leave, again) = (line == LEAVE, line == RESTART || line == AGAIN);
                if leave {
                    let who = confirmed.or(inputs.iter().position(|i| i.fire)).unwrap_or(0);
                    if !stays[who] {
                        self.stage = Stage::Over(End::Left);
                        return;
                    }
                    // Once it is all over there is still that to be decided.
                    if !play.world.game_over() {
                        play.resume();
                    }
                    for i in (0..self.controls.len()).filter(|&i| self.at_one(i, who)).collect::<Vec<_>>() {
                        self.set_control(i, Control::Partner);
                    }
                    return;
                }
                play.resume();
                if again {
                    play.world.start_again();
                    (play.waits, play.waited, play.over) = (true, 0, 0);
                    play.muted.fill(true);
                    self.begun += 1;
                }
            }
            Some(Choice::Back) if !play.world.game_over() => play.resume(),
            _ => {}
        }
    }

    /// Two runs that have come to differ differ in this, too.
    pub fn checksum(&self) -> u64 {
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        (self.controls, self.apart, self.begun).hash(&mut h);
        match &self.stage {
            Stage::Hire(hire) => (0u8, hire).hash(&mut h),
            Stage::Play(p) => {
                (1u8, p.start, p.world.checksum(), &p.between, p.waits, p.waited, p.fresh, &p.pause).hash(&mut h);
                (p.paused_by, p.paused, p.over).hash(&mut h);
                p.orders.iter().for_each(|o| o.hash(&mut h));
                (p.order, &p.pads, &p.muted).hash(&mut h);
                if self.controls.len() > 2 {
                    (p.ordered, p.stays).hash(&mut h);
                }
            }
            Stage::Over(end) => (2u8, end).hash(&mut h),
        }
        h.finish()
    }
}

/// FNV-1a: the same everywhere, unlike the standard one.
struct Fnv(u64);

impl Hasher for Fnv {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn write_usize(&mut self, n: usize) {
        self.write(&(n as u64).to_le_bytes());
    }

    fn write_isize(&mut self, n: isize) {
        self.write(&(n as i64).to_le_bytes());
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
