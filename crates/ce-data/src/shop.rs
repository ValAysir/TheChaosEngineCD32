//! Growing characters: what they can reach, what it costs, and the pictures of the shop.

use crate::gfx::{decode_deep, decode_images, decode_whole_planes, Image};
use crate::{long, palette, DataError, Palette};

/// Levels of skill, from none to the highest.
pub const SKILLS: usize = 11;
/// Entry of the settings that holds all of this, then where its parts begin.
const ENTRY: usize = 0x1C;
const PRICES: usize = 326;
const CARRIED: usize = 466;
/// The original's price list by number: these, and abilities from here on.
const FIRST_ABILITY: usize = 20;
/// Palettes of the three screens, as the program numbers them.
const PALETTES: [u8; 3] = [43, 47, 45];
/// Banks of sixteen colours for pieces of four planes; faces have one each, from the first.
const FACE_BANK: u8 = 2;
const SHOP_BANK: u8 = 10;
const DIGIT_BANK: u8 = 11;
const BONUS_BANK: u8 = 12;
const PICTURE: usize = 320 * 200 / 8 * 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Ability {
    Bomb = 1,
    ShotBurst,
    Map,
    DestroyNodes,
    RepelMonsters,
    FirstAid,
    FreezeMonsters,
    Shield,
    PartyPower,
    AirBurst,
    DistractMonsters,
    Molotov,
    GroundMine,
    Dynamite,
}

impl Ability {
    /// In the original's order, which numbers them from 1.
    pub const ALL: [Ability; 14] = [
        Ability::Bomb,
        Ability::ShotBurst,
        Ability::Map,
        Ability::DestroyNodes,
        Ability::RepelMonsters,
        Ability::FirstAid,
        Ability::FreezeMonsters,
        Ability::Shield,
        Ability::PartyPower,
        Ability::AirBurst,
        Ability::DistractMonsters,
        Ability::Molotov,
        Ability::GroundMine,
        Ability::Dynamite,
    ];

    /// Place in `ALL`.
    pub fn index(self) -> usize {
        self as usize - 1
    }

    pub fn name(self) -> &'static str {
        match self {
            Ability::Bomb => "BOMB",
            Ability::ShotBurst => "SHOT BURST",
            Ability::Map => "MAP",
            Ability::DestroyNodes => "HIT NODE",
            Ability::RepelMonsters => "REPEL",
            Ability::FirstAid => "FIRST AID",
            Ability::FreezeMonsters => "FREEZE",
            Ability::Shield => "SHIELD",
            Ability::PartyPower => "PARTY POWER",
            Ability::AirBurst => "AIR BURST",
            Ability::DistractMonsters => "DISTRACT",
            Ability::Molotov => "MOLOTOV",
            Ability::GroundMine => "GROUND MINE",
            Ability::Dynamite => "DYNAMITE",
        }
    }
}

/// The most that a character can have of everything at one level of skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Growth {
    /// Weapon power-ups.
    pub power: u8,
    /// How many abilities.
    pub abilities: u8,
    pub stamina: u8,
    pub speed: u8,
    pub wisdom: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Prices {
    pub life: u16,
    pub skill: u16,
    /// Five points of it.
    pub stamina: u16,
    pub speed: u16,
    pub wisdom: u16,
    pub weapon: u16,
    pub special: u16,
    /// By `Ability::index`.
    pub abilities: [u16; 14],
}

/// Everything that the screens between levels are made of. Pixels are numbers of 256 colours.
#[derive(Clone)]
pub struct Art {
    /// 320x200.
    pub shop: Image,
    pub bonus: Image,
    /// For buying back a partner.
    pub dead: Image,
    /// Of these three.
    pub shop_colours: Vec<u32>,
    pub bonus_colours: Vec<u32>,
    pub dead_colours: Vec<u32>,
    /// 48x48, 32x32 and 80x24, by character.
    pub portraits: Vec<Image>,
    pub faces: Vec<Image>,
    pub weapons: Vec<Image>,
    /// 16x18, by `Ability::index`: in the character's case, and on the counter.
    pub carried: Vec<Image>,
    pub for_sale: Vec<Image>,
    /// 16x8: A to Z, then a dash, a gap, 1 and 2.
    pub letters: Vec<Image>,
    /// 16x8, 0 to 9.
    pub digits: Vec<Image>,
    /// 48x8, in six parts: reached, within reach, and out of reach.
    pub bars: Vec<Image>,
    /// The same for the bonus screen.
    pub bonus_bars: Vec<Image>,
    /// 16x19: off, chosen, pressed.
    pub arrows: Vec<Image>,
    /// 32x32: the lamp of the left lever, that lever pulled, the same for the right one, and
    /// two frames around what is chosen.
    pub levers: Vec<Image>,
    /// 16x16, for whose turn it is.
    pub lamps: Vec<Image>,
    /// 16x8.
    pub small_lamps: Vec<Image>,
}

/// Moves a picture of sixteen colours to one bank of many; colour 0 stays see-through.
fn banked(mut image: Image, bank: u8) -> Image {
    image.pixels.iter_mut().filter(|p| **p != 0).for_each(|p| *p += bank * 16);
    image
}

fn part(data: &[u8], at: usize, len: usize) -> Result<&[u8], DataError> {
    data.get(at..at + len).ok_or(DataError::BadSettings)
}

/// `record` numbers characters as the settings do.
pub(crate) fn growth(settings: &[u8], record: usize) -> Result<Vec<Growth>, DataError> {
    let at = long(settings, ENTRY)? + record * SKILLS * 5;
    let rows = part(settings, at, SKILLS * 5)?.chunks_exact(5);
    Ok(rows.map(|r| Growth { power: r[0], abilities: r[1], stamina: r[2], speed: r[3], wisdom: r[4] }).collect())
}

pub(crate) fn abilities(settings: &[u8], record: usize) -> Result<Vec<Ability>, DataError> {
    // The first list belongs to nobody.
    let list = part(settings, long(settings, ENTRY)? + CARRIED + 4 * (record + 1), 4)?;
    let known = |&n: &u8| Ability::ALL.get(usize::from(n).wrapping_sub(1)).copied();
    let list: Vec<Ability> = list.iter().take_while(|&&n| n > 0).filter_map(known).collect();
    if list.is_empty() { Err(DataError::BadSettings) } else { Ok(list) }
}

pub(crate) fn prices(settings: &[u8]) -> Result<Prices, DataError> {
    let list = part(settings, long(settings, ENTRY)? + PRICES, (FIRST_ABILITY + 15) * 4)?;
    let price = |n: usize| u16::from_be_bytes([list[n * 4 + 2], list[n * 4 + 3]]);
    Ok(Prices {
        life: price(3),
        skill: price(4),
        stamina: price(5),
        speed: price(6),
        wisdom: price(7),
        weapon: price(9),
        special: price(11),
        abilities: Ability::ALL.map(|a| price(FIRST_ABILITY + a as usize)),
    })
}

pub(crate) fn art([shop, bonus, dead]: [&[u8]; 3], pieces: &[u8], program: &[u8]) -> Result<Art, DataError> {
    let cut = |at: usize, count: usize, (width, height, planes): (usize, usize, usize)| {
        let data = pieces.get(at..at + count * width / 8 * height * planes).ok_or(DataError::BadShop)?;
        decode_deep(data, width, height, planes)
    };
    let screen = |data: &[u8]| decode_whole_planes(data.get(..PICTURE).ok_or(DataError::BadShop)?, 320, 5);
    let colours = |n: usize| -> Result<Vec<u32>, DataError> {
        let banks: Result<Vec<Palette>, _> = (0..16).map(|bank| palette::from_program(program, PALETTES[n], bank)).collect();
        Ok(banks?.iter().flat_map(|p| p.0).collect())
    };
    let bars = cut(11_844, 3, (48, 8, 4))?;
    let faces = |images: Vec<Image>| (FACE_BANK..).zip(images).map(|(bank, i)| banked(i, bank)).collect();
    let all = |images: Vec<Image>, bank: u8| images.into_iter().map(|i| banked(i, bank)).collect();
    // Between two digits is one half turned to the next.
    let digits = decode_images(pieces.get(26_500..26_500 + 1280).ok_or(DataError::BadShop)?, 16, 8)?;
    Ok(Art {
        shop: screen(shop)?,
        bonus: screen(bonus)?,
        dead: screen(dead)?,
        shop_colours: colours(0)?,
        bonus_colours: colours(1)?,
        dead_colours: colours(2)?,
        portraits: faces(cut(29_060, 6, (48, 48, 4))?),
        faces: faces(cut(37_124, 6, (32, 32, 4))?),
        weapons: all(cut(6_084, 6, (80, 24, 4))?, SHOP_BANK),
        carried: cut(19_540, 14, (16, 18, 5))?,
        for_sale: cut(22_060, 14, (16, 18, 5))?,
        letters: cut(12_420, 30, (16, 8, 5))?,
        digits: all(digits.into_iter().step_by(2).collect(), DIGIT_BANK),
        bonus_bars: all(bars.clone(), BONUS_BANK),
        bars: all(bars, SHOP_BANK),
        small_lamps: cut(3_680, 3, (16, 8, 5))?,
        arrows: cut(3_920, 3, (16, 19, 5))?,
        levers: cut(15_700, 6, (32, 32, 5))?,
        lamps: cut(2_240, 4, (16, 16, 5))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_growth_prices_and_abilities() {
        let mut s = vec![0u8; 0x20];
        s[0x1F] = 0x20;
        let mut t = vec![0u8; 500];
        t[55..60].copy_from_slice(&[4, 2, 30, 7, 3]);
        t[PRICES + 4 * 4 + 2] = 1;
        t[PRICES + (FIRST_ABILITY + 14) * 4 + 3] = 9;
        t[CARRIED + 8..CARRIED + 12].copy_from_slice(&[14, 2, 0, 5]);
        s.extend(t);
        assert_eq!(growth(&s, 1).unwrap()[0], Growth { power: 4, abilities: 2, stamina: 30, speed: 7, wisdom: 3 });
        let p = prices(&s).unwrap();
        assert_eq!((p.skill, p.abilities[13]), (256, 9));
        assert_eq!(abilities(&s, 1).unwrap(), [Ability::Dynamite, Ability::ShotBurst]);
        assert!(abilities(&s, 0).is_err());
        assert!(growth(&s[..100], 1).is_err());
    }

    #[test]
    fn short_pictures_are_an_error() {
        let whole = [0; PICTURE];
        // Every palette is the same one at the end of the program.
        let mut program = vec![0; 0x222D8 + 200];
        let at = (program.len() as u32).to_be_bytes();
        program.iter_mut().skip(0x222D8).zip(at.into_iter().cycle()).for_each(|(b, a)| *b = a);
        program.extend([1, 0]);
        program.extend([7; 768]);
        assert_eq!(banked(Image { width: 2, pixels: vec![0, 3] }, 10).pixels, [0, 163]);
        assert!(art([&whole, &whole, &whole], &[0; 100], &program).is_err());
        assert!(art([&whole, &whole[..10], &whole], &[0; 45_000], &program).is_err());
        assert!(art([&whole, &whole, &whole], &[0; 45_000], &program).is_ok());
    }
}
