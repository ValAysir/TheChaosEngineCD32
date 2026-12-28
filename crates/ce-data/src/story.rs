//! What comes before and after the game: story, title, hiring and the ending.

use crate::anim::Film;
use crate::gfx::Image;

/// Where the texts are in the program: the story by scene, and a report on each character.
pub(crate) const STORY: [(usize, std::ops::Range<usize>); 6] =
    [(43_609, 0..4), (43_348, 0..2), (43_348, 2..3), (43_447, 0..4), (43_447, 4..6), (43_297, 0..2)];
pub(crate) const REPORTS: [usize; 6] = [43_738, 43_908, 44_082, 44_332, 44_234, 44_478];
pub(crate) const ENDING: [usize; 4] = [48_120, 48_147, 48_179, 48_201];
pub(crate) const CREDITS: std::ops::Range<usize> = 68_297..68_815;
/// The moving scenes: files, and the palettes they go with.
pub(crate) const FILMS: [(&str, u8); 4] = [("A-BARON2", 53), ("A-BARON", 51), ("A-MANOR", 59), ("A-MUTANT", 61)];
/// The still ones before and after those.
pub(crate) const ENGINE: (&str, usize, u8) = ("ENGINPIC.PIC", 224, 49);
pub(crate) const GROUP: (&str, usize, u8) = ("GROUP.PIC", 320, 71);
pub(crate) const HIRE_PALETTE: u8 = 19;
pub(crate) const TITLE_PALETTE: u8 = 17;
pub(crate) const MENU_PALETTE: u8 = 11;
pub(crate) const FACE_PALETTE: u8 = 37;
/// How the face moves while it speaks: three bytes a step, or a zero and which text comes next.
pub(crate) const SPEECH: usize = 48_264;

/// A picture and its colours.
#[derive(Clone)]
pub struct Painting {
    pub image: Image,
    pub colours: Vec<u32>,
}

#[derive(Clone)]
pub enum Picture {
    Still(Image),
    Moving(Box<Film>),
}

#[derive(Clone)]
pub struct Scene {
    pub picture: Picture,
    pub colours: Vec<u32>,
    pub text: Vec<String>,
}

/// One step of the face in the ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speech {
    /// Which mouth, lower and upper part of the eyes.
    Look([u8; 3]),
    /// The next text.
    Text(u8),
}

pub struct Ending {
    pub back: Painting,
    /// 80x96: the face, then six in which it goes.
    pub faces: Vec<Image>,
    /// 48x48 and 48x8, for over the first face.
    pub mouths: Vec<Image>,
    pub eyes: [Vec<Image>; 2],
    pub speech: Vec<Speech>,
    pub text: Vec<String>,
    pub credits: Vec<String>,
}

/// The menu's letters: 16x16, plain and lit. A to Z, a gap, 0 to 9, then `&` and `#`.
pub struct Menu {
    pub back: Painting,
    pub plain: Vec<Image>,
    pub lit: Vec<Image>,
}

/// Lines of plain text up to a zero; anything that is not a letter or sign ends a line.
pub(crate) fn lines(data: &[u8]) -> Vec<String> {
    let until = data.split(|&b| b == 0).next().unwrap_or_default();
    let lines = until.split(|b| !(0x20..0x7F).contains(b)).map(|l| String::from_utf8_lossy(l).trim().to_owned());
    lines.filter(|l| !l.is_empty()).collect()
}

pub(crate) fn speech(data: &[u8]) -> Vec<Speech> {
    let mut steps = Vec::new();
    let mut rest = data;
    loop {
        match rest {
            [0, n, more @ ..] => {
                steps.push(Speech::Text(*n));
                rest = more;
            }
            [mouth @ 1..=0x7F, lower, upper, more @ ..] => {
                steps.push(Speech::Look([*mouth, *lower, *upper]));
                rest = more;
            }
            _ => return steps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_into_lines() {
        assert_eq!(lines(b"\x05SOME TIME,\xff\x06  LATER..\xff \xff\0NOT THIS"), ["SOME TIME,", "LATER.."]);
        assert!(lines(b"").is_empty());
    }

    #[test]
    fn speech_ends_at_a_high_byte_or_the_end() {
        let look = |a, b, c| Speech::Look([a, b, c]);
        assert_eq!(speech(&[0, 1, 2, 1, 3, 4, 1, 1, 0x80, 9]), [Speech::Text(1), look(2, 1, 3), look(4, 1, 1)]);
        assert_eq!(speech(&[1, 2]), []);
    }
}
