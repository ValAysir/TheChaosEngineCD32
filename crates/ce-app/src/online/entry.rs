//! Typing something: a code, by keyboard or controller, or the server's name by keyboard.

use ce_net::{CODE, LETTERS};
use ce_sim::{Dir8, Input};

const LONGEST: usize = 38;
const REPEAT: (u32, u32) = (16, 5);
/// Ticks before it listens to buttons.
const SETTLE: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Code,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Yes,
    Back,
}

pub struct Entry {
    pub what: What,
    text: String,
    /// The letter of the code that is pointed at.
    cursor: usize,
    last: Input,
    holding: u32,
    ticks: u32,
}

impl Entry {
    pub fn new(what: What, text: &str) -> Entry {
        let last = Input { fire: true, special: true, ..Input::default() };
        Entry { what, text: text.to_ascii_uppercase(), cursor: 0, last, holding: 0, ticks: 0 }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    fn fits(&self, c: char) -> bool {
        match self.what {
            What::Code => c.is_ascii() && LETTERS.contains(&(c as u8)),
            What::Server => c.is_ascii_alphanumeric() || ".:-".contains(c),
        }
    }

    pub fn full(&self) -> bool {
        match self.what {
            What::Code => self.text.len() == CODE,
            // None is an answer, too.
            What::Server => true,
        }
    }

    pub fn letter(&mut self, c: char) {
        let c = c.to_ascii_uppercase();
        if !self.fits(c) {
            return;
        }
        if self.what == What::Code && self.cursor < self.text.len() {
            self.text.replace_range(self.cursor..=self.cursor, &c.to_string());
        } else if self.text.len() < if self.what == What::Code { CODE } else { LONGEST } {
            self.text.push(c);
        } else {
            return;
        }
        self.cursor = (self.cursor + 1).min(self.last_place());
    }

    fn last_place(&self) -> usize {
        self.text.len().min(CODE - 1)
    }

    pub fn erase(&mut self) {
        self.text.pop();
        self.cursor = self.last_place();
    }

    /// Instead of what is there.
    pub fn paste(&mut self, text: &str) {
        self.text.clear();
        self.cursor = 0;
        text.trim().chars().take(200).for_each(|c| self.letter(c));
    }

    /// Up and down turn the letter, left and right go to another, fire goes on and at last accepts.
    pub fn step(&mut self, input: &Input) -> Option<Done> {
        self.ticks += 1;
        let last = std::mem::replace(&mut self.last, *input);
        let way = |i: &Input| i.walk.or(i.aim);
        self.holding = if way(input) == way(&last) { self.holding + 1 } else { 0 };
        let again = self.holding >= REPEAT.0 && (self.holding - REPEAT.0) % REPEAT.1 == 0;
        if self.ticks <= SETTLE {
            return None;
        }
        if let Some((dx, dy)) = way(input).filter(|_| self.what == What::Code && (self.holding == 0 || again)).map(Dir8::step) {
            if dy != 0 {
                self.turn(dy);
            } else {
                let most = if self.full() { CODE - 1 } else { self.text.len() };
                self.cursor = (self.cursor as i32 + dx).clamp(0, most as i32) as usize;
            }
        }
        if input.special && !last.special {
            if self.text.is_empty() || self.what == What::Server {
                return Some(Done::Back);
            }
            self.erase();
        }
        if input.fire && !last.fire {
            if self.full() && (self.what == What::Server || self.cursor == CODE - 1) {
                return Some(Done::Yes);
            }
            if self.what == What::Code && self.cursor < self.text.len() {
                self.cursor = (self.cursor + 1).min(CODE - 1);
            }
        }
        None
    }

    fn turn(&mut self, by: i32) {
        let count = LETTERS.len() as i32;
        let now = self.text.as_bytes().get(self.cursor).and_then(|b| LETTERS.iter().position(|l| l == b));
        let next = match now {
            Some(n) => (n as i32 + by).rem_euclid(count),
            // Down from nothing is A, up is Z.
            None if by > 0 => 0,
            None => count - 1,
        };
        let c = char::from(LETTERS[next as usize]);
        if self.cursor < self.text.len() {
            self.text.replace_range(self.cursor..=self.cursor, &c.to_string());
        } else {
            self.text.push(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: Input = Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None };

    fn press(e: &mut Entry, input: Input) -> Option<Done> {
        for _ in 0..10 {
            e.step(&NOTHING);
        }
        e.step(&input)
    }

    fn way(d: Dir8) -> Input {
        Input { walk: Some(d), ..NOTHING }
    }

    #[test]
    fn typed_erased_and_pasted() {
        let mut e = Entry::new(What::Code, "");
        "ab1oxy zq".chars().for_each(|c| e.letter(c));
        assert_eq!((e.text(), e.full()), ("ABXYQ", true), "what does not fit is left out, and the last one can be corrected");
        e.erase();
        assert_eq!(e.text(), "ABXY");
        e.paste("  qrstu\n");
        assert_eq!(e.text(), "QRSTU");
        for _ in 0..9 {
            e.erase();
        }
        assert_eq!(e.text(), "");
        let mut e = Entry::new(What::Server, "");
        e.paste("play.example-1.com:7777 \u{1F600}");
        assert_eq!(e.text(), "PLAY.EXAMPLE-1.COM:7777");
        e.paste(&"x".repeat(500));
        assert_eq!(e.text().len(), LONGEST);
    }

    #[test]
    fn a_controller_can_do_it_alone() {
        let mut e = Entry::new(What::Code, "");
        let fire = Input { fire: true, ..NOTHING };
        for n in 0..5 {
            press(&mut e, way(Dir8::S));
            press(&mut e, way(Dir8::S));
            assert_eq!(press(&mut e, fire), if n == 4 { Some(Done::Yes) } else { None });
        }
        assert_eq!(e.text(), "BBBBB");
        press(&mut e, way(Dir8::W));
        press(&mut e, way(Dir8::N));
        assert_eq!(e.text(), "BBBAB");
        press(&mut e, way(Dir8::N));
        assert_eq!(e.text(), "BBBZB");
        let back = Input { special: true, ..NOTHING };
        for _ in 0..5 {
            assert_eq!(press(&mut e, back), None);
        }
        assert_eq!(press(&mut e, fire), None);
        assert_eq!(e.text(), "");
        assert_eq!(press(&mut e, back), Some(Done::Back));
    }

    #[test]
    fn what_was_held_does_not_count() {
        let mut e = Entry::new(What::Server, "HERE");
        for _ in 0..50 {
            assert_eq!(e.step(&Input { fire: true, special: true, ..NOTHING }), None);
        }
    }
}
