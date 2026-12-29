//! One run on two or three machines. Each answers its own people at once and guesses what the others
//! do; where a guess was wrong it goes back and plays those ticks again.

use super::handover::{has, mask, Words, TOLD};
use ce_sim::run::Stage;
use ce_sim::{Control, Dir8, Few, Input, Levels, Noise, Press, Run, Start, MOST};
use ggrs::{DesyncDetection, Frame, GgrsError, GgrsEvent, GgrsRequest, InputPredictor, InputStatus, Message, NonBlockingSocket, P2PSession, PlayerType, SessionBuilder, SessionState};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Ticks a second.
const RATE: usize = 50;
/// Ticks that may be played on guesses before one waits for the other.
const AHEAD: usize = 8;
/// Without a word for so long the other one is thought to be gone.
pub const GIVE_UP: Duration = Duration::from_secs(8);
/// And for so long, a note says what is being waited for.
pub const PATIENCE: Duration = Duration::from_secs(1);
/// Ticks between two looks whether both have the same.
const COMPARE: u32 = 25;
/// Whoever is ahead lets one tick in so many go by.
const BRAKE: u32 = 10;
/// Ticks in which the same noise, played again, is the same event a little earlier or later.
const NEAR: Frame = 8;

/// Between two times that the same words are said.
const AGAIN: Duration = Duration::from_millis(100);
/// Copies of the run that are kept: from any tick that may still have to be gone back to.
const KEPT: usize = 2 * AHEAD + 4;

/// A machine, counted from 0: the host's is the first. Mostly one player sits at each, and has the
/// same number.
pub type Seat = u8;

/// What there is between this machine and the others.
pub trait Lines {
    fn send(&mut self, to: Seat, epoch: u8, message: &Message);
    fn receive(&mut self, epoch: u8, players: usize) -> Vec<(Seat, Message)>;
    /// Those from whom something came that belongs before the last change of players.
    fn late(&mut self) -> Vec<Seat>;
    /// How long nothing has come from him.
    fn silent(&self, who: Seat) -> Duration;
    /// Whether he has said goodbye.
    fn gone(&self, who: Seat) -> bool;
    /// For settling how it goes on without somebody.
    fn say(&mut self, to: Seat, words: &[u8]);
    fn said(&mut self) -> Vec<(Seat, Vec<u8>)>;
}

/// What GGRS sends and receives through, for as long as nobody goes.
struct Mouth {
    lines: Rc<RefCell<dyn Lines>>,
    epoch: u8,
    players: usize,
}

impl NonBlockingSocket<Seat> for Mouth {
    fn send_to(&mut self, message: &Message, to: &Seat) {
        self.lines.borrow_mut().send(*to, self.epoch, message);
    }

    fn receive_all_messages(&mut self) -> Vec<(Seat, Message)> {
        self.lines.borrow_mut().receive(self.epoch, self.players)
    }
}

/// A press in twenty-three bits, of which one means nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire(u32);

const NO_WAY: u32 = 8;

impl Wire {
    pub fn new(p: &Press) -> Wire {
        let way = |d: Option<Dir8>| d.map_or(NO_WAY, |d| d.index() as u32);
        let i = p.input;
        let buttons = [i.fire, i.lock, i.special, i.switch, false, p.confirm, p.pause, p.undo, i.back];
        let bits = buttons.iter().enumerate().fold(0, |all, (n, &on)| all | u32::from(on) << n);
        // Turned over, so that no bits at all mean nothing pressed.
        Wire(bits << 8 | (way(i.walk) ^ NO_WAY) | (way(i.aim) ^ NO_WAY) << 4 | (way(i.pad) ^ NO_WAY) << 17 | u32::from(p.gone) << 21 | u32::from(p.back) << 22)
    }

    /// Any bits are a press of some sort.
    pub fn press(self) -> Press {
        let way = |bits: u32| Dir8::ALL.get((bits & 15 ^ NO_WAY) as usize).copied();
        let on = |n: u32| self.0 >> (8 + n) & 1 == 1;
        let input = Input { walk: way(self.0), aim: way(self.0 >> 4), fire: on(0), lock: on(1), special: on(2), switch: on(3), back: on(8), pad: way(self.0 >> 17) };
        Press { input, confirm: on(5), pause: on(6), undo: on(7), gone: on(13), back: on(14) }
    }
}

/// The other one goes on as he did; but what counts once is not pressed again and again.
#[derive(Debug, Clone)]
pub struct Guess;

impl InputPredictor<Wire> for Guess {
    fn predict(before: Wire) -> Wire {
        Wire(before.0 & !0x60_E000)
    }
}

#[derive(Debug, Clone)]
pub struct Terms;

impl ggrs::Config for Terms {
    type Input = Wire;
    type InputPredictor = Guess;
    type State = Run;
    type Address = Seat;
}

/// Remembers which noises have been heard, for ticks that are played again.
#[derive(Default)]
struct Echo {
    heard: VecDeque<(Frame, Noise)>,
    latest: Option<Frame>,
}

impl Echo {
    /// What of the noises of this tick has not been heard yet.
    fn fresh(&mut self, frame: Frame, noises: &[Noise]) -> Vec<Noise> {
        let again = self.latest.is_some_and(|l| frame <= l);
        self.latest = self.latest.max(Some(frame));
        while self.heard.front().is_some_and(|&(f, _)| f < frame - 4 * NEAR) {
            self.heard.pop_front();
        }
        let known = |n: &Noise| again && self.heard.iter().any(|(f, m)| m == n && (f - frame).abs() <= NEAR);
        let new: Vec<Noise> = noises.iter().filter(|n| !known(n)).copied().collect();
        self.heard.extend(new.iter().map(|&n| (frame, n)));
        new
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// They are still finding each other.
    Starting,
    Good,
    /// Nothing has come from this one for a while.
    Waiting(Seat, Duration),
    /// Somebody has gone, and the others are settling how it goes on.
    Settling,
}

/// What came of one tick.
#[derive(Debug, Default)]
pub struct Tick {
    /// Whether the run went on: only then has what was pressed been taken.
    pub taken: bool,
    pub noises: Vec<Noise>,
    /// A level that has begun, and this is certain.
    pub begun: Option<Start>,
    /// Players for whom the computer plays from now on, while others are still there.
    pub gone: Vec<usize>,
    /// And those who are back.
    pub back: Vec<usize>,
}

/// Something after which it goes on differently.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Turn {
    Level(Start),
    /// Nobody plays at this machine any more.
    Left(Seat),
    /// One of two at a machine has gone, or is back.
    Out(usize),
    In(usize),
    Over,
}

/// While it is being settled how it goes on without somebody.
struct Settling {
    /// Those who stay, as far as is known here.
    stay: u8,
    mine: Words,
    said: Option<Instant>,
    /// The last words of each other one.
    theirs: Vec<(Seat, Words)>,
}

pub struct Session {
    p2p: P2PSession<Terms>,
    lines: Rc<RefCell<dyn Lines>>,
    delay: usize,
    run: Run,
    me: Seat,
    /// The machines that are still there, in order.
    members: Vec<Seat>,
    /// Who sits at them, by player, and where. The computer has the other characters. One of two at
    /// a machine who has gone still counts: he may come back.
    people: Vec<(usize, Seat)>,
    /// How many times somebody has gone, and the tick with which the present line-up began.
    epoch: u8,
    base: Frame,
    /// The next tick to be played.
    frame: Frame,
    /// The last tick for which everybody's presses are known and played.
    sure: Frame,
    /// Presses by tick, and the run before a tick.
    pressed: VecDeque<(Frame, Vec<Wire>)>,
    states: VecDeque<(Frame, Run)>,
    settling: Option<Settling>,
    /// What was settled last, for one who did not hear it.
    settled: Option<Words>,
    /// When somebody was last told of it again.
    answered: Option<Instant>,
    /// Those who have chosen to leave, which is certain.
    leaving: Vec<Seat>,
    echo: Echo,
    /// Turns that may still be taken back, with the tick in which they came.
    turns: VecDeque<(Frame, Turn)>,
    /// The last of them that is certain and ends something.
    end: Option<Turn>,
    /// Nobody else is listened to any more.
    parted: bool,
    /// The others go on, but without this one.
    left_out: bool,
    /// Ticks to let go by, and how many have been asked for.
    brake: u32,
    ticks: u32,
    /// The last time that it went on.
    went: Instant,
    differs: bool,
}

fn connect(lines: &Rc<RefCell<dyn Lines>>, people: &[(usize, Seat)], me: Seat, epoch: u8, delay: usize) -> Result<P2PSession<Terms>, GgrsError> {
    let mut builder = SessionBuilder::<Terms>::new()
        .with_num_players(people.len())?
        .with_fps(RATE)?
        .with_max_prediction_window(AHEAD)
        .with_input_delay(delay)
        // When to give up is decided here: GGRS breaks if it has to do that at the wrong moment.
        .with_disconnect_timeout(Duration::from_secs(1 << 30))
        .with_disconnect_notify_delay(Duration::from_secs(1 << 29))
        .with_desync_detection_mode(DesyncDetection::On { interval: COMPARE });
    for (handle, &(_, seat)) in people.iter().enumerate() {
        builder = builder.add_player(if seat == me { PlayerType::Local } else { PlayerType::Remote(seat) }, handle)?;
    }
    builder.start_p2p_session(Mouth { lines: lines.clone(), epoch, players: people.len() })
}

impl Session {
    /// `homes`: the machine at which each character's player sits, `me` among them; the others are
    /// the computer's. `delay`: ticks before a press counts, the same for all.
    pub fn new(run: Run, me: Seat, homes: &[Option<Seat>], delay: usize, lines: Rc<RefCell<dyn Lines>>) -> Result<Session, GgrsError> {
        let people: Vec<(usize, Seat)> = homes.iter().enumerate().filter_map(|(i, home)| Some((i, (*home)?))).collect();
        let mut members: Vec<Seat> = people.iter().map(|p| p.1).collect();
        members.sort_unstable();
        members.dedup();
        let run = run.at_homes(Few::from_fn(homes.len(), |i| homes[i].unwrap_or(Seat::MAX)));
        Ok(Session {
            p2p: connect(&lines, &people, me, 0, delay)?,
            lines,
            delay,
            states: VecDeque::from([(0, run.clone())]),
            run,
            me,
            members,
            people,
            epoch: 0,
            base: 0,
            frame: 0,
            sure: -1,
            pressed: VecDeque::new(),
            settling: None,
            settled: None,
            answered: None,
            leaving: Vec::new(),
            echo: Echo::default(),
            turns: VecDeque::new(),
            end: None,
            parted: false,
            left_out: false,
            brake: 0,
            ticks: 0,
            went: Instant::now(),
            differs: false,
        })
    }

    pub fn run(&self) -> &Run {
        &self.run
    }

    /// Whether the machines have come to different ends, which nothing can mend.
    pub fn differs(&self) -> bool {
        self.differs
    }

    /// Whether this one plays on alone.
    pub fn deserted(&self) -> bool {
        self.parted
    }

    /// Whether that is because the others go on without it.
    pub fn left_out(&self) -> bool {
        self.left_out
    }

    /// Whether those at this machine have chosen to leave.
    pub fn left(&self) -> bool {
        self.end == Some(Turn::Left(self.me))
    }

    /// Whether the run is over, and that is certain.
    pub fn over(&self) -> bool {
        self.end == Some(Turn::Over)
    }

    pub fn others(&self) -> impl Iterator<Item = Seat> + '_ {
        self.members.iter().copied().filter(|&s| s != self.me)
    }

    /// The players at one machine, one or two.
    pub fn players(&self, at: Seat) -> impl Iterator<Item = usize> + '_ {
        self.people.iter().filter(move |p| p.1 == at).map(|p| p.0)
    }

    /// The computer plays for everybody at this machine.
    fn give_up(&mut self, at: Seat) {
        let controls = self.run.controls();
        for i in self.players(at).filter(|&i| controls.get(i) == Some(&Control::Human)).collect::<Vec<_>>() {
            self.run.set_control(i, Control::Partner);
        }
    }

    /// The others have gone. What has been played on guesses is as good as anything now.
    pub fn part(&mut self) {
        if !self.parted {
            // Whoever chose to leave may not have come to the tick yet in which he did.
            if !self.leaving.is_empty() {
                let words = self.words(mask([self.me])).write();
                for _ in 0..3 {
                    self.leaving.iter().for_each(|&s| self.lines.borrow_mut().say(s, &words));
                }
            }
            self.parted = true;
            self.settling = None;
            for other in self.others().collect::<Vec<_>>() {
                self.give_up(other);
            }
        }
    }

    pub fn link(&self) -> Link {
        if self.settling.is_some() {
            return Link::Settling;
        }
        if self.p2p.current_state() == SessionState::Synchronizing {
            return Link::Starting;
        }
        if self.went.elapsed() <= PATIENCE {
            return Link::Good;
        }
        let lines = self.lines.borrow();
        let silent = self.others().map(|s| (lines.silent(s), s)).max();
        silent.map_or(Link::Good, |(time, seat)| Link::Waiting(seat, time))
    }

    /// `mine`: a press for each player here, in order.
    pub fn tick(&mut self, mine: &[Press], levels: &dyn Levels) -> Tick {
        let mut tick = Tick::default();
        if !self.parted {
            self.look_round();
        }
        if self.settling.is_some() {
            self.settle(levels, &mut tick);
            if !self.parted {
                return tick;
            }
        }
        if self.parted {
            self.certain(Frame::MAX, &mut tick);
            return tick;
        }
        self.p2p.poll_remote_clients();
        let mut wait = 0;
        for event in self.p2p.events() {
            match event {
                GgrsEvent::WaitRecommendation { skip_frames } => wait = skip_frames,
                GgrsEvent::DesyncDetected { frame, .. } => {
                    eprintln!("the games differ at tick {}", frame + self.base);
                    self.differs = true;
                }
                _ => {}
            }
        }
        if wait > 0 {
            self.brake = wait;
        }
        if self.p2p.current_state() == SessionState::Synchronizing {
            return tick;
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.brake > 0 && self.ticks % BRAKE == 0 {
            self.brake -= 1;
            return tick;
        }
        let here = self.people.iter().enumerate().filter(|(_, p)| p.1 == self.me);
        for ((handle, _), n) in here.zip(0..) {
            if self.p2p.add_local_input(handle, mine.get(n).map(Wire::new).unwrap_or_default()).is_err() {
                return tick;
            }
        }
        let before = self.frame;
        let Ok(requests) = self.p2p.advance_frame() else {
            return tick;
        };
        for request in requests {
            match request {
                GgrsRequest::SaveGameState { cell, frame } => {
                    let sum = u128::from(self.run.checksum());
                    cell.save(frame, Some(self.run.clone()), Some(sum));
                    self.keep();
                }
                GgrsRequest::LoadGameState { cell, frame } => {
                    if let Some(run) = cell.load() {
                        self.run = run;
                    }
                    self.back_to(frame + self.base);
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let wires = inputs.iter().map(|&(wire, status)| if status == InputStatus::Disconnected { Wire::default() } else { wire }).collect();
                    tick.noises.extend(self.advance(wires, levels));
                }
            }
        }
        // Too far ahead of the others' presses, it stays where it is.
        if self.frame > before {
            (tick.taken, self.went) = (true, Instant::now());
        }
        // Presses are certain up to there: what they led to is, too. It need not be everything that
        // has been played; on a long line there are always a few ticks more.
        self.sure = self.sure.max((self.p2p.confirmed_frame() + self.base).min(self.frame - 1));
        self.certain(self.sure, &mut tick);
        tick
    }

    /// Keeps a copy of the run as it is before the next tick.
    fn keep(&mut self) {
        self.states.retain(|(f, _)| *f < self.frame);
        self.states.push_back((self.frame, self.run.clone()));
        if self.states.len() > KEPT {
            self.states.pop_front();
        }
    }

    /// The next tick to be played is an earlier one again.
    fn back_to(&mut self, frame: Frame) {
        self.frame = frame;
        self.turns.retain(|&(f, _)| f < frame);
        self.pressed.retain(|(f, _)| *f < frame);
        self.states.retain(|(f, _)| *f <= frame);
    }

    /// Whether anybody has gone, here or in the words of another.
    fn look_round(&mut self) {
        let said = self.lines.borrow_mut().said();
        for (from, bytes) in said {
            self.listen(from, &bytes);
        }
        let late = self.lines.borrow_mut().late();
        if self.answered.is_none_or(|t| t.elapsed() >= AGAIN) {
            for who in late {
                self.answered = Some(Instant::now());
                self.say_again(who);
            }
        }
        let stands = self.went.elapsed();
        let here: Vec<Seat> = {
            let lines = self.lines.borrow();
            let among = |s: &Seat| self.settling.as_ref().is_none_or(|p| has(p.stay, *s));
            let there = |s: &Seat| !lines.gone(*s) && !self.leaving.contains(s) && lines.silent(*s) <= GIVE_UP;
            self.members.iter().copied().filter(|s| *s == self.me || among(s) && there(s)).collect()
        };
        // Everybody is heard and still nothing goes on: that cannot be mended.
        let here = if stands > 3 * GIVE_UP { mask([self.me]) } else { mask(here) };
        if here != self.settling.as_ref().map_or(mask(self.members.iter().copied()), |p| p.stay) {
            self.lose(here);
        }
    }

    /// Only these stay.
    fn lose(&mut self, stay: u8) {
        if stay == mask([self.me]) {
            return self.part();
        }
        let mine = self.words(stay);
        let theirs = self.settling.take().map(|s| s.theirs).unwrap_or_default();
        self.settling = Some(Settling { stay, mine, said: None, theirs });
    }

    /// How things stand here.
    fn words(&self, stay: u8) -> Words {
        let from = self.sure - TOLD as Frame;
        let wires = self.pressed.iter().filter(|(f, _)| (from + 1..=self.sure).contains(f)).flat_map(|(_, w)| w.iter().copied()).collect();
        Words { epoch: self.epoch, again: false, stay, chose: mask(self.leaving.iter().copied()), last: self.sure, wires }
    }

    /// For somebody who did not hear how it was settled.
    fn say_again(&mut self, who: Seat) {
        if let Some(words) = self.settled.clone() {
            self.lines.borrow_mut().say(who, &Words { again: true, ..words }.write());
        }
    }

    fn listen(&mut self, from: Seat, bytes: &[u8]) {
        let Some(&[epoch, again]) = bytes.get(..2) else {
            return;
        };
        if epoch.wrapping_add(1) == self.epoch && again == 0 {
            // Whether he has been given up or goes on with us: he does not know it yet.
            return self.say_again(from);
        }
        if !self.members.contains(&from) || from == self.me {
            return;
        }
        let Some(words) = Words::read(bytes, self.people.len()).filter(|w| w.epoch == self.epoch && has(w.stay, from)) else {
            return;
        };
        let now = self.settling.as_ref().map_or(mask(self.members.iter().copied()), |s| s.stay);
        if !has(now, from) {
            // He is told with everybody else that he is out.
            return;
        }
        if !has(words.stay, self.me) {
            // They go on without us, perhaps because we asked for that.
            self.left_out = !has(words.chose, self.me);
            if !self.left_out {
                self.end = self.end.or(Some(Turn::Left(self.me)));
            }
            return self.lose(now & !mask([from]));
        }
        if words.stay & now != now || self.settling.is_none() {
            self.lose(words.stay & now);
        }
        if let Some(settling) = &mut self.settling {
            settling.theirs.retain(|(s, _)| *s != from);
            settling.theirs.push((from, words));
        }
    }

    /// Says how things stand here, and goes on once all who stay have said the same.
    fn settle(&mut self, levels: &dyn Levels, tick: &mut Tick) {
        let others: Vec<Seat> = self.others().collect();
        let Some(settling) = &mut self.settling else {
            return;
        };
        if settling.said.is_none_or(|t| t.elapsed() >= AGAIN) {
            settling.said = Some(Instant::now());
            let words = settling.mine.write();
            others.iter().for_each(|&s| self.lines.borrow_mut().say(s, &words));
        }
        let stay = settling.stay;
        let said: Vec<&Words> = settling.theirs.iter().filter(|(s, w)| has(stay, *s) && w.stay == stay).map(|(_, w)| w).collect();
        if said.len() + 1 < stay.count_ones() as usize {
            return;
        }
        // Everybody goes to the last tick that anybody is sure of.
        let players = self.people.len();
        let best = said.iter().copied().max_by_key(|w| w.last).filter(|w| w.last > self.sure).cloned();
        let last = best.as_ref().map_or(self.sure, |w| w.last);
        let missing: Option<Vec<Vec<Wire>>> = (self.sure + 1..=last).map(|f| best.as_ref()?.tick(f, players).map(<[Wire]>::to_vec)).collect();
        let state = self.states.iter().find(|(f, _)| *f == self.sure + 1).map(|(_, run)| run.clone()).or((self.frame == self.sure + 1).then(|| self.run.clone()));
        let (Some(missing), Some(state)) = (missing, state) else {
            eprintln!("online: too far apart to go on together");
            return self.part();
        };
        self.run = state;
        self.back_to(self.sure + 1);
        for wires in missing {
            tick.noises.extend(self.advance(wires, levels));
        }
        self.sure = last;
        self.certain(last, tick);
        for seat in others.into_iter().filter(|&s| !has(stay, s)) {
            self.give_up(seat);
            tick.gone.extend(self.players(seat));
        }
        let members: Vec<Seat> = self.members.iter().copied().filter(|&s| has(stay, s)).collect();
        self.people.retain(|p| has(stay, p.1));
        match connect(&self.lines, &self.people, self.me, self.epoch + 1, self.delay) {
            Ok(p2p) => self.p2p = p2p,
            Err(e) => {
                eprintln!("online: {e}");
                return self.part();
            }
        }
        self.settled = self.settling.take().map(|s| s.mine);
        self.leaving.retain(|s| members.contains(s));
        self.left_out = false;
        (self.members, self.epoch, self.base) = (members, self.epoch + 1, self.frame);
        (self.went, self.brake) = (Instant::now(), 0);
        self.pressed.clear();
        self.states.clear();
        self.keep();
    }

    fn certain(&mut self, frame: Frame, tick: &mut Tick) {
        while let Some((_, turn)) = self.turns.pop_front_if(|(f, _)| *f <= frame) {
            match turn {
                Turn::Level(start) => tick.begun = Some(start),
                Turn::Left(other) if other != self.me => self.leaving.push(other),
                Turn::Out(who) => tick.gone.push(who),
                Turn::In(who) => tick.back.push(who),
                end => self.end = self.end.or(Some(end)),
            }
        }
    }

    /// Plays one tick with what each of the people does.
    fn advance(&mut self, wires: Vec<Wire>, levels: &dyn Levels) -> Vec<Noise> {
        let mut presses = [Press::default(); MOST];
        for (&(who, _), wire) in self.people.iter().zip(&wires) {
            presses[who] = wire.press();
        }
        self.pressed.push_back((self.frame, wires));
        if self.pressed.len() > TOLD + KEPT {
            self.pressed.pop_front();
        }
        let state = |run: &Run| (run.begun(), run.controls(), matches!(run.stage(), Stage::Over(_)));
        let before = state(&self.run);
        self.run.step(&presses, levels);
        let after = state(&self.run);
        let mut turn = |t| self.turns.push_back((self.frame, t));
        if after.0 != before.0 {
            self.run.play().filter(|p| p.fresh).map(|p| Turn::Level(p.start)).into_iter().for_each(&mut turn);
        }
        let person = |i: usize| after.1.get(i) == Some(&Control::Human);
        for &seat in &self.members {
            let mut here = self.people.iter().filter(|p| p.1 == seat).map(|p| p.0);
            let changed = here.clone().filter(|&i| after.1.get(i) != before.1.get(i));
            if changed.clone().next().is_some() && !here.any(person) {
                turn(Turn::Left(seat));
            } else {
                changed.map(|i| if person(i) { Turn::In(i) } else { Turn::Out(i) }).for_each(&mut turn);
            }
        }
        if after.2 && !before.2 {
            turn(Turn::Over);
        }
        let new = self.echo.fresh(self.frame, self.run.noises());
        self.frame += 1;
        new
    }
}

#[cfg(test)]
#[path = "tests_session.rs"]
mod tests;
