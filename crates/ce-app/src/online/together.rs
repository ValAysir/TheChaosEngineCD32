//! An online game as it goes on: the session, the line under it, and how it ends.

use super::lobby::Shared;
use super::session::{Link, Seat, Session, Tick};
use ce_sim::{Levels, Press, Run};
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

/// After the end of it, the other one can still hear how it ended for so long.
const LINGER: Duration = Duration::from_millis(400);
/// So many ticks out of the last ones were waited for: that is a poor line.
const LOOK_BACK: usize = 100;
const POOR: usize = 8;

/// How it ends for this machine, unless others are still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parted {
    /// Everybody else has gone, and the computer plays for them.
    Alone,
    /// The others go on together without this one, who was away for too long.
    LeftOut,
    /// This one chose to go.
    Left,
    /// The run is over for both.
    Over,
    /// The two games are not the same any more.
    Differ,
}

pub struct Together {
    session: Session,
    line: Shared,
    me: Seat,
    /// It ends like this, once the other one has had time to hear of it.
    ending: Option<(Parted, Instant)>,
    waited: VecDeque<bool>,
}

impl Together {
    /// `homes`: the machine of each character's player, `me` among them.
    pub fn new(run: Run, me: Seat, homes: &[Option<Seat>], delay: usize, line: Shared) -> Option<Together> {
        line.borrow_mut().play();
        for (i, home) in homes.iter().enumerate() {
            if let Some(other) = home.filter(|&s| s != me) {
                let how = if line.borrow().direct(other.into(), Instant::now()) { "straight" } else { "through the server" };
                println!("player {}: {how}", i + 1);
            } else if home.is_some() {
                println!("player {}: here", i + 1);
            }
        }
        println!("{} ms there and back, {delay} ticks of delay", line.borrow().ping().unwrap_or(0));
        let session = Session::new(run, me, homes, delay, line.clone()).map_err(|e| eprintln!("online: {e}")).ok()?;
        Some(Together { session, line, me, ending: None, waited: VecDeque::new() })
    }

    /// The players at this machine, one or two.
    pub fn own(&self) -> Vec<usize> {
        self.at(self.me)
    }

    /// Those at another one.
    pub fn at(&self, machine: Seat) -> Vec<usize> {
        self.session.players(machine).collect()
    }

    /// The other players who were there to the end.
    pub fn others(&self) -> Vec<usize> {
        self.session.others().flat_map(|s| self.at(s)).collect()
    }

    pub fn run(&self) -> &Run {
        self.session.run()
    }

    pub fn link(&self) -> Link {
        self.session.link()
    }

    pub fn poor(&self) -> bool {
        self.waited.iter().filter(|w| **w).count() >= POOR
    }

    pub fn tick(&mut self, mine: &[Press], levels: &dyn Levels) -> (Tick, Option<Parted>) {
        let now = Instant::now();
        self.line.borrow_mut().poll(now);
        let mine = if self.ending.is_some() { &[] } else { mine };
        // Whatever the others send: a broken game ends, and not the program.
        let session = &mut self.session;
        let Ok(tick) = catch_unwind(AssertUnwindSafe(|| session.tick(mine, levels))) else {
            // The run itself is whole at any time, and can be gone on with.
            eprintln!("online: something from another player could not be made sense of");
            self.session.part();
            return (Tick::default(), Some(Parted::Alone));
        };
        if self.waited.len() == LOOK_BACK {
            self.waited.pop_front();
        }
        self.waited.push_back(!tick.taken);
        if self.session.differs() {
            return (tick, Some(Parted::Differ));
        }
        if self.ending.is_none() {
            let how = if self.session.left() {
                Some(Parted::Left)
            } else if self.session.over() {
                Some(Parted::Over)
            } else if self.session.deserted() {
                return (tick, Some(if self.session.left_out() { Parted::LeftOut } else { Parted::Alone }));
            } else {
                None
            };
            self.ending = how.map(|h| (h, now));
        }
        let end = self.ending.filter(|(_, since)| now.duration_since(*since) > LINGER);
        (tick, end.map(|(how, _)| how))
    }
}

impl Drop for Together {
    fn drop(&mut self) {
        self.line.borrow_mut().leave();
    }
}
