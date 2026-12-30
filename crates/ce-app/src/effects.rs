//! Which pictures show effects, shots and coins.

use crate::compose::Drawn;
use ce_data::gfx::Image;
use ce_data::monsters::Sheet;
use ce_data::Palette;
use ce_sim::tuning::GUN;
use ce_sim::{WHOLE_TURN, Bullet, Coin, Gadget, GadgetKind, Monster, Pictures, Player, Sight, SightKind};
use std::collections::BTreeMap;

/// The pictures they are taken from.
pub struct Pool {
    /// 8x8.
    pub small: Vec<Image>,
    /// 16x16 and 32x32 bursts.
    pub large: Vec<Image>,
    pub huge: Vec<Image>,
    pub shells: Vec<Image>,
    /// A piece of lightning, turned bit by bit through half a circle; and a shield as it moves.
    pub beam: Vec<Image>,
    pub shield: Vec<Image>,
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

/// How many pictures there are of a piece of lightning. Half a circle is enough: its ends are alike.
const TURNS: usize = 64;

/// The original has it in four directions only. `upright` is 16x16.
pub fn turned(upright: &Image) -> Vec<Image> {
    const SIZE: usize = 19;
    let turn = |n: usize| {
        let (sin, cos) = (n as f32 * std::f32::consts::PI / TURNS as f32).sin_cos();
        let pixel = |i: usize| {
            let (x, y) = ((i % SIZE) as f32 - 9.0, (i / SIZE) as f32 - 9.0);
            let (x, y) = ((x * cos + y * sin + 8.0).floor(), (y * cos - x * sin + 8.0).floor());
            let inside = (0.0..16.0).contains(&x) && (0.0..16.0).contains(&y);
            if inside { upright.pixels.get(y as usize * upright.width + x as usize).copied().unwrap_or(0) } else { 0 }
        };
        Image { width: SIZE, pixels: (0..SIZE * SIZE).map(pixel).collect() }
    };
    (0..TURNS).map(turn).collect()
}

/// A bubble in the colours of the lightning, with light running round it.
pub fn bubble() -> Vec<Image> {
    const SIZE: usize = 65;
    const STEPS: usize = 16;
    let step = |n: usize| {
        let pixel = |i: usize| {
            let (column, row) = (i % SIZE, i / SIZE);
            let (x, y) = (column as f32 - 32.0, row as f32 - 32.0);
            let far = x.hypot(y);
            let round = (y.atan2(x) / std::f32::consts::TAU + 1.0 + n as f32 / STEPS as f32 / 2.0) * 2.0 % 1.0;
            match far {
                _ if far > 31.5 => 0,
                _ if far > 29.5 => if round < 0.3 { 1 } else { 2 },
                _ if far > 28.0 => if round < 0.3 { 2 } else { 12 },
                // Thinner towards the middle.
                _ if far > 23.0 => if (column + row) % 2 == 0 { 12 } else { 0 },
                _ if far > 17.0 => if column % 2 == 0 && (row + n / 2) % 4 == 0 { 12 } else { 0 },
                _ => 0,
            }
        };
        Image { width: SIZE, pixels: (0..SIZE * SIZE).map(pixel).collect() }
    };
    (0..STEPS).map(step).collect()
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

    /// The last boss's lines of lightning, and his shield.
    pub fn boss(&self, monster: &Monster) -> Vec<Drawn<'_>> {
        let turned = |turn: u16| usize::from(turn) * 2 * self.beam.len() / usize::from(WHOLE_TURN) % self.beam.len().max(1);
        let pieces = monster.beams().into_iter().flat_map(|beam| beam.pieces().map(move |at| (turned(beam.turn), at)));
        let lines = pieces.filter_map(|(n, at)| Pool::middle(&self.beam, n, at, &self.palette));
        let shield = monster.shield().and_then(|(at, since)| {
            let n = usize::from(since / 3) % self.shield.len().max(1);
            Pool::middle(&self.shield, n, at, &self.palette)
        });
        lines.map(|d| Drawn { foot: d.foot + 16, ..d }).chain(shield).collect()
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
    fn lightning_points_every_way() {
        // Upright, and marked at the top.
        let upright = Image { width: 16, pixels: (0..256).map(|i| if (6..10).contains(&(i % 16)) { 1 + u8::from(i < 64) } else { 0 }).collect() };
        let all = turned(&upright);
        assert_eq!(all.len(), TURNS);
        let at = |n: usize, x: usize, y: usize| all[n].pixels[y * all[n].width + x];
        assert_eq!((at(0, 9, 3), at(0, 9, 15), at(0, 3, 9)), (2, 1, 0));
        // Clockwise.
        assert_eq!((at(TURNS / 2, 15, 9), at(TURNS / 2, 3, 9), at(TURNS / 2, 9, 3)), (2, 1, 0));
        assert_eq!((at(TURNS / 4, 13, 5), at(TURNS / 4, 5, 5)), (2, 0));
    }

    #[test]
    fn every_effect_has_pictures_for_its_whole_life() {
        let image = |size: usize| Image { width: size, pixels: vec![1; size * size] };
        let pool = Pool {
            small: (0..164).map(|_| image(8)).collect(),
            large: (0..103).map(|_| image(16)).collect(),
            huge: (0..18).map(|_| image(32)).collect(),
            shells: (0..24).map(|_| image(16)).collect(),
            beam: Vec::new(),
            shield: Vec::new(),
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
