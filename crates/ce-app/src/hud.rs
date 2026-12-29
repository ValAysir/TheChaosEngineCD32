//! What floats over a level: a face and numbers for each character, nodes and treasure.

use crate::compose::{blit, set, Drawn, Frame, HEIGHT, WIDTH};
use ce_data::gfx::Image;
use ce_data::panel::Panel;
use ce_data::shop::Art;
use ce_data::Palette;

const PIPS: u8 = 6;
/// Each character's block, and how far it is from the edge of the picture.
const BLOCK: (i32, i32) = (116, 32);
const EDGE: i32 = 5;
/// Inside a block: the bar and its height, the lives, the score, the ability and the pips.
const BAR: (i32, i32, i32) = (36, 4, 5);
const LIVES: (i32, i32) = (36, 15);
const SCORE: (i32, i32) = (54, 16);
const WINDOW: (i32, i32) = (91, 8);
const POWER: (i32, i32) = (108, 6);
/// The longest bar, in pixels; each stands for two points.
const BAR_MOST: i32 = 49;
const BLACK: Palette = Palette([0; 16]);
pub const NEXT_TO: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

/// What there is to tell about one character.
#[derive(Clone, Copy)]
pub struct Status {
    pub character: usize,
    pub lives: u8,
    /// They are never lost.
    pub endless: bool,
    pub score: u32,
    pub special: u8,
    /// `Ability::index` of the one that is ready.
    pub ability: Option<usize>,
    pub stamina: u8,
    pub most: u8,
    /// A person has borrowed one of his abilities.
    pub lends: bool,
}

/// With a black edge, so that it shows on anything.
fn put(image: &Image, palette: &Palette, (x, y): (i32, i32), out: &mut Frame) {
    for (dx, dy) in NEXT_TO {
        blit(&Drawn::image(image, (0, 0), &BLACK), (x + dx, y + dy), out);
    }
    plain(image, palette, (x, y), out);
}

/// Without the edge.
pub fn plain(image: &Image, palette: &Palette, at: (i32, i32), out: &mut Frame) {
    blit(&Drawn::image(image, (0, 0), palette), at, out);
}

/// One of the shop's pictures.
pub fn stamp(image: &Image, art: &Art, (left, top): (i32, i32), change: impl Fn(u32) -> u32, out: &mut Frame) {
    for (n, &value) in image.pixels.iter().enumerate().filter(|(_, &v)| v != 0) {
        let colour = art.shop_colours[usize::from(value) % art.shop_colours.len()];
        set(out, left + (n % image.width) as i32, top + (n / image.width) as i32, change(colour));
    }
}

pub fn grey(colour: u32) -> u32 {
    let light = ((colour >> 16 & 0xFF) + (colour >> 8 & 0xFF) + (colour & 0xFF)) / 6;
    light << 16 | light << 8 | light
}

/// Top-left of block `i` of so many, which stand in order.
fn corner(i: usize, count: usize, out: &Frame) -> (i32, i32) {
    let (w, top) = (out.width as i32, out.height as i32 - EDGE - BLOCK.1);
    let left = match (i, count) {
        (0, _) => EDGE,
        (1, 3) => (w - BLOCK.0) / 2,
        _ => w - EDGE - BLOCK.0,
    };
    (left, top)
}

/// What else there is to tell.
pub struct Rest<'a> {
    pub nodes: u8,
    pub treasure: u32,
    /// Where in the picture people and monsters are.
    pub about: &'a [(i32, i32)],
}

/// `palettes`: normal, and dimmed for what cannot be used.
pub fn draw(p: &Panel, art: &Art, palettes: &[Palette; 2], who: &[Status], rest: &Rest, out: &mut Frame) {
    let [palette, dim] = palettes;
    out.whole();
    // A pip's colours: what there is, and what there could be.
    let shade = |pip: &Image| palette.0[usize::from(pip.pixels[0] & 15)];
    let (is, could) = (shade(&p.pips[0]), shade(&p.pips[1]));
    for (i, status) in who.iter().enumerate() {
        let (left, top) = corner(i, who.len(), out);
        let under = |&(x, y): &(i32, i32)| x + 28 > left && x + 4 < left + BLOCK.0 && y + 32 > top && y < top + BLOCK.1;
        // Nobody disappears behind it.
        out.faint = rest.about.iter().any(under);
        let fallen = status.stamina == 0;
        stamp(&art.faces[status.character], art, (left, top), |c| if fallen { grey(c) } else { c }, out);
        let length = |points: u8| ((i32::from(points) + 1) / 2).min(BAR_MOST);
        let most = length(status.most);
        for (x, y) in (-1..=BAR.2).flat_map(|y| (-1..=most).map(move |x| (x, y))) {
            let inside = (0..most).contains(&x) && (0..BAR.2).contains(&y);
            let colour = if !inside { 0 } else if x < length(status.stamina) { is } else { could };
            set(out, left + BAR.0 + x, top + BAR.1 + y, colour);
        }
        let mut digits = |image: &Image, x: i32, y: i32| put(image, palette, (left + x, top + y), out);
        number(status.score, 6, &p.digits, 6, SCORE, &mut digits);
        if status.endless {
            endless((left + LIVES.0, top + LIVES.1 + 1), out);
        } else {
            number(status.lives.into(), 2, &p.large_digits, 7, LIVES, &mut |image, x, y| put(image, palette, (left + x, top + y), out));
        }
        for n in 0..PIPS {
            // They fill up from the bottom.
            let full = PIPS - n <= status.special;
            put(&p.pips[usize::from(!full)], palette, (left + POWER.0, top + POWER.1 + 3 * i32::from(n)), out);
        }
        if let Some(n) = status.ability {
            // Dark while there is no power for it.
            let ready = status.special > 0;
            let at = (left + WINDOW.0, top + WINDOW.1);
            match p.abilities.get(n).filter(|image| image.pixels.iter().any(|&v| v & 15 != 0)) {
                Some(image) => put(image, if ready { palette } else { dim }, at, out),
                // One of them is missing there; the shop has it.
                None => {
                    if let Some(image) = art.carried.get(n) {
                        stamp(image, art, at, |c| if ready { c } else { c >> 1 & 0x7F_7F7F }, out);
                    }
                }
            }
        }
        if status.lends {
            if let Some(lamp) = art.small_lamps.first() {
                stamp(lamp, art, (left + 13, top - 7), |c| c, out);
            }
        }
        out.faint = false;
    }
    team(p, palette, rest, out);
}

/// Nodes and treasure, which are everybody's.
pub fn team(p: &Panel, palette: &Palette, rest: &Rest, out: &mut Frame) {
    let middle = out.width as i32 / 2;
    icon(&NODE, (middle - 44, EDGE), 0xA8_D8FF, out);
    icon(&CHEST, (middle + 6, EDGE), 0xFF_D860, out);
    let mut digits = |image: &Image, x: i32, y: i32| put(image, palette, (x, y), out);
    number(rest.nodes.into(), 2, &p.large_digits, 7, (middle - 31, EDGE), &mut digits);
    number(rest.treasure, 4, &p.digits, 6, (middle + 20, EDGE + 1), &mut digits);
}

/// Eleven dots to a line.
const NODE: [u16; 9] = [0x070, 0x0F8, 0x0F8, 0x070, 0x020, 0x070, 0x070, 0x0F8, 0x1FC];
const CHEST: [u16; 9] = [0x000, 0x0FC, 0x1FE, 0x1FE, 0x000, 0x1CE, 0x1FE, 0x1FE, 0x1FE];

/// Thirteen dots to a line: no end of lives.
const ENDLESS: [u16; 6] = [0x0E38, 0x1144, 0x2082, 0x2082, 0x1144, 0x0E38];

pub fn endless((left, top): (i32, i32), out: &mut Frame) {
    let dots = (0..84).map(|n| (n % 14, n / 14)).filter(|&(x, y)| ENDLESS[y as usize] >> (13 - x) & 1 == 1);
    dots.clone().flat_map(|(x, y)| NEXT_TO.map(|(dx, dy)| (x + dx, y + dy))).for_each(|(x, y)| set(out, left + x, top + y, 0));
    dots.for_each(|(x, y)| set(out, left + x, top + y, 0xFF_D860));
}

/// A small sign of one colour.
fn icon(rows: &[u16; 9], (left, top): (i32, i32), colour: u32, out: &mut Frame) {
    let dots: Vec<(i32, i32)> = (0..99).map(|n| (n % 11, n / 11)).filter(|&(x, y)| rows[y as usize] >> (10 - x) & 1 == 1).collect();
    for &(x, y) in &dots {
        for (dx, dy) in NEXT_TO {
            set(out, left + x + dx, top + y + dy, 0);
        }
    }
    dots.iter().for_each(|&(x, y)| set(out, left + x, top + y, colour));
}

/// `count` digits, with zeros in front; too large a number shows as all nines.
pub fn number(n: u32, count: u32, digits: &[Image], step: i32, at: (i32, i32), put: &mut impl FnMut(&Image, i32, i32)) {
    let n = n.min(10u32.pow(count) - 1);
    for i in 0..count {
        let digit = n / 10u32.pow(count - 1 - i) % 10;
        put(&digits[digit as usize], at.0 + i as i32 * step, at.1);
    }
}

/// Puts a sign in the middle of the page.
pub fn sign(image: &Image, palette: &Palette, out: &mut Frame) {
    let height = (image.pixels.len() / image.width) as i32;
    sign_at(image, palette, (HEIGHT as i32 - height) / 2, out);
}

pub fn sign_at(image: &Image, palette: &Palette, top: i32, out: &mut Frame) {
    let left = (WIDTH as i32 - image.width as i32) / 2;
    blit(&Drawn::image(image, (0, 0), palette), (left, top), out);
}

const A: [u8; 7] = [14, 17, 17, 31, 17, 17, 17];
const E: [u8; 7] = [31, 16, 16, 30, 16, 16, 31];
const G: [u8; 7] = [14, 17, 16, 23, 17, 17, 14];
const M: [u8; 7] = [17, 27, 21, 21, 17, 17, 17];
const O: [u8; 7] = [14, 17, 17, 17, 17, 17, 14];
const R: [u8; 7] = [30, 17, 17, 30, 20, 18, 17];
const V: [u8; 7] = [17, 17, 17, 17, 17, 10, 4];
const GAP: [u8; 7] = [0; 7];

/// The original files have no such signs.
pub fn game_over() -> Image {
    spelled(&[G, A, M, E, GAP, O, V, E, R])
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
pub mod tests {
    use super::*;

    fn plain(width: usize, height: usize, value: u8) -> Image {
        Image { width, pixels: vec![value; width * height] }
    }

    /// Digit n is drawn in colour n + 1, small and large; pips in 11 and 12.
    pub fn test_panel() -> Panel {
        Panel {
            back: plain(320, 24, 15),
            digits: (0..10).map(|n| plain(6, 7, n + 1)).collect(),
            large_digits: (0..10).map(|n| plain(6, 9, n + 1)).collect(),
            pips: vec![plain(8, 2, 11), plain(8, 2, 12)],
            abilities: vec![plain(16, 16, 0), plain(16, 16, 14)],
        }
    }

    pub fn test_art() -> Art {
        let none = || plain(1, 1, 0);
        Art {
            shop: none(),
            bonus: none(),
            dead: none(),
            shop_colours: (0..64).map(|n| n * 0x01_0101).collect(),
            bonus_colours: vec![0],
            dead_colours: vec![0],
            portraits: Vec::new(),
            faces: vec![plain(32, 32, 60)],
            weapons: Vec::new(),
            carried: vec![plain(16, 18, 50); 2],
            for_sale: Vec::new(),
            letters: Vec::new(),
            digits: Vec::new(),
            bars: Vec::new(),
            bonus_bars: Vec::new(),
            arrows: Vec::new(),
            levers: Vec::new(),
            lamps: Vec::new(),
            small_lamps: Vec::new(),
        }
    }

    pub const ONE: Status = Status { character: 0, lives: 3, endless: false, score: 1250, special: 2, ability: Some(1), stamina: 11, most: 30, lends: false };
    /// The smallest and the largest picture of a level.
    const SIZES: [(usize, usize); 2] = [(424, 240), (480, 270)];

    fn drawn(size: (usize, usize), who: &[Status], nodes: u8, treasure: u32) -> Frame {
        among(size, who, &Rest { nodes, treasure, about: &[] })
    }

    fn among(size: (usize, usize), who: &[Status], rest: &Rest) -> Frame {
        let mut out = Frame::new(size.0, size.1);
        out.pixels.fill(0x00_9900);
        let palettes = [Palette(std::array::from_fn(|i| i as u32)), Palette(std::array::from_fn(|i| 100 + i as u32))];
        draw(&test_panel(), &test_art(), &palettes, who, rest, &mut out);
        out
    }

    fn at(out: &Frame, i: usize, count: usize, place: (i32, i32)) -> u32 {
        let (left, top) = corner(i, count, out);
        out.pixels[(top + place.1) as usize * out.width + (left + place.0) as usize]
    }

    #[test]
    fn blocks_are_in_the_picture_and_apart() {
        for size in SIZES {
            let out = Frame::new(size.0, size.1);
            for count in 1..=3 {
                let mut places: Vec<_> = (0..count).map(|i| corner(i, count, &out)).collect();
                places.sort_unstable();
                assert!(places.iter().all(|&(x, y)| x >= EDGE && y > 200 && x + BLOCK.0 + EDGE <= size.0 as i32 && y + BLOCK.1 < size.1 as i32));
                assert!(places.windows(2).all(|p| p[0].0 + BLOCK.0 + 8 < p[1].0), "{places:?}");
            }
        }
    }

    #[test]
    fn digits_are_at_their_places() {
        for size in SIZES {
            let out = drawn(size, &[ONE, ONE, ONE], 4, 87);
            for i in 0..3 {
                assert_eq!([LIVES.0, LIVES.0 + 7].map(|x| at(&out, i, 3, (x, LIVES.1))), [1, 4], "lives 03");
                let score: Vec<u32> = (0..6).map(|n| at(&out, i, 3, (SCORE.0 + n * 6, SCORE.1))).collect();
                assert_eq!(score, [1, 1, 2, 3, 6, 1]);
                assert_eq!(at(&out, i, 3, (0, 0)), 0x3C_3C3C, "a face");
            }
            let top = |x: i32| out.pixels[(EDGE + 1) as usize * out.width + (out.width as i32 / 2 + x) as usize];
            assert_eq!([-31, -24, 20, 26, 32, 38].map(top), [1, 5, 1, 1, 9, 8]);
        }
    }

    #[test]
    fn large_numbers_do_not_overflow() {
        let much = Status { lives: 200, score: 4_000_000, special: 200, most: 255, stamina: 255, ..ONE };
        let out = drawn(SIZES[0], &[much], 255, 70_000);
        assert_eq!([LIVES, SCORE].map(|p| at(&out, 0, 1, p)), [10, 10]);
        // The bar ends before the ability.
        assert_eq!(at(&out, 0, 1, (BAR.0 + BAR_MOST, BAR.1 + 2)), 0);
        assert_eq!(at(&out, 0, 1, (BAR.0 + BAR_MOST + 1, BAR.1 + 2)), 0x00_9900);
    }

    #[test]
    fn pips_and_bar_show_how_much() {
        let out = drawn(SIZES[0], &[ONE], 0, 0);
        let pips: Vec<u32> = (0..6).map(|n| at(&out, 0, 1, (POWER.0 + 2, POWER.1 + 3 * n))).collect();
        assert_eq!(pips, [12, 12, 12, 12, 11, 11]);
        let row: Vec<u32> = (0..60).map(|x| at(&out, 0, 1, (BAR.0 + x, BAR.1 + 2))).collect();
        assert_eq!((row.iter().filter(|&&c| c == 11).count(), row.iter().filter(|&&c| c == 12).count()), (6, 9));
    }

    #[test]
    fn the_ability_is_dark_without_power_and_never_missing() {
        let shown = |special, n| at(&drawn(SIZES[0], &[Status { special, ability: Some(n), ..ONE }], 0, 0), 0, 1, (WINDOW.0 + 3, WINDOW.1 + 3));
        assert_eq!((shown(1, 1), shown(0, 1)), (14, 114));
        assert_eq!((shown(1, 0), shown(0, 0)), (0x32_3232, 0x19_1919), "the shop's, where the panel has none");
    }

    #[test]
    fn a_fallen_face_is_dark() {
        let out = drawn(SIZES[0], &[Status { stamina: 0, ..ONE }], 0, 0);
        assert_eq!(at(&out, 0, 1, (0, 0)), 0x1E_1E1E);
    }

    #[test]
    fn whoever_stands_behind_a_block_shows_through() {
        let place = corner(1, 2, &Frame::new(424, 240));
        let out = among(SIZES[0], &[ONE, ONE], &Rest { nodes: 0, treasure: 0, about: &[(200, 100), place] });
        assert_eq!((at(&out, 0, 2, (0, 0)), at(&out, 1, 2, (0, 0))), (0x3C_3C3C, 0x1E_6A1E));
    }

    #[test]
    fn game_over_sign_has_its_shape() {
        let sign = game_over();
        assert_eq!((sign.width, sign.pixels.len()), (108, 108 * 14));
        let mut out = Frame::new(480, 270);
        out.page();
        super::sign(&sign, &Palette([7; 16]), &mut out);
        assert!(out.pixels.contains(&7));
    }
}
