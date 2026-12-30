use super::test_maps::*;
use super::*;

fn walk(world: &mut World, dir: Dir8, ticks: u32) {
    for _ in 0..ticks {
        world.step(&[Input { walk: Some(dir), ..Input::default() }]);
    }
}

/// Top-left of the first player's box.
fn corner(w: &World) -> (i32, i32) {
    (w.players()[0].body.x + tuning::WIDE.0, w.players()[0].body.y + tuning::BOX.1)
}

#[test]
fn stops_at_solid() {
    let mut w = World::new(map(&["...#."]), at_cells(0, 0));
    walk(&mut w, Dir8::E, 50);
    assert_eq!(corner(&w), (24, 0)); // 24 wide, wall starts at 48
}

#[test]
fn slides_along_wall_on_diagonal() {
    let mut w = World::new(map(&["...#", "...#", "...#", "...#"]), at_cells(1, 0));
    walk(&mut w, Dir8::SE, 10);
    assert_eq!(corner(&w), (24, 20));
}

#[test]
fn cannot_leave_map() {
    let mut w = World::new(map(&["...", "..."]), at_cells(0, 0));
    walk(&mut w, Dir8::NW, 10);
    assert_eq!(corner(&w), (0, 0));
    walk(&mut w, Dir8::SE, 100);
    assert_eq!(corner(&w), (24, 18)); // box bottom at 32
}

#[test]
fn cannot_step_to_other_height() {
    let mut w = World::new(map(&["..11"]), at_cells(0, 0));
    walk(&mut w, Dir8::E, 50);
    assert_eq!(corner(&w), (8, 0));
    assert_eq!(w.players()[0].body.height, 0);
}

#[test]
fn stairs_change_height_both_ways() {
    let mut w = World::new(map(&["..zs11"]), at_cells(0, 0));
    walk(&mut w, Dir8::E, 100);
    assert_eq!((corner(&w), w.players()[0].body.height), ((72, 0), 1));
    walk(&mut w, Dir8::W, 100);
    assert_eq!((corner(&w), w.players()[0].body.height), ((0, 0), 0));
}

/// Pillars a cell apart are a wall to people, as in the original.
#[test]
fn a_gap_of_one_cell_is_shut_to_people_and_one_of_two_is_not() {
    let rows = ["........", "...#.#..", "........", "...#..#.", "........"];
    let mut w = World::new(map(&rows), at_cells(3, 0));
    for (at, dir) in [((4, 0), Dir8::S), ((3, 0), Dir8::S), ((4, 2), Dir8::N), ((3, 2), Dir8::N)] {
        for off in -7..=7 {
            let (x, y) = at_cells(at.0, at.1);
            let mut body = Actor::player(&w.map, (x + off, y));
            body.walk(&w.map, dir, 40);
            assert!((body.y - y).abs() < 16, "{at:?} {off}");
        }
    }
    // Pressed a little to one side of the wide one, they are led in.
    for off in -8..=8 {
        let (x, y) = at_cells(4, 2);
        w.players[0].body = Actor::player(&w.map, (x + off, y));
        walk(&mut w, Dir8::S, 40);
        assert_eq!(w.players()[0].body.cell(), (4, 4, 0), "{off}");
    }
    // Monsters are half as wide.
    let mut body = Actor::new(&w.map, at_cell(4, 0));
    body.walk(&w.map, Dir8::S, 32);
    assert_eq!(body.y, at_cell(4, 2).1);
}

#[test]
fn a_partner_goes_round_a_gap_that_is_too_narrow() {
    let mut rows = open_floor();
    rows[4] = "####.######################..#";
    let mut w = with_partner(&rows, (5, 2), (5, 6));
    let_partner_play(&mut w, 900);
    assert!(apart(&w) <= 64, "{}", apart(&w));
}

#[test]
fn starts_at_the_height_of_its_cell() {
    let w = World::new(map(&["11"]), at_cell(0, 0));
    assert_eq!(w.players()[0].body.height, 1);
}

fn one(w: &mut World, input: Input) {
    w.step(&[input]);
}

#[test]
fn aim_overrides_walk_for_facing() {
    let mut w = World::new(map(&["....", "...."]), at_cells(1, 0));
    one(&mut w, Input { walk: Some(Dir8::E), aim: Some(Dir8::N), ..Input::default() });
    assert_eq!(w.players()[0].body.facing, Dir8::N);
    assert_eq!(corner(&w).0, 22); // still walked east
    assert!(!w.players()[0].firing, "the right stick only turns");
    one(&mut w, Input { walk: Some(Dir8::W), ..Input::default() });
    assert_eq!(w.players()[0].body.facing, Dir8::W);
    assert!(!w.players()[0].firing);
}

#[test]
fn lock_keeps_facing() {
    let mut w = World::new(map(&["....", "...."]), at_cell(1, 0));
    one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
    one(&mut w, Input { walk: Some(Dir8::W), aim: Some(Dir8::N), lock: true, ..Input::default() });
    assert_eq!(w.players()[0].body.facing, Dir8::E);
}

#[test]
fn fire_alone_keeps_facing() {
    let mut w = World::new(map(&["....", "...."]), at_cell(1, 0));
    one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
    one(&mut w, Input { fire: true, ..Input::default() });
    assert_eq!(w.players()[0].body.facing, Dir8::E);
    assert!(w.players()[0].firing);
}

#[test]
fn frame_numbers() {
    let mut w = World::new(map(&["......", "......"]), at_cell(1, 0));
    one(&mut w, Input { walk: Some(Dir8::N), ..Input::default() });
    one(&mut w, Input::default());
    assert_eq!(w.players()[0].body.frame(false), 0);
    one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
    assert_eq!(w.players()[0].body.frame(false), 16);
    for _ in 0..6 {
        one(&mut w, Input { walk: Some(Dir8::E), ..Input::default() });
    }
    assert_eq!(w.players()[0].body.frame(false), 17);
    one(&mut w, Input { walk: Some(Dir8::W), ..Input::default() });
    assert_eq!(w.players()[0].body.frame(true), 46);
}

const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };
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
    let m = &w.monsters()[0];
    assert!(m.body.x + tuning::BOX.0 >= 48 && !m.awake, "it cannot know that anyone is there");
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
    let (x, y) = (w.players()[0].body.x, w.players()[0].body.y);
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
        let (x, y) = data.contents(letter).unwrap().starts[0];
        let (x, y) = (i32::from(x) / 16, i32::from(y) / 16);
        assert!(m.reach(x, y) >= 20, "{letter}: {}", m.reach(x, y));
    }
}

#[test]
fn touch_hurts_once_per_immunity() {
    let mut w = World::new(map(&[LONG, LONG]), at_cell(2, 0));
    let (x, y) = at_cell(2, 0);
    w.add_monster(x, y);
    idle(&mut w, 1);
    assert_eq!(w.players()[0].health, 19);
    idle(&mut w, 24);
    assert_eq!(w.players()[0].health, 19);
    idle(&mut w, 1);
    assert_eq!(w.players()[0].health, 18);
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

/// Two people side by side on a wide map.
fn pair(rows: &[&str]) -> World {
    let mut w = World::new(map(rows), at_cell(4, 0));
    assert_eq!(w.add_player(Control::Human), Some(1));
    w
}

fn go(dir: Dir8) -> Input {
    Input { walk: Some(dir), ..Input::default() }
}

#[test]
fn a_joining_player_appears_beside_the_first() {
    let mut w = pair(&[LONG, LONG]);
    let gap = w.players()[1].body.x - w.players()[0].body.x;
    assert!(gap != 0 && gap.abs() <= 24, "{gap}");
    assert_eq!(w.add_player(Control::Human), Some(2));
    assert_eq!(w.add_player(Control::Human), None);
}

#[test]
fn each_player_follows_own_input() {
    let mut w = pair(&[LONG, LONG]);
    let (a, b) = (w.players()[0].body.x, w.players()[1].body.x);
    w.step(&[go(Dir8::W), go(Dir8::E)]);
    assert_eq!((w.players()[0].body.x - a, w.players()[1].body.x - b), (-2, 2));
    w.step(&[]);
    assert_eq!(w.players()[1].body.x - b, 2);
}

#[test]
fn monsters_chase_the_nearest_player_still_in() {
    let mut w = pair(&[LONG, LONG]);
    for _ in 0..80 {
        w.step(&[Input::default(), go(Dir8::E)]);
    }
    let (x, y) = at_cell(12, 0);
    w.add_monster(x, y);
    w.step(&[]);
    assert_eq!(w.monsters()[0].body.facing, Dir8::E);
    assert_eq!(w.monsters()[0].body.x, x + 1);
}

#[test]
fn bullets_ignore_players() {
    let mut w = pair(&[LONG, LONG]);
    w.players[0].body.facing = Dir8::E;
    for _ in 0..12 {
        w.step(&[FIRE]);
    }
    assert!(w.bullets().iter().any(|b| b.x > w.players()[1].body.x + 32));
    assert_eq!(w.players()[1].health, 20);
}

#[test]
fn checksum_covers_every_player() {
    let a = pair(&[LONG, LONG]);
    let mut b = a.clone();
    assert_eq!(a.checksum(), b.checksum());
    b.players[1].health -= 1;
    assert_ne!(a.checksum(), b.checksum());
}

const TALL: usize = 40;

/// A map 80 cells wide and `TALL` high with no walls.
fn field() -> Map {
    let row = ".".repeat(80);
    map(&vec![row.as_str(); TALL])
}

fn centre_of(w: &World, i: usize) -> (i32, i32) {
    (w.players()[i].body.x + 16, w.players()[i].body.y + 16)
}

#[test]
fn view_is_the_midpoint_of_humans() {
    let mut w = World::new(field(), at_cell(40, 20));
    w.add_player(Control::Human);
    for _ in 0..30 {
        w.step(&[go(Dir8::W), go(Dir8::E)]);
    }
    let (a, b) = (centre_of(&w, 0), centre_of(&w, 1));
    assert_eq!(w.view(), ((a.0 + b.0) / 2 - tuning::SEEN.0 / 2, (a.1 + b.1) / 2 - tuning::SEEN.1 / 2));
}

#[test]
fn partner_does_not_move_the_view() {
    let mut w = World::new(field(), at_cell(40, 20));
    w.add_player(Control::Partner);
    let before = w.view();
    for _ in 0..30 {
        w.step(&[Input::default(), go(Dir8::E)]);
    }
    assert_eq!(w.view(), before);
}

#[test]
fn everybody_is_in_every_picture() {
    // From the middle of the field into each corner, pulling apart as far as they can.
    let ways = [(Dir8::NW, Dir8::SE), (Dir8::NE, Dir8::NE), (Dir8::SW, Dir8::E), (Dir8::SE, Dir8::N), (Dir8::W, Dir8::W)];
    for (one, two) in ways {
        let mut w = World::new(field(), at_cell(40, 20));
        w.add_player(Control::Human);
        for _ in 0..700 {
            w.step(&[go(one), go(two)]);
            for size in [tuning::ROOM, (424, 270), (427, 267), (480, 240), tuning::SEEN] {
                let (vx, vy) = w.view_of(size);
                let (sx, sy) = w.view();
                assert!(vx >= sx && vy >= sy && vx + size.0 <= sx + tuning::SEEN.0 && vy + size.1 <= sy + tuning::SEEN.1);
                for p in w.players() {
                    let (x, y) = (p.body.x - vx, p.body.y - vy);
                    assert!((-8..=size.0 - 24).contains(&x) && (-16..=size.1 - 32).contains(&y), "{size:?}: {x} {y}");
                }
            }
        }
    }
}

#[test]
fn view_stays_on_small_and_large_maps() {
    assert_eq!(World::new(map(&["...."]), at_cell(0, 0)).view(), (0, 0));
    assert_eq!(World::new(field(), at_cell(0, 0)).view(), (0, 0));
    assert_eq!(World::new(field(), at_cell(79, 39)).view(), (80 * 16 - tuning::SEEN.0, TALL as i32 * 16 - tuning::SEEN.1));
}

#[test]
fn humans_cannot_separate_beyond_a_screen() {
    let mut w = World::new(field(), at_cell(40, 20));
    w.add_player(Control::Human);
    for _ in 0..300 {
        w.step(&[go(Dir8::NW), go(Dir8::SE)]);
    }
    let (a, b) = (&w.players()[0].body, &w.players()[1].body);
    assert_eq!((b.x - a.x, b.y - a.y), (392, 200));
    // Coming back together is always allowed.
    w.step(&[go(Dir8::SE), Input::default()]);
    assert_eq!(w.players()[1].body.x - w.players()[0].body.x, 390);
}

#[test]
fn partner_does_not_hold_a_human_back() {
    let mut w = World::new(field(), at_cell(10, 20));
    w.add_player(Control::Partner);
    let x = w.players()[0].body.x;
    for _ in 0..300 {
        w.step(&[go(Dir8::E)]);
    }
    assert_eq!(w.players()[0].body.x, x + 600);
}

#[test]
fn a_far_off_partner_is_brought_back_when_someone_takes_over() {
    let mut w = World::new(field(), at_cell(10, 20));
    w.add_player(Control::Partner);
    w.players[1].body.x += 500;
    w.set_control(1, Control::Human);
    assert!((w.players()[1].body.x - w.players()[0].body.x).abs() <= 24);
}

/// A partner at cell `from` and the player at cell `to`, the partner thinking for itself.
fn with_partner(rows: &[&str], to: (i32, i32), from: (i32, i32)) -> World {
    let mut w = World::new(map(rows), at_cell(to.0, to.1));
    w.add_player(Control::Partner);
    let (x, y) = at_cell(from.0, from.1);
    w.players[1].body = Actor::player(&w.map, (x, y));
    w
}

fn let_partner_play(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        let input = partner::think(w, 1);
        w.step(&[Input::default(), input]);
    }
}

fn apart(w: &World) -> i32 {
    let (a, b) = (&w.players()[0].body, &w.players()[1].body);
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

#[test]
fn walks_to_leader_round_a_wall() {
    let rows = [
        "............",
        ".....#......",
        ".....#......",
        ".....#......",
        ".....#......",
        "######......",
    ];
    let mut w = with_partner(&rows, (10, 4), (1, 4));
    // The only way is up and over.
    let_partner_play(&mut w, 300);
    assert!(apart(&w) <= 64, "{}", apart(&w));
}

#[test]
fn uses_stairs_to_reach_leader() {
    // Upper floor on top, lower floor below, joined by two flights in one column.
    let rows = [
        "1111111111111111",
        "##########ss####",
        "##########zz####",
        "................",
    ];
    let mut w = with_partner(&rows, (1, 0), (14, 3));
    let_partner_play(&mut w, 400);
    assert_eq!(w.players()[1].body.height, 1);
    assert!(apart(&w) <= 64, "{}", apart(&w));
}

#[test]
fn stands_still_when_close() {
    let mut w = with_partner(&[LONG, LONG], (5, 0), (8, 0));
    let x = w.players()[1].body.x;
    let_partner_play(&mut w, 20);
    assert_eq!(w.players()[1].body.x, x);
}

#[test]
fn teleports_after_three_seconds_off_screen() {
    let row = format!("{}#{}", ".".repeat(5), ".".repeat(60));
    let mut w = with_partner(&[&row, &row], (1, 0), (50, 0));
    let_partner_play(&mut w, 149);
    assert!(apart(&w) > 600);
    let_partner_play(&mut w, 1);
    assert!(apart(&w) <= 24, "{}", apart(&w));
}

#[test]
fn same_world_same_decision() {
    let w = with_partner(&[LONG, LONG], (2, 0), (20, 0));
    let (a, b) = (partner::think(&w, 1), partner::think(&w.clone(), 1));
    assert_eq!((a.walk, a.aim, a.fire), (b.walk, b.aim, b.fire));
    assert_eq!(a.walk, Some(Dir8::W));
}

/// Partner at cell (5, 3) beside a player at (3, 3), one monster `dx`, `dy` pixels from the partner.
fn facing_a_monster(rows: &[&str], dx: i32, dy: i32) -> World {
    let mut w = with_partner(rows, (3, 3), (5, 3));
    let p = w.players()[1].body.clone();
    w.add_monster(p.x + dx, p.y + dy);
    w
}

fn open_floor() -> [&'static str; 20] {
    [LONG; 20]
}

#[test]
fn shoots_monster_on_a_line() {
    let rows = open_floor();
    for (dx, dy, dir) in [(100, 6, Dir8::E), (0, 100, Dir8::S), (80, 84, Dir8::SE)] {
        let input = partner::think(&facing_a_monster(&rows, dx, dy), 1);
        assert_eq!((input.aim, input.fire), (Some(dir), true), "{dx},{dy}");
    }
    let out_of_range = partner::think(&facing_a_monster(&rows, 210, 0), 1);
    assert!(!out_of_range.fire);
}

#[test]
fn does_not_shoot_through_walls() {
    let mut rows = open_floor();
    rows[5] = "##############################";
    let input = partner::think(&facing_a_monster(&rows, 0, 80), 1);
    assert!(!input.fire);
}

#[test]
fn steps_to_line_up() {
    let rows = open_floor();
    let input = partner::think(&facing_a_monster(&rows, 100, 30), 1);
    assert_eq!((input.walk, input.fire), (Some(Dir8::S), false));
    let mut w = facing_a_monster(&rows, 100, 30);
    let_partner_play(&mut w, 40);
    assert!(w.monsters().first().is_none_or(|m| m.health < 3), "it should have hit by now");
}

#[test]
fn will_not_stray_from_leader() {
    let rows = open_floor();
    // Far to one side of the only target, with the leader 96 px the other way.
    let mut w = facing_a_monster(&rows, 100, 40);
    w.players[0].body.y -= 96;
    w.players[0].body.x = w.players[1].body.x;
    let input = partner::think(&w, 1);
    assert_ne!(input.walk, Some(Dir8::S));
}

#[test]
fn partner_keeps_one_facing_when_a_pixel_off_the_grid() {
    let mut w = with_partner(&open_floor(), (18, 5), (3, 5));
    w.players[1].body.y += 1;
    for tick in 0..40 {
        let input = partner::think(&w, 1);
        assert_eq!(input.walk, Some(Dir8::E), "tick {tick}");
        w.step(&[Input::default(), input]);
    }
}

#[test]
fn only_fires_shots_that_would_hit() {
    let rows = open_floor();
    for (dx, dy, hits) in [(100, -8, false), (100, -6, true), (-8, 100, false), (-7, 100, true), (8, 100, true)] {
        let mut w = facing_a_monster(&rows, dx, dy);
        assert_eq!(partner::think(&w, 1).fire, hits, "{dx},{dy}");
        if hits {
            let_partner_play(&mut w, 30);
            assert!(w.monsters().first().is_none_or(|m| m.health < 3), "{dx},{dy} missed");
        }
    }
}

#[test]
fn lines_up_on_a_monster_it_can_see() {
    let mut rows = open_floor();
    rows[5] = "#########.....................";
    let mut w = facing_a_monster(&rows, 0, 64);
    assert_eq!(partner::think(&w, 1).walk, None, "nothing to do about a hidden one");
    let p = w.players()[1].body.clone();
    w.add_monster(p.x + 120, p.y + 30);
    assert_eq!(partner::think(&w, 1).walk, Some(Dir8::S));
}

#[test]
fn does_not_walk_into_a_wall_to_line_up() {
    let mut rows = open_floor();
    rows[4] = "#######.......................";
    let mut w = with_partner(&rows, (3, 3), (5, 3));
    w.players[1].body.y += 2; // resting against the wall below
    let p = w.players()[1].body.clone();
    w.add_monster(p.x + 100, p.y + 30);
    assert_eq!(partner::think(&w, 1).walk, None);
}

#[test]
fn stairs_lead_to_floor_of_any_height() {
    // One row of stairs at height 0 between floors at 0 and 1.
    let mut w = World::new(map(&["..", "..", "zz", "11", "11"]), at_cells(0, 0));
    walk(&mut w, Dir8::S, 100);
    assert_eq!((corner(&w), w.players()[0].body.height), ((4, 66), 1));
    walk(&mut w, Dir8::N, 100);
    assert_eq!((corner(&w), w.players()[0].body.height), ((4, 0), 0));
}

/// As in the original: from stairs a ledge beside them cannot be climbed.
#[test]
fn nobody_steps_off_stairs_sideways_onto_a_ledge() {
    let rows = ["....11", ".ss.11", ".zz.11", "....11"];
    let mut w = World::new(map(&rows), at_cells(1, 2));
    for (x, y) in [(1, 2), (2, 2), (2, 1), (1, 3)] {
        for dir in [Dir8::E, Dir8::NE, Dir8::SE] {
            w.players[0].body = Actor::player(&w.map, at_cells(x, y));
            w.players[0].body.height = 0;
            walk(&mut w, dir, 60);
            assert!(w.players()[0].body.x <= 36, "{x} {y} {dir:?}");
        }
    }
    let there = Actor::player(&w.map, at_cells(4, 0));
    assert!(!w.map.walkable(&Actor::player(&w.map, at_cells(0, 3))).contains(&there.cell()));
}

#[test]
fn partner_uses_stairs_of_either_height() {
    let rows = ["111111111111111", "#########zz####", "..............."];
    let mut w = with_partner(&rows, (0, 0), (14, 2));
    let_partner_play(&mut w, 400);
    assert_eq!(w.players()[1].body.height, 1);
}
