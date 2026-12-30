//! The fourteen special abilities.

use super::test_maps::*;
use super::tests_growth::kit;
use super::tests_level::{contents, put};
use super::*;
use crate::ability::GadgetKind;
use ce_data::contents::{Change, Exit, Object, Pickup, When};

pub(super) const B: Input = Input { walk: None, aim: None, fire: false, lock: false, special: true, switch: false, back: false, pad: None };
const X: Input = Input { special: false, switch: true, ..B };
const NOTHING: Input = Input { special: false, ..B };
const ROOM: [&str; 14] = ["....................."; 14];

/// Two characters, the first with this ability and one use of it, facing east at cell (4, 6).
pub(super) fn ready(ability: Ability) -> World {
    ready_with(ability, contents((40, 40)))
}

fn ready_with(ability: Ability, contents: Contents) -> World {
    let mut w = World::open(&level_for(&ROOM, &contents), 'A', contents, 0);
    w.add_player(Control::Partner);
    for i in 0..2 {
        w.set_kit(i, kit(&[ability]));
        w.players[i].owned = 1;
        w.players[i].body.facing = Dir8::E;
        put(&mut w, i, 4, 6 + 4 * i as i32);
    }
    w.players[0].special = 1;
    w.step(&[]);
    w
}

pub(super) fn monster(w: &mut World, x: i32, y: i32, health: u16) -> usize {
    let at = at_cell(x, y);
    w.add_monster(at.0, at.1);
    let m = w.monsters.last_mut().unwrap();
    (m.health, m.speed) = (health, 0);
    w.monsters.len() - 1
}

pub(super) fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step(&[]);
    }
}

pub(super) fn node(w: &mut World, x: i32, y: i32, event: u16) {
    let object = Object { x: x as u16, y: y as u16, kind: NODE, health: 9, points: 50, event: event as u8, ..Object::default() };
    w.nodes.push(Node::new(&w.map, &object));
}

#[test]
fn takes_one_special_power() {
    let mut w = ready(Ability::Shield);
    w.players[0].special = 3;
    for _ in 0..10 {
        w.step(&[B]);
    }
    assert_eq!(w.players[0].special, 2, "holding it does not use another");
    w.step(&[]);
    w.step(&[B]);
    assert_eq!(w.players[0].special, 1);
}

#[test]
fn nothing_without_power_or_ability() {
    let mut w = ready(Ability::Dynamite);
    w.players[0].special = 0;
    w.step(&[B]);
    assert!(w.gadgets.is_empty());
    w.players[0].special = 1;
    w.kits[0].abilities.clear();
    w.step(&[]);
    w.step(&[B]);
    assert_eq!((w.players[0].special, w.gadgets.len()), (1, 0));
}

#[test]
fn switching_goes_round_what_is_owned() {
    let mut w = ready(Ability::Bomb);
    w.set_kit(0, kit(&[Ability::Bomb, Ability::Map, Ability::Shield, Ability::Molotov]));
    w.players[0].owned = 0b1101;
    // Nobody to borrow from.
    w.players[1].control = Control::Human;
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(w.ability(0).unwrap());
        w.step(&[X]);
        w.step(&[X]);
        w.step(&[]);
    }
    assert_eq!(seen, [Ability::Bomb, Ability::Shield, Ability::Molotov, Ability::Bomb]);
}

#[test]
fn bomb_flies_then_bursts_in_eight_directions() {
    let mut w = ready(Ability::Bomb);
    monster(&mut w, 8, 6, 30);
    monster(&mut w, 18, 1, 30);
    w.step(&[B]);
    assert_eq!(w.gadgets[0].kind, GadgetKind::Bomb);
    let mut most = 0;
    for _ in 0..60 {
        w.step(&[]);
        most = most.max(w.bullets.len());
    }
    assert!(most >= 6, "{most}");
    assert_eq!((w.monsters.len(), w.gadgets.len()), (1, 0), "only the near one is dead");
}

/// The blast takes in all who stand near, and the stars go through everyone in their way.
#[test]
fn a_bomb_hurts_all_around_and_its_stars_go_through() {
    let mut w = ready(Ability::Bomb);
    // Not straight ahead of any star, then two behind each other.
    for (x, y) in [(9, 4), (4, 9)] {
        monster(&mut w, x, y, 1);
    }
    w.step(&[]);
    let at = (112, 100);
    w.put(GadgetKind::Bomb, 0, at);
    let near: Vec<_> = [(34, 14), (-34, 14), (14, -36), (90, 0), (120, 0), (90, 40)]
        .iter()
        .map(|&(dx, dy)| {
            let i = monster(&mut w, 0, 0, 200);
            let m = &mut w.monsters[i];
            (m.body.x, m.body.y, m.speed) = (at.0 + dx - 16, at.1 + dy - 23, 0);
            m.id
        })
        .collect();
    w.step(&[]);
    let left = |w: &World, n: usize| w.monsters.iter().find(|m| m.id == near[n]).unwrap().health;
    for n in 0..3 {
        assert!(left(&w, n) <= 200 - u16::from(tuning::BOMB_DAMAGE), "{n}");
    }
    assert!(w.shake() > 0 && w.bullets.len() == 8);
    run(&mut w, 40);
    assert_eq!([3, 4, 5].map(|n| 200 - left(&w, n)), [20, 20, 0]);
}

#[test]
fn shot_burst_goes_eight_ways_and_is_strong() {
    let mut w = ready(Ability::ShotBurst);
    w.set_weapon(0, grown());
    for (x, y) in [(9, 6), (4, 2), (7, 9)] {
        monster(&mut w, x, y, 20);
    }
    w.step(&[B]);
    run(&mut w, 40);
    assert_eq!(w.monsters.len(), 0);
}

/// A weapon that starts with one weak shot and ends with four strong ones.
fn grown() -> Vec<weapon::Volley> {
    vec![weapon::PLAIN, weapon::Volley { shots: 4, damage: 11, ..weapon::PLAIN }]
}

#[test]
fn bursts_are_as_strong_as_the_weapon_can_ever_be() {
    // Found on the floor or used with the button, by somebody whose weapon is still at its weakest.
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 10, y: 6, cell: 6 << 11 | (0x17C + 9) }];
    c.kinds[9].effect = Effect::Special(Ability::ShotBurst);
    let mut found = ready_with(Ability::Map, c);
    found.set_weapon(0, grown());
    put(&mut found, 0, 10, 6);
    found.step(&[]);
    let mut own = ready(Ability::ShotBurst);
    own.set_weapon(0, grown());
    own.step(&[B]);
    let mut above = ready(Ability::AirBurst);
    above.set_weapon(0, grown());
    above.step(&[B]);
    while above.bullets.is_empty() {
        above.step(&[]);
    }
    for (w, over) in [(found, false), (own, false), (above, true)] {
        assert!(w.players[0].power == 0 && w.bullets.len() == 32, "{}", w.bullets.len());
        assert!(w.bullets.iter().all(|b| b.damage == 11 && b.over == over));
        for dir in Dir8::ALL {
            assert_eq!(w.bullets.iter().filter(|b| b.dir == dir).count(), 4, "{dir:?}");
        }
    }
}

#[test]
fn the_map_holds_everything_up_until_a_button_is_pressed() {
    let mut w = ready(Ability::Map);
    let m = monster(&mut w, 14, 6, 9);
    w.monsters[m].speed = 4;
    w.step(&[B]);
    assert!(w.map_open() && w.players[0].special == 0);
    let before = w.monsters[m].body.clone();
    for _ in 0..50 {
        w.step(&[B]);
    }
    w.step(&[NOTHING]);
    assert!(w.map_open() && w.monsters[m].body == before);
    w.step(&[Input { fire: true, ..NOTHING }]);
    assert!(!w.map_open());
    run(&mut w, 30);
    assert!(w.monsters[m].body != before);
}

#[test]
fn destroy_nodes_starts_the_nearest_and_raises_its_event_once() {
    let mut c = contents((40, 40));
    c.changes = vec![Change { x: 15, y: 1, when: When::Event(5), stamp: -1 }];
    let mut w = ready_with(Ability::DestroyNodes, c);
    node(&mut w, 200, 80, 5);
    node(&mut w, 300, 160, 6);
    w.players[0].special = 2;
    w.step(&[B]);
    assert_eq!(w.players[0].special, 1);
    run(&mut w, 80);
    assert_eq!((w.nodes[0].active(), w.nodes[1].active(), w.players[0].score), (true, false, 50));
    assert!(w.scenery.has_happened(5) && w.map().is_solid(15 * 16, 16));
    run(&mut w, 20);
    w.step(&[B]);
    run(&mut w, 80);
    assert!(w.nodes[1].active());
}

#[test]
fn it_is_not_wasted_when_it_could_do_nothing() {
    for ability in [Ability::DestroyNodes, Ability::FirstAid] {
        let mut w = ready(ability);
        w.step(&[B]);
        assert_eq!(w.players[0].special, 1, "{ability:?}");
    }
}

#[test]
fn a_node_shot_meanwhile_does_not_count_twice() {
    let mut w = ready(Ability::DestroyNodes);
    node(&mut w, 200, 80, 5);
    w.step(&[B]);
    w.nodes[0].health = 1;
    w.hit_node(0, Some(1));
    run(&mut w, 100);
    assert_eq!((w.players[0].score, w.players[1].score, w.gadgets.len()), (0, 50, 0));
}

#[test]
fn repelled_monsters_go_away() {
    let mut w = ready(Ability::RepelMonsters);
    let m = monster(&mut w, 8, 6, 9);
    (w.monsters[m].speed, w.monsters[m].awake) = (2, true);
    w.step(&[B]);
    run(&mut w, 60);
    assert!(w.monsters[m].body.x > at_cell(10, 6).0, "{}", w.monsters[m].body.x);
    run(&mut w, u32::from(tuning::REPEL) + 100);
    assert!(w.monsters[m].body.x < at_cell(10, 6).0, "it comes back");
}

#[test]
fn first_aid_gives_both_a_third() {
    let mut w = ready(Ability::FirstAid);
    for p in &mut w.players {
        (p.most, p.health) = (30, 5);
    }
    w.players[1].health = 25;
    w.step(&[B]);
    assert_eq!((w.players[0].health, w.players[1].health), (15, 30));
}

#[test]
fn frozen_monsters_neither_move_nor_hurt() {
    let mut w = ready(Ability::FreezeMonsters);
    let near = monster(&mut w, 8, 6, 9);
    w.monsters[near].speed = 4;
    let touching = monster(&mut w, 4, 6, 9);
    w.players[0].immune = 0;
    w.step(&[B]);
    let (before, health) = (w.monsters[near].body.clone(), w.players[0].health);
    run(&mut w, u32::from(tuning::FREEZE) - 10);
    assert_eq!((&w.monsters[near].body, w.players[0].health), (&before, health));
    w.monsters.remove(touching);
    run(&mut w, 60);
    assert!(w.monsters[near].body != before);
}

#[test]
fn frozen_monsters_can_be_killed_and_dens_wait() {
    let mut w = ready(Ability::FreezeMonsters);
    monster(&mut w, 7, 6, 2);
    w.step(&[B]);
    for _ in 0..40 {
        w.step(&[Input { fire: true, ..NOTHING }]);
    }
    assert!(w.monsters.is_empty() && w.frozen());
}

#[test]
fn shield_keeps_both_from_harm() {
    let mut w = ready(Ability::Shield);
    w.step(&[B]);
    let health = [w.players[0].health, w.players[1].health];
    for i in 0..2 {
        w.players[i].immune = 0;
        w.harm(i, 5);
    }
    assert_eq!([w.players[0].health, w.players[1].health], health);
    run(&mut w, tuning::SHIELD.into());
    w.players[0].immune = 0;
    w.harm(0, 5);
    assert_eq!(w.players[0].health, health[0] - 5);
}

#[test]
fn party_power_makes_everyone_quick_and_strong_for_a_while() {
    let mut w = ready(Ability::PartyPower);
    let strong = ce_data::weapons::Volley { damage: 9, ..weapon::PLAIN };
    w.set_weapon(0, vec![weapon::PLAIN, strong]);
    w.step(&[B]);
    let from = w.players[0].body.x;
    for _ in 0..20 {
        w.step(&[Input { walk: Some(Dir8::E), fire: true, ..NOTHING }]);
    }
    assert!(w.players[0].body.x - from > 45);
    assert!(w.bullets.iter().all(|b| b.damage == 9) && !w.bullets.is_empty());
    assert_eq!(w.players[0].power, 0);
    run(&mut w, tuning::PARTY_POWER.into());
    assert_eq!((w.speed(0), w.wisdom(0)), (7, w.players[0].wisdom));
}

#[test]
fn air_burst_reaches_over_walls() {
    let mut rows = ROOM;
    rows[5] = "#####################";
    let mut w = World::open(&level(&rows), 'A', contents((40, 140)), 0);
    w.set_kit(0, kit(&[Ability::AirBurst]));
    (w.players[0].owned, w.players[0].special) = (1, 1);
    put(&mut w, 0, 8, 8);
    w.set_weapon(0, grown());
    monster(&mut w, 8, 3, 20);
    w.step(&[]);
    w.step(&[B]);
    run(&mut w, 80);
    assert!(w.monsters.is_empty());
}

#[test]
fn monsters_go_for_the_decoy() {
    let mut w = ready(Ability::DistractMonsters);
    w.step(&[B]);
    put(&mut w, 0, 16, 1);
    put(&mut w, 1, 18, 1);
    let m = monster(&mut w, 11, 10, 9);
    (w.monsters[m].speed, w.monsters[m].awake) = (2, true);
    run(&mut w, 80);
    assert!(w.monsters[m].body.x < at_cell(8, 0).0);
    run(&mut w, u32::from(tuning::DECOY) + 60);
    assert!(w.gadgets.is_empty() && w.monsters[m].body.x > at_cell(8, 0).0);
}

#[test]
fn molotov_leaves_fire_that_hurts_only_monsters() {
    let mut w = ready(Ability::Molotov);
    w.step(&[B]);
    run(&mut w, 40);
    let flames = w.gadgets.iter().filter(|g| g.kind == GadgetKind::Flame).count();
    assert!(flames >= 6, "{flames}");
    let (x, y) = (w.gadgets[0].x, w.gadgets[0].y);
    w.add_monster(x - 16, y - 23);
    (w.monsters[0].health, w.monsters[0].speed) = (30, 0);
    put(&mut w, 0, x / 16, y / 16);
    let health = w.players[0].health;
    w.players[0].immune = 255;
    run(&mut w, 100);
    assert_eq!((w.monsters.len(), w.players[0].health), (0, health));
    run(&mut w, 200);
    assert!(w.gadgets.is_empty());
}

#[test]
fn a_mine_waits_for_a_monster() {
    let mut w = ready(Ability::GroundMine);
    w.step(&[B]);
    let (x, y) = (w.gadgets[0].x, w.gadgets[0].y);
    run(&mut w, 600);
    assert_eq!(w.gadgets.len(), 1, "it does not mind people");
    put(&mut w, 0, 16, 1);
    w.add_monster(x - 16, y - 23);
    (w.monsters[0].health, w.monsters[0].speed) = (60, 0);
    run(&mut w, 3);
    assert_eq!((w.monsters.len(), w.gadgets.len()), (0, 0));
}

#[test]
fn dynamite_clears_the_screen_and_every_event_happens_once() {
    let mut c = contents((40, 40));
    c.changes = vec![Change { x: 15, y: 1, when: When::Event(5), stamp: -1 }];
    let mut w = ready_with(Ability::Dynamite, c);
    for (x, y) in [(8, 6), (12, 2), (2, 11)] {
        let m = monster(&mut w, x, y, 100);
        (w.monsters[m].event, w.monsters[m].points) = (5, 10);
    }
    let steam = monster(&mut w, 10, 10, 1);
    w.monsters[steam].kind = 28;
    w.step(&[B]);
    run(&mut w, 120);
    assert_eq!((w.monsters.len(), w.players[0].score), (1, 30));
    assert!(w.scenery.has_happened(5));
}

#[test]
fn dynamite_does_not_kill_the_baron() {
    let mut w = ready(Ability::Dynamite);
    let m = monster(&mut w, 8, 6, 10);
    w.monsters[m].kind = BARON;
    w.step(&[B]);
    run(&mut w, 120);
    assert!(!w.won());
}

#[test]
fn thrown_things_stay_out_of_walls() {
    let mut rows = ROOM;
    rows[6] = "......###............";
    for ability in [Ability::Bomb, Ability::Molotov, Ability::Dynamite] {
        let mut w = World::open(&level(&rows), 'A', contents((40, 40)), 0);
        w.set_kit(0, kit(&[ability]));
        (w.players[0].owned, w.players[0].special) = (1, 1);
        w.players[0].body.facing = Dir8::E;
        put(&mut w, 0, 4, 6);
        w.step(&[]);
        w.step(&[B]);
        run(&mut w, 25);
        assert!(w.gadgets.iter().all(|g| !w.map().is_solid(g.x, g.y)), "{ability:?}");
    }
}

#[test]
fn abilities_on_the_floor_work_at_once() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 10, y: 6, cell: 6 << 11 | (0x17C + 9) }];
    let mut w = ready_with(Ability::Map, c);
    put(&mut w, 1, 10, 6);
    run(&mut w, 2);
    assert!(w.bullets.is_empty(), "the computer leaves it");
    put(&mut w, 1, 4, 10);
    put(&mut w, 0, 10, 6);
    run(&mut w, 2);
    assert_eq!((w.bullets.len(), w.players[0].special, w.map().cell(10, 6)), (8, 1, Some(0)));
}

#[test]
fn partner_uses_one_when_told() {
    let mut w = ready(Ability::FreezeMonsters);
    w.players[1].special = 1;
    let mut own = partner::think(&w, 1);
    assert!(!own.special, "not by itself");
    own.special = true;
    w.step(&[NOTHING, own]);
    assert_eq!((w.players[1].special, w.players[0].special, w.frozen()), (0, 1, true));
}

#[test]
fn partner_uses_one_himself_only_in_trouble() {
    let mut w = ready(Ability::FreezeMonsters);
    w.players[1].special = 1;
    for x in [6, 7, 8] {
        let m = monster(&mut w, x, 10, 30);
        w.monsters[m].awake = true;
    }
    assert!(!partner::think(&w, 1).special);
    w.players[1].health = 2;
    assert!(partner::think(&w, 1).special);
    w.monsters.clear();
    assert!(!partner::think(&w, 1).special);
}

#[test]
fn an_ability_as_the_level_ends_is_not_spent() {
    let mut c = contents((40, 40));
    c.exits = vec![Exit { level: 'B', entrance: 0 }];
    c.changes = vec![Change { x: 10, y: 6, when: When::Nodes { needed: 0, exit: 0 }, stamp: -2 }];
    let mut w = ready_with(Ability::Dynamite, c);
    let go = Input { walk: Some(Dir8::E), ..NOTHING };
    while w.finished().is_none() {
        let before = w.clone();
        w.step(&[go]);
        if w.finished().is_some() {
            w = before;
            w.step(&[Input { special: true, ..go }]);
        }
        assert!(w.players[0].body.x < 320);
    }
    assert_eq!(w.leave_with().members[0].special, 1);
}

#[test]
fn falling_with_a_bomb_in_the_air_is_harmless() {
    let mut w = ready(Ability::Bomb);
    monster(&mut w, 8, 6, 30);
    w.step(&[B]);
    (w.players[0].immune, w.players[0].lives) = (0, 1);
    w.harm(0, 200);
    run(&mut w, 60);
    assert!(w.monsters.is_empty() && w.players[0].standing(), "his partner gave a life");
}

#[test]
fn starting_again_puts_everything_away() {
    let mut w = ready(Ability::GroundMine);
    w.step(&[B]);
    w.spells.shield = 50;
    w.start_again();
    assert!(w.gadgets.is_empty() && w.spells == Default::default());
}

#[test]
fn every_ability_shows_in_the_checksum() {
    for ability in Ability::ALL {
        let mut w = ready(ability);
        node(&mut w, 200, 80, 0);
        w.players[0].health = 3;
        let mut idle = w.clone();
        w.step(&[B]);
        idle.step(&[]);
        idle.players[0].held = w.players[0].held;
        idle.players[0].special = w.players[0].special;
        assert_ne!(w.checksum(), idle.checksum(), "{ability:?}");
    }
}

#[test]
fn the_map_closes_beside_a_partner_who_wants_to_shoot() {
    let mut w = ready(Ability::Map);
    monster(&mut w, 8, 10, 30);
    w.step(&[B, NOTHING]);
    let shooting = Input { fire: true, ..NOTHING };
    for _ in 0..20 {
        w.step(&[NOTHING, shooting]);
    }
    w.step(&[shooting, shooting]);
    assert!(!w.map_open());
}

#[test]
fn a_partner_in_trouble_paces_himself_and_still_obeys() {
    let mut w = ready(Ability::FirstAid);
    (w.players[1].special, w.players[1].most, w.players[1].wisdom) = (6, 60, 10);
    let mut order = Input::default();
    let mut left = Vec::new();
    for t in 0..150 {
        (w.players[1].health, w.players[1].immune) = (2, 200);
        order.special |= t == 1;
        let mut input = partner::think(&w, 1);
        partner::obey(&w, 1, &mut input, &mut order);
        w.step(&[NOTHING, input]);
        left.push(w.players[1].special);
    }
    assert_eq!((left[0], left[3]), (5, 4), "at once by himself, then when told");
    assert!((2..=3).contains(left.last().unwrap()), "{left:?}");
}

#[test]
fn one_node_takes_one_seeker() {
    let mut w = ready(Ability::DestroyNodes);
    node(&mut w, 200, 80, 0);
    w.players[0].special = 2;
    w.step(&[B]);
    w.step(&[]);
    w.step(&[B]);
    assert_eq!((w.players[0].special, w.gadgets.len()), (1, 1));
}

#[test]
fn the_map_does_not_hide_the_end() {
    let mut w = ready(Ability::Map);
    w.map_open = true;
    w.win();
    assert!(!w.map_open());
}

#[test]
fn a_molotov_from_the_floor_is_thrown_the_way_you_face() {
    let mut c = contents((40, 40));
    c.kinds[9].effect = Effect::Special(Ability::Molotov);
    c.pickups = vec![Pickup { x: 10, y: 6, cell: 6 << 11 | (0x17C + 9) }];
    let mut w = ready_with(Ability::Map, c);
    put(&mut w, 0, 10, 6);
    let (x, _) = w.players[0].body.centre();
    w.step(&[]);
    assert!(w.gadgets[0].kind == GadgetKind::Molotov && w.gadgets[0].flies());
    run(&mut w, 40);
    let flames: Vec<_> = w.gadgets.iter().filter(|g| g.kind == GadgetKind::Flame).collect();
    assert!(flames.len() >= 6 && flames.iter().all(|g| g.x > x + 30));
    assert_eq!(w.players[0].special, 1);
}
