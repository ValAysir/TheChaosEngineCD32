//! Before an online game: finding each other, and making sure that all have the same game.

use super::handover::{has, mask};
use super::link::{look_up, Line, State, Udp, Why};
use crate::save::{Save, Text};
use super::session::Seat;
use ce_net::Code;
use ce_sim::MOST;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The host hears no answer to what is to be played.
/// It is longer than it takes to give up somebody who is silent.
const NO_ANSWER: Duration = Duration::from_secs(12);
/// It begins without this one, who has only just come.
const PASSED_OVER: Duration = Duration::from_secs(3);
/// Answers of a guest.
const YES: u8 = 0;
const OTHER_RULES: u8 = 1;
const OTHER_DATA: u8 = 2;
const NOT_UNDERSTOOD: u8 = 3;

/// What everybody must have the same: the rules of the program, and the levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Same {
    pub rules: u64,
    pub data: u64,
}

/// What all agree on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deal {
    /// Ticks before a press counts.
    pub delay: usize,
    /// Characters in the game, and the places of the people.
    pub count: usize,
    pub members: Vec<Seat>,
    /// Whether it begins now, or once the host says so.
    pub begin: bool,
    /// The level to go on from; without one the characters are chosen first.
    pub save: Option<Save>,
}

impl Deal {
    fn write(&self, same: &Same) -> String {
        let save = self.save.as_ref().map(Text::write).unwrap_or_default();
        let members = mask(self.members.iter().copied());
        format!("{:x} {:x} {} {} {members} {}\n{save}", same.rules, same.data, self.delay, self.count, u8::from(self.begin))
    }

    fn read(bytes: &[u8], same: &Same) -> Result<Deal, u8> {
        let text = std::str::from_utf8(bytes).map_err(|_| NOT_UNDERSTOOD)?;
        let (first, save) = text.split_once('\n').ok_or(NOT_UNDERSTOOD)?;
        let words: Vec<&str> = first.split(' ').collect();
        let [rules, data, rest @ ..] = &words[..] else {
            return Err(NOT_UNDERSTOOD);
        };
        let hex = |w| u64::from_str_radix(w, 16).map_err(|_| NOT_UNDERSTOOD);
        if hex(rules)? != same.rules {
            return Err(OTHER_RULES);
        }
        if hex(data)? != same.data {
            return Err(OTHER_DATA);
        }
        let numbers: Option<Vec<u8>> = rest.iter().map(|w| w.parse().ok()).collect();
        let Some(&[delay, count, members, begin]) = numbers.as_deref() else {
            return Err(NOT_UNDERSTOOD);
        };
        let save = if save.is_empty() { None } else { Some(<Save as Text>::read(save).ok_or(NOT_UNDERSTOOD)?) };
        let sound = (1..=6).contains(&delay)
            && (2..=MOST as u8).contains(&count)
            && has(members, 0)
            && u32::from(members) < 1 << count
            && begin < 2
            && save.as_ref().is_none_or(|s| s.characters.len() == usize::from(count));
        let members = (0..count).filter(|&s| has(members, s)).collect();
        sound.then_some(Deal { delay: delay.into(), count: count.into(), members, begin: begin == 1, save }).ok_or(NOT_UNDERSTOOD)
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
    /// Characters, which the host decides.
    count: usize,
    /// What is to be played, once it begins, and when that was said.
    deal: Option<(Deal, Instant)>,
    failed: Option<&'static str>,
    /// Somebody who cannot play along, and why.
    odd: Option<(usize, &'static str)>,
    /// Since when it has been said that it begins without this one.
    without: Option<Instant>,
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
    /// Everybody is there and agrees.
    Ready(Deal),
}

impl Lobby {
    /// With a code to join, or without one as the host of a game with so many characters, who may
    /// go on from a save.
    pub fn new(server: &str, join: Option<Code>, save: Option<Save>, count: usize, same: Same) -> std::io::Result<Lobby> {
        let line = Line::new(Udp::new()?, look_up(server), join, count, Instant::now());
        let line = Rc::new(RefCell::new(line));
        Ok(Lobby { line, host: join.is_none(), same, save, count, deal: None, failed: None, odd: None, without: None, told: false, handed: false })
    }

    /// For the game, which has to take leave of the others from now on.
    pub fn hand_over(&mut self) -> Shared {
        self.handed = true;
        self.line.clone()
    }

    pub fn me(&self) -> usize {
        self.line.borrow().me().unwrap_or(0)
    }

    /// The code to tell the others, while somebody can still come.
    pub fn code(&self) -> Option<String> {
        let line = self.line.borrow();
        let full = line.connected().len() + 1 >= self.count;
        let code = line.code().filter(|_| self.host && !full && self.failed.is_none() && !matches!(line.state(), State::Failed(_)))?;
        Some(code.iter().map(|&b| char::from(b)).collect())
    }

    /// Who is there, beside this one; and whether the host could begin without waiting for more.
    pub fn there(&self) -> (Vec<usize>, bool) {
        let there = self.line.borrow().connected();
        let begin = self.host && self.deal.is_none() && self.odd.is_none() && !there.is_empty() && there.len() + 1 < self.count;
        (there, begin)
    }

    /// How it goes, and whether that is the end of it.
    pub fn news(&self) -> (String, bool) {
        if let Some(why) = self.failed {
            return (why.into(), true);
        }
        let line = self.line.borrow();
        let text = match line.state() {
            State::Failed(why) => {
                let text = match why {
                    Why::NoName => "SERVER NOT FOUND. IS THE NAME RIGHT?",
                    Why::NoAnswer => "THE SERVER DOES NOT ANSWER",
                    Why::BadCode => "THERE IS NO GAME WITH THIS CODE",
                    Why::Full => "SOMEONE ELSE HAS JOINED THIS GAME",
                    Why::Busy => "SERVER BUSY. TRY AGAIN IN A MINUTE",
                    Why::Version => "THE SERVER HAS ANOTHER VERSION",
                    Why::Gone => "THE HOST CANNOT BE REACHED",
                };
                return (text.into(), true);
            }
            _ if self.deal.is_some() => "HERE WE GO",
            State::Asking => "ASKING THE SERVER",
            State::Waiting(_) => "WAITING FOR YOUR FRIEND",
            State::Reaching => "FOUND. LOOKING FOR THE BEST WAY",
            State::Connected => {
                if let Some((who, why)) = self.odd {
                    return (format!("PLAYER {} {why}", who + 1), false);
                }
                if self.host && self.count > 2 { "WAITING FOR ANOTHER PLAYER" } else if self.host { "CONNECTED" } else { "WAITING FOR THE HOST TO BEGIN" }
            }
        };
        (text.into(), false)
    }

    /// `begin`: the host does not want to wait for anybody else.
    pub fn poll(&mut self, now: Instant, begin: bool) -> Step {
        self.line.borrow_mut().poll(now);
        // To be copied from there and sent to the others.
        if let Some(code) = self.code().filter(|_| !self.told) {
            println!("the code of this game is {code}");
            self.told = true;
        }
        if self.failed.is_some() || matches!(self.line.borrow().state(), State::Failed(_)) {
            return Step::Going;
        }
        if self.host { self.lead(now, begin) } else { self.follow(now) }
    }

    fn lead(&mut self, now: Instant, begin: bool) -> Step {
        let mut line = self.line.borrow_mut();
        let there = line.connected();
        let members: Vec<Seat> = std::iter::once(0).chain(there.iter().map(|&n| n as Seat)).collect();
        // Whoever comes or goes in the last moment: it is asked anew.
        self.deal = self.deal.take().filter(|(d, _)| d.members == members);
        let answers: Vec<_> = there.iter().map(|&n| (n, line.ready(n))).collect();
        self.odd = answers.iter().find_map(|&(n, a)| a.filter(|a| a.answer != YES).map(|a| (n, reason(a.answer))));
        let agreed = !there.is_empty() && answers.iter().all(|(_, a)| a.is_some_and(|a| a.answer == YES));
        if let Some((deal, since)) = &self.deal {
            if agreed {
                return Step::Ready(deal.clone());
            }
            if now.duration_since(*since) > NO_ANSWER {
                self.failed = Some("THE OTHERS DO NOT REACH EACH OTHER");
            }
            return Step::Going;
        }
        let ping = answers.iter().filter_map(|(_, a)| Some(u32::from((*a)?.ping))).chain(line.ping()).max().unwrap_or(200);
        let full = there.len() + 1 >= self.count;
        let reaching = line.state() != State::Connected;
        let now_then = agreed && !reaching && (full || begin);
        // How long the ways are changes all the time: that is only settled as it begins.
        let deal = Deal { delay: if now_then { delay(ping) } else { 1 }, count: self.count, members, begin: now_then, save: self.save };
        line.offer(deal.write(&self.same).into_bytes());
        if now_then {
            self.deal = Some((deal, now));
        }
        Step::Going
    }

    fn follow(&mut self, now: Instant) -> Step {
        let mut line = self.line.borrow_mut();
        let Some(offered) = line.offered() else {
            return Step::Going;
        };
        match Deal::read(offered, &self.same) {
            Ok(deal) => {
                self.count = deal.count;
                let me = line.me().unwrap_or(0);
                let there = line.connected();
                let reached = deal.members.iter().all(|&s| usize::from(s) == me || there.contains(&s.into()));
                let member = deal.members.contains(&(me as Seat));
                self.without = self.without.or(Some(now)).filter(|_| deal.begin && !member);
                if self.without.is_some_and(|t| now.duration_since(t) > PASSED_OVER) {
                    self.failed = Some("THE GAME HAS BEGUN WITHOUT YOU");
                } else if !deal.begin {
                    self.deal = None;
                    line.answer(YES);
                } else if member && (reached || self.deal.is_some()) {
                    line.answer(YES);
                    // It has begun once the first of them plays, even if another has gone since.
                    if line.begun() {
                        return Step::Ready(deal);
                    }
                    self.deal.get_or_insert((deal, now));
                }
            }
            Err(why) => {
                line.answer(why);
                self.failed = Some(match why {
                    OTHER_RULES => "YOU HAVE ANOTHER VERSION OF THE GAME",
                    OTHER_DATA => "YOU HAVE OTHER GAME FILES",
                    _ => "THE HOST'S GAME WAS NOT UNDERSTOOD",
                });
            }
        }
        Step::Going
    }
}

/// Of somebody else.
fn reason(why: u8) -> &'static str {
    match why {
        OTHER_RULES => "HAS ANOTHER VERSION",
        OTHER_DATA => "HAS OTHER GAME FILES",
        _ => "DID NOT UNDERSTAND",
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
            let deal = Deal { delay: 2, count: 2, members: vec![0, 1], begin: true, save };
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
        // For three: two people and the computer, and a save that fits.
        let three = Deal { delay: 3, count: 3, members: vec![0, 2], begin: false, save: None };
        assert_eq!(Deal::read(three.write(&SAME).as_bytes(), &SAME), Ok(three.clone()));
        assert_eq!(Deal::read(Deal { save: Some(save), ..three }.write(&SAME).as_bytes(), &SAME), Err(NOT_UNDERSTOOD));
        for bad in ["", "\n", "abcdef 7\n", "abcdef 7 2\n", "abcdef 7 0 2 3 1\n", "abcdef 7 99 2 3 1\n", "abcdef 7 2 4 3 1\n", "abcdef 7 2 1 1 1\n", "abcdef 7 2 2 2 1\n", "abcdef 7 2 2 5 1\n", "abcdef 7 2 2 3 2\n", "abcdef 7 2 2 3 1 1\n", "x y z\n"] {
            assert_eq!(Deal::read(bad.as_bytes(), &SAME), Err(NOT_UNDERSTOOD), "{bad:?}");
        }
        assert_eq!(Deal::read(&[0xFF, 0xFE], &SAME), Err(NOT_UNDERSTOOD));
    }
}
