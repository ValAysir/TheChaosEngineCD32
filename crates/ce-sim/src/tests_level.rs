//! Triggers, keys, nodes and exits.

use super::test_maps::*;
use super::*;
use ce_data::contents::{Broken, Change, Contents, Exit, Object, Pickup, Thing, Trigger, When, NODE};

const WALL: u16 = 1 << 11;
const DOORWAY: u16 = 5 << 11;
/// A key as the levels store it: floor of kind 6, tile 0x17C + 8.
const KEY: u16 = 6 << 11 | (0x17C + 8);
const COIN: u16 = 6 << 11 | (0x17C + 15);

const OPEN: [&str; 12] = ["...................."; 12];

fn one_wide(cell: u16) -> [Option<u16>; 9] {
    let mut s = [None; 9];
    s[0] = Some(cell);
    s
}

/// A person arriving at pixel `start`; stamp 1 is one wall cell, stamp 2 one doorway.
fn contents(start: (u16, u16)) -> Contents {
    Contents {
        stamps: vec![[None; 9], one_wide(WALL), one_wide(DOORWAY)],
        starts: vec![start],
        ..Contents::default()
    }
}

fn open(rows: &[&str], contents: Contents) -> World {
    World::open(&level(rows), 'A', contents, 0)
}

fn cell_of(w: &World, i: usize) -> (i32, i32) {
    let (x, y) = w.players()[i].body.centre();
    (x / 16, y / 16)
}

/// Moves player `i` so that its box fills this cell.
fn put(w: &mut World, i: usize, x: i32, y: i32) {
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
        let mut w = World::open(&level(&OPEN), 'A', c, entrance);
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
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }, Pickup { x: 9, y: 9, cell: COIN }];
    c.triggers = vec![trigger(8, 8, 4)];
    c.changes = vec![wall_until(10, 2, 4)];
    let mut w = open(&rows, c);
    // The key keeps the height of the floor it lies on.
    assert_eq!(w.map().cell(8, 8), Some(KEY | 1 << 9));
    put(&mut w, 0, 8, 8);
    w.players[0].body.height = 1;
    w.step(&[]);
    assert_eq!(w.map().cell(8, 8), Some(1 << 9));
    assert_eq!(w.map().cell(10, 2), Some(0));
    put(&mut w, 0, 9, 9);
    w.players[0].body.height = 0;
    w.step(&[]);
    assert_eq!(w.map().cell(9, 9), Some(COIN), "nothing to collect coins for yet");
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
    c.objects = vec![Object { x: 160, y: 100, kind: NODE, health: 1, event: 0 }];
    let mut w = open(&OPEN, c);
    let fresh = w.clone();
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    w.hit_node(0);
    w.players[0].health = 1;
    w.players[0].immune = 0;
    let (x, y) = (w.players[0].body.x, w.players[0].body.y);
    w.monsters.push(Monster::new(w.map(), x, y));
    w.step(&[]);
    assert_eq!(w.deaths(), 1);
    assert_eq!(w.map().cell(8, 8), Some(KEY));
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    assert_eq!(w.nodes(), fresh.nodes());
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!(w.map().cell(10, 2), Some(0), "the trigger works again");
}

fn node(x: u16, y: u16, health: u8, event: u8) -> Object {
    Object { x, y, kind: NODE, health, event }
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
    w.hit_node(0);
    w.hit_node(0);
    w.hit_node(0);
    assert!(door(&w, 6) && !door(&w, 8));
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
        w.hit_node(0);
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
        c.objects = vec![Object { x: 88, y: 80, kind: 11, health: 9, event: 4 }];
        c.changes = vec![wall_until(10, 2, 4)];
    });
    assert_eq!(w.monsters().len(), 1);
    shoot_for(&mut w, 80);
    assert_eq!((w.monsters().len(), w.map().cell(10, 2)), (0, Some(0)));
}

/// A switch in one cell; its stamp is a wall that can be shot.
fn switch(x: u16, y: u16, event: u16, wakes_on: u16) -> Thing {
    let (idle, awake, broken) = (Some(3), None, Broken::Bare);
    Thing { x, y, strength: 3, idle, awake, broken, event, wakes_on, breaks_on: 0 }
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

#[test]
fn sleeping_switch_waits_for_its_event() {
    let mut w = with_switches(vec![switch(6, 6, 4, 9)]);
    shoot_for(&mut w, 100);
    assert_eq!(w.map().cell(10, 2), Some(WALL));
    w.raise(9);
    shoot_for(&mut w, 60);
    assert_eq!(w.map().cell(10, 2), Some(0));
}

#[test]
fn an_event_can_break_a_thing() {
    let mut w = with_switches(vec![Thing { breaks_on: 9, ..switch(6, 6, 4, 0) }]);
    w.raise(9);
    assert_eq!((w.map().cell(6, 6), w.map().cell(10, 2)), (Some(0), Some(0)));
}

/// Every level but the last two can be finished by walking, treading and shooting.
#[test]
#[ignore]
fn every_real_level_can_be_finished() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut stuck = Vec::new();
    for letter in 'A'..='P' {
        let level = data.level(letter).unwrap();
        let mut w = World::open(&level, letter, data.contents(letter).unwrap(), 0);
        // Ways may close behind people, so walking goes on from everywhere they have been.
        let body = w.players()[0].body.clone();
        let (cx, cy) = body.centre();
        let mut been = BTreeSet::from([(cx / 16, cy / 16, body.height)]);
        let mut out = BTreeSet::new();
        loop {
            let before = (w.checksum(), been.len());
            been = w.map().walkable(been);
            for (x, y, _) in been.clone() {
                if let Some(event) = w.scenery.tread(&mut w.map, x, y) {
                    w.raise(event);
                }
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let Some(exit) = w.scenery.exit_at(&w.map, x + dx, y + dy) else {
                        continue;
                    };
                    if exit.level != letter {
                        out.insert((exit.level, exit.entrance));
                    } else if w.scenery.visits[usize::from(exit.entrance)] == 0 {
                        w.scenery.arrive(exit.entrance.into());
                        let mut a = Actor::new(&w.map, w.scenery.start(exit.entrance.into()));
                        w.map.settle(&mut a);
                        let (cx, cy) = a.centre();
                        been.insert((cx / 16, cy / 16, a.height));
                    }
                }
            }
            for i in 0..w.scenery.contents.things.len() {
                let t = w.scenery.contents.things[i];
                let near = been.iter().any(|&(x, y, _)| (x - i32::from(t.x) - 1).abs().max((y - i32::from(t.y) - 1).abs()) <= 7);
                while near && w.scenery.can_break(i) {
                    w.hit_thing(i);
                }
            }
            for i in 0..w.nodes().len() {
                // Close enough to shoot from somewhere walked to.
                let (nx, ny) = w.nodes()[i].centre();
                let near = been.iter().any(|&(x, y, _)| {
                    let (dx, dy) = ((x * 16 + 8 - nx).abs(), (y * 16 + 8 - ny).abs());
                    dx.max(dy) <= 128 && (dx < 12 || dy < 24)
                });
                while near && !w.nodes()[i].active() {
                    w.hit_node(i);
                }
            }
            if before == (w.checksum(), been.len()) {
                break;
            }
        }
        let keys = w.scenery.contents.pickups.iter().filter(|p| [6, 8, 26, 28].contains(&((p.cell & 0x1FF) as usize).wrapping_sub(0x17C)));
        println!(
            "{letter}: {} cells, nodes {}/{}, events {}/{}, keys {}, out {out:?}",
            been.len(), w.active_nodes(), w.nodes().len(), w.scenery.fired_count(),
            w.scenery.contents.triggers.iter().map(|t| t.event).collect::<BTreeSet<_>>().len(), keys.count(),
        );
        if out.iter().all(|&(l, _)| l <= letter) {
            stuck.push(letter);
        }
    }
    // Their gates wait for monsters that dens send out, and for the last boss (stage 4c).
    assert_eq!(stuck, ['O', 'P']);
}
