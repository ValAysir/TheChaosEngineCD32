//! Choosing the characters: the players pick in turn. Whoever is alone picks for the computer too.

use crate::{Control, Few, Input};

pub const CHARACTERS: usize = 6;
/// Characters in a row on the screen.
const ROW: usize = 3;
/// Ticks before a new choice listens to buttons.
const SETTLE: u16 = 12;
const REPEAT: (u16, u16) = (18, 8);

#[derive(Debug, Clone, Hash)]
pub struct Hire {
    controls: Few<Control>,
    picks: Vec<usize>,
    cursor: usize,
    ticks: u16,
    last: Input,
    holding: u16,
    chosen: bool,
    back: bool,
}

impl Hire {
    pub fn new(controls: impl Into<Few<Control>>) -> Hire {
        Hire { controls: controls.into(), picks: Vec::new(), cursor: 0, ticks: 0, last: held(), holding: 0, chosen: false, back: false }
    }

    /// Whose controls count now.
    pub fn driver(&self) -> usize {
        // The first one has the last word.
        let own = if self.full() { 0 } else { self.picks.len() };
        let person = |&i: &usize| self.controls[i] == Control::Human;
        Some(own).filter(person).or_else(|| (0..self.controls.len()).find(person)).unwrap_or(own)
    }

    /// How many characters there will be.
    pub fn count(&self) -> usize {
        self.controls.len()
    }

    /// Whether everyone has been picked.
    pub fn full(&self) -> bool {
        self.picks.len() == self.count()
    }

    /// Whose character is picked now, and whether a person will play it.
    pub fn turn(&self) -> Option<(usize, Control)> {
        Some(self.picks.len()).and_then(|i| Some((i, *self.controls.get(i)?)))
    }

    /// The character pointed at.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn picks(&self) -> &[usize] {
        &self.picks
    }

    /// All, once that has been confirmed.
    pub fn chosen(&self) -> Option<Few<usize>> {
        Few::of(&self.picks).filter(|_| self.chosen)
    }

    /// Somebody wants to go back to where they came from.
    pub fn back(&self) -> bool {
        self.back
    }

    /// Someone joins or leaves; what has been picked stays.
    pub fn set_control(&mut self, i: usize, control: Control) {
        if let Some(c) = self.controls.get_mut(i) {
            *c = control;
        }
        self.settle();
    }

    fn settle(&mut self) {
        (self.ticks, self.last, self.holding) = (0, held(), 0);
    }

    pub fn step(&mut self, inputs: &[Input]) {
        if self.chosen || self.back {
            return;
        }
        self.ticks = self.ticks.saturating_add(1);
        let now = inputs.get(self.driver()).copied().unwrap_or_default();
        let last = std::mem::replace(&mut self.last, now);
        let ready = self.ticks > SETTLE;
        let way = |i: Input| i.walk.or(i.aim);
        self.holding = if way(now) == way(last) { self.holding.saturating_add(1) } else { 0 };
        let again = self.holding >= REPEAT.0 && (self.holding - REPEAT.0) % REPEAT.1 == 0;
        if let Some(dir) = way(now).filter(|_| !self.full() && (self.holding == 0 || again)) {
            self.go(dir.step());
        }
        if ready && now.fire && !last.fire {
            if self.full() {
                self.chosen = true;
            } else if !self.picks.contains(&self.cursor) {
                self.picks.push(self.cursor);
                let next = self.free().next();
                self.cursor = next.unwrap_or(0);
                self.settle();
            }
        } else if ready && now.special && !last.special {
            self.undo();
        }
    }

    /// One step back at a time.
    pub fn undo(&mut self) {
        match self.picks.pop() {
            Some(pick) => self.cursor = pick,
            None => self.back = true,
        }
        self.settle();
    }

    fn free(&self) -> impl Iterator<Item = usize> + '_ {
        (0..CHARACTERS).filter(|c| !self.picks.contains(c))
    }

    /// To the next one that way who is still free, round the edges.
    fn go(&mut self, (dx, dy): (i32, i32)) {
        let rows = CHARACTERS / ROW;
        let (mut x, mut y) = (self.cursor % ROW, self.cursor / ROW);
        for _ in 0..ROW {
            x = (x as i32 + dx).rem_euclid(ROW as i32) as usize;
            y = (y as i32 + dy).rem_euclid(rows as i32) as usize;
            if !self.picks.contains(&(y * ROW + x)) {
                self.cursor = y * ROW + x;
                return;
            }
            if dx == 0 {
                // Whoever stood there is taken: try beside them.
                x = (x + 1) % ROW;
                y = (y as i32 - dy).rem_euclid(rows as i32) as usize;
            }
        }
    }
}

/// As if every button had been held all along.
fn held() -> Input {
    Input { fire: true, special: true, ..Input::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dir8;

    const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };
    const NOTHING: Input = Input { fire: false, ..FIRE };
    const BACK: Input = Input { special: true, ..NOTHING };
    const HUMAN: [Control; 2] = [Control::Human; 2];
    const ALONE: [Control; 2] = [Control::Human, Control::Partner];

    fn press(h: &mut Hire, who: usize, input: Input) {
        let mut inputs = [NOTHING; 2];
        for _ in 0..=SETTLE {
            h.step(&inputs);
        }
        inputs[who] = input;
        h.step(&inputs);
    }

    fn go(dir: Dir8) -> Input {
        Input { walk: Some(dir), ..NOTHING }
    }

    #[test]
    fn alone_picks_both() {
        let mut h = Hire::new(ALONE);
        press(&mut h, 0, go(Dir8::E));
        press(&mut h, 0, FIRE);
        assert_eq!((h.picks(), h.cursor(), h.driver()), (&[1][..], 0, 0));
        press(&mut h, 0, FIRE);
        assert_eq!(h.chosen(), None, "that still has to be confirmed");
        press(&mut h, 0, FIRE);
        assert_eq!(h.chosen(), Some([1, 0].into()));
    }

    #[test]
    fn first_player_picks_first() {
        let mut h = Hire::new(HUMAN);
        press(&mut h, 1, FIRE);
        assert!(h.picks().is_empty());
        press(&mut h, 0, FIRE);
        press(&mut h, 0, FIRE);
        assert_eq!(h.picks(), [0], "now it is the other's turn");
        press(&mut h, 1, FIRE);
        press(&mut h, 0, FIRE);
        assert_eq!(h.chosen(), Some([0, 1].into()));
    }

    #[test]
    fn nobody_twice() {
        for first in 0..CHARACTERS {
            let mut h = Hire::new(ALONE);
            h.picks = vec![first];
            for start in h.free().collect::<Vec<_>>() {
                for dir in [Dir8::N, Dir8::E, Dir8::S, Dir8::W, Dir8::NE, Dir8::SW] {
                    h.cursor = start;
                    h.go(dir.step());
                    assert_ne!(h.cursor, first, "{start} {dir:?}");
                }
            }
            // Everybody else can be reached.
            let mut seen = vec![h.free().next().unwrap()];
            let mut n = 0;
            while n < seen.len() {
                for dir in [Dir8::N, Dir8::E, Dir8::S, Dir8::W] {
                    h.cursor = seen[n];
                    h.go(dir.step());
                    if !seen.contains(&h.cursor) {
                        seen.push(h.cursor);
                    }
                }
                n += 1;
            }
            assert_eq!(seen.len(), 5, "{first}");
        }
    }

    #[test]
    fn can_take_a_pick_back() {
        let mut h = Hire::new(ALONE);
        press(&mut h, 0, FIRE);
        press(&mut h, 0, FIRE);
        press(&mut h, 0, BACK);
        assert_eq!((h.picks(), h.cursor()), (&[0][..], 1));
        press(&mut h, 0, BACK);
        assert!(h.picks().is_empty() && !h.back());
        press(&mut h, 0, BACK);
        assert!(h.back());
    }

    #[test]
    fn joining_and_leaving() {
        let mut h = Hire::new(HUMAN);
        press(&mut h, 0, FIRE);
        h.set_control(1, Control::Partner);
        press(&mut h, 0, FIRE);
        h.set_control(1, Control::Human);
        press(&mut h, 1, BACK);
        assert_eq!(h.picks().len(), 2, "the first player has the last word");
        press(&mut h, 0, FIRE);
        assert!(h.chosen().is_some());
    }

    #[test]
    fn a_button_held_from_before_does_nothing() {
        let mut h = Hire::new(ALONE);
        for _ in 0..100 {
            h.step(&[Input { special: true, ..FIRE }]);
        }
        assert!(h.picks().is_empty() && !h.back());
    }
}
