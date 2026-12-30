//! The fight with the last boss: three rounds, and what guards him between them.

use super::test_maps::*;
use super::tests_dens::{den, lizard, with};
use super::tests_level::contents;
use super::*;
use crate::baron::{GLOBE, WHOLE_TURN};
use ce_data::contents::Object;
use std::collections::BTreeSet;
use Difficulty::{Easy, Hard, Normal};

/// A large platform with him in the middle, sunk into it.
fn room(difficulty: Difficulty) -> World {
    let rows: Vec<String> = (0..30i32)
        .map(|y| (0..36i32).map(|x| match () {
            _ if (17..19).contains(&x) && (14..16).contains(&y) => '.',
            _ if (8..28).contains(&x) && (7..23).contains(&y) => '3',
            _ => '1',
        }).collect())
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mut c = contents((160, 128));
    let boss = Object { kind: 41, health: 128, damage: 26, points: 1000, ..Object::default() };
    let shot = |shot, reload| Object { shot, reload, damage: 12, shot_speed: 6, shot_range: 12, ..Object::default() };
    let walker = |kind| Object { kind, shot: 36, reload: 80, shot_speed: 6, shot_range: 12, ..lizard() };
    c.things = vec![
        den(16, 13, 0, boss),
        // The rest of the level's monsters, none of which come by themselves.
        den(1, 1, 90, Object { kind: GLOBE, health: 125, speed: 3, ..lizard() }),
        den(1, 1, 90, walker(37)),
        den(1, 1, 90, walker(18)),
        with(den(1, 1, 90, Object { kind: 17, ..lizard() }), |d| d.count = Some(1)),
    ];
    c.baron = vec![shot(38, 30), shot(39, 60), shot(33, 40)];
    let mut w = World::open(&level_for(&rows, &c), 'P', c, 0);
    w.set_party(Party { difficulty, ..Party::new([90; 2], 3) });
    steps(&mut w, 60);
    w
}

/// Nobody can be hurt meanwhile.
fn steps(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.players.iter_mut().for_each(|p| p.immune = 99);
        w.step(&[]);
    }
}

fn boss(w: &mut World) -> &mut Monster {
    w.monsters.iter_mut().find(|m| m.kind == 41).unwrap()
}

/// Hits him until his shield goes up, or he dies.
fn beat(w: &mut World) {
    while !boss(w).sealed() && boss(w).health > 0 {
        boss(w).struck(0, 200);
    }
}

fn guards(w: &World) -> Vec<u16> {
    w.monsters.iter().filter(|m| m.guard).map(|m| m.kind).collect()
}

/// Lets all of them come, and kills them.
fn clear(w: &mut World) -> Vec<u16> {
    let mut all = Vec::new();
    for _ in 0..2000 {
        all.extend(guards(w));
        w.monsters.iter_mut().filter(|m| m.guard).for_each(|m| m.health = 0);
        steps(w, 1);
        if !boss(w).sealed() {
            break;
        }
    }
    assert!(!boss(w).sealed());
    all
}

#[test]
fn his_lines_turn_smoothly_and_hurt_a_great_deal() {
    let mut w = room(Normal);
    let mut turns = Vec::new();
    for _ in 0..600 {
        steps(&mut w, 1);
        let beams = boss(&mut w).beams();
        assert_eq!(beams.len(), 2);
        turns.push(i32::from(beams[0].turn));
    }
    let whole = i32::from(WHOLE_TURN);
    let went: BTreeSet<i32> = turns.windows(2).map(|t| (t[0] - t[1]).rem_euclid(whole)).collect();
    assert!(went.len() == 1 && *went.first().unwrap() * 100 < whole, "{went:?}");
    // More than anything else that he does.
    let (x, y) = boss(&mut w).body.centre();
    let mut person = w.players[0].body.clone();
    let (cx, cy) = person.centre();
    (person.x, person.y) = (person.x + x + 40 - cx, person.y + y - 6 - cy);
    let mut least = u8::MAX;
    for _ in 0..600 {
        steps(&mut w, 1);
        w.players[0].body = person.clone();
        (w.players[0].immune, w.players[0].health) = (0, 90);
        w.bullets.clear();
        w.hurt();
        least = least.min(w.players[0].health);
    }
    assert_eq!(90 - least, 2 * boss(&mut w).damage);
}

#[test]
fn he_is_shielded_at_two_thirds_until_the_globes_are_dead() {
    for (difficulty, many) in [(Easy, 5), (Normal, 7), (Hard, 10)] {
        let mut w = room(difficulty);
        let whole = boss(&mut w).health;
        beat(&mut w);
        // However hard the last blow was.
        assert_eq!(boss(&mut w).health, whole * 2 / 3);
        assert!(boss(&mut w).beams().is_empty());
        boss(&mut w).struck(0, 200);
        assert_eq!(boss(&mut w).health, whole * 2 / 3, "nothing hurts him");
        w.bullets.clear();
        for _ in 0..200 {
            steps(&mut w, 1);
            assert!(w.bullets.is_empty(), "he does not shoot");
        }
        assert_eq!(guards(&w), vec![GLOBE; many]);
        let him = boss(&mut w).body.clone();
        assert!(!boss(&mut w).touches(&him));
        // One of them is enough to keep it up.
        w.monsters.iter_mut().filter(|m| m.guard).skip(1).for_each(|m| m.health = 0);
        steps(&mut w, 300);
        assert!(boss(&mut w).sealed());
        clear(&mut w);
        boss(&mut w).struck(0, 10);
        assert_eq!(boss(&mut w).health, whole * 2 / 3 - 10);
    }
}

#[test]
fn at_one_third_the_others_come() {
    for (difficulty, many) in [(Easy, 10), (Normal, 14), (Hard, 18)] {
        let mut w = room(difficulty);
        let whole = boss(&mut w).health;
        beat(&mut w);
        clear(&mut w);
        beat(&mut w);
        assert_eq!(boss(&mut w).health, whole / 3);
        let mut came = BTreeSet::new();
        for _ in 0..600 {
            steps(&mut w, 1);
            came.extend(w.monsters.iter().filter(|m| m.guard).map(|m| (m.id, m.kind)));
            assert!(guards(&w).len() <= tuning::MOST_GUARDS);
            // The first are killed, so that there is room for the last.
            if came.len() == tuning::MOST_GUARDS {
                w.monsters.iter_mut().filter(|m| m.guard).for_each(|m| m.health = 0);
            }
        }
        assert!(came.len() >= tuning::MOST_GUARDS.min(many));
        let kinds: BTreeSet<u16> = came.iter().map(|c| c.1).collect();
        assert_eq!(kinds, BTreeSet::from([18, 37]), "not the turret, nor the globes");
        clear(&mut w);
        // The last round, with four globes; he can be killed at once.
        steps(&mut w, 100);
        assert_eq!(guards(&w), [GLOBE; 4]);
        beat(&mut w);
        steps(&mut w, 1);
        assert!(w.won());
    }
}

#[test]
fn each_round_is_harder() {
    let mut w = room(Normal);
    let mut rounds = Vec::new();
    for round in 0..3 {
        steps(&mut w, 100);
        let (mut long, mut bombs, mut shots, mut volley, mut places) = (0, 0, 0, 0, BTreeSet::new());
        for _ in 0..800 {
            steps(&mut w, 1);
            long = long.max(boss(&mut w).beams()[0].length);
            let new = w.bullets.iter().filter(|b| b.by.is_none() && b.age <= 1);
            let (b, s): (Vec<_>, Vec<_>) = new.partition(|b| b.lob.is_some());
            places.extend(b.iter().map(|b| b.speed));
            (bombs, shots, volley) = (bombs + b.len(), shots + s.len(), volley.max(s.len()));
        }
        rounds.push((long, bombs, shots, volley));
        assert!(round == 0 || places.len() > 10, "all about the place");
        beat(&mut w);
        if round < 2 {
            clear(&mut w);
        }
    }
    for pair in rounds.windows(2) {
        assert!(pair[0].0 < pair[1].0 && pair[0].1 < pair[1].1 && pair[0].2 < pair[1].2, "{rounds:?}");
    }
    assert_eq!((rounds[0].1, rounds[0].3, rounds[1].3), (0, 1, 3), "{rounds:?}");
}

#[test]
fn in_the_last_round_only_the_edge_of_the_platform_is_safe() {
    let mut w = room(Normal);
    for _ in 0..2 {
        beat(&mut w);
        clear(&mut w);
    }
    steps(&mut w, 100);
    let middle = boss(&mut w).body.centre();
    let mut hit = BTreeSet::new();
    let spots = w.arena(middle);
    assert!(spots.len() > 150);
    for _ in 0..500 {
        steps(&mut w, 1);
        let him = boss(&mut w).clone();
        hit.extend(spots.iter().enumerate().filter(|(_, s)| him.touches(s)).map(|(n, _)| n));
    }
    let edge = |s: &Actor| {
        let (x, y) = s.centre();
        ((x - middle.0).abs() - 128).max((y - middle.1).abs() - 100)
    };
    for (n, s) in spots.iter().enumerate() {
        assert!(hit.contains(&n) || edge(s) > 0, "{:?}", (s.centre(), middle));
    }
    assert!(hit.len() < spots.len() && hit.len() * 3 > spots.len() * 2, "{} of {}", hit.len(), spots.len());
}

#[test]
fn his_guards_stay_on_the_platform() {
    let mut w = room(Normal);
    beat(&mut w);
    steps(&mut w, 150);
    let middle = boss(&mut w).body.centre();
    let lost = w.monsters.iter().position(|m| m.guard).unwrap();
    // Where nobody would ever find it.
    w.monsters[lost].body = Actor::new(&w.map, (16, 16));
    for _ in 0..300 {
        steps(&mut w, 1);
        for m in w.monsters.iter().filter(|m| m.guard) {
            let (x, y) = m.body.centre();
            assert!(m.body.height == 3 && (x - middle.0).abs() < 170 && (y - middle.1).abs() < 150);
        }
    }
}

#[test]
fn with_nobody_to_send_the_shield_does_not_last() {
    let mut w = room(Normal);
    let mut c = (*w.scenery.contents).clone();
    c.things.iter_mut().skip(1).for_each(|t| t.den = None);
    w.scenery.contents = c.into();
    w.dens.truncate(1);
    beat(&mut w);
    steps(&mut w, 60);
    assert!(!boss(&mut w).sealed());
}

#[test]
fn the_computer_gets_out_of_the_way_of_his_lines() {
    let mut hits = 0;
    for place in 0..6 {
        let mut w = room(Normal);
        w.add_player(Control::Partner);
        for _ in 0..2 {
            beat(&mut w);
            clear(&mut w);
        }
        steps(&mut w, 20);
        let middle = boss(&mut w).body.centre();
        let spots = w.arena(middle);
        w.players[1].body = Actor { ..spots[spots.len() * (place + 1) / 8].clone() };
        for _ in 0..500 {
            w.players[0].immune = 99;
            (w.players[1].immune, w.players[1].health) = (0, 90);
            w.monsters.retain(|m| !m.guard);
            w.bullets.clear();
            let input = partner::think(&w, 1);
            w.step(&[Input::default(), input]);
            hits += u32::from(w.players[1].health < 90);
        }
    }
    assert!(hits < 60, "{hits} ticks of 3000");
}

#[test]
fn starting_again_begins_the_fight_anew() {
    let mut w = room(Normal);
    let whole = boss(&mut w).health;
    beat(&mut w);
    steps(&mut w, 50);
    w.start_again();
    steps(&mut w, 60);
    assert!(boss(&mut w).health == whole && !boss(&mut w).sealed() && guards(&w).is_empty());
}

#[test]
fn there_is_only_one_of_him() {
    let mut w = room(Hard);
    steps(&mut w, 2000);
    assert_eq!(w.monsters.iter().filter(|m| m.kind == 41).count(), 1);
}

#[test]
fn his_guards_come_from_the_other_end_of_the_platform() {
    let mut w = room(Normal);
    beat(&mut w);
    clear(&mut w);
    beat(&mut w);
    steps(&mut w, tuning::SENDS.into());
    let middle = boss(&mut w).body.centre();
    let spots = w.arena(middle);
    let (first, last) = (spots.first().unwrap().clone(), spots.last().unwrap().clone());
    w.players[0].body = Actor::player(&w.map, (first.x, first.y));
    let guard = w.monsters.iter().position(|m| m.guard).unwrap();
    let id = w.monsters[guard].id;
    w.monsters[guard].body = last;
    let far = |w: &World| {
        let (a, b) = (w.monsters.iter().find(|m| m.id == id).unwrap().body.centre(), w.players[0].body.centre());
        (a.0 - b.0).abs().max((a.1 - b.1).abs())
    };
    assert!(far(&w) > 250);
    steps(&mut w, 400);
    assert!(far(&w) < 100, "{}", far(&w));
}
