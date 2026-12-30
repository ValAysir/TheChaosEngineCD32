//! Letters on the screen.

use crate::compose::{set, Frame, WIDTH};
use ce_data::gfx::Image;
use ce_data::story::Menu;

/// Small signs that the original's letters leave out, 5x7.
const SIGNS: [(char, [u8; 7]); 17] = [
    ('0', [14, 17, 19, 21, 25, 17, 14]),
    ('1', [4, 12, 4, 4, 4, 4, 14]),
    ('2', [14, 17, 1, 6, 8, 16, 31]),
    ('3', [30, 1, 1, 14, 1, 1, 30]),
    ('4', [2, 6, 10, 18, 31, 2, 2]),
    ('5', [31, 16, 30, 1, 1, 17, 14]),
    ('6', [14, 16, 30, 17, 17, 17, 14]),
    ('7', [31, 1, 2, 4, 4, 8, 8]),
    ('8', [14, 17, 17, 14, 17, 17, 14]),
    ('9', [14, 17, 17, 15, 1, 1, 14]),
    (',', [0, 0, 0, 0, 0, 4, 8]),
    ('\'', [4, 4, 0, 0, 0, 0, 0]),
    (':', [0, 4, 0, 0, 4, 0, 0]),
    ('/', [1, 1, 2, 4, 8, 16, 16]),
    ('[', [14, 8, 8, 8, 8, 8, 14]),
    (']', [14, 2, 2, 2, 2, 2, 14]),
    ('!', [4, 4, 4, 4, 4, 0, 4]),
];
/// Pixels from one letter to the next.
const SMALL: i32 = 8;
const BIG: i32 = 16;

/// `letters` as `GameData::small_letters` gives them.
pub struct Small(pub Vec<Image>);

impl Small {
    fn dot(&self, letter: char, x: i32, y: i32) -> bool {
        let index = match letter {
            'A'..='Z' => letter as usize - 'A' as usize,
            '&' => 26,
            '(' => 27,
            ')' => 28,
            '-' => 29,
            '.' => 30,
            _ => {
                let sign = SIGNS.iter().find(|(c, _)| *c == letter);
                return sign.is_some_and(|(_, rows)| x < 5 && y < 7 && rows[y as usize] >> (4 - x) & 1 == 1);
            }
        };
        self.0.get(index).and_then(|i| i.pixels.get((y * 8 + x) as usize)).is_some_and(|&p| p != 0)
    }

    /// With a shadow, so that it shows on anything.
    pub fn draw(&self, text: &str, (left, top): (i32, i32), colour: u32, out: &mut Frame) {
        for (n, letter) in (0..).zip(text.chars()) {
            for (x, y) in (0..64).map(|i| (i % 8, i / 8)).filter(|&(x, y)| self.dot(letter, x, y)) {
                set(out, left + n * SMALL + x + 1, top + y + 1, 0);
            }
            for (x, y) in (0..64).map(|i| (i % 8, i / 8)).filter(|&(x, y)| self.dot(letter, x, y)) {
                set(out, left + n * SMALL + x, top + y, colour);
            }
        }
    }

    pub fn centred(&self, text: &str, top: i32, colour: u32, out: &mut Frame) {
        self.draw(text, ((WIDTH as i32 - text.chars().count() as i32 * SMALL) / 2, top), colour, out);
    }
}

/// Words joined into lines of at most `most` letters.
pub fn wrap(words: &str, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= most => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// How wide an apostrophe is among them.
const NARROW: i32 = 6;

/// In the menu's letters, in the middle; `dark` for what cannot be chosen.
pub fn big(menu: &Menu, text: &str, top: i32, lit: bool, dark: bool, out: &mut Frame) {
    let wide = |letter: char| if letter == '\'' { NARROW } else { BIG };
    let mut next = (WIDTH as i32 - text.chars().map(wide).sum::<i32>()) / 2;
    for letter in text.chars() {
        let left = next;
        next += wide(letter);
        // There is no such sign: a piece of the stem of an I does for one.
        let stem = letter == '\'';
        let index = match letter {
            '\'' => 8,
            'A'..='Z' => letter as usize - 'A' as usize,
            '0'..='9' => letter as usize - '0' as usize + 27,
            _ => continue,
        };
        let Some(image) = if lit { &menu.lit } else { &menu.plain }.get(index) else {
            continue;
        };
        for (i, &value) in image.pixels.iter().enumerate().filter(|&(_, &v)| v != 0) {
            let colour = menu.back.colours[usize::from(value)];
            let colour = if dark { colour >> 2 & 0x3F_3F3F } else { colour };
            let (x, y) = ((i % 16) as i32, (i / 16) as i32);
            if !stem {
                set(out, left + x, top + y, colour);
            } else if (5..9).contains(&y) {
                set(out, left + x - (BIG - NARROW) / 2, top + y - 4, colour);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_no_longer_than_asked() {
        assert_eq!(wrap("ONE  TWO THREE FOUR", 8), ["ONE TWO", "THREE", "FOUR"]);
        assert!(wrap("", 5).is_empty());
    }

    #[test]
    fn unknown_signs_leave_a_gap() {
        let mut out = Frame::new(20, 20);
        Small(Vec::new()).draw("A~é", (0, 0), 1, &mut out);
        assert!(out.pixels.iter().all(|&p| p == 0));
        Small(Vec::new()).draw("1", (-3, -3), 1, &mut out);
        assert!(out.pixels.contains(&1));
    }
}
