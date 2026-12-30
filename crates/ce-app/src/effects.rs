//! Which pictures show effects, shots and coins.

use crate::compose::Drawn;
use ce_data::gfx::Image;
use ce_data::monsters::Sheet;
use ce_data::Palette;
use ce_sim::tuning::GUN;
use ce_sim::{Bullet, Coin, Gadget, GadgetKind, Monster, Pictures, Player, Sight, SightKind};
use std::collections::BTreeMap;

/// The pictures they are taken from.
pub struct Pool {
    /// 8x8.
    pub small: Vec<Image>,
    /// 16x16 and 32x32 bursts.
    pub large: Vec<Image>,
    pub huge: Vec<Image>,
    pub shells: Vec<Image>,
    /// Straight pieces in four directions, then sparks.
    pub lightning: Vec<Image>,
    pub palette: Palette,
    pub sheets: BTreeMap<u16, Sheet>,
    /// The colours of each sheet when its monster is frozen.
    pub ice: BTreeMap<u16, Palette>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Size {
    Small,
    Large,
    Huge,
}

/// First of eight turning pictures of a silver coin, then of a gold one.
const COINS: [usize; 2] = [120, 128];
/// Flashes at the muzzle, clockwise from up.
const FLASHES: usize = 20;
/// Where flashes are, from the middle of whoever fires: straight on, and along each side of a diagonal.
const REACH: i32 = 18;
const ACROSS: i32 = 13;

fn frames(kind: SightKind) -> (Size, &'static [usize]) {
    match kind {
        SightKind::Spark => (Size::Small, &[32, 28, 30, 28]),
        SightKind::Hit => (Size::Large, &[13, 14, 15, 14]),
        SightKind::Clang => (Size::Small, &[143, 144, 145, 146]),
        SightKind::Burst => (Size::Large, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        SightKind::Blast => (Size::Huge, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        SightKind::Node | SightKind::Return => (Size::Huge, &[10, 11, 12, 13, 14, 15, 16, 17]),
        SightKind::Twinkle => (Size::Large, &[12, 13, 14, 15, 16, 17, 18, 19]),
        SightKind::Glint => (Size::Large, &[65, 66, 67, 68]),
        SightKind::Puff => (Size::Large, &[4, 5, 6, 7, 8, 9]),
    }
}

impl Pool {
    fn of(&self, size: Size) -> &[Image] {
        match size {
            Size::Small => &self.small,
            Size::Large => &self.large,
            Size::Huge => &self.huge,
        }
    }

    /// A picture with its middle at a place on the map; nothing if there is no such picture.
    fn middle<'a>(images: &'a [Image], index: usize, (x, y): (i32, i32), palette: &'a Palette) -> Option<Drawn<'a>> {
        let image = images.get(index)?;
        let (width, height) = (image.width as i32, (image.pixels.len() / image.width) as i32);
        Some(Drawn::image(image, (x - width / 2, y - height / 2), palette))
    }

    pub fn sight(&self, sight: &Sight) -> Option<Drawn<'_>> {
        let (size, all) = frames(sight.kind);
        let index = all[usize::from(sight.age) * all.len() / usize::from(sight.kind.life()).max(1)];
        let mut drawn = Pool::middle(self.of(size), index, (sight.x, sight.y), &self.palette)?;
        // Over whatever it happens to.
        drawn.foot += 32;
        Some(drawn)
    }

    pub fn gadget(&self, gadget: &Gadget) -> Option<Drawn<'_>> {
        let (age, dir) = (usize::from(gadget.age), gadget.dir.index());
        let index = match gadget.kind {
            GadgetKind::Bomb => 10 + age / 4 % 2,
            GadgetKind::Rocket => 10,
            GadgetKind::Molotov => 44 + age / 3 % 8,
            GadgetKind::Flame => if age < 8 { 71 + age / 4 } else { 73 + age / 4 % 4 },
            GadgetKind::Dynamite => if gadget.flies() { 80 + age / 3 % 8 } else { 88 + age / 4 % 4 },
            GadgetKind::Seeker => 52 + (dir + 4) % 8,
            GadgetKind::Decoy => 40 + age / 8 % 2,
            GadgetKind::Mine => 42 + usize::from(age / 2 % 7 > 4),
        };
        let drawn = Pool::middle(&self.large, index, (gadget.x, gadget.y - gadget.rise()), &self.palette)?;
        Some(Drawn { foot: drawn.foot + gadget.rise(), ..drawn })
    }

    pub fn coin(&self, coin: &Coin) -> Option<Drawn<'_>> {
        // It blinks before it goes.
        if coin.ticks < 40 && coin.ticks / 4 % 2 == 0 {
            return None;
        }
        let first = COINS[usize::from(coin.value > 5)];
        Pool::middle(&self.small, first + usize::from(coin.ticks / 4 % 8), (coin.x, coin.y), &self.palette)
    }

    pub fn flash(&self, player: &Player) -> Option<Drawn<'_>> {
        let ((x, y), (dx, dy)) = (player.body.centre(), player.body.facing.step());
        let reach = if dx != 0 && dy != 0 { ACROSS } else { REACH };
        let at = (x + dx * reach, y + dy * reach - GUN);
        let mut drawn = Pool::middle(&self.large, FLASHES + player.body.facing.index(), at, &self.palette)?;
        drawn.foot += 8 * dy + GUN - 4;
        Some(drawn)
    }

    /// The last boss's arm.
    pub fn arm(&self, monster: &Monster) -> Vec<Drawn<'_>> {
        let Some((dir, places)) = monster.arm() else {
            return Vec::new();
        };
        let drawn = places.iter().filter_map(|&at| Pool::middle(&self.lightning, dir.index() % 4, at, &self.palette));
        drawn.map(|d| Drawn { foot: d.foot + 16, ..d }).collect()
    }

    /// Fire about to come out of the floor.
    pub fn smoulder(&self, at: (i32, i32), ticks: u16) -> Option<Drawn<'_>> {
        Pool::middle(&self.large, 69 + usize::from(ticks / 4 % 2), at, &self.palette)
    }

    /// A shot and what trails behind it.
    pub fn shot(&self, bullet: &Bullet) -> Vec<Drawn<'_>> {
        let look = bullet.look;
        let (images, palette) = match look.from {
            Pictures::Small => (&self.small[..], &self.palette),
            Pictures::Large => (&self.large[..], &self.palette),
            Pictures::Shell => (&self.shells[..], &self.palette),
            Pictures::Monster(kind) => match self.sheets.get(&kind) {
                Some(sheet) => (&sheet.images[..], &sheet.palette),
                None => return Vec::new(),
            },
        };
        let first = usize::from(look.first);
        let index = match (look.turns, look.from) {
            (true, Pictures::Shell) => 3 * bullet.dir.index() + usize::from(bullet.age / 3).min(2),
            (true, _) => first + bullet.dir.index(),
            _ => first + usize::from(bullet.age / 4 % look.frames.max(1)),
        };
        let (dx, dy) = bullet.dir.step();
        let gap = i32::from(look.gap);
        let tail = look.tail.iter().flatten().zip(1..).filter(|&(_, n)| n * gap <= 6 * i32::from(bullet.age) + 6);
        let tail = tail.map(|(&image, n)| (usize::from(image), (bullet.x - dx * gap * n, bullet.y - bullet.rise() - dy * gap * n)));
        let drawn = std::iter::once((index, (bullet.x, bullet.y - bullet.rise())))
            .chain(tail)
            .filter_map(|(index, at)| Pool::middle(images, index, at, palette));
        // In front or behind goes by the floor below it, not by how high it is.
        drawn.map(|d| Drawn { foot: d.foot + bullet.rise(), ..d }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_has_pictures_for_its_whole_life() {
        let image = |size: usize| Image { width: size, pixels: vec![1; size * size] };
        let pool = Pool {
            small: (0..164).map(|_| image(8)).collect(),
            large: (0..103).map(|_| image(16)).collect(),
            huge: (0..18).map(|_| image(32)).collect(),
            shells: (0..24).map(|_| image(16)).collect(),
            lightning: Vec::new(),
            palette: Palette::grey(),
            sheets: BTreeMap::new(),
            ice: BTreeMap::new(),
        };
        use SightKind::*;
        for kind in [Spark, Hit, Clang, Burst, Blast, Node, Twinkle, Glint, Puff, Return] {
            for age in 0..kind.life() {
                assert!(pool.sight(&Sight { x: 0, y: 0, kind, age }).is_some(), "{kind:?} {age}");
            }
        }
        for value in [5, 10] {
            assert!(pool.coin(&Coin { x: 0, y: 0, value, ticks: 100 }).is_some());
        }
    }
}
