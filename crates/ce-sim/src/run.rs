//! A whole run through the game, from hiring to the last level, as one state. Two programs that
//! put the same presses in, tick by tick, have the same run: online play rests on that.

use crate::menu::{Choice, Line, List};
use crate::orders::Orders;
use crate::{partner, tuning, Control, Hire, Input, Interlude, Kit, Noise, Party, World};
use ce_data::contents::Exit;
use ce_data::shop::Prices;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// How long "GET READY" stays, and the explosions after the last boss.
const READY_TICKS: u32 = 50;
const WON_TICKS: u32 = 150;
/// Two people who both press pause mean the same.
const TOGETHER: u32 = 25;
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
}

/// How a level begins. This is what is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Start {
    pub level: char,
    pub entrance: u8,
    pub characters: [usize; 2],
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
    /// With both characters on it, the second one as the computer's; `None` if it cannot be read.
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
    /// Ticks for which "GET READY" still holds everything up.
    pub ready: u32,
    /// Whether this level was reached by playing, so that it ought to be saved.
    pub fresh: bool,
    pub pause: Option<List>,
    /// Who asked for the pause, and how long ago.
    paused_by: Option<usize>,
    paused: u32,
    /// Ticks since it was all over, one way or the other.
    over: u32,
    orders: Orders,
    order: Input,
    /// Buttons of both players, and the one for the computer, that were held as a menu closed:
    /// they count again once they have been let go.
    muted: [bool; 3],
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
    controls: [Control; 2],
    /// Whether the two sit at different machines: one can leave without the other.
    apart: bool,
    /// How many times a level has begun.
    begun: u32,
    stock: Arc<Stock>,
    /// Of the last step.
    noises: Vec<Noise>,
}

impl Play {
    fn resume(&mut self) {
        (self.pause, self.muted, self.orders, self.order) = (None, [true; 3], Orders::default(), Input::default());
    }

    fn mute(&mut self, inputs: &mut [Input; 2], ask: &mut bool) {
        for (input, muted) in inputs.iter_mut().zip(&mut self.muted) {
            *muted &= input.fire || input.special || input.switch;
            if *muted {
                (input.fire, input.special, input.switch) = (false, false, false);
            }
        }
        self.muted[2] &= *ask;
        *ask &= !self.muted[2];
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

/// Either person may answer a menu.
fn both(inputs: &[Input; 2]) -> Input {
    let [a, b] = *inputs;
    Input { walk: a.walk.or(b.walk), aim: a.aim.or(b.aim), fire: a.fire || b.fire, special: a.special || b.special, ..Input::default() }
}

/// Four levels to a world.
fn world_of(letter: char) -> u32 {
    (letter as u32).saturating_sub('A' as u32) / 4
}

impl Run {
    /// From choosing the characters on.
    pub fn hire(controls: [Control; 2], apart: bool, stock: Arc<Stock>) -> Run {
        Run { stage: Stage::Hire(Hire::new(controls)), controls, apart, begun: 0, stock, noises: Vec::new() }
    }

    /// Going on with a level.
    pub fn resume(start: Start, controls: [Control; 2], apart: bool, stock: Arc<Stock>, levels: &dyn Levels) -> Run {
        let mut run = Run::hire(controls, apart, stock);
        run.enter(start, false, levels);
        run
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn play(&self) -> Option<&Play> {
        if let Stage::Play(play) = &self.stage { Some(play) } else { None }
    }

    fn play_mut(&mut self) -> Option<&mut Play> {
        if let Stage::Play(play) = &mut self.stage { Some(play) } else { None }
    }

    pub fn controls(&self) -> [Control; 2] {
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
        self.controls[i] = control;
        match &mut self.stage {
            Stage::Hire(hire) => hire.set_control(i, control),
            Stage::Play(play) => {
                play.world.set_control(i, control);
                (play.orders, play.order) = Default::default();
                if let Some((it, _)) = &mut play.between {
                    it.set_control(i, control);
                }
            }
            Stage::Over(_) => {}
        }
    }

    /// From now on everybody left sits at this machine.
    pub fn at_one_machine(&mut self) {
        self.apart = false;
    }

    /// The one person there is, if the computer has the other character.
    fn alone(&self) -> Option<usize> {
        match self.controls {
            [Control::Human, Control::Human] => None,
            [_, Control::Human] => Some(1),
            _ => Some(0),
        }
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
    pub fn finish(&mut self) {
        let prices = self.stock.prices;
        if let Some(play) = self.play_mut() {
            let playing = play.between.is_none() && play.pause.is_none() && !play.world.game_over() && !play.world.won();
            if playing && play.start.level < LAST {
                let exit = Exit { level: (play.start.level as u8 + 1) as char, entrance: 0 };
                play.between = Some((Interlude::after(&play.world, play.start.level, prices), exit));
            }
        }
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
        for member in &mut party.members {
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
        for (i, control) in self.controls.into_iter().enumerate() {
            world.set_control(i, control);
        }
        self.begun += 1;
        self.stage = Stage::Play(Box::new(Play {
            start,
            world,
            between: None,
            ready: READY_TICKS,
            fresh,
            pause: None,
            paused_by: None,
            paused: 0,
            over: 0,
            orders: Orders::default(),
            order: Input::default(),
            muted: [false; 3],
        }));
    }

    pub fn step(&mut self, presses: &[Press; 2], levels: &dyn Levels) {
        self.noises.clear();
        for (i, press) in presses.iter().enumerate() {
            if press.gone && self.controls[i] == Control::Human {
                self.set_control(i, Control::Partner);
            }
        }
        // Whoever has gone does nothing any more.
        let presses: [Press; 2] = std::array::from_fn(|i| if self.controls[i] == Control::Human { presses[i] } else { Press::default() });
        let inputs = presses.map(|p| p.input);
        match &mut self.stage {
            Stage::Hire(hire) => {
                let driver = hire.driver();
                if presses[driver].undo {
                    hire.undo();
                }
                let mut inputs = inputs;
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

    fn play_on(&mut self, mut inputs: [Input; 2], presses: &[Press; 2], levels: &dyn Levels) {
        let alone = self.alone();
        let prices = self.stock.prices;
        let Stage::Play(play) = &mut self.stage else {
            return;
        };
        if play.pause.is_some() {
            return self.menu(&inputs, presses);
        }
        let mut ask = alone.is_some_and(|i| presses[i].ask);
        play.mute(&mut inputs, &mut ask);
        if let Some(i) = alone {
            play.orders.read(ask, &mut inputs[i], &mut play.order);
        }
        if let Some((it, exit)) = &mut play.between {
            play.order = Input::default();
            it.step(&inputs);
            if it.done() {
                let start = Start { level: exit.level, entrance: exit.entrance as u8, characters: play.start.characters, party: it.party() };
                self.enter(start, true, levels);
            }
            return;
        }
        if play.ready > 0 {
            play.ready -= 1;
            play.order = Input::default();
            return;
        }
        if play.world.game_over() || play.world.won() {
            // Explosions still come to an end.
            play.world.step(&[]);
            play.over += 1;
            if play.world.won() && play.over >= WON_TICKS {
                self.stage = Stage::Over(End::Won);
            } else if play.over == READY_TICKS && play.world.game_over() {
                play.stop();
            }
            return;
        }
        if let Some(i) = alone {
            let other = 1 - i;
            inputs[other] = partner::think(&play.world, other);
            partner::obey(&play.world, other, &mut inputs[other], &mut play.order);
        }
        play.world.step(&inputs);
        self.noises.extend(play.world.noises());
        if let Some(exit) = play.world.finished() {
            self.noises.push(if world_of(play.start.level) == world_of(exit.level) { Noise::LevelDone } else { Noise::WorldDone });
            play.between = Some((Interlude::after(&play.world, play.start.level, prices), exit));
        }
    }

    fn menu(&mut self, inputs: &[Input; 2], presses: &[Press; 2]) {
        let other_stays = |who: usize| self.apart && self.controls[1 - who] == Control::Human;
        let Stage::Play(play) = &mut self.stage else {
            return;
        };
        let Some(list) = &mut play.pause else {
            return;
        };
        play.order = Input::default();
        play.paused = play.paused.saturating_add(1);
        let confirmed = presses.iter().position(|p| p.confirm);
        match list.step(&both(inputs)).or(list.confirm().filter(|_| confirmed.is_some())) {
            Some(Choice::Pick(n)) => {
                let line = list.lines[n].text.as_str();
                let (leave, again) = (line == LEAVE, line == RESTART || line == AGAIN);
                if leave {
                    let who = confirmed.or(inputs.iter().position(|i| i.fire)).unwrap_or(0);
                    if !other_stays(who) {
                        self.stage = Stage::Over(End::Left);
                        return;
                    }
                    // Once it is all over there is still that to be decided.
                    if !play.world.game_over() {
                        play.resume();
                    }
                    self.set_control(who, Control::Partner);
                    return;
                }
                play.resume();
                if again {
                    play.world.start_again();
                    (play.ready, play.over) = (READY_TICKS, 0);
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
                (1u8, p.start, p.world.checksum(), &p.between, p.ready, p.fresh, &p.pause).hash(&mut h);
                (p.paused_by, p.paused, p.over, &p.orders, p.order, p.muted).hash(&mut h);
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
