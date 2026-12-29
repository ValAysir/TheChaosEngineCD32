//! What floats over a level, on a picture drawn by hand: portrait, lives, ability, power, health
//! and money of each character, in the corners. It is shown smaller than the level's own dots would
//! allow, so it is laid over the finished picture. Without the drawn one there is `hud` alone.

use crate::compose::{set, Card, Frame};
use crate::hud::{self, grey, number, Status};
use crate::scale::Fit;
use crate::three::Picture;
use ce_data::gfx::Image;
use ce_data::panel::Panel;
use ce_data::shop::Art;
use ce_data::Palette;

pub const SIZE: (usize, usize) = (160, 97);
/// How large it is next to the level, in hundredths, and how far from the edge in the level's dots.
const PART: i32 = 40;
const EDGE: i32 = 3;
/// The portrait, a little larger than the game has it, so that it fills its circle.
const PORTRAIT: (i32, i32, i32) = (11, 27, 57);
const LIVES: (i32, i32) = (9, 11);
const ABILITY: (i32, i32) = (69, 17);
/// Around an ability.
const RIM: u32 = 0x4F_4F5B;
const MONEY: (i32, i32) = (92, 64);
/// The first column and line inside each glass tube, and how long both are.
const POWER: (i32, i32) = (97, 23);
const HEALTH: (i32, i32) = (104, 41);
const TUBE: i32 = 46;
/// As much power as fits in, and as much health as anybody can ever have.
const PARTS: i32 = 6;
const MOST_HEALTH: i32 = 100;
/// What is in a tube, line by line.
const GREEN: [u32; 8] = [0x0A_5551, 0x3B_9D06, 0x4B_B200, 0x47_AB00, 0x47_AB00, 0x4A_B300, 0x45_A600, 0x14_3100];
const ORANGE: [u32; 8] = [0x6B_4430, 0xD8_7808, 0xF0_9000, 0xE8_8400, 0xE8_8400, 0xF0_9000, 0xD8_7400, 0x4C_2000];
/// Between two parts.
const DARK: [u32; 8] = [0x00_1828, 0x00_1728, 0x0F_2639, 0x0A_3A57, 0x00_456A, 0x00_476C, 0x00_4164, 0x00_131D];
/// The lamp for whoever lends an ability, on the golden knob.
const LAMP: (i32, i32) = (81, 40);

/// Left, top, width and height of block `i` in the window: at the bottom left and right, the third
/// at the top right.
pub fn place(i: usize, fit: &Fit, window: (u32, u32)) -> (i32, i32, u32, u32) {
    let (left, top, width, height) = fit.place(window);
    let scale = fit.scale as i32;
    let long = |n: usize| (n as i32 * PART * scale + 50) / 100;
    let (w, h, edge) = (long(SIZE.0), long(SIZE.1), EDGE * scale);
    let (right, bottom) = (left + width as i32 - edge - w, top + height as i32 - edge - h);
    let (x, y) = match i {
        0 => (left + edge, bottom),
        1 => (right, bottom),
        _ => (right, top + edge),
    };
    (x, y, w as u32, h as u32)
}

/// `about`: where in the picture people and monsters are.
pub fn draw(plate: &Picture, p: &Panel, art: &Art, palette: &Palette, who: &[Status], about: &[(i32, i32)], out: &mut Frame) {
    // One dot of the level to one of the window is enough to know who is behind what.
    let fit = Fit { scale: 1, size: (out.width, out.height) };
    for (player, status) in who.iter().enumerate() {
        let (left, top, ..) = place(player, &fit, (out.width as u32, out.height as u32));
        let block = block(plate, p, art, palette, status);
        let dot = |n: usize| if plate.solid(((n % SIZE.0) as i32, (n / SIZE.0) as i32)) { 0xFF00_0000 | block.pixels[n] } else { 0 };
        // Nobody disappears behind it.
        let faint = about.iter().any(|&(x, y)| {
            let mut body = (y + 4..y + 32).step_by(2).flat_map(|y| (x + 4..x + 28).step_by(2).map(move |x| (x - left, y - top)));
            body.any(|(x, y)| x >= 0 && y >= 0 && plate.solid((x * 100 / PART, y * 100 / PART)))
        });
        out.cards.push(Card { player, pixels: (0..SIZE.0 * SIZE.1).map(dot).collect(), faint, dark: false });
    }
}

/// A card in this many dots, each the mean of what it covers: 0xAARRGGBB.
pub fn sized(card: &Card, (width, height): (u32, u32)) -> Vec<u32> {
    let (width, height) = (width as usize, height as usize);
    // Which dots each one covers, and how much of them, in parts of one new dot.
    let covers = |n: usize, new: usize, old: usize| {
        (n * old / new..((n + 1) * old).div_ceil(new)).map(move |k| (k, (((k + 1) * new).min((n + 1) * old) - (k * new).max(n * old)) as u64))
    };
    let whole = (SIZE.0 * SIZE.1) as u64;
    let dot = |x: usize, y: usize| {
        let mut sums = [0u64; 4];
        for ((i, wide), (j, high)) in covers(x, width, SIZE.0).flat_map(|c| covers(y, height, SIZE.1).map(move |r| (c, r))) {
            let c = card.pixels[j * SIZE.0 + i];
            if c >> 24 != 0 {
                sums[3] += wide * high;
                (0..3).for_each(|k| sums[k] += wide * high * u64::from(c >> (8 * k) & 0xFF));
            }
        }
        let solid = sums[3];
        if solid == 0 {
            return 0;
        }
        let part = |k: usize| ((sums[k] / solid) as u32 >> u32::from(card.dark)) << (8 * k);
        let alpha = (solid * 255 / whole) as u32 >> u32::from(card.faint);
        alpha << 24 | part(2) | part(1) | part(0)
    };
    (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| dot(x, y)).collect()
}

/// Everything about one character.
fn block(plate: &Picture, p: &Panel, art: &Art, palette: &Palette, status: &Status) -> Frame {
    let mut out = Frame::new(SIZE.0, SIZE.1);
    plate.draw(0, &mut out);
    let colour = |value: u8| art.shop_colours[usize::from(value) % art.shop_colours.len()];

    if let Some(image) = art.portraits.get(status.character) {
        let (left, top, size) = PORTRAIT;
        for (x, y) in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
            // Only in the hole, not on the ring around it.
            if out.pixels[(top + y) as usize * SIZE.0 + (left + x) as usize] == 0 {
                let c = larger(image, size, (x, y), &colour);
                set(&mut out, left + x, top + y, if status.stamina == 0 { grey(c) } else { c });
            }
        }
    }
    if let Some(image) = status.ability.and_then(|n| art.carried.get(n)) {
        let ready = status.special > 0;
        // Dark while there is no power for it.
        let shade = |c: u32| if ready { c } else { c >> 1 & 0x7F_7F7F };
        let own = itself(art, image);
        let dots = || (0..own.len()).filter(|&n| own[n]).map(|n| (n, ABILITY.0 + (n % image.width) as i32, ABILITY.1 + (n / image.width) as i32));
        // Some are nearly black themselves.
        for ((_, x, y), (dx, dy)) in dots().flat_map(|dot| hud::NEXT_TO.map(|next| (dot, next))) {
            set(&mut out, x + dx, y + dy, shade(RIM));
        }
        dots().for_each(|(n, x, y)| set(&mut out, x, y, shade(colour(image.pixels[n]))));
    }

    let mut fill = |tube: (i32, i32), from: i32, to: i32, colours: &[u32; 8]| {
        for (x, (y, &c)) in (from..to).flat_map(|x| (0..).zip(colours).map(move |line| (x, line))) {
            set(&mut out, tube.0 + x, tube.1 + y, c);
        }
    };
    let part = |n: i32| (TUBE * n * 2 + PARTS) / (PARTS * 2);
    for n in 0..PARTS.min(status.special.into()) {
        fill(POWER, part(n), part(n + 1) - 1, &GREEN);
        fill(POWER, part(n + 1) - 1, part(n + 1), &DARK);
    }
    // Whoever has any has at least one line of it.
    let length = |points: u8| (i32::from(points).min(MOST_HEALTH) * TUBE + MOST_HEALTH - 1) / MOST_HEALTH;
    fill(HEALTH, 0, length(status.most), &ORANGE);
    fill(HEALTH, 0, length(status.stamina), &GREEN);

    if status.endless {
        hud::endless((LIVES.0 - 1, LIVES.1 + 1), &mut out);
    } else {
        number(status.lives.into(), 2, &p.large_digits, 7, LIVES, &mut |image, x, y| hud::plain(image, palette, (x, y), &mut out));
    }
    number(status.score, 6, &art.digits, 8, MONEY, &mut |image, x, y| hud::stamp(image, art, (x, y), |c| c, &mut out));
    if let Some(lamp) = art.small_lamps.first().filter(|_| status.lends) {
        hud::stamp(lamp, art, LAMP, |c| c, &mut out);
    }
    out
}

/// Which dots of an ability's picture are not the ground on which the shop shows it, or a shadow
/// on that. Those are the two values that are most common along the edges of all of them.
fn itself(art: &Art, image: &Image) -> Vec<bool> {
    let edge = |i: &Image, n: usize| {
        let (x, last) = (n % i.width, i.pixels.iter().rposition(|&v| v != 0).unwrap_or(0));
        x == 0 || x + 1 == i.width || n < i.width || n / i.width == last / i.width
    };
    let mut counts = [0; 256];
    for i in &art.carried {
        (0..i.pixels.len()).filter(|&n| edge(i, n)).for_each(|n| counts[usize::from(i.pixels[n])] += 1);
    }
    counts[0] = 0;
    let mut values: Vec<u8> = (1..=255).collect();
    values.sort_by_key(|&v| std::cmp::Reverse(counts[usize::from(v)]));
    let ground = &values[..2];

    // Only as far as it goes on from the edge: the thing itself may have the same colours.
    let mut own: Vec<bool> = image.pixels.iter().map(|&v| v != 0).collect();
    let mut open: Vec<usize> = (0..own.len()).filter(|&n| edge(image, n)).collect();
    while let Some(n) = open.pop() {
        if own[n] && ground.contains(&image.pixels[n]) {
            own[n] = false;
            let x = n % image.width;
            open.extend([(x > 0).then(|| n - 1), (x + 1 < image.width).then_some(n + 1), n.checked_sub(image.width), Some(n + image.width)].into_iter().flatten().filter(|&n| n < own.len()));
        }
    }
    own
}

/// The colour at a place of a picture that has been stretched to `size`, mixed from the four
/// dots around it, in 256ths.
fn larger(image: &Image, size: i32, (x, y): (i32, i32), colour: &impl Fn(u8) -> u32) -> u32 {
    let (width, height) = (image.width as i32, (image.pixels.len() / image.width) as i32);
    let place = |n: i32, of: i32| {
        let at = ((2 * n + 1) * of * 128 / size - 128).clamp(0, (of - 1) * 256);
        (at >> 8, at & 0xFF)
    };
    let ((left, right_part), (top, low_part)) = (place(x, width), place(y, height));
    let dot = |x: i32, y: i32| match image.pixels[(y.min(height - 1) * width + x.min(width - 1)) as usize] {
        0 => 0,
        v => colour(v),
    };
    let four = [
        (dot(left, top), (256 - right_part) * (256 - low_part)),
        (dot(left + 1, top), right_part * (256 - low_part)),
        (dot(left, top + 1), (256 - right_part) * low_part),
        (dot(left + 1, top + 1), right_part * low_part),
    ];
    let mixed = |shift: u32| four.iter().map(|&(c, part)| (c >> shift & 0xFF) * part as u32).sum::<u32>() >> 16;
    mixed(16) << 16 | mixed(8) << 8 | mixed(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::tests::{test_art, test_panel, ONE};

    /// Colour 0x123456 with a black hole for the portrait, and nothing in the last column.
    fn plate() -> Picture {
        let hole = |x: usize, y: usize| (x as i32 - 39).pow(2) + (y as i32 - 55).pow(2) < 30 * 30;
        let dot = |n: usize| match (n % SIZE.0, n / SIZE.0) {
            (159, _) => None,
            (x, y) => Some(if hole(x, y) { 0 } else { 0x12_3456 }),
        };
        Picture::of(SIZE.0, (0..SIZE.0 * SIZE.1).map(dot).collect())
    }

    fn art() -> Art {
        let plain = |width: usize, height: usize, value: u8| Image { width, pixels: vec![value; width * height] };
        Art { portraits: vec![plain(48, 48, 40)], digits: (0..10).map(|n| plain(8, 8, 20 + n)).collect(), small_lamps: vec![plain(8, 8, 33)], ..test_art() }
    }

    fn one(status: Status) -> impl Fn((i32, i32)) -> u32 {
        let out = block(&plate(), &test_panel(), &art(), &Palette(std::array::from_fn(|i| i as u32)), &status);
        move |(x, y)| out.pixels[y as usize * SIZE.0 + x as usize]
    }

    #[test]
    fn everything_is_at_its_place() {
        let at = one(ONE);
        assert_eq!([LIVES.0, LIVES.0 + 7].map(|x| at((x, LIVES.1))), [1, 4], "three lives");
        let gold = |at: &dyn Fn((i32, i32)) -> u32| (0..14).filter(|&x| at((LIVES.0 - 1 + x, LIVES.1 + 3)) == 0xFF_D860).count();
        assert_eq!((gold(&at), gold(&one(Status { endless: true, ..ONE }))), (0, 3), "or no end of them");
        let money: Vec<u32> = (0..6).map(|n| at((MONEY.0 + 8 * n, MONEY.1)) >> 16).collect();
        assert_eq!(money, [20, 20, 21, 22, 25, 20]);
        assert_eq!((at((39, 55)), at((39, 23))), (0x28_2828, 0x12_3456), "the portrait stays in its hole");
        assert_eq!(at(LAMP), 0x12_3456);
        assert_eq!(one(Status { lends: true, ..ONE })(LAMP), 0x21_2121);
        assert_eq!(one(Status { stamina: 0, ..ONE })((39, 55)), 0x14_1414, "fallen");
    }

    #[test]
    fn power_comes_in_six_parts() {
        let row = |special| {
            let at = one(Status { special, ..ONE });
            (0..TUBE).map(|x| at((POWER.0 + x, POWER.1 + 3))).collect::<Vec<_>>()
        };
        for special in [0, 1, 3, 6, 9] {
            let row = row(special);
            let parts = usize::from(special.min(6));
            assert_eq!(row.iter().filter(|&&c| c == DARK[3]).count(), parts);
            let end = row.iter().rposition(|&c| c != 0x12_3456).map_or(0, |n| n + 1);
            assert_eq!(end, [0, 8, 15, 23, 31, 38, 46][parts]);
        }
    }

    #[test]
    fn health_is_green_on_orange_and_leaves_room_to_grow() {
        let row = |stamina, most| {
            let at = one(Status { stamina, most, ..ONE });
            let count = |colours: [u32; 8]| (0..=TUBE).filter(|x| at((HEALTH.0 + x, HEALTH.1 + 3)) == colours[3]).count();
            (count(GREEN), count(ORANGE))
        };
        assert_eq!(row(30, 30), (14, 0));
        assert_eq!(row(15, 30), (7, 7));
        assert_eq!(row(1, 100), (1, 45));
        assert_eq!(row(0, 50), (0, 23));
        assert_eq!(row(255, 255), (46, 0));
    }

    #[test]
    fn the_ability_is_dark_without_power() {
        // The ground of the pictures is left out, but not what is of the same colour inside.
        let mut art = art();
        for image in &mut art.carried {
            for n in [40, 55, 56, 57, 72] {
                image.pixels[n] = 60;
            }
            image.pixels[56] = 50;
        }
        let shown = |special| {
            let status = Status { special, ability: Some(0), ..ONE };
            let out = block(&plate(), &test_panel(), &art, &Palette([0; 16]), &status);
            [40, 56, 45].map(|n| out.pixels[(ABILITY.1 as usize + n / 16) * SIZE.0 + ABILITY.0 as usize + n % 16])
        };
        assert_eq!((shown(1), shown(0)), ([0x3C_3C3C, 0x32_3232, 0x12_3456], [0x1E_1E1E, 0x19_1919, 0x12_3456]));
    }

    #[test]
    fn blocks_are_small_and_in_the_corners() {
        for window in [(1280, 800), (1920, 1080), (2560, 1440), (3840, 2160), (424, 240)] {
            let fit = crate::scale::level(window, Default::default());
            let places = [0, 1, 2].map(|i| place(i, &fit, window));
            let (left, top, across, down) = fit.place(window);
            for (x, y, w, h) in places {
                assert!(x >= left && y >= top && x + w as i32 <= left + across as i32 && y + h as i32 <= top + down as i32);
                assert!((w * 100).abs_diff(160 * 40 * fit.scale) <= 50 && (h * 100).abs_diff(97 * 40 * fit.scale) <= 50);
            }
            assert!(places[0].0 < places[1].0 && places[1].0 == places[2].0 && places[2].1 < places[1].1);
        }
        assert_eq!(place(0, &crate::scale::level((1920, 1080), Default::default()), (1920, 1080)), (12, 913, 256, 155));
    }

    #[test]
    fn whoever_is_behind_shows_through() {
        let mut out = Frame::new(480, 270);
        let behind = (420, 230);
        draw(&plate(), &test_panel(), &art(), &Palette([0; 16]), &[ONE; 3], &[behind], &mut out);
        assert_eq!(out.cards.iter().map(|c| c.faint).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!((out.cards[0].pixels[0], out.cards[0].pixels[159]), (0xFF12_3456, 0));
        crate::screens::dim(&mut out);
        assert!(out.cards.iter().all(|c| c.dark));
        out.clear((320, 200));
        assert!(out.cards.is_empty());
    }

    #[test]
    fn a_smaller_one_is_the_mean_of_what_it_covers() {
        let half = |n: usize| if n % 2 == 0 { 0xFF00_0020 } else { 0xFF00_0040 };
        let mut card = Card { player: 0, pixels: (0..SIZE.0 * SIZE.1).map(half).collect(), faint: false, dark: false };
        let all = (SIZE.0 as u32, SIZE.1 as u32);
        assert_eq!(sized(&card, all), card.pixels);
        assert!(sized(&card, (80, 97)).iter().all(|&c| c == 0xFF00_0030));
        (card.faint, card.dark) = (true, true);
        assert!(sized(&card, (80, 97)).iter().all(|&c| c == 0x7F00_0018));
        // Where only half is there, it is half there.
        card = Card { player: 0, pixels: (0..SIZE.0 * SIZE.1).map(|n| if n % 2 == 0 { 0 } else { 0xFF11_2233 }).collect(), faint: false, dark: false };
        assert!(sized(&card, (80, 97)).iter().all(|&c| c == 0x7F11_2233));
        assert_eq!(sized(&card, (192, 116)).len(), 192 * 116);
    }
}
