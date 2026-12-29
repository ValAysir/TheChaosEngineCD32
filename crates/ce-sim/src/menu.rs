//! A list of lines to choose from.

use crate::Input;

/// Ticks before a new list listens to buttons, and how a held direction repeats.
const SETTLE: u32 = 8;
const REPEAT: (u32, u32) = (18, 7);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Line {
    pub text: String,
    /// Shown below in small letters while this line is pointed at.
    pub detail: String,
    /// Whether it can be chosen.
    pub open: bool,
}

impl Line {
    pub fn new(text: impl Into<String>) -> Line {
        Line { text: text.into(), detail: String::new(), open: true }
    }

    pub fn with(self, detail: impl Into<String>) -> Line {
        Line { detail: detail.into(), ..self }
    }

    pub fn open(self, open: bool) -> Line {
        Line { open, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Pick(usize),
    Back,
}

#[derive(Debug, Clone, Hash)]
pub struct List {
    pub lines: Vec<Line>,
    pub cursor: usize,
    ticks: u32,
    last: Input,
    holding: u32,
    /// The same for left and right.
    aside: u32,
    /// Whether the stick has been let go since this came up.
    free: bool,
    settle: u32,
}

impl List {
    pub fn new(lines: Vec<Line>) -> List {
        let cursor = lines.iter().position(|l| l.open).unwrap_or(0);
        // What is held as it comes up does not count.
        let last = Input { fire: true, special: true, ..Input::default() };
        List { lines, cursor, ticks: 0, last, holding: 0, aside: 0, free: false, settle: SETTLE }
    }

    pub fn at(mut self, cursor: usize) -> List {
        self.cursor = cursor.min(self.lines.len().saturating_sub(1));
        self
    }

    /// For one that comes up while people are busy with something else.
    pub fn after(self, settle: u32) -> List {
        List { settle, ..self }
    }

    /// Chooses the line pointed at, if that is possible.
    pub fn confirm(&self) -> Option<Choice> {
        self.lines.get(self.cursor).filter(|l| l.open).map(|_| Choice::Pick(self.cursor))
    }

    /// Left or right, as often as a held direction repeats; for lines that have a value.
    pub fn sideways(&self) -> i32 {
        let (x, y) = self.last.walk.or(self.last.aim).map_or((0, 0), |d| d.step());
        let now = self.aside == 0 || self.aside >= REPEAT.0 && (self.aside - REPEAT.0) % REPEAT.1 == 0;
        if self.ticks > self.settle && y == 0 && now { x } else { 0 }
    }

    pub fn step(&mut self, input: &Input) -> Option<Choice> {
        self.ticks += 1;
        let last = std::mem::replace(&mut self.last, *input);
        let side = |i: &Input| i.walk.or(i.aim).map_or(0, |d| d.step().0);
        self.aside = if side(input) == side(&last) { self.aside + 1 } else { 0 };
        let way = |i: &Input| i.walk.or(i.aim).map_or(0, |d| d.step().1);
        self.holding = if way(input) == way(&last) { self.holding + 1 } else { 0 };
        self.free |= way(input) == 0;
        if self.free && way(input) != 0 && (self.holding == 0 || self.holding >= REPEAT.0 && (self.holding - REPEAT.0) % REPEAT.1 == 0) {
            let count = self.lines.len() as i32;
            let next = |at: usize| (at as i32 + way(input)).rem_euclid(count.max(1)) as usize;
            let mut at = next(self.cursor);
            while at != self.cursor && !self.lines[at].open {
                at = next(at);
            }
            self.cursor = at;
        }
        if self.ticks <= self.settle {
            return None;
        }
        let pick = self.confirm().filter(|_| input.fire && !last.fire);
        pick.or((input.special && !last.special).then_some(Choice::Back))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dir8;

    fn list(open: &[bool]) -> List {
        List::new(open.iter().map(|&o| Line::new("X").open(o)).collect())
    }

    fn press(l: &mut List, input: Input) -> Option<Choice> {
        for _ in 0..=SETTLE {
            assert_eq!(l.step(&Input::default()), None);
        }
        l.step(&input)
    }

    const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };

    #[test]
    fn skips_what_is_shut_and_goes_round() {
        let mut l = list(&[false, true, false, true]);
        assert_eq!(l.cursor, 1);
        let down = Input { walk: Some(Dir8::S), ..Input::default() };
        press(&mut l, down);
        assert_eq!(l.cursor, 3);
        press(&mut l, down);
        assert_eq!(l.cursor, 1);
        assert_eq!(press(&mut l, FIRE), Some(Choice::Pick(1)));
    }

    #[test]
    fn a_held_button_is_not_an_answer() {
        let mut l = list(&[true]);
        for _ in 0..50 {
            assert_eq!(l.step(&Input { special: true, ..FIRE }), None);
        }
        assert_eq!(press(&mut l, FIRE), Some(Choice::Pick(0)));
    }

    #[test]
    fn left_and_right_repeat() {
        let mut l = list(&[true, true]);
        let east = Input { walk: Some(Dir8::E), ..Input::default() };
        press(&mut l, east);
        let mut count = l.sideways();
        for _ in 0..REPEAT.0 + REPEAT.1 {
            l.step(&east);
            count += l.sideways();
        }
        assert_eq!((count, l.cursor), (3, 0));
        l.step(&Input { walk: Some(Dir8::NW), ..Input::default() });
        assert_eq!(l.sideways(), 0);
        l.step(&Input { walk: Some(Dir8::W), ..Input::default() });
        assert_eq!(l.sideways(), 0, "it was left already");
        l.step(&Input::default());
        l.step(&Input { walk: Some(Dir8::W), ..Input::default() });
        assert_eq!(l.sideways(), -1);
    }

    #[test]
    fn nothing_open_is_no_trap() {
        let mut l = list(&[false, false]);
        press(&mut l, Input { walk: Some(Dir8::S), ..Input::default() });
        assert_eq!(press(&mut l, FIRE), None);
        assert_eq!(press(&mut l, Input { special: true, ..Input::default() }), Some(Choice::Back));
    }
}
