//! The screens between levels, and the map of a whole level.

use crate::compose::{set, HEIGHT, WIDTH};
use ce_data::contents::{Contents, When};
use ce_data::gfx::{Image, Tile};
use ce_data::shop::{Ability, Art};
use ce_data::story::Painting;
use ce_data::Palette;
use ce_sim::interlude::{Item, Phase, Refusal};
use ce_sim::{Hire, Interlude, Kit, Member, World};

/// The pictures are 200 lines high; they sit in the middle.
const TOP: i32 = (HEIGHT as i32 - 200) / 2;
/// Letters and digits are this wide, whatever their pictures are.
const GLYPH: i32 = 8;
/// Ticks for which the bonus screen counts up.
const COUNTING: u32 = 40;

/// Draws one of these screens; `characters` are the numbers of the two that are played.
pub fn draw(art: &Art, it: &Interlude, characters: [usize; 2], out: &mut [u32]) {
    out.fill(0);
    let colours = match it.phase() {
        Phase::Bonus | Phase::Done => &art.bonus_colours,
        Phase::Revive(_) => &art.dead_colours,
        Phase::Shop(_) => &art.shop_colours,
    };
    let mut page = Page { top: TOP, art, colours, out };
    match it.phase() {
        Phase::Bonus | Phase::Done => page.bonus(it, characters),
        Phase::Revive(i) => page.revive(it, i, characters),
        Phase::Shop(i) => page.shop(it, i, characters),
    }
}

struct Page<'a> {
    /// Line of the screen where it begins.
    top: i32,
    art: &'a Art,
    colours: &'a [u32],
    out: &'a mut [u32],
}

impl Page<'_> {
    /// Colour 0 is see-through.
    fn put(&mut self, image: &Image, x: i32, y: i32) {
        stamp(image, self.colours, (x, self.top + y), self.out);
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
                set(self.out, x + column as i32, self.top + y + line as i32, self.colours[usize::from(colour)]);
            }
        }
    }

    fn bonus(&mut self, it: &Interlude, characters: [usize; 2]) {
        let art = self.art;
        self.put(&art.bonus, 0, 0);
        let shown = |n: u32| (u64::from(n) * u64::from(u32::from(it.ticks()).min(COUNTING)) / u64::from(COUNTING)) as u32;
        let (tally, to_do) = it.tally();
        for n in 0..6 {
            let (x, y) = (2 * n as i32, 36 + 24 * n as i32 + (n as i32 + 1) / 3);
            let all = u32::from(tally[0][n]) + u32::from(tally[1][n]);
            self.number(to_do[n].into(), 4, 14 + x, y);
            self.number(shown(all), 4, 112 + x, y);
            self.bar(&art.bonus_bars, (shown(all), 0, to_do[n].into()), 55 + x, y);
            for (i, x) in [196, 276].into_iter().enumerate() {
                self.number(shown(tally[i][n].into()), 4, x, 56 + 16 * n as i32);
            }
        }
        let sum = |all: &[u16; 6]| all.iter().map(|&n| u32::from(n)).sum::<u32>();
        let (did, whole) = (sum(&tally[0]) + sum(&tally[1]), sum(&to_do));
        self.bar(&art.bonus_bars, (shown(did), 0, whole), 68, 181);
        self.number(shown((did * 100).checked_div(whole).unwrap_or(0)), 3, 138, 180);
        // Whose share is how large.
        let shares = it.shares();
        let part = (u64::from(shares[0]) * 100).checked_div(u64::from(it.treasure())).unwrap_or(50) as u32;
        self.number(shown(part), 3, 196, 152);
        self.number(shown(100 - part), 3, 282, 152);
        self.bar(&art.bonus_bars, (part, 100, 100), 229, 163);
        for (i, x) in [196, 276].into_iter().enumerate() {
            self.number(shown(shares[i]), 4, x, 178);
            self.put(&art.faces[characters[i]], 200 + 72 * i as i32, 9);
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

    fn shop(&mut self, it: &Interlude, i: usize, characters: [usize; 2]) {
        let art = self.art;
        self.put(&art.shop, 0, 0);
        self.character(it.member(i), it.kit(i), characters[i]);
        self.number(it.member(i).skill.into(), 2, 8, 12);
        self.number(it.member(i).money, 6, 18, 125);
        for (n, x) in [224, 272].into_iter().enumerate() {
            self.put(&art.faces[characters[n]], x, 15);
        }
        self.put(&art.lamps[2 * i], [208, 257][i], 47);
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

    fn revive(&mut self, it: &Interlude, i: usize, characters: [usize; 2]) {
        let art = self.art;
        self.put(&art.dead, 0, 0);
        self.character(it.member(1 - i), it.kit(1 - i), characters[1 - i]);
        self.number(it.member(1 - i).skill.into(), 2, 8, 12);
        self.number(it.member(1 - i).money, 6, 18, 125);
        self.put(&art.portraits[characters[i]], 255, 31);
        self.number(it.life_price().into(), 4, 224, 149);
        // Lamps by "yes" and "no".
        let x = if it.yes() { 165 } else { 301 };
        for (dx, dy) in (0..36).map(|n| (n % 6, n / 6)).filter(|&(x, y)| !(matches!(x, 0 | 5) && matches!(y, 0 | 5))) {
            set(self.out, x + 5 + dx, self.top + 172 + dy, 0x00_C8_00);
        }
    }
}

pub const NAMES: [&str; 6] = ["NAVVIE", "THUG", "MERCENARY", "GENTLEMAN", "BRIGAND", "PREACHER"];

/// The hiring screen, at the top, so that there is room below it.
pub fn hire(art: &Art, back: &Painting, it: &Hire, kits: &[Kit; 6], lives: u8, out: &mut [u32]) {
    out.fill(0);
    let mut page = Page { top: 0, art, colours: &back.colours, out };
    page.put(&back.image, 0, 0);
    let full = it.picks().len() == 2;
    let shown = if full { it.picks()[1] } else { it.cursor() };
    page.character(&kits[shown].member(lives), &kits[shown], shown);
    page.words(NAMES[shown], 83);
    for (n, face) in art.faces.iter().enumerate().filter(|(n, _)| !it.picks().contains(n)) {
        let (x, y) = (42 * (n % 3) as i32, 43 * (n / 3) as i32);
        page.put(face, 174 + x, 110 + y);
        if !full && n == it.cursor() {
            page.put(&art.small_lamps[0], 165 + x, 101 + y);
        }
    }
    for (&pick, x) in it.picks().iter().zip([192, 264]) {
        page.put(&art.faces[pick], x, 9);
    }
    if full {
        page.put(&art.small_lamps[0], 305, 164);
    }
}

/// A whole picture at a place, on black.
pub fn painting(p: &Painting, at: (i32, i32), out: &mut [u32]) {
    out.fill(0);
    stamp(&p.image, &p.colours, at, out);
}

/// Darkens everything, for something to be read over it.
pub fn dim(out: &mut [u32]) {
    out.iter_mut().for_each(|p| *p = *p >> 1 & 0x7F_7F7F);
}

fn stamp(image: &Image, colours: &[u32], (left, top): (i32, i32), out: &mut [u32]) {
    for (i, &value) in image.pixels.iter().enumerate().filter(|&(_, &value)| value != 0) {
        let (x, y) = (left + (i % image.width) as i32, top + (i / image.width) as i32);
        set(out, x, y, colours[usize::from(value) % colours.len()]);
    }
}

/// The whole level, made to fit above the panel: what each cell looks like on average.
pub fn map(world: &World, contents: &Contents, tiles: &[Tile], palette: &Palette, blink: bool, out: &mut [u32]) {
    out.fill(0);
    let (width, height) = world.map().pixel_size();
    let room = (WIDTH as i32, HEIGHT as i32 - 24);
    // As large as fits, whatever part of a cell a dot then stands for.
    let (long, short) = if width * room.1 > height * room.0 { (width, room.0) } else { (height, room.1) };
    let (long, short) = (long.max(1), short.min(long.max(1)));
    let (across, down) = (width * short / long, height * short / long);
    let (left, top) = ((room.0 - across) / 2, (room.1 - down) / 2);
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
pub fn flash(left: u8, out: &mut [u32]) {
    for pixel in out.iter_mut().filter(|_| left > 0) {
        *pixel = if left > 5 { 0xFF_FFFF } else { tint(&Palette([*pixel; 16]), 0xFF_FFFF).0[0] };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut out = [0u32; 2];
        flash(0, &mut out);
        assert_eq!(out, [0; 2]);
        flash(3, &mut out);
        assert_eq!(out, [0x7F_7F7F; 2]);
        flash(9, &mut out);
        assert_eq!(out, [0xFF_FFFF; 2]);
    }
}
