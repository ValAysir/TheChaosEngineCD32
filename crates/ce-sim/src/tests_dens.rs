use super::test_maps::*;
use super::tests_level::contents;
use super::*;
use ce_data::contents::{Broken, Den, Object, Thing};

const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };
const FIELD: [&str; 14] = ["......................"; 14];

pub(super) fn lizard() -> Object {
    Object { kind: 21, health: 5, speed: 3, damage: 9, ..Object::default() }
}

/// A den with its corner at a cell.
pub(super) fn den(x: u16, y: u16, wakes_on: u16, sends: Object) -> Thing {
    let sends = Object { x: x * 16, y: y * 16, ..sends };
    let den = Den { sends, count: Some(1), first: 0, pause: 20, sound: 0, open: None, shut: None, spent: None, spent_event: 0 };
    let (idle, awake, broken) = (None, None, Broken::AsItWas);
    Thing { x, y, strength: 5, idle, awake, broken, event: 0, wakes_on, breaks_on: 0, den: Some(den), puff: 0, sound: 0, starts_node: false, clears: false, gone: false, calls: 0, pops: None }
}

pub(super) fn with(thing: Thing, change: impl Fn(&mut Den)) -> Thing {
    let mut den = thing.den.unwrap();
    change(&mut den);
    Thing { den: Some(den), ..thing }
}

fn world(rows: &[&str], person: (i32, i32), more: impl Fn(&mut Contents)) -> World {
    let mut c = contents((72, 40));
    c.leaves_coin = vec![true; 43];
    more(&mut c);
    let mut w = World::open(&level_for(rows, &c), 'A', c, 0);
    w.players[0].body = Actor::player(&w.map, at_cell(person.0, person.1));
    w.players[0].body.facing = Dir8::E;
    w
}

/// One of these on open floor, and somebody at some distance.
pub(super) fn yard(thing: Thing) -> World {
    world(&FIELD, (2, 2), |c| c.things = vec![thing])
}

fn none(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step(&[]);
    }
}

#[test]
fn an_ambush_waits_for_its_trigger() {
    let mut w = world(&FIELD, (2, 2), |c| c.things = vec![den(10, 6, 7, lizard())]);
    none(&mut w, 100);
    assert!(w.monsters().is_empty());
    w.raise(7);
    none(&mut w, 15);
    assert_eq!(w.monsters().len(), 1);
    assert!(w.monsters()[0].awake);
    let (x, y) = (w.monsters()[0].body.x, w.monsters()[0].body.y);
    assert!((x - 160).abs() < 20 && (y - 96).abs() < 20, "{x} {y}");
}

#[test]
fn sends_out_its_number_then_stops() {
    let mut w = world(&FIELD, (2, 2), |c| {
        c.things = vec![with(den(10, 6, 0, lizard()), |d| (d.count, d.spent_event) = (Some(3), 9))];
    });
    w.players[0].immune = 255;
    none(&mut w, 60);
    assert_eq!((w.monsters().len(), w.scenery.has_happened(9)), (2, false));
    none(&mut w, 300);
    assert_eq!((w.next_id, w.scenery.has_happened(9)), (3, true));
}

#[test]
fn one_without_end_has_one_out_at_a_time() {
    let mut w = world(&FIELD, (2, 2), |c| {
        c.things = vec![with(den(10, 6, 0, Object { speed: 0, ..lizard() }), |d| (d.count, d.first) = (None, 30))];
    });
    none(&mut w, 25);
    assert!(w.monsters().is_empty());
    none(&mut w, 300);
    assert_eq!(w.monsters().len(), 1);
    w.monsters[0].health = 0;
    none(&mut w, 100);
    assert_eq!((w.monsters().len(), w.next_id), (1, 2));
}

#[test]
fn waits_while_someone_stands_on_it() {
    let mut w = world(&FIELD, (11, 7), |c| c.things = vec![den(10, 6, 0, lizard())]);
    none(&mut w, 200);
    assert!(w.monsters().is_empty());
    w.players[0].body = Actor::player(&w.map, at_cell(2, 2));
    none(&mut w, 30);
    assert_eq!(w.monsters().len(), 1);
}

#[test]
fn sleeps_off_the_screen() {
    let wide = ["............................................................"; 14];
    let mut w = world(&wide, (2, 2), |c| c.things = vec![den(40, 6, 0, lizard())]);
    none(&mut w, 200);
    assert!(w.monsters().is_empty());
    w.players[0].body = Actor::player(&w.map, at_cell(30, 2));
    none(&mut w, 30);
    assert_eq!(w.monsters().len(), 1);
}

#[test]
fn a_broken_den_sends_nothing_more() {
    let mut w = world(&FIELD, (2, 2), |c| {
        c.things = vec![Thing { breaks_on: 5, ..with(den(10, 6, 0, lizard()), |d| d.count = Some(9)) }];
    });
    none(&mut w, 60);
    w.raise(5);
    let sent = w.next_id;
    none(&mut w, 300);
    assert_eq!(w.next_id, sent);
}

#[test]
fn it_opens_and_puts_back_what_was_there() {
    let wall = Some(1 << 11);
    let mut w = world(&FIELD, (2, 2), |c| {
        c.stamps = vec![[None; 9], [wall; 9], [Some(4 << 11); 9]];
        let thing = Thing { idle: Some(1), ..den(10, 6, 7, lizard()) };
        c.things = vec![with(thing, |d| (d.open, d.shut) = (Some(Broken::Stamp(2)), Some(Broken::Bare)))];
    });
    assert_eq!(w.map.cell(11, 7), wall);
    w.raise(7);
    none(&mut w, 3);
    assert_eq!(w.map.cell(11, 7), Some(4 << 11));
    none(&mut w, 40);
    assert_eq!(w.map.cell(11, 7), Some(0), "the map from underneath");
}

#[test]
fn what_comes_out_can_reach_somebody() {
    // The den's own corner is shut in on its left.
    let rows = [
        "..........#...........", "..........#...........", "..........#...........", "..........#...........",
        "..........#...........", "..........#...........", "..........#...........", "..........#...........",
    ];
    let mut w = world(&rows, (15, 3), |c| c.things = vec![den(9, 2, 0, lizard())]);
    none(&mut w, 15);
    assert!(w.monsters()[0].body.x > 10 * 16, "{:?}", w.monsters()[0].body);
}

#[test]
fn newcomers_do_no_harm_at_first() {
    let mut w = world(&FIELD, (9, 6), |c| c.things = vec![den(10, 6, 0, lizard())]);
    while w.monsters().is_empty() {
        none(&mut w, 1);
    }
    w.players[0].body = w.monsters()[0].body.clone();
    none(&mut w, 23);
    assert_eq!(w.players()[0].health, 20);
    none(&mut w, 5);
    assert!(w.players()[0].health < 20);
}

#[test]
fn never_more_than_the_most_at_once_but_those_that_matter_come() {
    let still = Object { speed: 0, ..lizard() };
    let mut w = world(&FIELD, (2, 2), |c| {
        let spot = |n: u16| (4 + n % 5 * 3, 4 + n / 5 % 3 * 3);
        c.things = (0..40).map(|n| den(spot(n).0, spot(n).1, 0, still)).collect();
        c.things.push(den(18, 9, 0, Object { event: 5, ..still }));
    });
    w.players[0].immune = 255;
    none(&mut w, 200);
    assert_eq!(w.monsters().len(), tuning::MOST_SENT + 1);
    assert!(w.monsters().iter().any(|m| m.event == 5));
}

#[test]
fn a_node_can_come_out() {
    let mut w = world(&FIELD, (2, 7), |c| {
        c.things = vec![den(6, 5, 7, Object { kind: NODE, health: 1, event: 3, ..Object::default() })];
    });
    assert!(w.nodes().is_empty());
    w.raise(7);
    none(&mut w, 15);
    assert_eq!(w.nodes().len(), 1);
    w.hit_node(0, Some(0));
    assert!(w.scenery.has_happened(3));
    w.start_again();
    assert!(w.nodes().is_empty());
}

#[test]
fn deaths_raise_the_dens_event() {
    let mut w = world(&FIELD, (2, 6), |c| c.things = vec![den(8, 6, 0, Object { event: 12, health: 1, ..lizard() })]);
    for _ in 0..200 {
        w.step(&[FIRE]);
    }
    assert!(w.scenery.has_happened(12));
}

#[test]
fn starting_again_refills_dens() {
    let mut w = world(&FIELD, (2, 2), |c| c.things = vec![den(10, 6, 0, lizard())]);
    none(&mut w, 60);
    let first = w.checksum();
    assert_eq!(w.monsters().len(), 1);
    w.start_again();
    assert!(w.monsters().is_empty());
    w.players[0].body = Actor::player(&w.map, at_cell(2, 2));
    none(&mut w, 60);
    assert_eq!(w.monsters().len(), 1);
    assert_ne!(w.checksum(), first, "dens are part of it");
}

#[test]
fn chained_events_take_monsters_away() {
    let pipe = Object { x: 160, y: 62, kind: 8, shot: 31, patrol: 7, reload: 10, shot_speed: 15, shot_range: 7, damage: 99, gone_on: 4, ..Object::default() };
    let mut w = world(&FIELD, (5, 6), |c| {
        c.objects = vec![pipe, Object { x: 40, y: 160, gone_on: 4, health: 5, ..lizard() }];
        c.things = vec![Thing { event: 4, breaks_on: 3, den: None, ..den(18, 2, 0, lizard()) }];
    });
    // It sprays across the way, and pulses.
    let mut seen = BTreeSet::new();
    for _ in 0..60 {
        none(&mut w, 1);
        seen.extend(w.monsters().iter().filter_map(|m| m.pylon()).map(|p| p.0));
    }
    assert_eq!(w.players()[0].lives, 2);
    assert_eq!(seen, BTreeSet::from([3, 4, 5, 6]));
    w.raise(3);
    none(&mut w, 2);
    // The pylon itself stays, at rest.
    let left: Vec<_> = w.monsters().iter().map(|m| (m.kind, m.pylon())).collect();
    assert_eq!(left, [(8, Some((3, (160, 62))))]);
    w.bullets.clear();
    none(&mut w, 60);
    assert!(w.bullets().is_empty());
}

#[test]
fn each_kind_moves_and_hurts() {
    for kind in [0, 3, 11, 12, 15, 16, 18, 19, 20, 21, 22, 23, 26, 27, 32, 33, 34, 35, 36, 37, 42] {
        let mut w = world(&FIELD, (6, 6), |c| c.things = vec![den(12, 5, 0, Object { kind, ..lizard() })]);
        let mut hurt = false;
        for _ in 0..1500 {
            w.step(&[]);
            hurt |= w.players()[0].health < 20;
        }
        assert!(hurt, "{kind}");
        assert!(!w.monsters()[0].pictures().is_empty(), "{kind}");
    }
}

fn throne() -> World {
    let boss = Object { kind: 41, health: 128, speed: 2, damage: 26, points: 1000, ..Object::default() };
    let shot = |shot, reload| Object { shot, reload, damage: 12, shot_speed: 6, shot_range: 12, ..Object::default() };
    world(&FIELD, (3, 6), |c| {
        c.things = vec![den(10, 5, 16, boss)];
        c.baron = vec![shot(38, 30), shot(39, 60), shot(33, 40)];
    })
}

#[test]
fn he_comes_when_his_room_is_entered() {
    let mut w = throne();
    none(&mut w, 50);
    assert!(w.monsters().is_empty());
    w.raise(16);
    none(&mut w, 50);
    assert!(w.monsters()[0].arm().is_some());
}

#[test]
fn his_arm_turns_and_hurts() {
    let mut w = throne();
    w.raise(16);
    none(&mut w, 50);
    let at = (w.monsters()[0].body.x, w.monsters()[0].body.y);
    let mut ways = BTreeSet::new();
    w.players[0].body = Actor { x: at.0 + 44, ..w.monsters()[0].body.clone() };
    for _ in 0..60 {
        w.step(&[]);
        ways.insert(w.monsters()[0].arm().unwrap().0.index());
    }
    assert_eq!(ways.len(), 8);
    assert_eq!((w.monsters()[0].body.x, w.monsters()[0].body.y), at);
    assert!(w.players()[0].health < 20);
}

#[test]
fn he_shoots_three_ways_along_his_arm() {
    let mut w = throne();
    w.raise(16);
    w.players[0].immune = 255;
    let mut looks = BTreeSet::new();
    for _ in 0..700 {
        w.players[0].immune = 255;
        w.step(&[]);
        looks.extend(w.bullets().iter().map(|b| (b.look.first, b.look.turns)));
    }
    assert_eq!(looks.len(), 3, "{looks:?}");
}

#[test]
fn his_death_wins_the_game() {
    let mut w = throne();
    w.raise(16);
    none(&mut w, 30);
    w.players[0].immune = 255;
    // One shot counts for little.
    let i = w.monsters.len() - 1;
    w.monsters[i].health = 1;
    w.add_monster(20, 20);
    for _ in 0..60 {
        w.step(&[FIRE]);
    }
    assert!(w.won() && w.monsters().is_empty() && !w.game_over());
    assert_eq!(w.players()[0].score, 1000);
    w.start_again();
    assert!(!w.won());
}

#[test]
fn winning_beats_falling_at_the_same_moment() {
    let mut w = throne();
    w.raise(16);
    none(&mut w, 30);
    w.players[0].health = 1;
    w.players[0].lives = 1;
    w.players[0].body = w.monsters()[0].body.clone();
    w.monsters[0].health = 0;
    none(&mut w, 5);
    assert!(w.won() && !w.game_over());
}

#[test]
fn a_broken_machine_starts_a_node_from_afar() {
    let node = |x, event| Object { x, y: 20, kind: NODE, health: 9, event, ..Object::default() };
    let mut w = world(&FIELD, (2, 6), |c| {
        c.objects = vec![node(200, 1), node(230, 2)];
        c.things = vec![Thing { den: None, starts_node: true, ..den(12, 6, 0, lizard()) }];
    });
    for _ in 0..5 {
        w.hit_target(Target::Thing(0), 1);
    }
    assert_eq!(w.nodes().iter().map(Node::active).collect::<Vec<_>>(), [true, false]);
    assert!(w.scenery.has_happened(1) && !w.scenery.has_happened(2));
}

#[test]
fn he_hits_people_on_the_higher_floor_around_him_wherever_they_stand() {
    // His throne is lower than the floor around it.
    let rows: Vec<String> = (0..18i32)
        .map(|y| (0..30i32).map(|x| if (12..16).contains(&x) && (6..10).contains(&y) { '.' } else { '1' }).collect())
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    for (dx, dy) in [(100, 0), (100, -12), (-110, -16), (60, 90), (-20, 100), (100, 50)] {
        let boss = Object { kind: 41, health: 128, damage: 26, ..Object::default() };
        let mut w = world(&rows, (3, 3), |c| {
            c.things = vec![den(12, 7, 0, boss)];
            c.baron = vec![Object { shot: 39, reload: 40, damage: 12, shot_speed: 6, shot_range: 12, ..Object::default() }];
        });
        none(&mut w, 40);
        let at = w.monsters()[0].body.clone();
        w.players[0].body = Actor::player(&w.map, (at.x + dx, at.y + dy));
        let mut hurt = false;
        for _ in 0..400 {
            w.step(&[]);
            hurt |= w.players()[0].health < 20;
        }
        assert!(hurt, "{dx},{dy}");
    }
}

#[test]
fn stronger_weapons_tell_against_him() {
    let left = |damage| {
        let mut w = throne();
        w.raise(16);
        none(&mut w, 30);
        w.set_weapon(0, vec![ce_data::weapons::Volley { damage, ..weapon::PLAIN }]);
        w.step(&[FIRE]);
        none(&mut w, 30);
        w.monsters()[0].health
    };
    assert_eq!((left(5), left(15)), (1024 - 5, 1024 - 15));
}

#[test]
fn a_den_far_off_moves_nobody() {
    let mut w = world(&FIELD, (2, 2), |c| c.things = vec![den(10, 6, 0, lizard())]);
    // Where stairs meet, people may stand across an edge that would not do elsewhere.
    w.map.set(3, 2, 1 << 9);
    w.players[0].body.x += 6;
    let at = w.players[0].body.clone();
    assert!(w.map.fits(&at).is_none());
    none(&mut w, 40);
    assert_eq!(w.players()[0].body.x, at.x);
}

#[test]
fn a_broken_den_takes_its_hole_with_it() {
    let mut w = world(&FIELD, (2, 2), |c| {
        c.stamps = vec![[None; 9], [Some(3 << 11); 9]];
        let thing = Thing { broken: Broken::Bare, ..den(10, 6, 0, lizard()) };
        c.things = vec![with(thing, |d| (d.open, d.count) = (Some(Broken::Stamp(1)), Some(5)))];
    });
    none(&mut w, 25);
    assert_eq!(w.map.cell(11, 7), Some(3 << 11), "it stays open between one and the next");
    for _ in 0..5 {
        w.hit_target(Target::Thing(0), 1);
    }
    none(&mut w, 1);
    assert_eq!(w.map.cell(11, 7), Some(0));
}

#[test]
fn two_dens_in_one_place_leave_nothing_behind() {
    let mut w = world(&FIELD, (2, 2), |c| {
        c.stamps = vec![[None; 9], [Some(3 << 11); 9], [Some(3 << 11 | 7); 9]];
        let one = |stamp, pause, count| {
            let looks = |d: &mut Den| {
                (d.open, d.spent) = (Some(Broken::Stamp(stamp)), Some(Broken::Bare));
                (d.pause, d.count) = (pause, Some(count));
            };
            with(den(10, 6, 0, lizard()), looks)
        };
        c.things = vec![one(1, 20, 2), one(2, 5, 3)];
    });
    w.players[0].immune = 255;
    none(&mut w, 400);
    assert_eq!((w.next_id, w.map.cell(11, 7)), (5, Some(0)));
}
