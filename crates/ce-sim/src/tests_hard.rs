//! Easy, normal and hard.

use super::test_maps::*;
use super::tests_dens::{den, lizard, with};
use super::tests_level::contents;
use super::*;
use ce_data::contents::Object;
use Difficulty::{Easy, Hard, Normal};

const FIELD: [&str; 14] = ["..............................."; 14];

/// Somebody on the left, and so many lizards in a row on the right.
fn field(difficulty: Difficulty, lizards: u16, more: impl Fn(&mut Contents)) -> World {
    let mut c = contents((40, 100));
    c.objects = (0..lizards).map(|n| Object { x: 200 + 40 * n, y: 96, ..lizard() }).collect();
    more(&mut c);
    let mut w = World::open(&level_for(&FIELD, &c), 'A', c, 0);
    w.set_party(Party { difficulty, ..Party::new([90; 2], 3) });
    w
}

fn steps(w: &mut World, ticks: u32) {
    (0..ticks).for_each(|_| w.step(&[]));
}

#[test]
fn in_an_easy_game_monsters_are_slower() {
    let went = |difficulty| {
        let mut w = field(difficulty, 1, |_| {});
        w.monsters[0].awake = true;
        let before = w.monsters[0].body.x;
        steps(&mut w, 60);
        before - w.monsters[0].body.x
    };
    let (easy, normal) = (went(Easy), went(Normal));
    assert_eq!(went(Hard), normal);
    assert!((easy * 3 - normal * 2).abs() <= 6 && easy > 0, "{easy} {normal}");
    let shot = |difficulty| {
        let turret = Object { x: 160, y: 80, kind: 9, patrol: 7, shot: 12, shot_speed: 6, shot_range: 12, reload: 30, health: 9, ..Object::default() };
        let mut w = field(difficulty, 0, |c| c.objects = vec![turret]);
        for _ in 0..400 {
            if w.bullets.is_empty() {
                w.step(&[]);
            }
        }
        let x = w.bullets[0].x;
        steps(&mut w, 6);
        (x - w.bullets[0].x).abs()
    };
    assert!(shot(Easy) * 4 < shot(Normal) * 3, "{} {}", shot(Easy), shot(Normal));
}

#[test]
fn a_slow_round_is_the_same_round() {
    let ends = |difficulty| {
        let mut w = field(difficulty, 0, |c| {
            c.objects = vec![Object { x: 200, y: 96, patrol: 1, ..lizard() }];
            c.patrols = vec![vec![], [vec![(1, 0); 20], vec![(0, 1); 10], vec![(-1, 0); 20], vec![(0, -1); 10]].concat()];
        });
        let mut all = Vec::new();
        for _ in 0..2000 {
            // Too far off to be seen.
            w.monsters[0].awake = false;
            w.players.iter_mut().for_each(|p| p.out = false);
            w.step(&[]);
            if !w.monsters[0].awake {
                all.push((w.monsters[0].body.x, w.monsters[0].body.y));
            }
        }
        let edge = |f: fn(&(i32, i32)) -> i32| (all.iter().map(f).min().unwrap(), all.iter().map(f).max().unwrap());
        (edge(|p| p.0), edge(|p| p.1))
    };
    let (easy, normal) = (ends(Easy), ends(Normal));
    assert!(normal.0 .1 - normal.0 .0 > 40, "{normal:?}");
    assert_eq!(easy, normal);
}

#[test]
fn what_is_thrown_flies_longer_in_an_easy_game() {
    let time = |difficulty| {
        let thrower = Object { x: 180, y: 90, kind: 31, health: 40, shot: 28, shot_speed: 4, shot_range: 12, reload: 40, ..Object::default() };
        let mut w = field(difficulty, 0, |c| c.objects = vec![thrower]);
        w.monsters[0].awake = true;
        (0..400).find_map(|_| {
            w.step(&[]);
            w.bullets.first().and_then(|b| b.lob)
        })
    };
    let (easy, normal) = (time(Easy).unwrap(), time(Normal).unwrap());
    assert!(easy * 2 >= normal * 3 - 2, "{easy} {normal}");
}

#[test]
fn in_an_easy_game_nobody_runs_out_of_lives() {
    for (difficulty, lives) in [(Easy, 3), (Normal, 2)] {
        let mut w = field(difficulty, 0, |_| {});
        w.players[0].health = 1;
        w.harm(0, 5);
        assert!(!w.players[0].standing());
        assert_eq!(w.players[0].lives, lives);
        steps(&mut w, 3);
        assert!(w.players[0].standing() && !w.game_over());
    }
    let mut w = field(Easy, 0, |_| {});
    for _ in 0..40 {
        (w.players[0].health, w.players[0].immune) = (1, 0);
        w.harm(0, 5);
        steps(&mut w, 2);
    }
    assert!(w.players[0].standing() && w.players[0].lives == 3);
}

#[test]
fn a_hard_game_has_half_as_many_more_and_starts_again_with_them() {
    assert_eq!([Easy, Normal].map(|d| field(d, 6, |_| {}).monsters.len()), [6, 6]);
    let mut w = field(Hard, 6, |_| {});
    let places: Vec<_> = w.monsters.iter().map(|m| (m.body.x, m.body.y)).collect();
    assert_eq!(places.len(), 9);
    let mut ids: Vec<u32> = w.monsters.iter().map(|m| m.id).collect();
    ids.dedup();
    assert_eq!((ids.len(), w.next_id), (9, 9));
    for (i, a) in places.iter().enumerate() {
        assert!(places[..i].iter().all(|b| (a.0 - b.0).abs().max((a.1 - b.1).abs()) >= tuning::ELBOW_ROOM));
    }
    // Being told again changes nothing.
    w.set_party(w.brought);
    assert_eq!(w.monsters.len(), 9);
    steps(&mut w, 200);
    w.start_again();
    assert_eq!(w.monsters.iter().map(|m| (m.body.x, m.body.y)).collect::<Vec<_>>(), places);
}

#[test]
fn dens_send_more_in_a_hard_game_but_not_of_those_that_matter() {
    let sent = |difficulty, count: Option<u8>, event: u8| {
        let mut w = field(difficulty, 0, |c| c.things = vec![with(den(14, 6, 0, Object { event, ..lizard() }), |d| d.count = count)]);
        let mut most = 0;
        for _ in 0..1500 {
            w.players[0].health = 90;
            w.step(&[]);
            most = most.max(w.monsters.len());
        }
        most
    };
    assert_eq!([Normal, Hard].map(|d| sent(d, Some(4), 0)), [4, 6]);
    assert_eq!([Normal, Hard].map(|d| sent(d, Some(4), 9)), [4, 4]);
    assert_eq!([Normal, Hard].map(|d| sent(d, None, 0)), [1, 2]);
}
