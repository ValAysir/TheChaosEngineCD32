//! Before an online game: finding each other, and making sure that both have the same game.

use super::link::{look_up, Line, State, Udp, Why};
use crate::save::{Save, Text};
use ce_net::Code;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The host hears no answer to what is to be played.
const NO_ANSWER: Duration = Duration::from_secs(8);
/// Answers of the guest.
const YES: u8 = 0;
const OTHER_RULES: u8 = 1;
const OTHER_DATA: u8 = 2;
const NOT_UNDERSTOOD: u8 = 3;

/// What both must have the same: the rules of the program, and the levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Same {
    pub rules: u64,
    pub data: u64,
}

/// What both agree on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deal {
    /// Ticks before a press counts.
    pub delay: usize,
    /// The level to go on from; without one the characters are chosen first.
    pub save: Option<Save>,
}

impl Deal {
    fn write(&self, same: &Same) -> String {
        let save = self.save.as_ref().map(Text::write).unwrap_or_default();
        format!("{:x} {:x} {}\n{save}", same.rules, same.data, self.delay)
    }

    fn read(bytes: &[u8], same: &Same) -> Result<Deal, u8> {
        let text = std::str::from_utf8(bytes).map_err(|_| NOT_UNDERSTOOD)?;
        let (first, save) = text.split_once('\n').ok_or(NOT_UNDERSTOOD)?;
        let words: Vec<&str> = first.split(' ').collect();
        let [rules, data, delay] = words[..] else {
            return Err(NOT_UNDERSTOOD);
        };
        let hex = |w| u64::from_str_radix(w, 16).map_err(|_| NOT_UNDERSTOOD);
        if hex(rules)? != same.rules {
            return Err(OTHER_RULES);
        }
        if hex(data)? != same.data {
            return Err(OTHER_DATA);
        }
        let delay = delay.parse().ok().filter(|d| (1..=6).contains(d)).ok_or(NOT_UNDERSTOOD)?;
        let save = if save.is_empty() { None } else { Some(<Save as Text>::read(save).filter(|s| s.characters.len() == 2).ok_or(NOT_UNDERSTOOD)?) };
        Ok(Deal { delay, save })
    }
}

/// On a slow line both wait a little with their own presses, too: less has to be guessed.
fn delay(ping: u32) -> usize {
    match ping {
        0..=40 => 1,
        41..=110 => 2,
        _ => 3,
    }
}

pub type Shared = Rc<RefCell<Line<Udp>>>;

pub struct Lobby {
    line: Shared,
    host: bool,
    same: Same,
    save: Option<Save>,
    deal: Option<Deal>,
    /// When the host said what is to be played.
    said: Option<Instant>,
    failed: Option<&'static str>,
    /// The code has been written to the console.
    told: bool,
    /// The game has the line now.
    handed: bool,
}

impl Drop for Lobby {
    fn drop(&mut self) {
        if !self.handed {
            self.line.borrow_mut().leave();
        }
    }
}

pub enum Step {
    Going,
    /// Both are there and agree.
    Ready(Deal),
}

impl Lobby {
    /// With a code to join, or without one as the host, who may go on from a save.
    pub fn new(server: &str, join: Option<Code>, save: Option<Save>, same: Same) -> std::io::Result<Lobby> {
        let line = Line::new(Udp::new()?, look_up(server), join, Instant::now());
        Ok(Lobby { line: Rc::new(RefCell::new(line)), host: join.is_none(), same, save, deal: None, said: None, failed: None, told: false, handed: false })
    }

    /// For the game, which has to take leave of the other one from now on.
    pub fn hand_over(&mut self) -> Shared {
        self.handed = true;
        self.line.clone()
    }

    pub fn host(&self) -> bool {
        self.host
    }

    /// The code to tell the other one.
    pub fn code(&self) -> Option<String> {
        let State::Waiting(code) = self.line.borrow().state() else {
            return None;
        };
        Some(code.iter().map(|&b| char::from(b)).collect())
    }

    /// How it goes, and whether that is the end of it.
    pub fn news(&self) -> (&'static str, bool) {
        if let Some(why) = self.failed {
            return (why, true);
        }
        match self.line.borrow().state() {
            State::Asking => ("ASKING THE SERVER", false),
            State::Waiting(_) => ("WAITING FOR YOUR FRIEND", false),
            State::Reaching => ("FOUND. LOOKING FOR THE BEST WAY", false),
            State::Connected => ("CONNECTED", false),
            State::Failed(why) => {
                let text = match why {
                    Why::NoName => "THE SERVER CANNOT BE FOUND. IS ITS NAME RIGHT?",
                    Why::NoAnswer => "THE SERVER DOES NOT ANSWER",
                    Why::BadCode => "THERE IS NO GAME WITH THIS CODE",
                    Why::Full => "SOMEONE ELSE HAS JOINED THIS GAME",
                    Why::Busy => "THE SERVER IS BUSY. TRY AGAIN IN A MINUTE",
                    Why::Version => "THE SERVER HAS ANOTHER VERSION",
                    Why::Gone => "THE OTHER PLAYER CANNOT BE REACHED",
                };
                (text, true)
            }
        }
    }

    pub fn poll(&mut self, now: Instant) -> Step {
        self.line.borrow_mut().poll(now);
        // To be copied from there and sent to the other one.
        if let Some(code) = self.code().filter(|_| !self.told) {
            println!("the code of this game is {code}");
            self.told = true;
        }
        let mut line = self.line.borrow_mut();
        if self.failed.is_some() || line.state() != State::Connected {
            // Whoever comes next is asked anew.
            (self.deal, self.said) = (None, None);
            return Step::Going;
        }
        if self.host {
            if self.deal.is_none() {
                let deal = Deal { delay: delay(line.ping().unwrap_or(200)), save: self.save };
                line.offer(deal.write(&self.same).into_bytes());
                (self.deal, self.said) = (Some(deal), Some(now));
            }
            match line.ready() {
                Some(YES) => return self.deal.clone().map_or(Step::Going, Step::Ready),
                Some(why) => self.failed = Some(reason(why)),
                None if self.said.is_some_and(|t| now.duration_since(t) > NO_ANSWER) => self.failed = Some(reason(NOT_UNDERSTOOD)),
                None => {}
            }
        } else if let Some(offered) = line.offered() {
            match Deal::read(offered, &self.same) {
                Ok(deal) => {
                    line.answer(YES);
                    return Step::Ready(deal);
                }
                Err(why) => {
                    line.answer(why);
                    self.failed = Some(reason(why));
                }
            }
        }
        Step::Going
    }
}

fn reason(why: u8) -> &'static str {
    match why {
        OTHER_RULES => "YOU TWO HAVE DIFFERENT VERSIONS OF THE GAME",
        OTHER_DATA => "YOU TWO HAVE DIFFERENT GAME FILES",
        _ => "THE OTHER GAME WAS NOT UNDERSTOOD",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ce_sim::{Kit, Party};

    const SAME: Same = Same { rules: 0xABCDEF, data: 7 };

    #[test]
    fn a_deal_is_understood_or_refused() {
        let kit = Kit { stamina: 60, ..Kit::default() };
        let save = Save { level: 'C', entrance: 1, characters: [2, 3].into(), party: Party::of([&kit, &kit], 3) };
        for save in [None, Some(save)] {
            let deal = Deal { delay: 2, save };
            let text = deal.write(&SAME);
            assert_eq!(Deal::read(text.as_bytes(), &SAME), Ok(deal));
            assert_eq!(Deal::read(text.as_bytes(), &Same { rules: 1, ..SAME }), Err(OTHER_RULES));
            assert_eq!(Deal::read(text.as_bytes(), &Same { data: 1, ..SAME }), Err(OTHER_DATA));
            for n in 0..text.len() {
                // Whole apart from its last line end, or without its save, it still makes sense.
                if n != text.find('\n').unwrap() + 1 && n != text.len() - 1 {
                    assert!(Deal::read(&text.as_bytes()[..n], &SAME).is_err(), "{n}");
                }
            }
        }
        for bad in ["", "\n", "abcdef 7\n", "abcdef 7 0\n", "abcdef 7 99\n", "abcdef 7 2 2\n", "x y z\n"] {
            assert_eq!(Deal::read(bad.as_bytes(), &SAME), Err(NOT_UNDERSTOOD), "{bad:?}");
        }
        assert_eq!(Deal::read(&[0xFF, 0xFE], &SAME), Err(NOT_UNDERSTOOD));
    }
}
