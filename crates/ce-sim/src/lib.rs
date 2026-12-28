//! Game state and rules. Integers only, no clocks, no SDL: the same inputs give the same world.

mod actor;
mod dir;
mod map;
pub mod tuning;

pub use actor::Actor;
pub use dir::Dir8;
pub use map::Map;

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
}

impl World {
    /// `start` is the player's sprite top-left.
    pub fn new(map: Map, start: (i32, i32)) -> World {
        let player = Actor::new(&map, start);
        World { map, player, firing: false }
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
        self.firing = input.fire || input.aim.is_some();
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
    }

    /// Whether the fire control was held on the last tick.
    pub fn firing(&self) -> bool {
        self.firing
    }

    /// Equal worlds give equal numbers; used to spot diverging games.
    pub fn checksum(&self) -> u64 {
        // FNV-1a.
        self.player.words().into_iter().chain([i64::from(self.firing)]).fold(0xcbf2_9ce4_8422_2325, |h, v| {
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
        assert!(w.firing(), "the right stick also fires");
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
