//! The status panel over the bottom of the picture. Places are in `docs/formats.md`.

use crate::compose::{blit, set, Drawn, HEIGHT, WIDTH};
use ce_data::gfx::Image;
use ce_data::panel::{self, Panel, PARTS};
use ce_data::Palette;

/// The panel's top line on the screen.
pub const TOP: i32 = (HEIGHT - panel::HEIGHT) as i32;
const PIPS: u8 = 6;
/// The stamina bar: from the left of the character's part, from the top, and its height.
const BAR: (i32, i32, i32) = (8, 18, 5);
/// The window that shows the ability.
const WINDOW: (i32, i32) = (65, 4);
/// Its longest, in pixels; each stands for two points.
const BAR_MOST: i32 = 49;

/// What the panel tells about one character.
pub struct Status<'a> {
    pub face: &'a Image,
    pub lives: u8,
    pub score: u32,
    pub special: u8,
    /// `Ability::index` of the one that is ready.
    pub ability: Option<usize>,
    pub stamina: u8,
    pub most: u8,
}

/// `palettes`: normal, and dimmed for the face of someone who has fallen.
pub fn draw(p: &Panel, palettes: &[Palette; 2], who: &[Status], nodes: u8, treasure: u32, out: &mut [u32]) {
    let [palette, dim] = palettes;
    for y in TOP..HEIGHT as i32 {
        for x in 0..WIDTH as i32 {
            set(out, x, y, palette.0[0]);
        }
    }
    blit(&Drawn::image(&p.back, (0, 0), palette), (0, TOP), out);
    for (status, part) in who.iter().zip(PARTS) {
        let left = part as i32 - if part == PARTS[0] { 24 } else { 32 };
        let colours = if status.stamina == 0 { dim } else { palette };
        blit(&Drawn::image(status.face, (0, 0), colours), (left, TOP), out);
    }
    for (status, part) in who.iter().zip(PARTS) {
        let x = part as i32;
        if let Some(image) = status.ability.and_then(|n| p.abilities.get(n)) {
            // Dark while there is no power for it.
            let colours = if status.special > 0 { palette } else { dim };
            blit(&Drawn::image(image, (0, 0), colours), (x + WINDOW.0, TOP + WINDOW.1), out);
        }
        let mut put = |image: &Image, x: i32, y: i32| blit(&Drawn::image(image, (0, 0), palette), (x, TOP + y), out);
        number(status.lives.into(), 2, &p.large_digits, 7, (x, 3), &mut put);
        number(status.score, 6, &p.digits, 6, (x + 21, 5), &mut put);
        for n in 0..PIPS {
            // They fill up from the bottom.
            let full = PIPS - n <= status.special;
            put(&p.pips[usize::from(!full)], x + 86, 3 + 3 * i32::from(n));
        }
    }
    let mut put = |image: &Image, x: i32, y: i32| blit(&Drawn::image(image, (0, 0), palette), (x, TOP + y), out);
    number(nodes.into(), 2, &p.large_digits, 7, (137, 6), &mut put);
    number(treasure, 4, &p.digits, 6, (171, 7), &mut put);
    // A pip's colours: what there is, and what there could be.
    let shade = |pip: &Image| palette.0[usize::from(pip.pixels[0] & 15)];
    let (is, could) = (shade(&p.pips[0]), shade(&p.pips[1]));
    for (status, part) in who.iter().zip(PARTS) {
        let (left, top, height) = (part as i32 + BAR.0, TOP + BAR.1, BAR.2);
        let length = |points: u8| (i32::from(points) + 1) / 2;
        for x in 0..length(status.most).min(BAR_MOST) {
            let colour = if x < length(status.stamina) { is } else { could };
            for y in 0..height {
                set(out, left + x, top + y, colour);
            }
        }
    }
}

/// `count` digits, with zeros in front; too large a number shows as all nines.
fn number(n: u32, count: u32, digits: &[Image], step: i32, at: (i32, i32), put: &mut impl FnMut(&Image, i32, i32)) {
    let n = n.min(10u32.pow(count) - 1);
    for i in 0..count {
        let digit = n / 10u32.pow(count - 1 - i) % 10;
        put(&digits[digit as usize], at.0 + i as i32 * step, at.1);
    }
}

/// Puts a sign in the middle of the playing area.
pub fn sign(image: &Image, palette: &Palette, out: &mut [u32]) {
    let height = image.pixels.len() / image.width;
    let at = ((WIDTH - image.width) / 2, (TOP as usize - height) / 2);
    blit(&Drawn::image(image, (0, 0), palette), (at.0 as i32, at.1 as i32), out);
}

const A: [u8; 7] = [14, 17, 17, 31, 17, 17, 17];
const D: [u8; 7] = [30, 17, 17, 17, 17, 17, 30];
const E: [u8; 7] = [31, 16, 16, 30, 16, 16, 31];
const G: [u8; 7] = [14, 17, 16, 23, 17, 17, 14];
const H: [u8; 7] = [17, 17, 17, 31, 17, 17, 17];
const M: [u8; 7] = [17, 27, 21, 21, 17, 17, 17];
const N: [u8; 7] = [17, 25, 21, 19, 17, 17, 17];
const O: [u8; 7] = [14, 17, 17, 17, 17, 17, 14];
const R: [u8; 7] = [30, 17, 17, 30, 20, 18, 17];
const T: [u8; 7] = [31, 4, 4, 4, 4, 4, 4];
const V: [u8; 7] = [17, 17, 17, 17, 17, 10, 4];
const GAP: [u8; 7] = [0; 7];

/// The original files have no such signs.
pub fn game_over() -> Image {
    spelled(&[G, A, M, E, GAP, O, V, E, R])
}

pub fn the_end() -> Image {
    spelled(&[T, H, E, GAP, E, N, D])
}

/// 5x7 letters, two pixels to a dot.
fn spelled(letters: &[[u8; 7]]) -> Image {
    let width = letters.len() * 12;
    let dot = |x: usize, y: usize| {
        let (letter, column) = (x / 12, x % 12 / 2);
        column < 5 && letters[letter][y / 2] >> (4 - column) & 1 == 1
    };
    let pixels = (0..14).flat_map(|y| (0..width).map(move |x| u8::from(dot(x, y)))).collect();
    Image { width, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: usize, height: usize, value: u8) -> Image {
        Image { width, pixels: vec![value; width * height] }
    }

    /// Digit n is drawn in colour n + 1, small and large; pips in 11 and 12.
    fn test_panel() -> Panel {
        Panel {
            back: plain(320, 24, 15),
            digits: (0..10).map(|n| plain(6, 7, n + 1)).collect(),
            large_digits: (0..10).map(|n| plain(6, 9, n + 1)).collect(),
            pips: vec![plain(8, 2, 11), plain(8, 2, 12)],
            abilities: vec![plain(16, 16, 9), plain(16, 16, 14)],
        }
    }

    fn drawn(lives: u8, score: u32, special: u8, stamina: u8, nodes: u8, treasure: u32) -> impl Fn(i32, i32) -> u32 {
        let face = plain(32, 24, 13);
        let status = || Status { face: &face, lives, score, special, ability: Some(1), stamina, most: 30 };
        let palette = Palette(std::array::from_fn(|i| i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        let dim = Palette(std::array::from_fn(|i| 100 + i as u32));
        draw(&test_panel(), &[palette, dim], &[status(), status()], nodes, treasure, &mut out);
        move |x, y| out[(TOP + y) as usize * WIDTH + x as usize]
    }

    #[test]
    fn digits_are_at_their_places() {
        let at = drawn(3, 1250, 0, 30, 4, 87);
        for x in [24, 224] {
            assert_eq!((at(x, 3), at(x + 7, 3)), (1, 4), "lives 03");
            let score: Vec<u32> = (0..6).map(|i| at(x + 21 + i * 6, 5)).collect();
            assert_eq!(score, [1, 1, 2, 3, 6, 1]);
        }
        assert_eq!((at(137, 6), at(144, 6)), (1, 5));
        assert_eq!([at(171, 7), at(177, 7), at(183, 7), at(189, 7)], [1, 1, 9, 8]);
        assert_eq!((at(0, 0), at(192, 0)), (13, 13), "faces");
    }

    #[test]
    fn large_numbers_do_not_overflow() {
        let at = drawn(200, 4_000_000, 0, 30, 255, 70_000);
        assert_eq!((at(24, 3), at(45, 5), at(137, 6), at(189, 7)), (10, 10, 10, 10));
    }

    #[test]
    fn the_ability_is_dark_without_power() {
        let at = |special| drawn(0, 0, special, 30, 0, 0)(PARTS[0] as i32 + WINDOW.0 + 3, WINDOW.1 + 3);
        assert_eq!((at(1), at(0)), (14, 114));
    }

    #[test]
    fn pips_fill_with_special_power() {
        let at = drawn(3, 0, 2, 30, 0, 0);
        let pips: Vec<u32> = (0..6).map(|n| at(24 + 86, 3 + 3 * n)).collect();
        assert_eq!(pips, [12, 12, 12, 12, 11, 11]);
    }

    #[test]
    fn bar_is_half_the_stamina() {
        let at = drawn(3, 0, 0, 11, 0, 0);
        let row: Vec<u32> = (32..60).map(|x| at(x, 18)).collect();
        assert_eq!(row.iter().filter(|&&c| c == 11).count(), 6);
        assert_eq!(row.iter().filter(|&&c| c == 12).count(), 9);
    }

    #[test]
    fn a_fallen_face_is_dimmed() {
        let at = drawn(3, 0, 0, 0, 0, 0);
        assert_eq!((at(0, 0), at(24 + 50, 0)), (113, 15));
    }

    #[test]
    fn game_over_sign_has_its_shape() {
        let sign = game_over();
        assert_eq!((sign.width, sign.pixels.len()), (108, 108 * 14));
        let mut out = vec![0; WIDTH * HEIGHT];
        super::sign(&sign, &Palette([7; 16]), &mut out);
        assert!(out.contains(&7));
    }
}
