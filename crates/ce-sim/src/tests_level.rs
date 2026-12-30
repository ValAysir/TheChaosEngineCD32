//! Triggers, keys, nodes and exits.

use super::test_maps::*;
use super::*;
use ce_data::contents::{Broken, Change, Contents, Exit, Object, Pickup, Thing, Trigger, When, NODE};
use ce_data::pickups::{Effect, PickupKind};

const WALL: u16 = 1 << 11;
const DOORWAY: u16 = 5 << 11;
/// A key as the levels store it: floor of kind 6, tile 0x17C + 8.
pub(super) const KEY: u16 = 6 << 11 | (0x17C + 8);
const POWER: u16 = 6 << 11 | (0x17C + 12);

pub(super) const OPEN: [&str; 12] = ["...................."; 12];

fn one_wide(cell: u16) -> [Option<u16>; 9] {
    let mut s = [None; 9];
    s[0] = Some(cell);
    s
}

/// Pickup kinds as in world 1, but one tile each and the rest nothing.
fn kinds() -> Vec<PickupKind> {
    let known = [
        (0, Effect::FullStamina, 50),
        (2, Effect::Token, 100),
        (4, Effect::Bring, 0),
        (8, Effect::Key, 75),
        (9, Effect::Special(ce_data::shop::Ability::Bomb), 0),
        (11, Effect::SpecialPower, 0),
        (12, Effect::WeaponPower, 0),
        (13, Effect::Food(5), 0),
        (15, Effect::Treasure(5), 0),
        (19, Effect::Life, 0),
    ];
    let mut kinds = vec![PickupKind { effect: Effect::None, score: 0 }; 40];
    for (tile, effect, score) in known {
        kinds[tile] = PickupKind { effect, score };
    }
    kinds
}

/// A person arriving at pixel `start`; stamp 1 is one wall cell, stamp 2 one doorway.
pub(super) fn contents(start: (u16, u16)) -> Contents {
    Contents {
        stamps: vec![[None; 9], one_wide(WALL), one_wide(DOORWAY)],
        starts: vec![start],
        kinds: kinds(),
        ..Contents::default()
    }
}

fn open(rows: &[&str], contents: Contents) -> World {
    World::open(&level_for(rows, &contents), 'A', contents, 0)
}

fn cell_of(w: &World, i: usize) -> (i32, i32) {
    let (x, y) = w.players()[i].body.centre();
    (x / 16, y / 16)
}

/// Moves player `i` so that its box fills this cell.
pub(super) fn put(w: &mut World, i: usize, x: i32, y: i32) {
    let (px, py) = at_cell(x, y);
    (w.players[i].body.x, w.players[i].body.y) = (px, py);
}

fn trigger(x: u16, y: u16, event: u16) -> Trigger {
    Trigger { x, y, event, condition: 0 }
}

fn wall_until(x: u16, y: u16, event: u16) -> Change {
    Change { x, y, when: When::Event(event), stamp: 1 }
}

#[test]
fn people_arrive_side_by_side_at_the_start() {
    let mut w = open(&OPEN, contents((160, 90)));
    w.add_player(Control::Partner);
    assert_eq!(w.players()[0].body.centre(), (144, 89));
    assert!(w.players()[1].body.x > w.players()[0].body.x);
}

#[test]
fn trigger_fires_its_event_once() {
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![wall_until(10, 2, 4)];
    let mut w = open(&OPEN, c);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    w.step(&[]);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!(w.map().cell(10, 2), Some(0));
    for _ in 0..60 {
        w.step(&[]);
    }
    // The dust has settled.
    let after = w.checksum();
    w.step(&[]);
    assert_eq!(w.checksum(), after);
}

#[test]
fn event_restores_the_original_scenery() {
    let mut rows = OPEN;
    rows[2] = "..........1.........";
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![wall_until(10, 2, 4), wall_until(12, 2, 5)];
    let mut w = open(&rows, c);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!(w.map().cell(10, 2), Some(1 << 9));
    assert_eq!(w.map().cell(12, 2), Some(WALL), "another event's");
}

#[test]
fn event_with_negative_stamp_draws_it() {
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![Change { x: 10, y: 2, when: When::Event(4), stamp: -1 }];
    let mut w = open(&OPEN, c);
    assert_eq!(w.map().cell(10, 2), Some(0));
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    assert_eq!(w.map().cell(11, 2), Some(0));
}

#[test]
fn entrance_condition_holds_back_a_trigger() {
    // Condition 2: only once somebody has come in by entrance 1.
    let make = |entrance| {
        let mut c = contents((40, 40));
        c.starts.push((80, 80));
        c.triggers = vec![Trigger { condition: 2, ..trigger(8, 8, 4) }];
        c.changes = vec![wall_until(10, 2, 4)];
        let mut w = World::open(&level_for(&OPEN, &c), 'A', c, entrance);
        put(&mut w, 0, 8, 8);
        w.step(&[]);
        w.map().cell(10, 2)
    };
    assert_eq!(make(0), Some(WALL));
    assert_eq!(make(1), Some(0));
}

#[test]
fn key_is_collected_and_fires_its_trigger() {
    let mut rows = OPEN;
    rows[8] = "........1...........";
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }, Pickup { x: 9, y: 9, cell: POWER }];
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![wall_until(10, 2, 4)];
    let mut w = open(&rows, c);
    // The key keeps the height of the floor it lies on.
    assert_eq!(w.map().cell(8, 8), Some(KEY | 1 << 9 | 0x4000));
    put(&mut w, 0, 8, 8);
    w.players[0].body.height = 1;
    w.step(&[]);
    assert_eq!(w.map().cell(8, 8), Some(1 << 9));
    assert_eq!(w.map().cell(10, 2), Some(0));
    put(&mut w, 0, 9, 9);
    w.players[0].body.height = 0;
    w.step(&[]);
    assert_eq!(w.map().cell(9, 9), Some(POWER), "no use for weapon power yet");
}

#[test]
fn both_on_one_key_collect_it_once() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }];
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![wall_until(10, 2, 4)];
    let mut w = open(&OPEN, c);
    w.add_player(Control::Partner);
    put(&mut w, 0, 8, 8);
    put(&mut w, 1, 8, 8);
    w.step(&[]);
    assert_eq!((w.map().cell(8, 8), w.map().cell(10, 2)), (Some(0), Some(0)));
}

#[test]
fn nobody_is_left_inside_changed_scenery() {
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(8, 8, 4)];
    c.stamps[1] = [Some(WALL); 9];
    c.changes = vec![Change { x: 9, y: 4, when: When::Event(4), stamp: -1 }];
    let mut w = open(&OPEN, c);
    w.add_player(Control::Human);
    let (x, y) = at_cell(10, 5);
    w.add_monster(x, y);
    put(&mut w, 0, 8, 8);
    put(&mut w, 1, 10, 5);
    w.players[1].immune = 200;
    w.step(&[]);
    for body in [&w.players()[1].body, &w.monsters()[0].body] {
        let (x, y) = body.centre();
        assert!(!w.map().is_solid(x, y), "{x},{y}");
        assert!(w.map().fits(body).is_some());
    }
}

#[test]
fn raised_floor_lifts_whoever_stands_on_it() {
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(8, 8, 4)];
    c.stamps[1] = [Some(1 << 9); 9];
    c.changes = vec![Change { x: 7, y: 7, when: When::Event(4), stamp: -1 }];
    let mut w = open(&OPEN, c);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!((cell_of(&w, 0), w.players()[0].body.height), ((8, 8), 1));
}

#[test]
fn restart_puts_everything_back() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }];
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![wall_until(10, 2, 4)];
    c.objects = vec![Object { x: 160, y: 100, kind: NODE, health: 1, event: 0, ..Object::default() }];
    let mut w = open(&OPEN, c);
    let fresh = w.clone();
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    w.hit_node(0, None);
    w.start_again();
    assert_eq!(w.map().cell(8, 8), Some(KEY | 0x4000));
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    assert_eq!(w.nodes(), fresh.nodes());
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!(w.map().cell(10, 2), Some(0), "the trigger works again");
}

fn node(x: u16, y: u16, health: u8, event: u8) -> Object {
    Object { x, y, kind: NODE, health, event, ..Object::default() }
}

/// A person at cell (2, 6) facing a node whose foot is at cell (6, 6).
fn at_a_node(extra: impl FnOnce(&mut Contents)) -> World {
    let mut c = contents((40, 40));
    c.objects = vec![node(96, 64, 3, 4)];
    extra(&mut c);
    let mut w = open(&OPEN, c);
    put(&mut w, 0, 2, 6);
    w.players[0].body.facing = Dir8::E;
    w
}

fn shoot_for(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step(&[Input { fire: true, ..Input::default() }]);
    }
}

#[test]
fn node_activates_after_its_strength_in_hits() {
    let mut w = at_a_node(|_| ());
    shoot_for(&mut w, 1 + 10 + 10);
    assert!(!w.nodes()[0].active());
    shoot_for(&mut w, 15);
    assert!(w.nodes()[0].active());
}

#[test]
fn active_node_raises_its_event() {
    let mut w = at_a_node(|c| c.changes = vec![wall_until(10, 2, 4)]);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    shoot_for(&mut w, 60);
    assert_eq!(w.map().cell(10, 2), Some(0));
}

#[test]
fn a_standing_node_blocks_the_way_until_it_is_active() {
    let mut w = at_a_node(|_| ());
    let east = Input { walk: Some(Dir8::E), ..Input::default() };
    for _ in 0..60 {
        w.step(&[east]);
    }
    assert_eq!(cell_of(&w, 0), (5, 6));
    shoot_for(&mut w, 40);
    for _ in 0..60 {
        w.step(&[east]);
    }
    assert!(cell_of(&w, 0).0 > 7);
}

/// A gate at cell (10, 6): a wall that turns into a doorway.
fn gate(needed: u8, exit: u8, y: u16) -> Change {
    Change { x: 10, y, when: When::Nodes { needed, exit }, stamp: -2 }
}

fn exits() -> Vec<Exit> {
    vec![Exit { level: 'B', entrance: 0 }, Exit { level: 'C', entrance: 2 }, Exit { level: 'A', entrance: 1 }]
}

fn walk_east(w: &mut World) {
    for _ in 0..80 {
        w.step(&[Input { walk: Some(Dir8::E), ..Input::default() }]);
    }
}

#[test]
fn exit_opens_at_its_node_count() {
    let mut w = at_a_node(|c| {
        c.exits = exits();
        c.changes = vec![gate(1, 0, 6), gate(2, 1, 8), gate(0, 1, 10)];
    });
    let door = |w: &World, y| w.map().cell(10, y) == Some(DOORWAY);
    assert!(!door(&w, 6) && !door(&w, 8) && door(&w, 10));
    assert_eq!(w.nodes_left(), 1);
    w.hit_node(0, None);
    w.hit_node(0, None);
    w.hit_node(0, None);
    assert!(door(&w, 6) && !door(&w, 8));
    assert!(w.sights().iter().any(|s| s.kind == SightKind::Puff && s.y / 16 == 6));
    assert_eq!(w.nodes_left(), 1, "one more for the other way out");
}

#[test]
fn closed_exit_does_nothing() {
    let mut rows = OPEN;
    rows[8] = "..........#.........";
    let mut w = at_a_node(|c| {
        c.exits = exits();
        c.changes = vec![gate(1, 0, 8)];
    });
    w.map = map(&rows);
    put(&mut w, 0, 8, 8);
    walk_east(&mut w);
    assert_eq!(w.finished(), None);
}

#[test]
fn open_exit_finishes_with_its_own_destination() {
    for (y, exit) in [(8, 0), (10, 1)] {
        let mut w = at_a_node(|c| {
            c.exits = exits();
            c.changes = vec![gate(0, 0, 8), gate(0, 1, 10)];
        });
        put(&mut w, 0, 8, y);
        walk_east(&mut w);
        assert_eq!(w.finished(), Some(exits()[exit]));
        let done = w.checksum();
        walk_east(&mut w);
        assert_eq!(w.checksum(), done, "nothing more happens here");
    }
}

#[test]
fn the_computer_does_not_leave_the_level() {
    let mut w = at_a_node(|c| {
        c.exits = exits();
        c.changes = vec![gate(0, 0, 8)];
    });
    w.add_player(Control::Partner);
    put(&mut w, 1, 8, 8);
    for _ in 0..40 {
        w.step(&[Input::default(), Input { walk: Some(Dir8::E), ..Input::default() }]);
    }
    assert_eq!(w.finished(), None);
}

#[test]
fn teleporter_moves_both_and_keeps_the_level() {
    let mut w = at_a_node(|c| {
        c.exits = exits();
        c.starts.push((272, 40));
        c.changes = vec![gate(1, 2, 8), wall_until(3, 3, 4)];
        c.triggers = vec![Trigger { condition: 2, ..trigger(18, 10, 5) }];
    });
    w.add_player(Control::Partner);
    for _ in 0..3 {
        w.hit_node(0, None);
    }
    put(&mut w, 0, 8, 8);
    put(&mut w, 1, 7, 8);
    let east = Input { walk: Some(Dir8::E), ..Input::default() };
    for _ in 0..40 {
        if cell_of(&w, 0).1 != 8 {
            break;
        }
        w.step(&[east]);
    }
    assert_eq!(w.finished(), None);
    assert_eq!((cell_of(&w, 0).1, cell_of(&w, 1).1), (2, 2));
    assert!(cell_of(&w, 0).0 >= 15 && cell_of(&w, 1).0 >= 15);
    assert!(w.nodes()[0].active());
    assert_eq!(w.map().cell(3, 3), Some(0));
}

#[test]
fn partner_shoots_a_node_it_can_see() {
    let mut w = at_a_node(|_| ());
    w.add_player(Control::Partner);
    put(&mut w, 0, 2, 6);
    put(&mut w, 1, 3, 6);
    for _ in 0..80 {
        let input = partner::think(&w, 1);
        w.step(&[Input::default(), input]);
    }
    assert!(w.nodes()[0].active());
}

#[test]
fn partner_goes_round_a_node() {
    let mut w = at_a_node(|c| c.objects[0].health = 200);
    w.add_player(Control::Partner);
    put(&mut w, 0, 14, 6);
    put(&mut w, 1, 5, 6);
    for _ in 0..200 {
        let input = partner::think(&w, 1);
        w.step(&[Input::default(), input]);
    }
    assert!(cell_of(&w, 1).0 > 7, "{:?}", cell_of(&w, 1));
}

#[test]
fn a_dying_monster_raises_its_event() {
    let mut w = at_a_node(|c| {
        c.objects = vec![Object { x: 88, y: 80, kind: 11, health: 3, event: 4, ..Object::default() }];
        c.changes = vec![wall_until(10, 2, 4)];
    });
    assert_eq!(w.monsters().len(), 1);
    shoot_for(&mut w, 80);
    assert_eq!((w.monsters().len(), w.map().cell(10, 2)), (0, Some(0)));
}

/// A switch in one cell; its stamp is a wall that can be shot.
fn switch(x: u16, y: u16, event: u16, wakes_on: u16) -> Thing {
    let (idle, awake, broken) = (Some(3), None, Broken::Bare);
    Thing { x, y, strength: 3, idle, awake, broken, event, wakes_on, breaks_on: 0, den: None, puff: 0, sound: 0, starts_node: false, clears: false, gone: false, calls: 0, pops: None }
}

fn with_switches(things: Vec<Thing>) -> World {
    at_a_node(|c| {
        c.objects.clear();
        c.stamps.push(one_wide(3 << 11));
        c.things = things;
        c.changes = vec![wall_until(10, 2, 4)];
    })
}

#[test]
fn switch_breaks_when_shot_and_raises_its_event() {
    let mut w = with_switches(vec![switch(6, 6, 4, 0)]);
    assert!(w.map().is_solid(6 * 16, 6 * 16));
    shoot_for(&mut w, 20);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    shoot_for(&mut w, 30);
    assert_eq!((w.map().cell(6, 6), w.map().cell(10, 2)), (Some(0), Some(0)));
}

/// While it sleeps it is what it looks like: here solid rock.
#[test]
fn sleeping_switch_waits_for_its_event() {
    let mut w = with_switches(vec![Thing { idle: Some(1), awake: Some(3), ..switch(6, 6, 4, 9) }]);
    shoot_for(&mut w, 100);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    w.raise(9);
    shoot_for(&mut w, 60);
    assert_eq!(w.map().cell(10, 2), Some(0));
}

/// Two blocks of which one can be had: the first to break makes rock of the other.
#[test]
fn breaking_one_of_two_blocks_makes_rock_of_the_other() {
    let rock = |x, event, wakes_on| Thing { awake: Some(1), ..switch(x, 6, event, wakes_on) };
    let mut w = with_switches(vec![rock(6, 4, 5), rock(9, 5, 4)]);
    shoot_for(&mut w, 60);
    let (map, cells) = (w.map(), [(6, 6), (9, 6), (10, 2)]);
    assert_eq!(cells.map(|(x, y)| map.cell(x, y)), [Some(0), Some(WALL), Some(0)]);
    shoot_for(&mut w, 200);
    assert_eq!(w.map().cell(9, 6), Some(WALL));
}

/// What lies under a node is not to be had before the node is on.
#[test]
fn a_trigger_under_a_node_waits_for_it() {
    let mut w = at_a_node(|c| c.triggers = vec![trigger(6, 6, 7)]);
    let (x, y) = at_cells(4, 6);
    (w.players[0].body.x, w.players[0].body.y) = (x + 8, y);
    let touched = |w: &World| w.scenery.has_happened(7);
    w.step(&[Input { walk: Some(Dir8::E), ..Input::default() }]);
    assert!(cells_under(&w.players()[0].body, (0, 0)).contains(&(6, 6)) && !touched(&w));
    while !w.nodes()[0].active() {
        w.hit_node(0, None);
    }
    w.step(&[]);
    assert!(touched(&w));
}

/// On two levels a way shuts behind people who may not have enough nodes to get out ahead.
#[test]
fn a_way_does_not_shut_before_there_are_enough_nodes() {
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(5, 5, 48)];
    // The last stands where one is reached only afterwards.
    c.objects = vec![node(200, 20, 1, 0), node(240, 20, 1, 0), node(56 * 16, 14 * 16, 1, 0)];
    let row = ".".repeat(70);
    for letter in ['J', 'K'] {
        let rows = vec![row.as_str(); 20];
        let mut w = World::open(&level_for(&rows, &c), letter, c.clone(), 0);
        put(&mut w, 0, 5, 5);
        for n in [2, 0, 1] {
            w.step(&[]);
            assert_eq!(w.scenery.has_happened(48), letter == 'K', "{letter} {n}");
            w.hit_node(n, None);
        }
        w.step(&[]);
        assert!(w.scenery.has_happened(48));
    }
}

/// Something to pick up that would shut the way stays until it may.
#[test]
fn a_key_that_would_shut_the_way_too_soon_is_not_used_up() {
    let mut c = contents((40, 40));
    c.triggers = vec![trigger(5, 5, 48)];
    c.pickups = vec![Pickup { x: 5, y: 5, cell: KEY }];
    c.objects = vec![node(200, 20, 1, 0), node(240, 20, 1, 0)];
    let mut w = World::open(&level_for(&OPEN, &c), 'J', c, 0);
    put(&mut w, 0, 5, 5);
    w.step(&[]);
    assert!(w.scenery.pickup(&w.map, 5, 5).is_some() && !w.scenery.has_happened(48));
    w.hit_node(0, None);
    w.hit_node(1, None);
    w.step(&[]);
    assert!(w.scenery.pickup(&w.map, 5, 5).is_none() && w.scenery.has_happened(48));
}

/// In the same way stairs stay for as long as the only node behind them is off.
#[test]
fn stairs_stay_while_a_node_behind_them_is_off() {
    let mut c = contents((40, 40));
    c.objects = vec![node(90 * 16, 40 * 16, 1, 0)];
    c.changes = vec![Change { x: 68, y: 34, when: When::Event(30), stamp: -1 }];
    let row = ".".repeat(100);
    for (letter, on) in [('G', false), ('G', true), ('F', false)] {
        let mut w = World::open(&level(&vec![row.as_str(); 50]), letter, c.clone(), 0);
        if on {
            w.hit_node(0, None);
        }
        w.raise(30);
        let stays = letter == 'G' && !on;
        assert_eq!(w.map().cell(68, 34), Some(if stays { 0 } else { WALL }));
    }
}

/// Beside an island in the void, one arrives on the island.
#[test]
fn one_arrives_at_the_height_of_the_place() {
    let mut rows = OPEN;
    (rows[5], rows[6]) = ("........1111........", "........1111........");
    let w = World::open(&level(&rows), 'A', contents((9 * 16 + 4, 6 * 16)), 0);
    assert_eq!(w.players()[0].body.height, 1);
    assert_eq!(w.map().fits(&w.players()[0].body), Some(1));
}

/// Where nobody can ever get to, it can be shot from above.
#[test]
fn a_node_in_a_pit_is_shot_from_the_edge() {
    let mut c = contents((40, 40));
    c.objects = vec![node(128, 64, 3, 4)];
    let mut w = open(&["111111......1111111111"; 12], c);
    w.players[0].body = Actor { facing: Dir8::E, ..Actor::player(&w.map, at_cell(2, 6)) };
    shoot_for(&mut w, 200);
    assert!(w.nodes()[0].active());
}

/// The same goes for a monster whose death changes the level.
#[test]
fn a_monster_that_matters_is_not_shot_from_higher_up() {
    for (event, dies) in [(4, false), (0, true)] {
        let mut c = contents((40, 40));
        c.objects = vec![Object { x: 128, y: 80, kind: 11, health: 1, event, ..Object::default() }];
        let mut w = open(&["111111......1111111111"; 12], c);
        w.players[0].body = Actor { facing: Dir8::E, ..Actor::player(&w.map, at_cell(2, 6)) };
        shoot_for(&mut w, 60);
        assert_eq!(w.monsters().is_empty(), dies);
    }
}

/// Targets that come up and go down can only be hit while they are up, and not under anybody.
#[test]
fn targets_pop_up_until_one_is_hit() {
    let target = Thing { idle: None, awake: Some(3), pops: Some((20, 30)), strength: 4, ..switch(6, 6, 4, 9) };
    let mut w = with_switches(vec![target]);
    let up = |w: &World| w.map().is_solid(6 * 16, 6 * 16);
    for _ in 0..60 {
        w.step(&[]);
        assert!(!up(&w));
    }
    w.raise(9);
    let seen: Vec<bool> = (0..100).map(|_| { w.step(&[]); up(&w) }).collect();
    assert_eq!(seen.iter().filter(|&&u| u).count(), 40);
    // Whoever stands there keeps it down.
    let away = w.players[0].body.clone();
    w.players[0].body = Actor::player(&w.map, at_cells(6, 6));
    while up(&w) {
        w.step(&[]);
    }
    w.players[0].body = Actor::player(&w.map, at_cells(6, 6));
    for _ in 0..120 {
        w.step(&[]);
        assert!(!up(&w));
    }
    w.players[0].body = away;
    // A strong shot counts for more than one.
    while !up(&w) {
        w.step(&[]);
    }
    let hit = w.scenery.target(&w.map, 6 * 16 + 4, 6 * 16 + 4, 0).unwrap();
    w.hit_target(hit, 3);
    assert!(up(&w));
    w.hit_target(hit, 3);
    assert_eq!((up(&w), w.map().cell(10, 2)), (false, Some(0)));
}

/// A mine picked up is ready where it lay.
#[test]
fn a_found_mine_stays_in_its_place() {
    let mut c = contents((40, 40));
    c.kinds[9] = PickupKind { effect: Effect::Special(ce_data::shop::Ability::GroundMine), score: 0 };
    c.pickups = vec![Pickup { x: 5, y: 5, cell: 6 << 11 | (0x17C + 9) }];
    let mut w = open(&OPEN, c);
    put(&mut w, 0, 5, 5);
    w.players[0].body.x -= 6;
    w.step(&[]);
    let mines: Vec<_> = w.gadgets().iter().map(|g| (g.kind, g.x, g.y)).collect();
    assert_eq!(mines, [(GadgetKind::Mine, 88, 88)]);
}

/// A trigger under a stamp does nothing until the stamp comes off.
#[test]
fn a_covered_trigger_waits_to_be_uncovered() {
    let mut c = contents((40, 40));
    c.stamps.push(one_wide(0));
    c.triggers = vec![trigger(5, 5, 7)];
    c.changes = vec![Change { x: 5, y: 5, when: When::Event(3), stamp: 3 }];
    let mut w = open(&OPEN, c);
    put(&mut w, 0, 5, 5);
    w.step(&[]);
    assert!(!w.scenery.has_happened(7));
    w.raise(3);
    w.step(&[]);
    assert!(w.scenery.has_happened(7));
}

/// Some blocks vanish by an event; if another event comes first they stay for good.
#[test]
fn a_cover_comes_off_when_it_wakes_unless_it_broke_before() {
    let cover = Thing { clears: true, gone: true, calls: 4, breaks_on: 8, broken: Broken::AsItWas, idle: Some(1), ..switch(6, 6, 0, 9) };
    for order in [[9, 8], [8, 9]] {
        let mut w = with_switches(vec![cover]);
        assert_eq!(w.map().cell(6, 6), Some(WALL));
        let _ = order.map(|event| w.raise(event));
        let off = order[0] == 9;
        assert_eq!(w.map().cell(6, 6), Some(if off { 0 } else { WALL }));
        assert_eq!(w.scenery.has_happened(4), off, "what it sets off as it wakes");
    }
    // Awake from the start, it is only seen once it breaks.
    let mut w = with_switches(vec![Thing { wakes_on: 0, gone: false, broken: Broken::Stamp(1), ..cover }]);
    assert_eq!(w.map().cell(6, 6), Some(0));
    w.raise(8);
    assert_eq!(w.map().cell(6, 6), Some(WALL));
}

/// As in the original, a shot counts against what was drawn last where it hits.
#[test]
fn of_two_things_in_one_place_the_one_on_top_breaks_first() {
    let under = Thing { strength: 40, ..switch(6, 6, 4, 9) };
    let over = Thing { idle: Some(4), broken: Broken::AsItWas, strength: 1, ..switch(5, 6, 9, 0) };
    let mut w = at_a_node(|c| {
        c.objects.clear();
        let mut second = [None; 9];
        second[1] = Some(3 << 11);
        c.stamps.extend([one_wide(3 << 11), second]);
        c.things = vec![under, over];
        c.changes = vec![wall_until(10, 2, 4)];
    });
    shoot_for(&mut w, 40);
    assert!(w.scenery.has_happened(9) && !w.scenery.has_happened(4));
    // That wakes the one below, which is now on top.
    shoot_for(&mut w, 600);
    assert!(w.scenery.has_happened(4));
}

/// A node on lower ground is for those who go down to it, or drop something on it.
#[test]
fn shots_pass_over_a_node_on_lower_ground() {
    let up_here = || {
        let mut c = contents((40, 40));
        c.objects = vec![node(128, 64, 3, 4)];
        // People can arrive down there.
        c.starts.push((160, 100));
        let mut w = open(&["111111......1111111111"; 12], c);
        put(&mut w, 0, 2, 6);
        w.players[0].body = Actor { facing: Dir8::E, ..Actor::player(&w.map, (w.players[0].body.x, w.players[0].body.y)) };
        assert_eq!(w.players[0].body.height, 1);
        w
    };
    let mut w = up_here();
    shoot_for(&mut w, 200);
    assert_eq!((w.nodes()[0].active(), w.nodes()[0].health), (false, 3));
    let (x, y) = at_cells(6, 6);
    w.players[0].body = Actor { facing: Dir8::E, ..Actor::player(&w.map, (x, y)) };
    shoot_for(&mut w, 200);
    assert!(w.nodes()[0].active(), "from its own ground");
    let mut w = up_here();
    w.invoke(ce_data::shop::Ability::Bomb, 0, true);
    for _ in 0..200 {
        w.step(&[]);
    }
    assert!(w.nodes()[0].health < 3, "something dropped on it");
}

#[test]
fn an_event_can_break_a_thing() {
    let mut w = with_switches(vec![Thing { breaks_on: 9, ..switch(6, 6, 4, 0) }]);
    w.raise(9);
    assert_eq!((w.map().cell(6, 6), w.map().cell(10, 2)), (Some(0), Some(0)));
}

#[test]
fn shots_pass_over_lower_ground_and_stop_at_higher() {
    let hits = |rows: &[&str], height| {
        let mut w = open(rows, Contents { objects: vec![node(96, 64, 1, 0)], ..contents((40, 40)) });
        put(&mut w, 0, 2, 6);
        w.players[0].body.height = height;
        w.players[0].body.facing = Dir8::E;
        shoot_for(&mut w, 40);
        w.nodes()[0].active()
    };
    let mut rows = OPEN;
    rows[6] = "...##...............";
    assert!(!hits(&rows, 0), "a wall as high as the shooter");
    rows[6] = "111##1111...........";
    assert!(hits(&rows, 1), "slime below");
    rows[6] = "...11...............";
    assert!(!hits(&rows, 0), "a ledge above");
}

/// A teleporter whose own stamp is empty: the doorway is part of the map, or an event draws it.
#[test]
fn doorway_drawn_by_something_else_works() {
    let run = |drawn_by_event: bool| {
        let mut w = at_a_node(|c| {
            c.exits = exits();
            c.changes = vec![Change { stamp: 0, ..gate(0, 1, 8) }];
            let door = Change { x: 10, y: 8, when: When::Event(4), stamp: -2 };
            if drawn_by_event {
                c.changes.push(door);
            } else {
                c.pickups = vec![Pickup { x: 10, y: 8, cell: DOORWAY }];
            }
        });
        w.raise(4);
        put(&mut w, 0, 8, 8);
        walk_east(&mut w);
        w.finished()
    };
    assert_eq!(run(true), Some(exits()[1]));
    assert_eq!(run(false), Some(exits()[1]));
}

#[test]
fn doorway_belongs_to_the_exit_at_its_corner() {
    // Two exits' blocks overlap; the two-cell doorway starts at the second one's corner.
    let mut w = at_a_node(|c| {
        c.exits = exits();
        c.changes = vec![Change { stamp: 0, ..gate(0, 0, 7) }, Change { stamp: 0, ..gate(0, 1, 8) }];
        c.pickups = [(10, 8), (10, 9)].map(|(x, y)| Pickup { x, y, cell: DOORWAY }).to_vec();
    });
    put(&mut w, 0, 8, 9);
    walk_east(&mut w);
    assert_eq!(w.finished(), Some(exits()[1]));
}

#[test]
fn a_closing_way_does_not_part_two_people() {
    let mut rows = OPEN;
    for row in rows.iter_mut().take(5) {
        *row = "............#.......";
    }
    for row in rows.iter_mut().skip(8) {
        *row = "............#.......";
    }
    let mut c = contents((40, 40));
    c.stamps[1] = [None, Some(WALL), None, None, Some(WALL), None, None, Some(WALL), None];
    c.triggers = vec![trigger(15, 6, 4)];
    c.changes = vec![Change { x: 11, y: 5, when: When::Event(4), stamp: -1 }];
    let mut w = open(&rows, c);
    w.add_player(Control::Human);
    put(&mut w, 0, 5, 6);
    put(&mut w, 1, 15, 6);
    w.step(&[]);
    assert_eq!(w.map().cell(12, 6), Some(WALL));
    assert!(cell_of(&w, 0).0 > 12, "{:?}", cell_of(&w, 0));
    assert_eq!(cell_of(&w, 1), (15, 6));
}

#[test]
fn the_computer_takes_keys_but_leaves_hidden_triggers() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }];
    c.triggers = vec![trigger(8, 8, 4), trigger(12, 8, 5)];
    c.changes = vec![wall_until(10, 2, 4), wall_until(12, 2, 5)];
    let mut w = open(&OPEN, c);
    w.add_player(Control::Partner);
    put(&mut w, 1, 12, 8);
    w.step(&[]);
    assert_eq!(w.map().cell(12, 2), Some(WALL));
    put(&mut w, 1, 8, 8);
    w.step(&[]);
    assert_eq!((w.map().cell(8, 8), w.map().cell(10, 2)), (Some(0), Some(0)));
}

#[test]
fn level_can_be_started_again_by_hand() {
    let mut w = at_a_node(|c| c.changes = vec![wall_until(10, 2, 4)]);
    w.add_player(Control::Partner);
    let fresh = w.clone();
    shoot_for(&mut w, 60);
    w.start_again();
    assert_eq!(w.nodes(), fresh.nodes());
    assert_eq!(w.map().cell(10, 2), Some(WALL));
}

#[test]
fn partner_does_not_snag_on_a_node() {
    let mut w = at_a_node(|c| c.objects[0].health = 255);
    w.add_player(Control::Partner);
    put(&mut w, 0, 6, 11);
    put(&mut w, 1, 6, 3);
    w.players[1].body.x -= 15; // one pixel in line with the node
    w.players[1].body.walking_ticks = 1;
    for _ in 0..150 {
        let walk = path::next_step(w.map(), w.nodes(), &w.players()[1].body, &w.players()[0].body);
        w.step(&[Input::default(), Input { walk, ..Input::default() }]);
    }
    assert!(cell_of(&w, 1).1 >= 7, "{:?}", cell_of(&w, 1));
}

#[test]
fn checksum_sees_a_taken_key_and_the_way_out() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }];
    let mut w = open(&OPEN, c);
    put(&mut w, 0, 8, 8);
    let mut other = w.clone();
    other.map.set(8, 8, 0);
    assert_ne!(w.checksum(), other.checksum());
    let (mut b, mut c) = (w.clone(), w);
    (b.finished, c.finished) = (Some(exits()[0]), Some(exits()[1]));
    assert_ne!(b.checksum(), c.checksum());
}

#[test]
fn a_barrier_with_strength_can_be_shot_away() {
    let mut w = at_a_node(|c| {
        c.objects.clear();
        c.changes = vec![Change { x: 6, y: 6, when: When::Shots(3), stamp: 2 }];
    });
    assert_eq!(w.map().cell(6, 6), Some(DOORWAY));
    shoot_for(&mut w, 20);
    assert_eq!(w.map().cell(6, 6), Some(DOORWAY));
    shoot_for(&mut w, 11);
    assert_eq!(w.map().cell(6, 6), Some(0));
    assert!(w.sights().iter().any(|s| s.kind == SightKind::Puff));
}
