//! One run on two machines. Each answers its own person at once and guesses what the other one
//! does; where a guess was wrong it goes back and plays those ticks again.

use ce_sim::run::Stage;
use ce_sim::{Control, Dir8, Input, Levels, Noise, Press, Run, Start};
use ggrs::{DesyncDetection, Frame, GgrsError, GgrsEvent, GgrsRequest, InputPredictor, InputStatus, NonBlockingSocket, P2PSession, PlayerType, SessionBuilder, SessionState};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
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

/// What the other machine calls us; there are only two.
pub type Seat = u8;

/// A press in sixteen bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire(u16);

const NO_WAY: u16 = 8;

impl Wire {
    pub fn new(p: &Press) -> Wire {
        let way = |d: Option<Dir8>| d.map_or(NO_WAY, |d| d.index() as u16);
        let i = p.input;
        let buttons = [i.fire, i.lock, i.special, i.switch, p.ask, p.confirm, p.pause, p.undo];
        let bits = buttons.iter().enumerate().fold(0, |all, (n, &on)| all | u16::from(on) << n);
        // Turned over, so that no bits at all mean nothing pressed.
        Wire(bits << 8 | (way(i.walk) ^ NO_WAY) | (way(i.aim) ^ NO_WAY) << 4)
    }

    /// Any sixteen bits are a press of some sort.
    pub fn press(self) -> Press {
        let way = |bits: u16| Dir8::ALL.get(usize::from(bits & 15 ^ NO_WAY)).copied();
        let on = |n: u32| self.0 >> (8 + n) & 1 == 1;
        let input = Input { walk: way(self.0), aim: way(self.0 >> 4), fire: on(0), lock: on(1), special: on(2), switch: on(3) };
        Press { input, ask: on(4), confirm: on(5), pause: on(6), undo: on(7), gone: false }
    }
}

/// The other one goes on as he did; but what counts once is not pressed again and again.
#[derive(Debug, Clone)]
pub struct Guess;

impl InputPredictor<Wire> for Guess {
    fn predict(before: Wire) -> Wire {
        Wire(before.0 & 0x1FFF)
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
    /// The two are still finding each other.
    Starting,
    Good,
    /// Nothing has come from the other one for a while.
    Waiting(Duration),
}

/// What came of one tick.
#[derive(Debug, Default)]
pub struct Tick {
    /// Whether the run went on: only then has what was pressed been taken.
    pub taken: bool,
    pub noises: Vec<Noise>,
    /// A level that has begun, and this is certain.
    pub begun: Option<Start>,
}

/// Something after which it goes on differently.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Turn {
    Level(Start),
    /// The computer plays for this one from now on.
    Gone(usize),
    Over,
}

pub struct Session {
    p2p: P2PSession<Terms>,
    run: Run,
    me: usize,
    /// The next tick to be played.
    frame: Frame,
    echo: Echo,
    /// Turns that may still be taken back, with the tick in which they came.
    turns: VecDeque<(Frame, Turn)>,
    /// The last of them that is certain and ends something.
    end: Option<Turn>,
    /// The other one is not listened to any more.
    parted: bool,
    /// Ticks to let go by, and how many have been asked for.
    brake: u32,
    ticks: u32,
    heard: Instant,
    differs: bool,
}

impl Session {
    /// `me` is 0 for the host. `delay`: ticks before a press counts, on both sides.
    pub fn new(run: Run, me: usize, delay: usize, line: impl NonBlockingSocket<Seat> + 'static) -> Result<Session, GgrsError> {
        let other = 1 - me;
        let p2p = SessionBuilder::<Terms>::new()
            .with_num_players(2)?
            .with_fps(RATE)?
            .with_max_prediction_window(AHEAD)
            .with_input_delay(delay)
            // When to give up is decided here: GGRS breaks if it has to do that at the wrong moment.
            .with_disconnect_timeout(Duration::from_secs(1 << 30))
            .with_disconnect_notify_delay(Duration::from_secs(1 << 29))
            .with_desync_detection_mode(DesyncDetection::On { interval: COMPARE })
            .add_player(PlayerType::Local, me)?
            .add_player(PlayerType::Remote(other as Seat), other)?
            .start_p2p_session(line)?;
        Ok(Session {
            p2p,
            run,
            me,
            frame: 0,
            echo: Echo::default(),
            turns: VecDeque::new(),
            end: None,
            parted: false,
            brake: 0,
            ticks: 0,
            heard: Instant::now(),
            differs: false,
        })
    }

    pub fn run(&self) -> &Run {
        &self.run
    }

    /// Whether the two machines have come to different ends, which nothing can mend.
    pub fn differs(&self) -> bool {
        self.differs
    }

    /// Whether this one plays on alone.
    pub fn deserted(&self) -> bool {
        self.parted || self.end == Some(Turn::Gone(1 - self.me))
    }

    /// Whether this person has chosen to leave.
    pub fn left(&self) -> bool {
        self.end == Some(Turn::Gone(self.me))
    }

    /// Whether the run is over, and that is certain.
    pub fn over(&self) -> bool {
        self.end == Some(Turn::Over)
    }

    /// The other one has gone. What has been played on guesses is as good as anything now.
    pub fn part(&mut self) {
        if !self.parted {
            self.parted = true;
            self.run.set_control(1 - self.me, Control::Partner);
        }
    }

    pub fn link(&self) -> Link {
        if self.p2p.current_state() == SessionState::Synchronizing {
            return Link::Starting;
        }
        let silent = self.heard.elapsed();
        if silent > PATIENCE { Link::Waiting(silent) } else { Link::Good }
    }

    pub fn tick(&mut self, mine: &Press, levels: &dyn Levels) -> Tick {
        let mut tick = Tick::default();
        if self.heard.elapsed() > GIVE_UP {
            self.part();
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
                    eprintln!("the two games differ at tick {frame}");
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
        if self.p2p.add_local_input(self.me, Wire::new(mine)).is_err() {
            return tick;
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
                }
                GgrsRequest::LoadGameState { cell, frame } => {
                    if let Some(run) = cell.load() {
                        self.run = run;
                    }
                    self.frame = frame;
                    self.turns.retain(|&(f, _)| f < frame);
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    tick.noises.extend(self.advance(&inputs, levels));
                }
            }
        }
        // Too far ahead of the other one's presses, it stays where it is.
        if self.frame > before {
            (tick.taken, self.heard) = (true, Instant::now());
        }
        // Presses are certain up to there: what they led to is, too. It need not be everything that
        // has been played; on a long line there are always a few ticks more.
        self.certain(self.p2p.confirmed_frame(), &mut tick);
        tick
    }

    fn certain(&mut self, frame: Frame, tick: &mut Tick) {
        while let Some((_, turn)) = self.turns.pop_front_if(|(f, _)| *f <= frame) {
            match turn {
                Turn::Level(start) => tick.begun = Some(start),
                end => self.end = self.end.or(Some(end)),
            }
        }
    }

    fn advance(&mut self, inputs: &[(Wire, InputStatus)], levels: &dyn Levels) -> Vec<Noise> {
        let presses: [Press; 2] = std::array::from_fn(|i| match inputs.get(i) {
            Some((_, InputStatus::Disconnected)) | None => Press { gone: true, ..Press::default() },
            Some((wire, _)) => wire.press(),
        });
        let state = |run: &Run| (run.begun(), run.controls(), matches!(run.stage(), Stage::Over(_)));
        let before = state(&self.run);
        self.run.step(&presses, levels);
        let after = state(&self.run);
        let mut turn = |t| self.turns.push_back((self.frame, t));
        if after.0 != before.0 {
            self.run.play().filter(|p| p.fresh).map(|p| Turn::Level(p.start)).into_iter().for_each(&mut turn);
        }
        (0..2).filter(|&i| after.1[i] != before.1[i]).map(Turn::Gone).for_each(&mut turn);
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
