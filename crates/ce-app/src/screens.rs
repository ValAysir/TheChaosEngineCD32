//! The screens between levels, and the map of a whole level.

use crate::compose::{set, Frame, LOW, WIDTH};
use crate::three::Three;
use ce_data::contents::{Contents, When};
use ce_data::gfx::{Image, Tile};
use ce_data::shop::{Ability, Art};
use ce_data::story::Painting;
use ce_data::Palette;
use ce_sim::interlude::{Item, Phase, Refusal};
use ce_sim::{Hire, Interlude, Kit, Member, World};

/// Letters and digits are this wide, whatever their pictures are.
const GLYPH: i32 = 8;
/// Ticks for which the bonus screen counts up.
const COUNTING: u32 = 40;

/// Draws one of these screens; `characters` are the numbers of those that are played.
pub fn draw(art: &Art, three: &Three, it: &Interlude, characters: &[usize], out: &mut Frame) {
    out.clear((WIDTH, LOW));
    let colours = match it.phase() {
        Phase::Bonus | Phase::Done => &art.bonus_colours,
        Phase::Revive(_) => &art.dead_colours,
        Phase::Shop(_) => &art.shop_colours,
    };
    let mut page = Page { art, colours, out };
    match it.phase() {
        Phase::Bonus | Phase::Done => page.bonus(it, characters, three),
        Phase::Revive(i) => page.revive(it, i, characters),
        Phase::Shop(i) => page.shop(it, i, characters),
    }
}

/// Where the summary has what one character did: left of the column and of the face, and where
/// the part in a hundred and the money are.
struct Column {
    face: i32,
    column: i32,
    part: (i32, i32),
    money: (i32, i32),
}

const FOR_TWO: [Column; 2] = [
    Column { face: 200, column: 196, part: (196, 152), money: (196, 178) },
    Column { face: 272, column: 276, part: (282, 152), money: (276, 178) },
];
/// On the picture for three.
const FOR_THREE: [Column; 3] = [
    Column { face: 191, column: 190, part: (196, 152), money: (196, 178) },
    Column { face: 234, column: 235, part: (240, 150), money: (236, 189) },
    Column { face: 277, column: 280, part: (284, 152), money: (276, 178) },
];
/// The third one between the others, on the picture for two.
const SQUEEZED: [Column; 3] = [
    Column { face: 200, column: 196, part: (196, 152), money: (196, 178) },
    Column { face: 236, column: 236, part: (241, 148), money: (236, 189) },
    Column { face: 272, column: 276, part: (282, 152), money: (276, 178) },
];

/// How large each share is, so that all of them make a hundred.
fn percent(shares: &[u32]) -> Vec<u32> {
    let all: u64 = shares.iter().map(|&s| u64::from(s)).sum();
    let mut left = 100;
    let count = shares.len();
    let part = |(i, &share): (usize, &u32)| {
        let own = (u64::from(share) * 100).checked_div(all).unwrap_or(100 / count.max(1) as u64) as u32;
        let own = if i + 1 == count { left } else { own };
        left -= own;
        own
    };
    shares.iter().enumerate().map(part).collect()
}

/// Of the first, second and third character's part.
const BLOCKS: [u32; 3] = [0x18_B838, 0xF0_A010, 0x28_70F0];
/// The length of the bar.
const LONG: i32 = 48;

/// Where each block begins and ends: together they fill the bar, but for one dark column before
/// each except the first.
fn blocks(parts: &[u32]) -> Vec<(i32, i32)> {
    let all = parts.iter().sum::<u32>().max(1);
    let mut done = 0;
    let mut blocks = Vec::new();
    for &part in parts {
        let from = (done * LONG as u32 / all) as i32;
        done += part;
        let to = (done * LONG as u32 / all) as i32;
        blocks.push((if from > 0 && to > from { from + 1 } else { from }, to));
    }
    blocks
}

struct Page<'a> {
    art: &'a Art,
    colours: &'a [u32],
    out: &'a mut Frame,
}

impl Page<'_> {
    /// Colour 0 is see-through.
    fn put(&mut self, image: &Image, x: i32, y: i32) {
        stamp(image, self.colours, (x, y), self.out);
    }

    /// `count` digits with zeros in front; too large a number shows as all nines.
    fn number(&mut self, n: u32, count: u32, x: i32, y: i32) {
        let art = self.art;
        let n = n.min(10u32.pow(count) - 1);
        for i in 0..count {
            let digit = n / 10u32.pow(count - 1 - i) % 10;
            self.put(&art.digits[digit as usize], x + i as i32 * GLYPH, y);
        }
    }

    /// One word to a line, in the middle of the shop's plate.
    fn words(&mut self, text: &str, middle: i32) {
        let art = self.art;
        let lines: Vec<&str> = text.split(' ').collect();
        let apart = if lines.len() > 2 { 8 } else { 10 };
        let top = middle - apart * lines.len() as i32 / 2;
        for (n, line) in lines.iter().enumerate() {
            let left = 277 - line.len() as i32 * GLYPH / 2;
            for (i, letter) in line.bytes().enumerate() {
                if let Some(image) = letter.checked_sub(b'A').and_then(|l| art.letters.get(usize::from(l))) {
                    self.put(image, left + i as i32 * GLYPH, top + apart * n as i32);
                }
            }
        }
    }

    /// How much of something there is, how much there could be now, and room for the rest.
    fn bar(&mut self, bars: &[Image], (has, could, most): (u32, u32, u32), x: i32, y: i32) {
        let length = |n: u32| (n.min(most) * 48).checked_div(most).unwrap_or(0) as usize;
        for column in 0..48 {
            let bar = if column < length(has) { 0 } else if column < length(could) { 1 } else { 2 };
            // The empty one is shorter than the others, but the same all along.
            let from = if bar == 2 { 4 + column % 24 } else { column };
            for line in 0..8 {
                let colour = bars[bar].pixels[line * bars[bar].width + from];
                set(self.out, x + column as i32, y + line as i32, self.colours[usize::from(colour)]);
            }
        }
    }

    /// A block for each part of a hundred, in a colour of its own, with a gap between them.
    fn division(&mut self, parts: &[u32], x: i32, y: i32) {
        for (i, (from, to)) in blocks(parts).into_iter().enumerate() {
            for (column, line) in (from..to).flat_map(|c| (0..8).map(move |l| (c, l))) {
                let colour = BLOCKS[i % BLOCKS.len()];
                // Lit from above, like the rest.
                let colour = match line {
                    0 => tint(&Palette([colour; 16]), 0xFF_FFFF).0[0],
                    1..=5 => colour,
                    _ => colour >> 1 & 0x7F_7F7F,
                };
                set(self.out, x + column, y + line, colour);
            }
            for line in (0..8).filter(|_| i > 0 && from > 0 && to > from) {
                set(self.out, x + from - 1, y + line, 0);
            }
        }
    }

    fn bonus(&mut self, it: &Interlude, characters: &[usize], three: &Three) {
        let art = self.art;
        let own = three.summary.as_ref().filter(|_| characters.len() > 2);
        match own {
            Some(picture) => picture.draw(0, self.out),
            None => self.put(&art.bonus, 0, 0),
        }
        let places = match (characters.len(), own) {
            (0..=2, _) => &FOR_TWO[..],
            (_, Some(_)) => &FOR_THREE[..],
            (_, None) => &SQUEEZED[..],
        };
        let shown = |n: u32| (u64::from(n) * u64::from(u32::from(it.ticks()).min(COUNTING)) / u64::from(COUNTING)) as u32;
        let (tally, to_do) = it.tally();
        for n in 0..6 {
            let (x, y) = (2 * n as i32, 36 + 24 * n as i32 + (n as i32 + 1) / 3);
            let all: u32 = tally.iter().map(|t| u32::from(t[n])).sum();
            self.number(to_do[n].into(), 4, 14 + x, y);
            self.number(shown(all), 4, 112 + x, y);
            self.bar(&art.bonus_bars, (shown(all), 0, to_do[n].into()), 55 + x, y);
            for (done, place) in tally.iter().zip(places) {
                self.number(shown(done[n].into()), 4, place.column, 56 + 16 * n as i32);
            }
        }
        let sum = |all: &[u16; 6]| all.iter().map(|&n| u32::from(n)).sum::<u32>();
        let (did, whole) = (tally.iter().map(sum).sum::<u32>(), sum(&to_do));
        self.bar(&art.bonus_bars, (shown(did), 0, whole), 68, 181);
        self.number(shown((did * 100).checked_div(whole).unwrap_or(0)), 3, 138, 180);
        // Whose share is how large.
        let shares = it.shares();
        let parts = percent(&shares);
        if parts.len() > 2 {
            self.division(&parts, 229, 163);
        } else {
            self.bar(&art.bonus_bars, (parts[0], parts[0] + parts[1], 100), 229, 163);
        }
        for (i, place) in places.iter().enumerate().take(characters.len()) {
            self.number(shown(parts[i]), 3, place.part.0, place.part.1);
            self.number(shown(shares[i]), 4, place.money.0, place.money.1);
            self.put(&art.faces[characters[i]], place.face, 9);
        }
    }

    /// The left half: what a character has.
    fn character(&mut self, m: &Member, kit: &Kit, character: usize) {
        let art = self.art;
        let (now, top) = (kit.limits(m.skill), kit.limits(u8::MAX));
        self.put(&art.portraits[character], 17, 32);
        self.bar(&art.bars, (m.skill.into(), 0, 10), 97, 23);
        self.bar(&art.bars, (m.stamina.into(), now.stamina.into(), top.stamina.into()), 105, 43);
        self.bar(&art.bars, (m.speed.into(), now.speed.into(), 10), 105, 63);
        self.bar(&art.bars, (m.wisdom.into(), now.wisdom.into(), 10), 97, 83);
        self.put(&art.weapons[character], 80, 112);
        self.bar(&art.bars, (m.power.into(), now.power.into(), top.power.into()), 96, 140);
        self.bar(&art.bars, (m.special.into(), 0, 6), 96, 181);
        let own = kit.abilities.iter().enumerate().filter(|&(n, _)| m.owns(n));
        for (slot, (_, ability)) in own.enumerate().take(4) {
            let (x, y) = ([14, 37][slot % 2], [150, 174][slot / 2]);
            self.put(&art.carried[ability.index()], x, y);
        }
    }

    fn shop(&mut self, it: &Interlude, i: usize, characters: &[usize]) {
        let art = self.art;
        self.put(&art.shop, 0, 0);
        self.character(it.member(i), it.kit(i), characters[i]);
        self.number(it.member(i).skill.into(), 2, 8, 12);
        self.number(it.member(i).money, 6, 18, 125);
        // There is room for two: the third comes with the one before.
        let first = i.saturating_sub(1);
        for (n, x) in [224, 272].into_iter().enumerate() {
            self.put(&art.faces[characters[first + n]], x, 15);
        }
        let turn = i - first;
        self.put(&art.lamps[2 * turn], [208, 257][turn], 47);
        self.number(it.member(i).lives.into(), 2, 247, 127);
        let abilities = &it.kit(i).abilities;
        for (n, ability) in abilities.iter().enumerate().filter(|&(n, _)| !it.member(i).owns(n)) {
            self.put(&art.carried[ability.index()], 213 + 23 * n as i32, 173);
        }
        let cursor = it.cursor();
        let said = it.said().filter(|&(item, _)| item == cursor).map(|(_, result)| result);
        let sold = said == Some(Ok(()));
        let arrow = &art.arrows[if sold { 2 } else { 1 }];
        match cursor {
            Item::Life => self.put(arrow, 170, 8),
            Item::Skill => self.put(arrow, 163, 35),
            Item::Stamina => self.put(arrow, 163, 62),
            Item::Speed => self.put(arrow, 172, 89),
            Item::Wisdom => self.put(arrow, 181, 116),
            Item::SpecialPower => self.put(arrow, 172, 174),
            Item::All => self.put(&art.levers[usize::from(sold)], 168, 136),
            Item::Exit => self.put(&art.levers[2], 288, 128),
            Item::WeaponPower => self.put(&art.small_lamps[0], 205, 149),
            Item::Ability(n) => {
                self.put(&art.levers[4], 206 + 23 * i32::from(n), 165);
                let Some(ability) = abilities.get(usize::from(n)) else {
                    return;
                };
                if !it.member(i).owns(n.into()) {
                    self.put(&art.for_sale[ability.index()], 213 + 23 * i32::from(n), 173);
                }
                self.put(&art.for_sale[ability.index()], 243, 139);
            }
        }
        if let Some(price) = it.price(i, cursor) {
            self.number(price.into(), 5, 247, 81);
        }
        let ability = |n: u8| abilities.get(usize::from(n)).map_or("", |a: &Ability| a.name());
        self.words(match (said, cursor) {
            (Some(Ok(())), _) => "SOLD",
            (Some(Err(Refusal::Money)), _) => "NOT ENOUGH MONEY",
            (Some(Err(Refusal::Most)), Item::Ability(_)) => "ALREADY YOURS",
            (Some(Err(Refusal::Most)), _) => "NO MORE TO BUY",
            (Some(Err(Refusal::Skill)), _) => "NEEDS MORE SKILL",
            (Some(Err(Refusal::NotReady)), _) => "RAISE THE REST",
            (Some(Err(Refusal::Computer)), _) => "FOR THE COMPUTER",
            (None, Item::Life) => "EXTRA LIFE",
            (None, Item::Skill) => "SKILL",
            (None, Item::Stamina) => "STAMINA",
            (None, Item::Speed) => "SPEED",
            (None, Item::Wisdom) => "WISDOM",
            (None, Item::All) => "BUY ALL",
            (None, Item::WeaponPower) => "WEAPON POWER",
            (None, Item::SpecialPower) => "SPECIAL POWER",
            (None, Item::Ability(n)) => ability(n),
            (None, Item::Exit) => "EXIT",
        }, 106);
    }

    fn revive(&mut self, it: &Interlude, i: usize, characters: &[usize]) {
        let art = self.art;
        self.put(&art.dead, 0, 0);
        let payer = it.payer(i).unwrap_or(i);
        self.character(it.member(payer), it.kit(payer), characters[payer]);
        self.number(it.member(payer).skill.into(), 2, 8, 12);
        self.number(it.member(payer).money, 6, 18, 125);
        self.put(&art.portraits[characters[i]], 255, 31);
        self.number(it.life_price().into(), 4, 224, 149);
        // Lamps by "yes" and "no".
        let x = if it.yes() { 165 } else { 301 };
        for (dx, dy) in (0..36).map(|n| (n % 6, n / 6)).filter(|&(x, y)| !(matches!(x, 0 | 5) && matches!(y, 0 | 5))) {
            set(self.out, x + 5 + dx, 172 + dy, 0x00_C8_00);
        }
    }
}

/// Lines of the picture around the map of a level.
const ABOVE: i32 = 18;
const BELOW: i32 = 42;

pub const NAMES: [&str; 6] = ["NAVVIE", "THUG", "MERCENARY", "GENTLEMAN", "BRIGAND", "PREACHER"];

/// The hiring screen.
pub fn hire(art: &Art, three: &Three, back: &Painting, it: &Hire, kits: &[Kit; 6], lives: u8, out: &mut Frame) {
    out.clear((WIDTH, LOW));
    let mut page = Page { art, colours: &back.colours, out };
    page.put(&back.image, 0, 0);
    let own = three.hire.as_ref().filter(|_| it.count() > 2);
    if let Some(picture) = own {
        picture.draw(WIDTH as i32 / 2, page.out);
    }
    let full = it.full();
    let shown = it.picks().last().copied().filter(|_| full).unwrap_or(it.cursor());
    page.character(&kits[shown].member(lives), &kits[shown], shown);
    page.words(NAMES[shown], 83);
    for (n, face) in art.faces.iter().enumerate().filter(|(n, _)| !it.picks().contains(n)) {
        let (x, y) = (42 * (n % 3) as i32, 43 * (n / 3) as i32);
        page.put(face, 174 + x, 110 + y);
        if !full && n == it.cursor() {
            page.put(&art.small_lamps[0], 165 + x, 101 + y);
        }
    }
    let places = match (it.count(), own) {
        (0..=2, _) => [192, 264, 0],
        (_, Some(_)) => [181, 224, 267],
        (_, None) => [192, 228, 264],
    };
    for (&pick, x) in it.picks().iter().zip(places) {
        page.put(&art.faces[pick], x, 9);
    }
    if full {
        page.put(&art.small_lamps[0], 305, 164);
    }
}

/// A page that is one picture.
pub fn painting(p: &Painting, out: &mut Frame) {
    out.clear((WIDTH, LOW));
    stamp(&p.image, &p.colours, (0, 0), out);
}

/// Darkens everything, for something to be read over it.
pub fn dim(out: &mut Frame) {
    out.pixels.iter_mut().for_each(|p| *p = *p >> 1 & 0x7F_7F7F);
    out.cards.iter_mut().for_each(|c| c.dark = true);
}

fn stamp(image: &Image, colours: &[u32], (left, top): (i32, i32), out: &mut Frame) {
    for (i, &value) in image.pixels.iter().enumerate().filter(|&(_, &value)| value != 0) {
        let (x, y) = (left + (i % image.width) as i32, top + (i / image.width) as i32);
        set(out, x, y, colours[usize::from(value) % colours.len()]);
    }
}

/// The whole level, made to fit between what floats above and below it: what each cell looks like on average.
pub fn map(world: &World, contents: &Contents, tiles: &[Tile], palette: &Palette, blink: bool, out: &mut Frame) {
    let (width, height) = world.map().pixel_size();
    let room = (out.width as i32, out.height as i32 - ABOVE - BELOW);
    // As large as fits, whatever part of a cell a dot then stands for.
    let (long, short) = if width * room.1 > height * room.0 { (width, room.0) } else { (height, room.1) };
    let (long, short) = (long.max(1), short.min(long.max(1)));
    let (across, down) = (width * short / long, height * short / long);
    let (left, top) = ((room.0 - across) / 2, ABOVE + (room.1 - down) / 2);
    let at = |x: i32, y: i32| {
        let tile = world.map().cell(x / 16, y / 16).and_then(|c| tiles.get(usize::from(c & 0x1FF)));
        tile.map_or(0, |t| palette.0[usize::from(t.0[(y % 16 * 16 + x % 16) as usize] & 15)])
    };
    for (x, y) in (0..down).flat_map(|y| (0..across).map(move |x| (x, y))) {
        // Nine places inside the dot.
        let part = |n: i32, k: i32| (n * 6 + 1 + 2 * k) * long / (short * 6);
        let places = (0..9).map(|k| at(part(x, k % 3), part(y, k / 3)));
        set(out, left + x, top + y, average(places));
    }
    let mut mark = |(x, y): (i32, i32), colour: u32| {
        let (x, y) = (left + x * short / long, top + y * short / long);
        for (dx, dy) in (0..25i32).map(|n| (n % 5 - 2, n / 5 - 2)) {
            let edge = dx.abs() == 2 || dy.abs() == 2;
            set(out, x + dx, y + dy, if edge { 0 } else { colour });
        }
    };
    for change in contents.changes.iter().filter(|c| matches!(c.when, When::Nodes { .. })) {
        mark((i32::from(change.x) * 16 + 8, i32::from(change.y) * 16 + 8), 0x40_FF40);
    }
    for node in world.nodes() {
        mark((node.x + 8, node.y + 40), if node.active() { 0x80_8080 } else { 0xFF_D020 });
    }
    for player in world.players().iter().filter(|p| p.standing() && blink) {
        mark(player.body.centre(), 0xFF_FFFF);
    }
}

fn average(colours: impl Iterator<Item = u32>) -> u32 {
    let (mut sum, mut count) = ([0u32; 3], 0);
    for colour in colours {
        for (part, shift) in sum.iter_mut().zip([16, 8, 0]) {
            *part += colour >> shift & 0xFF;
        }
        count += 1;
    }
    let [r, g, b] = sum.map(|s| s / count.max(1));
    r << 16 | g << 8 | b
}

/// Colours moved towards another one.
pub fn tint(palette: &Palette, towards: u32) -> Palette {
    Palette(palette.0.map(|c| {
        let part = |shift: u32| ((c >> shift & 0xFF) + (towards >> shift & 0xFF)) / 2 << shift;
        part(16) | part(8) | part(0)
    }))
}

/// Lights up the whole picture.
pub fn flash(left: u8, out: &mut Frame) {
    for pixel in out.pixels.iter_mut().filter(|_| left > 0) {
        *pixel = if left > 5 { 0xFF_FFFF } else { tint(&Palette([*pixel; 16]), 0xFF_FFFF).0[0] };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_fill_the_bar() {
        assert_eq!(blocks(&[33, 33, 34]), [(0, 15), (16, 31), (32, 48)]);
        assert_eq!(blocks(&[100, 0, 0]), [(0, 48), (48, 48), (48, 48)]);
        assert_eq!(blocks(&[0, 50, 50]), [(0, 0), (0, 24), (25, 48)]);
        assert_eq!(blocks(&[98, 1, 1]).last(), Some(&(48, 48)));
    }

    #[test]
    fn parts_make_a_hundred() {
        assert_eq!(percent(&[1, 1, 1]), [33, 33, 34]);
        assert_eq!(percent(&[0, 0, 0]), [33, 33, 34]);
        assert_eq!(percent(&[0, 0]), [50, 50]);
        assert_eq!(percent(&[3, 1]), [75, 25]);
        assert_eq!(percent(&[u32::MAX, u32::MAX, 0]), [50, 50, 0]);
    }

    #[test]
    fn tint_is_half_way() {
        assert_eq!(tint(&Palette([0x00_80FF; 16]), 0xFF_FFFF).0[0], 0x7F_BFFF);
    }

    #[test]
    fn average_keeps_the_colours_apart() {
        assert_eq!(average([0x10_00FF, 0x30_02FF].into_iter()), 0x20_01FF);
        assert_eq!(average(std::iter::empty()), 0);
    }

    #[test]
    fn flash_fades() {
        let mut out = Frame::new(2, 1);
        flash(0, &mut out);
        assert_eq!(out.pixels, [0; 2]);
        flash(3, &mut out);
        assert_eq!(out.pixels, [0x7F_7F7F; 2]);
        flash(9, &mut out);
        assert_eq!(out.pixels, [0xFF_FFFF; 2]);
    }
}
