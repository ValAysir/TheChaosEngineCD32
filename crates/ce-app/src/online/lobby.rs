//! Before an online game: finding each other, and making sure that all have the same game.

use super::link::{look_up, Line, State, Udp, Why};
use crate::save::{Save, Text};
use super::session::Seat;
use ce_net::{Code, PLACES};
use ce_sim::{Difficulty, MOST};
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
/// Yes, and there are two people here.
const BOTH: u8 = 4;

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
    /// For each character the machine at which its player sits; the computer has the others.
    pub homes: Vec<Option<Seat>>,
    /// Whether it begins now, or once the host says so.
    pub begin: bool,
    /// Of a new game; a saved one has its own.
    pub difficulty: Difficulty,
    /// The level to go on from; without one the characters are chosen first.
    pub save: Option<Save>,
}

impl Deal {
    fn write(&self, same: &Same) -> String {
        let save = self.save.as_ref().map(Text::write).unwrap_or_default();
        let homes: String = self.homes.iter().map(|h| h.map_or('-', |s| char::from(b'0' + s))).collect();
        format!("{:x} {:x} {} {homes} {} {}\n{save}", same.rules, same.data, self.delay, u8::from(self.begin), self.difficulty as u8)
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
        let &[delay, homes, begin, difficulty] = rest else {
            return Err(NOT_UNDERSTOOD);
        };
        let number = |w: &str| w.parse::<u8>().map_err(|_| NOT_UNDERSTOOD);
        let (delay, begin) = (number(delay)?, number(begin)?);
        let difficulty = *Difficulty::ALL.get(usize::from(number(difficulty)?)).ok_or(NOT_UNDERSTOOD)?;
        let home = |c: char| match c.to_digit(PLACES as u32) {
            Some(n) => Ok(Some(n as Seat)),
            None if c == '-' => Ok(None),
            None => Err(NOT_UNDERSTOOD),
        };
        let homes: Vec<Option<Seat>> = homes.chars().map(home).collect::<Result<_, _>>()?;
        let save = if save.is_empty() { None } else { Some(<Save as Text>::read(save).ok_or(NOT_UNDERSTOOD)?) };
        let sound = (1..=6).contains(&delay)
            && (2..=MOST).contains(&homes.len())
            && homes[0] == Some(0)
            // Those at one machine are next to each other.
            && (2..homes.len()).all(|i| homes[i].is_none() || homes[i] == homes[i - 1] || !homes[..i].contains(&homes[i]))
            && begin < 2
            && save.as_ref().is_none_or(|s| s.characters.len() == homes.len());
        sound.then_some(Deal { delay: delay.into(), homes, begin: begin == 1, difficulty, save }).ok_or(NOT_UNDERSTOOD)
    }

    fn has(&self, machine: usize) -> bool {
        self.homes.contains(&Some(machine as Seat))
    }
}

/// Which character is whose: one for each machine, the host's first, and what is left over for those
/// who are second at one. `there`: the other machines, and how many people sit at each.
fn settle(count: usize, host: usize, there: &[(usize, usize)]) -> Vec<Option<Seat>> {
    let mut homes = vec![None; count];
    let all: Vec<(usize, usize)> = std::iter::once((0, host)).chain(there.iter().copied()).take(count).collect();
    let mut left = count - all.len();
    let mut next = 0;
    // Where nobody has two, everybody has the number of his place, even if somebody before him has gone.
    let single = left == 0 || all.iter().all(|a| a.1 == 1);
    for (seat, people) in all {
        let his = 1 + left.min(people - 1);
        left -= his - 1;
        let from = if single && seat < count { seat } else { next };
        homes[from..from + his].fill(Some(seat as Seat));
        next = from + his;
    }
    homes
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
    difficulty: Difficulty,
    /// Characters and machines, which the host decides.
    count: usize,
    places: usize,
    /// Which machines have two people, as far as has been said.
    pairs: [bool; PLACES],
    /// Whose the characters are to be, as things stand.
    homes: Vec<Option<Seat>>,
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
    /// go on from a save. `two`: two people sit here, which leaves one place less for others.
    pub fn new(server: &str, join: Option<Code>, save: Option<Save>, count: usize, difficulty: Difficulty, two: bool, same: Same) -> std::io::Result<Lobby> {
        let places = if two { (count - 1).max(2) } else { count };
        let line = Line::new(Udp::new()?, look_up(server), join, places, Instant::now());
        let line = Rc::new(RefCell::new(line));
        Ok(Lobby { line, host: join.is_none(), same, save, difficulty: save.map_or(difficulty, |s| s.party.difficulty), count, places, pairs: [false; PLACES], homes: Vec::new(), deal: None, failed: None, odd: None, without: None, told: false, handed: false })
    }

    /// For the game, which has to take leave of the others from now on.
    pub fn hand_over(&mut self) -> Shared {
        self.handed = true;
        self.line.clone()
    }

    pub fn me(&self) -> Seat {
        self.line.borrow().me().unwrap_or(0) as Seat
    }

    /// Whether nobody else can come.
    fn full(&self, there: usize) -> bool {
        there > 0 && (there + 1 >= self.places || !self.homes.contains(&None))
    }

    /// Players by where they sit; as long as that is not settled, everybody has the number of his place.
    fn players(&self, machine: usize) -> Vec<usize> {
        let his: Vec<usize> = (0..self.homes.len()).filter(|&i| self.homes[i] == Some(machine as Seat)).collect();
        if his.is_empty() { vec![machine] } else { his }
    }

    /// As far as it has been said.
    pub fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    /// Which players sit here.
    pub fn own(&self) -> Vec<usize> {
        self.players(self.me().into())
    }

    /// The code to tell the others, while somebody can still come.
    pub fn code(&self) -> Option<String> {
        let line = self.line.borrow();
        let full = self.full(line.connected().len());
        let code = line.code().filter(|_| self.host && !full && self.failed.is_none() && !matches!(line.state(), State::Failed(_)))?;
        Some(code.iter().map(|&b| char::from(b)).collect())
    }

    /// Who is there, beside this one; and whether the host could begin without waiting for more.
    pub fn there(&self) -> (Vec<usize>, bool) {
        let there = self.line.borrow().connected();
        let begin = self.host && self.deal.is_none() && self.odd.is_none() && !there.is_empty() && !self.full(there.len());
        (there.into_iter().flat_map(|n| self.players(n)).collect(), begin)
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
                    return (format!("PLAYER {} {why}", self.players(who)[0] + 1), false);
                }
                if self.host && self.places > 2 { "WAITING FOR ANOTHER PLAYER" } else if self.host { "CONNECTED" } else { "WAITING FOR THE HOST TO BEGIN" }
            }
        };
        (text.into(), false)
    }

    /// `begin`: the host does not want to wait for anybody else. `two`: two people sit here.
    pub fn poll(&mut self, now: Instant, begin: bool, two: bool) -> Step {
        self.line.borrow_mut().poll(now);
        // To be copied from there and sent to the others.
        if let Some(code) = self.code().filter(|_| !self.told) {
            println!("the code of this game is {code}");
            self.told = true;
        }
        if self.failed.is_some() || matches!(self.line.borrow().state(), State::Failed(_)) {
            return Step::Going;
        }
        if self.host { self.lead(now, begin, two) } else { self.follow(now, two) }
    }

    fn lead(&mut self, now: Instant, begin: bool, two: bool) -> Step {
        let line = self.line.clone();
        let mut line = line.borrow_mut();
        let there = line.connected();
        let answers: Vec<_> = there.iter().map(|&n| (n, line.ready(n))).collect();
        for &(n, a) in &answers {
            // What was said before counts until something else is.
            if let Some(a) = a {
                self.pairs[n] = a.answer == BOTH;
            }
        }
        let people = |n: usize| 1 + usize::from(self.pairs[n]);
        let homes = settle(self.count, 1 + usize::from(two), &there.iter().map(|&n| (n, people(n))).collect::<Vec<_>>());
        self.homes.clone_from(&homes);
        // Whoever comes or goes in the last moment: it is asked anew.
        self.deal = self.deal.take().filter(|(d, _)| d.homes == homes);
        let deal = Deal { delay: 1, homes, begin: false, difficulty: self.difficulty, save: self.save };
        let fine = |answer| answer == YES || answer == BOTH;
        // Those for whom there is no character are not waited for.
        let answers: Vec<_> = answers.into_iter().filter(|a| deal.has(a.0)).collect();
        self.odd = answers.iter().find_map(|&(n, a)| a.filter(|a| !fine(a.answer)).map(|a| (n, reason(a.answer))));
        let agreed = !answers.is_empty() && answers.iter().all(|(_, a)| a.is_some_and(|a| fine(a.answer)));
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
        let full = self.full(there.len());
        let reaching = line.state() != State::Connected;
        let now_then = agreed && !reaching && (full || begin);
        // How long the ways are changes all the time: that is only settled as it begins.
        let deal = Deal { delay: if now_then { delay(ping) } else { 1 }, begin: now_then, ..deal };
        line.offer(deal.write(&self.same).into_bytes());
        if now_then {
            self.deal = Some((deal, now));
        }
        Step::Going
    }

    fn follow(&mut self, now: Instant, two: bool) -> Step {
        let line = self.line.clone();
        let mut line = line.borrow_mut();
        let yes = if two { BOTH } else { YES };
        let Some(offered) = line.offered() else {
            return Step::Going;
        };
        match Deal::read(offered, &self.same) {
            Ok(deal) => {
                self.count = deal.homes.len();
                self.homes.clone_from(&deal.homes);
                self.difficulty = deal.save.map_or(deal.difficulty, |s| s.party.difficulty);
                let me = line.me().unwrap_or(0);
                let there = line.connected();
                let reached = deal.homes.iter().flatten().all(|&s| usize::from(s) == me || there.contains(&s.into()));
                let member = deal.has(me);
                self.without = self.without.or(Some(now)).filter(|_| deal.begin && !member);
                if self.without.is_some_and(|t| now.duration_since(t) > PASSED_OVER) {
                    self.failed = Some("THE GAME HAS BEGUN WITHOUT YOU");
                } else if !deal.begin {
                    self.deal = None;
                    line.answer(yes);
                } else if member && (reached || self.deal.is_some()) {
                    line.answer(yes);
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
            let deal = Deal { delay: 2, homes: vec![Some(0), Some(1)], begin: true, difficulty: Difficulty::Hard, save };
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
        let three = Deal { delay: 3, homes: vec![Some(0), None, Some(2)], begin: false, difficulty: Difficulty::Hard, save: None };
        assert_eq!(Deal::read(three.write(&SAME).as_bytes(), &SAME), Ok(three.clone()));
        assert_eq!(Deal::read(Deal { save: Some(save), ..three }.write(&SAME).as_bytes(), &SAME), Err(NOT_UNDERSTOOD));
        // Two at one machine.
        for homes in [[Some(0), Some(0), Some(1)], [Some(0), Some(2), Some(2)]] {
            let deal = Deal { delay: 1, homes: homes.into(), begin: true, difficulty: Difficulty::Hard, save: None };
            assert_eq!(Deal::read(deal.write(&SAME).as_bytes(), &SAME), Ok(deal));
        }
        for bad in ["", "\n", "abcdef 7\n", "abcdef 7 2\n", "abcdef 7 0 01 1 1\n", "abcdef 7 99 01 1 1\n", "abcdef 7 2 0111 1 1\n", "abcdef 7 2 0 1 1\n", "abcdef 7 2 -1 1 1\n", "abcdef 7 2 03 1 1\n", "abcdef 7 2 01 2 1\n", "abcdef 7 2 01 1 3\n", "abcdef 7 2 01 1\n", "abcdef 7 2 01 1 1 1\n", "abcdef 7 2 010 1 1\n", "abcdef 7 2 0x 1 1\n", "x y z\n"] {
            assert_eq!(Deal::read(bad.as_bytes(), &SAME), Err(NOT_UNDERSTOOD), "{bad:?}");
        }
        assert_eq!(Deal::read(&[0xFF, 0xFE], &SAME), Err(NOT_UNDERSTOOD));
    }

    #[test]
    fn everybody_gets_a_character_while_there_are_any() {
        let (o, a, b, c) = (None, Some(0), Some(1), Some(2));
        for (count, host, there, homes) in [
            (2, 1, &[(1, 1)][..], &[a, b][..]),
            (3, 1, &[(1, 1)], &[a, b, o]),
            (3, 1, &[(2, 1)], &[a, o, c]),
            (3, 1, &[(1, 1), (2, 1)], &[a, b, c]),
            (3, 2, &[(1, 1)], &[a, a, b]),
            (3, 1, &[(1, 2)], &[a, b, b]),
            (3, 1, &[(2, 2)], &[a, c, c]),
            // Too many of them: one at each machine comes first.
            (3, 1, &[(1, 2), (2, 1)], &[a, b, c]),
            (3, 2, &[(1, 1), (2, 1)], &[a, b, c]),
            (2, 2, &[(1, 1)], &[a, b]),
            (3, 1, &[(1, 1), (2, 2)], &[a, b, c]),
            (3, 2, &[(1, 2)], &[a, a, b]),
            (2, 1, &[(1, 2)], &[a, b]),
            (3, 2, &[], &[a, a, o]),
        ] {
            assert_eq!(settle(count, host, there), homes, "{count} {host} {there:?}");
        }
    }
}
