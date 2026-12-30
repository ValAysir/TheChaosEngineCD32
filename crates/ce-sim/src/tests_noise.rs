//! Every noise is made once, in the step in which it happens.

use super::test_maps::*;
use super::tests_ability::{monster, node, ready, run, B};
use super::tests_level::{contents, put, KEY, OPEN};
use super::tests_monsters::{meeting, until, walker, WIDE};
use super::*;
use ce_data::contents::{Change, Object, Pickup, Thing, When};

const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };

/// Every noise of so many steps, those of one step together.
fn heard(w: &mut World, ticks: u32, input: Input) -> Vec<Vec<Noise>> {
    let step = |_| {
        w.step(&[input]);
        w.noises().to_vec()
    };
    (0..ticks).map(step).filter(|n| !n.is_empty()).collect()
}

fn count(heard: &[Vec<Noise>], noise: Noise) -> usize {
    heard.iter().flatten().filter(|&&n| n == noise).count()
}

#[test]
fn hits_deaths_and_coins() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), Object { health: 2, ..walker(0) });
    let all = heard(&mut w, 60, FIRE);
    assert_eq!((count(&all, Noise::Struck), count(&all, Noise::Large), count(&all, Noise::Small)), (2, 1, 0));
    let all = heard(&mut w, 100, Input { walk: Some(Dir8::E), ..Input::default() });
    assert_eq!(all, [[Noise::Coin]]);
    let mut w = meeting(&[WIDE; 6], (1, 1), (6, 1), Object { kind: 3, health: 1, ..walker(0) });
    let all = heard(&mut w, 60, FIRE);
    assert_eq!((count(&all, Noise::Large), count(&all, Noise::Small)), (0, 1));
}

#[test]
fn monsters_that_fire_and_people_who_are_hit() {
    let turret = Object { kind: 9, shot: 12, shot_speed: 5, shot_range: 8, reload: 40, damage: 2, ..walker(4) };
    let mut w = meeting(&[WIDE; 10], (2, 2), (8, 2), turret);
    until(&mut w, 200, Input::default(), |w| w.players()[0].hurt > 0);
    assert_eq!(w.noises().iter().filter(|&&n| n == Noise::Hurt(0)).count(), 1);
    let all = heard(&mut w, 200, Input::default());
    let shots = count(&all, Noise::Shot(12));
    assert!((2..=6).contains(&shots), "{shots}");
}

#[test]
fn falling_and_the_end() {
    let mut w = meeting(&[WIDE; 6], (1, 1), (14, 1), walker(0));
    w.players[0].lives = 2;
    w.players[0].immune = 0;
    w.noises.clear();
    w.harm(0, 255);
    assert_eq!(w.noises(), [Noise::Down(0)]);
    w.step(&[]);
    assert_eq!(w.noises(), []);
    w.players[0].immune = 0;
    w.harm(0, 255);
    w.step(&[]);
    assert_eq!(w.noises(), [Noise::Over]);
    w.step(&[]);
    assert_eq!(w.noises(), []);
}

#[test]
fn nodes_and_the_way_out() {
    let mut w = ready(Ability::Bomb);
    node(&mut w, 100, 60, 0);
    node(&mut w, 200, 60, 0);
    w.noises.clear();
    w.nodes[0].health = 1;
    w.hit_node(0, None);
    assert_eq!(w.noises(), [Noise::Node]);

    let mut c = contents((40, 40));
    c.objects = vec![Object { x: 96, y: 64, kind: NODE, health: 2, ..Object::default() }];
    c.exits = vec![Exit { level: 'B', entrance: 0 }];
    c.changes = vec![Change { x: 10, y: 6, when: When::Nodes { needed: 1, exit: 0 }, stamp: -2 }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    assert_eq!(w.noises(), []);
    put(&mut w, 0, 2, 6);
    w.players[0].body.facing = Dir8::E;
    let all = heard(&mut w, 80, FIRE);
    assert_eq!([Noise::Node, Noise::Exits].map(|n| count(&all, n)), [1, 1]);

    // A teleporter to somewhere on the same level is not an exit.
    let mut c = contents((40, 40));
    c.objects = vec![Object { x: 96, y: 64, kind: NODE, health: 2, ..Object::default() }];
    c.exits = vec![Exit { level: 'A', entrance: 0 }];
    c.changes = vec![Change { x: 10, y: 6, when: When::Nodes { needed: 1, exit: 0 }, stamp: -2 }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    put(&mut w, 0, 2, 6);
    w.players[0].body.facing = Dir8::E;
    let all = heard(&mut w, 80, FIRE);
    assert_eq!([Noise::Node, Noise::Exits].map(|n| count(&all, n)), [1, 0]);
    w.start_again();
    assert_eq!(w.noises(), []);
}

#[test]
fn a_pickup_tells_which() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: KEY }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    put(&mut w, 0, 8, 8);
    let which = (usize::from(KEY & 0x1FF) - ce_data::FIRST_PICKUP) as u8;
    assert_eq!(heard(&mut w, 20, Input::default()), [[Noise::Pickup(which)]]);
}

#[test]
fn abilities() {
    for ability in Ability::ALL {
        let mut w = ready(ability);
        node(&mut w, 300, 60, 0);
        w.players[0].health = 1;
        w.step(&[B]);
        assert_eq!(w.noises().iter().filter(|&&n| n == Noise::Ability(ability)).count(), 1, "{ability:?}");
        // The map stands still, and has no more to say.
        w.step(&[B]);
        assert!(!w.noises().contains(&Noise::Ability(ability)));
    }
    let mut w = ready(Ability::Dynamite);
    let all = heard(&mut w, 200, B);
    assert_eq!([Noise::Fuse, Noise::Large].map(|n| count(&all, n)), [1, 1]);
    let mut w = ready(Ability::Molotov);
    let all = heard(&mut w, 200, B);
    assert_eq!([Noise::Middle, Noise::Large].map(|n| count(&all, n)), [1, 0]);
    let mut w = ready(Ability::Bomb);
    assert_eq!(count(&heard(&mut w, 100, B), Noise::Large), 1);
    let mut w = ready(Ability::GroundMine);
    w.step(&[B]);
    run(&mut w, 5);
    monster(&mut w, 4, 6, 40);
    assert_eq!(count(&heard(&mut w, 30, Input::default()), Noise::Large), 1);
}

#[test]
fn dens_send_and_break() {
    use super::tests_dens::{den, lizard, with, yard};
    let gate = |sound| with(den(10, 6, 0, lizard()), |d| (d.count, d.sound) = (Some(2), sound));
    let mut w = yard(gate(0));
    let before = w.monsters().len();
    let all = heard(&mut w, 400, Input::default());
    assert_eq!((w.monsters().len() - before, count(&all, Noise::Spawn)), (2, 2));
    let mut w = yard(gate(100));
    assert_eq!(count(&heard(&mut w, 400, Input::default()), Noise::Table(100)), 4);
    // A shot at it is not heard; what it goes up with depends on the thing.
    for (puff, sound, noises) in [(21, 0, vec![Noise::Large]), (5, 0, vec![Noise::Small]), (0, 99, vec![Noise::Table(99)]), (0, 0, vec![])] {
        let mut w = yard(Thing { puff, sound, ..gate(0) });
        w.noises.clear();
        for _ in 0..4 {
            w.hit_target(scenery::Target::Thing(0), 1);
        }
        assert_eq!(w.noises(), []);
        w.hit_target(scenery::Target::Thing(0), 1);
        assert_eq!(w.noises(), noises);
    }
}
