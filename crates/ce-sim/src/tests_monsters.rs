use super::test_maps::*;
use super::tests_level::contents;
use super::*;
use ce_data::contents::Object;
use ce_data::weapons::Shape;

const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };
pub(super) const WIDE: &str = "........................................";

/// A person at a cell of this map, facing east, and one object with its sprite over another cell.
pub(super) fn meeting(rows: &[&str], person: (i32, i32), at: (i32, i32), object: Object) -> World {
    meeting_with(rows, person, at, object, |_| {})
}

fn meeting_with(rows: &[&str], person: (i32, i32), at: (i32, i32), object: Object, more: impl Fn(&mut Contents)) -> World {
    let mut c = contents((72, 40));
    let small = matches!(object.kind, 3 | 12 | 13 | 28 | 39);
    let (x, y) = if small { (at.0 * 16, at.1 * 16) } else { at_cell(at.0, at.1) };
    c.objects = vec![Object { x: x.max(0) as u16, y: y.max(0) as u16, ..object }];
    c.patrols = vec![vec![], [vec![(1, 0); 20], vec![(-1, 0); 20]].concat()];
    c.leaves_coin = vec![true; 43];
    c.coin_ticks = 160;
    more(&mut c);
    let mut w = World::open(&level_for(rows, &c), 'A', c, 0);
    w.players[0].body = Actor::player(&w.map, at_cell(person.0, person.1));
    w.players[0].body.facing = Dir8::E;
    w
}

pub(super) fn walker(speed: u8) -> Object {
    Object { kind: 21, health: 5, speed, damage: 9, ..Object::default() }
}

/// Runs until something holds; the number of ticks it took.
pub(super) fn until(w: &mut World, most: u32, input: Input, done: impl Fn(&World) -> bool) -> u32 {
    for t in 0..most {
        if done(w) {
            return t;
        }
        w.step(&[input]);
    }
    panic!("still not after {most} ticks");
}

fn none(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step(&[]);
    }
}

#[test]
fn walker_walks_its_round_then_comes_round_a_corner() {
    let rows = [WIDE; 14];
    let mut w = meeting(&rows, (1, 1), (13, 1), Object { patrol: 1, ..walker(2) });
    let start = w.monsters()[0].body.x;
    none(&mut w, 20);
    assert_eq!((w.monsters()[0].body.x, w.monsters()[0].awake), (start + 20, false));
    none(&mut w, 60);
    assert_eq!(w.monsters()[0].body.x, start, "there and back");
    let rows = ["............", ".########...", ".#......#...", ".#.####.....", "............"];
    let mut w = meeting(&rows, (3, 2), (10, 2), walker(3));
    until(&mut w, 400, Input::default(), |w| w.players()[0].health < 20);
}

#[test]
fn frog_moves_in_leaps() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (9, 1), Object { kind: 20, ..walker(4) });
    let (mut still, mut fast) = (0, 0);
    for _ in 0..60 {
        let x = w.monsters()[0].body.x;
        none(&mut w, 1);
        match x - w.monsters()[0].body.x {
            0 => still += 1,
            n => fast += i32::from(n >= 2),
        }
    }
    assert!(still >= 20 && fast >= 15, "{still} {fast}");
}

#[test]
fn turret_stays_and_faces_you() {
    let turret = Object { kind: 9, shot: 12, shot_speed: 5, shot_range: 8, reload: 40, ..walker(4) };
    let mut w = meeting(&[WIDE; 10], (2, 2), (6, 2), turret);
    let at = (w.monsters()[0].body.x, w.monsters()[0].body.y);
    until(&mut w, 100, Input::default(), |w| w.players()[0].health < 20);
    let m = &w.monsters()[0];
    assert_eq!(((m.body.x, m.body.y), m.body.facing), (at, Dir8::W));
    // Damage 9 becomes a third.
    assert_eq!(w.players()[0].health, 17);
}

#[test]
fn a_fixed_turret_shoots_one_way_only() {
    let turret = Object { kind: 9, patrol: 5, shot: 12, shot_speed: 5, shot_range: 8, reload: 40, ..walker(4) };
    let mut w = meeting(&[WIDE; 10], (2, 2), (6, 2), turret);
    until(&mut w, 100, Input::default(), |w| !w.bullets().is_empty());
    assert_eq!(w.bullets()[0].dir, Dir8::S);
}

#[test]
fn a_face_in_the_wall_can_shoot_and_be_shot() {
    let rows = ["##########", "##########", "..........", "..........", "..........", ".........."];
    let face = Object { kind: 29, health: 2, shot: 21, shot_speed: 5, shot_range: 6, reload: 40, ..walker(0) };
    // Its feet are at the edge of the wall.
    let mut w = meeting(&rows, (4, 4), (4, 1), face);
    let shot = w.clone();
    until(&mut w, 200, Input::default(), |w| w.players()[0].health < 20);
    let mut w = shot;
    w.players[0].body.facing = Dir8::N;
    until(&mut w, 100, FIRE, |w| w.monsters().is_empty());
}

#[test]
fn bouncer_rebounds_off_walls() {
    let mut w = meeting(&["..............."; 8], (1, 6), (7, 3), Object { kind: 19, ..walker(4) });
    w.players[0].immune = 255;
    let (mut left, mut right) = (i32::MAX, 0);
    for _ in 0..240 {
        none(&mut w, 1);
        (left, right) = (left.min(w.monsters()[0].body.x), right.max(w.monsters()[0].body.x));
    }
    assert!(left <= 0 && right >= 15 * 16 - 26, "{left} {right}");
}

#[test]
fn trap_hurts_only_at_its_moment() {
    let steam = Object { kind: 28, health: 5, reload: 30, damage: 1, ..Object::default() };
    let mut w = meeting(&[WIDE; 8], (5, 4), (5, 2), steam);
    // Two cells below the valve: out of it, but in the way of the steam.
    let ticks = until(&mut w, 300, Input::default(), |w| w.players()[0].health < 20);
    assert!(ticks > 60, "{ticks}");
    let blown: usize = w.monsters()[0].pictures().len();
    assert!(blown > 1);
}

#[test]
fn an_event_shuts_the_steam() {
    let steam = Object { kind: 28, health: 5, reload: 30, damage: 1, gone_on: 7, event: 3, ..Object::default() };
    let mut w = meeting(&[WIDE; 8], (5, 4), (5, 2), steam);
    w.raise(7);
    none(&mut w, 1);
    assert!(w.monsters().is_empty() && w.scenery.has_happened(3));
    assert!(w.coins().is_empty(), "nobody earned one");
}

#[test]
fn lobber_reaches_over_a_wall() {
    let lobber = Object { kind: 31, health: 40, shot: 28, shot_speed: 4, shot_range: 6, reload: 60, ..walker(0) };
    let mut w = meeting(&["....#.....", "....#.....", "....#....."], (1, 1), (6, 1), lobber);
    w.monsters[0].awake = true;
    let ticks = until(&mut w, 900, Input::default(), |w| w.players()[0].health < 20);
    assert!(ticks > 29, "it takes a while to come down");
}

#[test]
fn everything_fits_gaps_of_one_cell() {
    let rows = [".....#.....", ".....#.....", "...........", ".....#.....", ".....#....."];
    for kind in [3, 11, 21, 23, 27] {
        let mut w = meeting(&rows, (1, 0), (9, 4), Object { kind, ..walker(3) });
        w.monsters[0].awake = true;
        until(&mut w, 400, Input::default(), |w| w.players()[0].health < 20);
    }
}

#[test]
fn monsters_do_not_pile_into_one() {
    let mut w = meeting(&[WIDE; 10], (1, 4), (8, 4), walker(3));
    for y in [2, 6] {
        w.add_monster(at_cell(8, y).0, at_cell(8, y).1);
    }
    w.players[0].immune = 255;
    none(&mut w, 200);
    for (i, a) in w.monsters().iter().enumerate() {
        for b in &w.monsters()[..i] {
            let apart = (a.body.x - b.body.x).abs().max((a.body.y - b.body.y).abs());
            assert!(apart >= tuning::ELBOW_ROOM - 1, "{apart}");
        }
    }
}

#[test]
fn a_shot_wakes_a_monster_and_it_shows() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (14, 1), Object { health: 30, ..walker(0) });
    none(&mut w, 5);
    assert!(!w.monsters()[0].awake);
    until(&mut w, 60, FIRE, |w| w.monsters()[0].hurt > 0);
    assert!(w.monsters()[0].awake);
    assert!(w.sights().iter().any(|s| s.kind == SightKind::Hit));
}

#[test]
fn shots_of_monsters_do_not_hurt_monsters() {
    let turret = Object { kind: 9, shot: 12, shot_speed: 5, shot_range: 8, reload: 40, ..walker(4) };
    let mut w = meeting(&[WIDE; 10], (2, 2), (8, 2), turret);
    w.add_monster(at_cell(5, 2).0, at_cell(5, 2).1);
    until(&mut w, 100, Input::default(), |w| w.bullets().iter().any(|b| b.x < 70));
    assert_eq!(w.monsters()[1].health, tuning::MONSTER_HEALTH);
}

#[test]
fn a_kill_scores_for_who_fired_and_leaves_a_coin() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), Object { health: 1, points: 30, ..walker(0) });
    w.add_player(Control::Human);
    w.players[1].body = Actor::player(&w.map, at_cell(1, 4));
    until(&mut w, 60, FIRE, |w| w.monsters().is_empty());
    assert_eq!((w.players()[0].score, w.players()[1].score), (30, 0));
    assert_eq!(w.coins().iter().map(|c| c.value).collect::<Vec<_>>(), [10]);
    assert!(w.sights().iter().any(|s| s.kind == SightKind::Blast));
    let mut left = w.clone();
    until(&mut w, 100, Input { walk: Some(Dir8::E), ..Input::default() }, |w| w.coins().is_empty());
    assert_eq!(w.treasure(), 10);
    // It does not wait for ever.
    none(&mut left, 170);
    assert_eq!((left.coins().len(), left.treasure()), (0, 0));
}

#[test]
fn small_monsters_leave_small_coins() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), Object { kind: 3, health: 1, ..walker(0) });
    until(&mut w, 60, FIRE, |w| w.monsters().is_empty());
    assert_eq!(w.coins()[0].value, 5);
}

#[test]
fn a_coin_does_not_cover_a_key() {
    // A pickup lying where the monster dies is taken as well as the coin.
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), Object { health: 1, ..walker(0) });
    let before: Vec<_> = (0..40).map(|x| w.map.cell(x, 1)).collect();
    until(&mut w, 60, FIRE, |w| !w.coins().is_empty());
    assert_eq!((0..40).map(|x| w.map.cell(x, 1)).collect::<Vec<_>>(), before);
}

#[test]
fn coming_back_is_safe_from_shots() {
    let turret = Object { kind: 9, shot: 12, shot_speed: 5, shot_range: 8, reload: 24, ..walker(4) };
    let mut w = meeting(&[WIDE; 10], (2, 2), (5, 2), turret);
    w.players[0].health = 1;
    until(&mut w, 100, Input::default(), |w| w.players()[0].lives == 2);
    assert!(w.bullets().is_empty() && w.players()[0].standing());
    let health = w.players()[0].health;
    w.players[0].body = Actor::player(&w.map, at_cell(2, 2));
    none(&mut w, u32::from(tuning::RETURN_GRACE) - 1);
    assert_eq!(w.players()[0].health, health);
}

#[test]
fn death_event_happens_once_however_it_dies() {
    let object = Object { health: 1, event: 4, gone_on: 9, points: 10, ..walker(0) };
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), object);
    let mut shot = w.clone();
    w.raise(9);
    none(&mut w, 1);
    assert!(w.scenery.has_happened(4) && w.players()[0].score == 0);
    until(&mut shot, 60, FIRE, |w| w.monsters().is_empty());
    assert!(shot.scenery.has_happened(4));
}

#[test]
fn the_computer_is_hurt_less() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), Object { damage: 26, ..walker(0) });
    w.add_player(Control::Partner);
    (w.players[0].health, w.players[1].health) = (20, 20);
    w.harm(0, 10);
    w.harm(1, 10);
    w.harm(1, 10);
    assert_eq!((w.players()[0].health, w.players()[1].health), (10, 16));
}

fn volley(shots: u8, shape: Shape) -> Volley {
    Volley { shots, shape, damage: 4, ..weapon::PLAIN }
}

fn armed(weapon: Vec<Volley>) -> World {
    let mut w = meeting(&[WIDE; 8], (2, 3), (8, 3), Object { health: 30, ..walker(0) });
    w.set_weapon(0, weapon);
    w
}

#[test]
fn each_shape_fires_its_volley() {
    for (n, sides) in [(1, vec![0]), (2, vec![-5, 5]), (3, vec![-10, 0, 10]), (4, vec![-15, -5, 5, 15])] {
        let mut w = armed(vec![volley(n, Shape::Row)]);
        w.step(&[FIRE]);
        let y = w.players()[0].body.centre().1;
        assert_eq!(w.bullets().iter().map(|b| b.y - y).collect::<Vec<_>>(), sides);
    }
    let mut w = armed(vec![volley(6, Shape::Fan(7))]);
    w.step(&[FIRE]);
    none(&mut w, 10);
    let ys: BTreeSet<i32> = w.bullets().iter().map(|b| b.y).collect();
    assert!(ys.len() >= 4, "{ys:?}");
    let mut w = armed(vec![volley(1, Shape::Beam { gap: 3 })]);
    w.step(&[FIRE]);
    assert_eq!((w.bullets()[0].look.tail.iter().flatten().count(), w.bullets()[0].look.gap), (4, 3));
}

#[test]
fn strong_shots_go_through_and_hit_once() {
    for (pierces, second) in [(true, 26), (false, 30)] {
        let mut w = armed(vec![Volley { pierces, ..volley(1, Shape::Row) }]);
        w.add_monster(at_cell(12, 3).0, at_cell(12, 3).1);
        w.monsters[1].health = 30;
        w.monsters[1].speed = 0;
        w.step(&[FIRE]);
        none(&mut w, 40);
        assert_eq!((w.monsters()[0].health, w.monsters()[1].health), (26, second));
    }
}

#[test]
fn shots_beside_a_wall_are_not_lost() {
    let mut w = armed(vec![volley(4, Shape::Row)]);
    w.map = map(&["....................", "####################", "....................", "####################"]);
    w.players[0].body = Actor::player(&w.map, at_cell(2, 2));
    w.players[0].body.facing = Dir8::E;
    w.step(&[FIRE]);
    assert_eq!(w.bullets().len(), 4);
}

#[test]
fn power_goes_up_to_its_most_and_stays() {
    let mut w = armed(vec![volley(1, Shape::Row), volley(2, Shape::Row)]);
    w.brought.members[0].power = 0;
    assert!(w.takes(0, PickupKind { effect: Effect::WeaponPower, score: 0 }));
    w.use_pickup(0, Effect::WeaponPower);
    assert!(!w.takes(0, PickupKind { effect: Effect::WeaponPower, score: 0 }));
    w.step(&[FIRE]);
    assert_eq!(w.bullets().len(), 2);
    assert_eq!(w.leave_with().members[0].power, 1);
    let back = w.players()[0].back_at(w.players()[0].body.clone());
    assert_eq!(back.power, 1);
    // Another character with fewer levels does not lose what was collected.
    w.set_weapon(0, vec![volley(3, Shape::Row)]);
    until(&mut w, 60, Input::default(), |w| w.bullets().is_empty() && w.players()[0].reload == 0);
    w.step(&[FIRE]);
    assert_eq!((w.bullets().len(), w.players()[0].power), (3, 1));
    // Starting again gives back what one came with.
    w.start_again();
    assert_eq!(w.players()[0].power, 0);
}

#[test]
fn the_computer_takes_power_only_when_behind() {
    let mut w = armed(vec![volley(1, Shape::Row); 5]);
    w.add_player(Control::Partner);
    w.set_weapon(1, vec![volley(1, Shape::Row); 5]);
    let power = PickupKind { effect: Effect::WeaponPower, score: 0 };
    assert!(!w.takes(1, power));
    w.players[0].power = 1;
    assert!(w.takes(1, power));
}

#[test]
fn effects_come_and_go() {
    let mut w = meeting(&["....#.....", "....#....."], (1, 0), (8, 0), walker(0));
    until(&mut w, 30, FIRE, |w| w.sights().iter().any(|s| s.kind == SightKind::Spark));
    none(&mut w, 60);
    assert!(w.sights().is_empty());
    let mut w = meeting_with(&[WIDE; 6], (1, 1), (9, 4), walker(0), |c| {
        c.objects.push(Object { x: 80, y: 0, kind: NODE, health: 1, points: 100, ..Object::default() });
    });
    until(&mut w, 60, FIRE, |w| w.sights().iter().any(|s| s.kind == SightKind::Node));
    assert_eq!(w.players()[0].score, 100);
}

#[test]
fn effects_and_coins_are_part_of_the_checksum() {
    let w = meeting(&[WIDE; 6], (1, 1), (9, 4), walker(0));
    let mut a = w.clone();
    a.coins.push(Coin { x: 1, y: 2, value: 5, ticks: 9 });
    let mut b = w.clone();
    b.seed = 5;
    let mut c = w.clone();
    c.monsters[0].hurt = 1;
    for other in [a, b, c] {
        assert_ne!(other.checksum(), w.checksum());
    }
}

#[test]
fn a_chaser_does_not_stop_on_stairs() {
    // The stairs turn a corner, so it cannot come straight.
    let rows = ["1111111111", "1########1", "s........1", "s.######.1", "z.######.1", "z.######.1", "..######.1", "..........", ".........."];
    let mut w = meeting(&rows, (3, 0), (8, 7), walker(3));
    w.monsters[0].awake = true;
    until(&mut w, 900, Input::default(), |w| w.players()[0].health < 20);
}

#[test]
fn a_node_between_them_does_not_hold_it_up() {
    let mut w = meeting_with(&[WIDE; 12], (2, 5), (12, 5), walker(3), |c| {
        c.objects.push(Object { x: 112, y: 48, kind: NODE, health: 9, ..Object::default() });
    });
    w.monsters[0].awake = true;
    until(&mut w, 400, Input::default(), |w| w.players()[0].health < 20);
}

#[test]
fn it_reaches_someone_round_the_very_next_corner() {
    let rows = ["......", ".####.", ".####.", "......"];
    for off in 0..14 {
        let mut w = meeting(&rows, (0, 1), (2, 0), walker(3));
        w.players[0].body.y += off;
        w.monsters[0].awake = true;
        until(&mut w, 200, Input::default(), |w| w.players()[0].health < 20);
    }
}

fn beside_computer(rows: &[&str], person: (i32, i32), at: (i32, i32), object: Object) -> World {
    let mut w = meeting(rows, person, at, object);
    w.add_player(Control::Partner);
    w.players[1].body = Actor::player(&w.map, at_cell(person.0, person.1));
    w
}

#[test]
fn the_computer_leaves_alone_what_cannot_be_hit() {
    for kind in [28, 39] {
        let object = Object { kind, health: 5, reload: 30, shot: 29, shot_range: 6, shot_speed: 4, ..Object::default() };
        let mut w = beside_computer(&[WIDE; 10], (5, 5), (8, 5), object);
        for _ in 0..200 {
            let input = partner::think(&w, 1);
            assert!(!input.fire, "{kind}");
            w.step(&[Input::default(), input]);
        }
    }
}

#[test]
fn the_computer_shoots_faces_in_the_wall() {
    let rows = ["##########", "##########", "..........", "..........", "..........", "..........", ".........."];
    for x in [4, 6] {
        let face = Object { kind: 29, health: 3, ..walker(0) };
        let mut w = beside_computer(&rows, (4, 5), (x, 1), face);
        for _ in 0..400 {
            let input = partner::think(&w, 1);
            w.step(&[Input::default(), input]);
        }
        assert!(w.monsters().is_empty(), "{x}");
    }
}

#[test]
fn hidden_fire_warns_and_only_when_someone_is_near() {
    let fire = Object { kind: 39, health: 5, reload: 30, shot: 29, shot_range: 6, shot_speed: 4, ..Object::default() };
    let mut w = meeting(&[WIDE; 10], (2, 5), (11, 5), fire);
    for _ in 0..200 {
        none(&mut w, 1);
        assert!(w.monsters()[0].smoulders().is_none() && w.bullets().is_empty());
    }
    w.players[0].body = Actor::player(&w.map, at_cell(8, 5));
    let warned = until(&mut w, 60, Input::default(), |w| w.monsters()[0].smoulders().is_some());
    assert!(until(&mut w, 60, Input::default(), |w| !w.bullets().is_empty()) >= 20, "{warned}");
}

#[test]
fn a_coin_from_inside_a_wall_can_be_reached() {
    let rows = ["##########", "##########", "..........", "..........", "..........", ".........."];
    let mut w = meeting(&rows, (4, 4), (4, 0), Object { kind: 30, health: 1, ..walker(0) });
    (w.monsters[0].health, w.monsters[0].hit_by) = (0, Some(0));
    none(&mut w, 1);
    let coin = w.coins()[0];
    assert!(!w.map.is_solid(coin.x, coin.y));
}

#[test]
fn explosions_finish_after_the_game_is_over() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (9, 4), walker(0));
    w.players[0].lives = 1;
    w.harm(0, 99);
    none(&mut w, 2);
    assert!(w.game_over() && !w.sights().is_empty());
    none(&mut w, 60);
    assert!(w.sights().is_empty());
}
