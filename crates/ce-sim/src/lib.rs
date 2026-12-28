//! Game state and rules. Integers only, no clocks, no SDL: the same inputs give the same world.

mod actor;
mod bullet;
mod dir;
mod map;
mod monster;
pub mod tuning;

pub use actor::Actor;
pub use bullet::Bullet;
pub use dir::Dir8;
pub use map::Map;
pub use monster::Monster;

/// One player's controls for one tick.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    pub walk: Option<Dir8>,
    pub aim: Option<Dir8>,
    pub fire: bool,
    pub lock: bool,
}

#[derive(Debug, Clone)]
pub struct World {
    map: Map,
    player: Actor,
    firing: bool,
    bullets: Vec<Bullet>,
    /// Ticks until the next shot is allowed.
    reload: u8,
    monsters: Vec<Monster>,
    /// Everything as first placed, for starting the level again.
    start: (i32, i32),
    spawned: Vec<Monster>,
    health: u8,
    /// Ticks until the player can be hurt again.
    immune: u8,
    deaths: u32,
}

impl World {
    /// `start` is the player's sprite top-left.
    pub fn new(map: Map, start: (i32, i32)) -> World {
        let player = Actor::new(&map, start);
        let health = tuning::PLAYER_HEALTH;
        let (bullets, monsters, spawned) = (Vec::new(), Vec::new(), Vec::new());
        World { map, player, firing: false, bullets, reload: 0, monsters, start, spawned, health, immune: 0, deaths: 0 }
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn player(&self) -> &Actor {
        &self.player
    }

    /// One tick. `inputs[0]` is the player's.
    pub fn step(&mut self, inputs: &[Input]) {
        let input = inputs.first().copied().unwrap_or_default();
        self.firing = input.fire;
        if !input.lock {
            if let Some(dir) = input.aim.or(input.walk) {
                self.player.facing = dir;
            }
        }
        match input.walk {
            Some(dir) => {
                self.player.walk(&self.map, dir, tuning::WALK_SPEED);
                self.player.walking_ticks = self.player.walking_ticks.wrapping_add(1);
            }
            None => self.player.walking_ticks = 0,
        }
        for monster in &mut self.monsters {
            monster.advance(&self.map, &self.player);
        }
        let (map, monsters) = (&self.map, &mut self.monsters);
        self.bullets.retain_mut(|b| {
            if !b.advance(map) {
                return false;
            }
            match monsters.iter_mut().find(|m| m.health > 0 && m.is_hit(b.x, b.y)) {
                Some(m) => {
                    m.health -= 1;
                    false
                }
                None => true,
            }
        });
        self.monsters.retain(|m| m.health > 0);
        self.reload = self.reload.saturating_sub(1);
        if self.firing && self.reload == 0 {
            self.shoot();
        }
        self.immune = self.immune.saturating_sub(1);
        if self.immune == 0 && self.monsters.iter().any(|m| m.touches(&self.player)) {
            self.immune = tuning::IMMUNITY;
            self.health -= 1;
            if self.health == 0 {
                self.restart();
            }
        }
    }

    /// Whether the fire control was held on the last tick.
    pub fn firing(&self) -> bool {
        self.firing
    }

    pub fn bullets(&self) -> &[Bullet] {
        &self.bullets
    }

    /// True for the first few ticks after a shot.
    pub fn flash(&self) -> bool {
        self.reload > tuning::RELOAD - tuning::FLASH
    }

    fn shoot(&mut self) {
        self.reload = tuning::RELOAD;
        let (cx, cy) = self.player.centre();
        let (dx, dy) = self.player.facing.step();
        let (x, y) = (cx + dx * tuning::MUZZLE, cy + dy * tuning::MUZZLE);
        // A monster closer than the muzzle would otherwise be shot straight past.
        let close = (0..=tuning::MUZZLE)
            .map(|d| (cx + dx * d, cy + dy * d))
            .take_while(|&(px, py)| !self.map.is_solid(px, py))
            .find_map(|(px, py)| self.monsters.iter().position(|m| m.is_hit(px, py)));
        if let Some(i) = close {
            self.monsters[i].health -= 1;
            self.monsters.retain(|m| m.health > 0);
        } else if !self.map.is_solid(x, y) {
            self.bullets.push(Bullet { x, y, dir: self.player.facing, life: tuning::BULLET_LIFE });
        }
    }

    /// Places a monster with its sprite top-left at `x`, `y`.
    pub fn add_monster(&mut self, x: i32, y: i32) {
        let monster = Monster::new(&self.map, x, y);
        self.spawned.push(monster.clone());
        self.monsters.push(monster);
    }

    pub fn monsters(&self) -> &[Monster] {
        &self.monsters
    }

    pub fn health(&self) -> u8 {
        self.health
    }

    pub fn deaths(&self) -> u32 {
        self.deaths
    }

    fn restart(&mut self) {
        self.player = Actor::new(&self.map, self.start);
        self.monsters.clone_from(&self.spawned);
        self.bullets.clear();
        self.health = tuning::PLAYER_HEALTH;
        self.immune = 0;
        self.reload = 0;
        self.deaths += 1;
    }

    /// Equal worlds give equal numbers; used to spot diverging games.
    pub fn checksum(&self) -> u64 {
        // FNV-1a.
        let bullets = self.bullets.iter().flat_map(|b| [b.x.into(), b.y.into(), b.dir.index() as i64, b.life.into()]);
        let own = [
            i64::from(self.firing),
            self.reload.into(),
            self.health.into(),
            self.immune.into(),
            self.deaths.into(),
            self.bullets.len() as i64,
        ];
        let monsters = self.monsters.iter().flat_map(Monster::words);
        self.player.words().into_iter().chain(own).chain(bullets).chain(monsters).fold(0xcbf2_9ce4_8422_2325, |h, v| {
            (h ^ v as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

#[cfg(test)]
pub(crate) mod test_maps {
    use super::*;
    use ce_data::level::Level;

    /// Rows of: `.` floor, `#` wall, `1` floor at height 1, `s` stairs to height 1, `z` stairs to height 0.
    pub fn map(rows: &[&str]) -> Map {
        let cells = rows
            .iter()
            .flat_map(|r| r.chars())
            .map(|c| match c {
                '.' => 0,
                '#' => 1 << 11,
                '1' => 1 << 9,
                's' => 2 << 11 | 1 << 9,
                'z' => 2 << 11,
                _ => panic!("unknown cell {c}"),
            })
            .collect();
        let mut file = 64u32.to_be_bytes().to_vec();
        file.resize(64, 0);
        let (w, h) = (rows[0].len() as u16, rows.len() as u16);
        for v in [w, h, 0] {
            file.extend(v.to_be_bytes());
        }
        let cells: Vec<u16> = cells;
        for c in cells {
            file.extend(c.to_be_bytes());
        }
        Map::from_level(&Level::parse(&file).unwrap())
    }

    /// Where to put a sprite so that its box starts at this cell's top-left.
    pub fn at_cell(x: i32, y: i32) -> (i32, i32) {
        (x * 16 - tuning::BOX.0, y * 16 - tuning::BOX.1)
    }
}

#[cfg(test)]
mod tests {
    use super::test_maps::*;
    use super::*;

    fn walk(world: &mut World, dir: Dir8, ticks: u32) {
        for _ in 0..ticks {
            world.step(&[Input { walk: Some(dir), ..Input::default() }]);
        }
    }

    /// Top-left of the collision box.
    fn corner(w: &World) -> (i32, i32) {
        (w.player().x + tuning::BOX.0, w.player().y + tuning::BOX.1)
    }

    #[test]
    fn stops_at_solid() {
        let mut w = World::new(map(&["...#."]), at_cell(0, 0));
        walk(&mut w, Dir8::E, 50);
        assert_eq!(corner(&w), (32, 0)); // box 16 wide, wall starts at 48
    }

    #[test]
    fn slides_along_wall_on_diagonal() {
        let mut w = World::new(map(&["..#", "..#", "..#", "..#"]), at_cell(1, 0));
        walk(&mut w, Dir8::SE, 10);
        assert_eq!(corner(&w), (16, 20));
    }

    #[test]
    fn cannot_leave_map() {
        let mut w = World::new(map(&["..", ".."]), at_cell(0, 0));
        walk(&mut w, Dir8::NW, 10);
        assert_eq!(corner(&w), (0, 0));
        walk(&mut w, Dir8::SE, 100);
        assert_eq!(corner(&w), (16, 18)); // box bottom at 32
    }

    #[test]
    fn cannot_step_to_other_height() {
        let mut w = World::new(map(&["..11"]), at_cell(0, 0));
        walk(&mut w, Dir8::E, 50);
        assert_eq!(corner(&w), (16, 0));
        assert_eq!(w.player().height, 0);
    }

    #[test]
    fn stairs_change_height_both_ways() {
        let mut w = World::new(map(&["..zs11"]), at_cell(0, 0));
        walk(&mut w, Dir8::E, 100);
        assert_eq!((corner(&w), w.player().height), ((80, 0), 1));
        walk(&mut w, Dir8::W, 100);
        assert_eq!((corner(&w), w.player().height), ((0, 0), 0));
    }

    #[test]
    fn starts_at_the_height_of_its_cell() {
        let w = World::new(map(&["11"]), at_cell(0, 0));
        assert_eq!(w.player().height, 1);
    }

    fn one(w: &mut World, input: Input) {
        w.step(&[input]);
    }

    #[test]
    fn aim_overrides_walk_for_facing() {
        let mut w = World::new(map(&["....", "...."]), at_cell(1, 0));
        one(&mut w, Input { walk: Some(Dir8::E), aim: Some(Dir8::N), ..Input::default() });
        assert_eq!(w.player().facing, Dir8::N);
        assert_eq!(corner(&w).0, 18); // still walked east
        assert!(!w.firing(), "the right stick only turns");
        one(&mut w, Input { walk: Some(Dir8::W), ..Input::default() });
        assert_eq!(w.player().facing, Dir8::W);
        assert!(!w.firing());
    }

    #[test]
    fn lock_keeps_facing() {
        let mut w = World::new(map(&["....", "...."]), at_cell(1, 0));
        one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
        one(&mut w, Input { walk: Some(Dir8::W), aim: Some(Dir8::N), lock: true, ..Input::default() });
        assert_eq!(w.player().facing, Dir8::E);
    }

    #[test]
    fn fire_alone_keeps_facing() {
        let mut w = World::new(map(&["....", "...."]), at_cell(1, 0));
        one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
        one(&mut w, Input { fire: true, ..Input::default() });
        assert_eq!(w.player().facing, Dir8::E);
        assert!(w.firing());
    }

    #[test]
    fn frame_numbers() {
        let mut w = World::new(map(&["......", "......"]), at_cell(1, 0));
        one(&mut w, Input { walk: Some(Dir8::N), ..Input::default() });
        one(&mut w, Input::default());
        assert_eq!(w.player().frame(false), 0);
        one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
        assert_eq!(w.player().frame(false), 16);
        for _ in 0..6 {
            one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
        }
        assert_eq!(w.player().frame(false), 17);
        one(&mut w, Input { walk: Some(Dir8::W), ..Input::default() });
        assert_eq!(w.player().frame(true), 46);
    }

    const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false };
    const LONG: &str = "..............................";

    fn run(w: &mut World, input: Input, ticks: u32) {
        for _ in 0..ticks {
            w.step(&[input]);
        }
    }

    /// A player at the left of a row, facing east.
    fn shooter(rows: &[&str]) -> World {
        let mut w = World::new(map(rows), at_cell(0, 0));
        run(&mut w, Input { walk: Some(Dir8::E), ..Input::default() }, 1);
        w
    }

    #[test]
    fn held_fire_shoots_every_ten_ticks() {
        let mut w = shooter(&[LONG, LONG]);
        run(&mut w, FIRE, 1);
        assert_eq!(w.bullets().len(), 1);
        run(&mut w, FIRE, 9);
        assert_eq!(w.bullets().len(), 1);
        run(&mut w, FIRE, 1);
        assert_eq!(w.bullets().len(), 2);
    }

    #[test]
    fn fire_without_aim_uses_facing() {
        let mut w = shooter(&[LONG, LONG]);
        run(&mut w, FIRE, 1);
        let b = w.bullets()[0].clone();
        assert_eq!(b.dir, Dir8::E);
        run(&mut w, Input::default(), 2);
        assert_eq!((w.bullets()[0].x - b.x, w.bullets()[0].y - b.y), (12, 0));
    }

    #[test]
    fn bullet_stops_at_wall() {
        let mut w = shooter(&["...#......", ".........."]);
        // Starts at x 22; the wall begins at 48, five ticks of 6 away.
        run(&mut w, FIRE, 1);
        run(&mut w, Input::default(), 4);
        assert_eq!(w.bullets().len(), 1);
        run(&mut w, Input::default(), 1);
        assert!(w.bullets().is_empty());
    }

    #[test]
    fn bullet_removed_at_map_edge() {
        let mut w = World::new(map(&["....", "...."]), at_cell(0, 0));
        run(&mut w, Input { aim: Some(Dir8::W), fire: true, ..Input::default() }, 1);
        run(&mut w, Input::default(), 2);
        assert!(w.bullets().is_empty());
    }

    #[test]
    fn bullet_expires() {
        let mut w = shooter(&["........................................"; 2]);
        run(&mut w, FIRE, 1);
        run(&mut w, Input::default(), 39);
        assert_eq!(w.bullets().len(), 1);
        run(&mut w, Input::default(), 1);
        assert!(w.bullets().is_empty());
    }

    fn idle(w: &mut World, ticks: u32) {
        run(w, Input::default(), ticks);
    }

    #[test]
    fn sleeps_until_near() {
        let mut w = World::new(map(&[LONG, LONG]), at_cell(0, 0));
        w.add_monster(at_cell(20, 0).0, at_cell(20, 0).1);
        idle(&mut w, 10);
        assert_eq!(w.monsters()[0].body.x, at_cell(20, 0).0);
        w.add_monster(at_cell(8, 0).0, at_cell(8, 0).1);
        idle(&mut w, 10);
        assert_eq!(w.monsters()[1].body.x, at_cell(8, 0).0 - 10);
        assert_eq!(w.monsters()[1].body.facing, Dir8::W);
    }

    #[test]
    fn does_not_walk_through_walls() {
        let mut w = World::new(map(&["..#....", "..#....", "..#...."]), at_cell(0, 0));
        let (x, y) = at_cell(5, 0);
        w.add_monster(x, y);
        idle(&mut w, 200);
        assert_eq!(w.monsters()[0].body.x + tuning::BOX.0, 48);
    }

    #[test]
    fn three_hits_kill() {
        let mut w = shooter(&[LONG, LONG]);
        let (x, y) = at_cell(8, 0);
        w.add_monster(x, y);
        for hits in 1..=3 {
            run(&mut w, FIRE, 1);
            idle(&mut w, 19);
            assert_eq!(w.monsters().len(), usize::from(hits < 3), "after {hits}");
        }
        assert!(w.bullets().is_empty());
    }

    #[test]
    fn a_monster_on_top_of_the_player_can_be_shot() {
        let mut w = shooter(&[LONG, LONG]);
        let (x, y) = (w.player().x, w.player().y);
        w.add_monster(x, y);
        run(&mut w, FIRE, 1);
        assert_eq!(w.monsters()[0].health, 2);
        assert!(w.bullets().is_empty());
    }

    #[test]
    fn point_blank_shots_do_not_pass_through_walls() {
        let mut w = World::new(map(&["....", "####", "....", "...."]), at_cell(1, 0));
        let (x, y) = at_cell(1, 2);
        w.add_monster(x, y);
        run(&mut w, Input { aim: Some(Dir8::S), fire: true, ..Input::default() }, 40);
        assert_eq!(w.monsters()[0].health, 3);
    }

    #[test]
    fn start_is_in_the_largest_area_nearest_the_middle() {
        // A two-cell pocket in the middle, a large room to the right.
        let m = map(&["#####....", "#..##....", "#####....", "#####...."]);
        assert_eq!(m.reach(1, 1), 2);
        assert_eq!(m.reach(5, 0), 16);
        assert_eq!(m.open_start(), Some((5, 2)));
        assert_eq!(map(&["##"]).open_start(), None);
    }

    #[test]
    #[ignore]
    fn no_real_level_starts_sealed_in() {
        let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
        let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
        for letter in 'A'..='P' {
            let m = Map::from_level(&data.level(letter).unwrap());
            let (x, y) = data.start(letter).map_or_else(|| m.open_start().unwrap(), |(x, y)| (x.into(), y.into()));
            assert!(m.reach(x, y) >= 300, "{letter}: {}", m.reach(x, y));
        }
    }

    #[test]
    fn touch_hurts_once_per_immunity() {
        let mut w = World::new(map(&[LONG, LONG]), at_cell(2, 0));
        let (x, y) = at_cell(2, 0);
        w.add_monster(x, y);
        idle(&mut w, 1);
        assert_eq!(w.health(), 19);
        idle(&mut w, 24);
        assert_eq!(w.health(), 19);
        idle(&mut w, 1);
        assert_eq!(w.health(), 18);
    }

    #[test]
    fn death_resets_level() {
        let mut w = World::new(map(&[LONG, LONG]), at_cell(2, 0));
        let (x, y) = at_cell(4, 0);
        w.add_monster(x, y);
        let fresh = w.clone();
        // 20 touches, 25 ticks apart, then the reset.
        idle(&mut w, 600);
        assert!(w.deaths() >= 1);
        let mut w = fresh;
        while w.deaths() == 0 {
            idle(&mut w, 1);
        }
        assert_eq!(w.health(), 20);
        assert_eq!(w.player().x, at_cell(2, 0).0);
        assert_eq!(w.monsters()[0].body.x, x);
        assert!(w.bullets().is_empty());
    }

    #[test]
    fn same_inputs_same_checksum_including_clone() {
        let mut a = World::new(map(&["....", "..#.", "...."]), at_cell(0, 0));
        let mut b = a.clone();
        let start = a.checksum();
        walk(&mut a, Dir8::SE, 9);
        assert_ne!(a.checksum(), start);
        walk(&mut b, Dir8::SE, 9);
        assert_eq!(a.checksum(), b.checksum());
    }
}
