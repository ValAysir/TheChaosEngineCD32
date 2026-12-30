//! How well the computer plays, on both sides.

use super::test_maps::*;
use super::tests_level::{contents, put};
use super::tests_monsters::{meeting, until, walker, WIDE};
use super::*;
use ce_data::contents::{Object, Pickup};
use ce_data::pickups::{Effect, PickupKind};

fn real() -> ce_data::GameData {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    ce_data::GameData::open(std::path::Path::new(&dir)).unwrap()
}

/// Somebody walks through each level from node to node and shoots a little, with one partner.
#[test]
#[ignore]
fn how_a_partner_does() {
    let data = real();
    for wisdom in [0u8, 5, 10] {
        let (mut fired, mut seen, mut kills, mut coins, mut left, mut hurt, mut mine) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
        let mut slowest = std::time::Duration::ZERO;
        for letter in 'A'..='P' {
            let mut w = World::open(&data.level(letter).unwrap(), letter, data.contents(letter).unwrap(), 0);
            w.add_player(Control::Partner);
            let member = |c: usize| Member { power: (letter as u8 - b'A') / 2, wisdom, ..Member::plain(data.stamina(c).unwrap(), 9) };
            w.set_party(Party { members: [member(4), member(0)].into(), treasure: 0, ..Party::default() });
            w.set_weapon(0, data.weapon(4).unwrap());
            w.set_weapon(1, data.weapon(0).unwrap());
            for t in 0..6000u32 {
                let walk = {
                    let me = &w.players[0].body;
                    let goal = w.nodes.iter().filter(|n| !n.active()).min_by_key(|n| (n.x - me.x).abs() + (n.y - me.y).abs());
                    let to = goal.map(|n| Actor::new(&w.map, (n.x, n.y + 30)));
                    to.and_then(|to| path::next_step(&w.map, &w.nodes, me, &to)).filter(|_| t / 100 % 3 != 0).or(Some(Dir8::ALL[(t / 50 % 8) as usize]).filter(|_| t % 50 < 12))
                };
                let start = std::time::Instant::now();
                let other = partner::think(&w, 1);
                slowest = slowest.max(start.elapsed());
                let p = &w.players[1];
                let (x, y) = p.body.centre();
let clear = |dx: i32, dy: i32| (0..=16).all(|i| !w.map.stops_shot(x + dx * i / 16, y + dy * i / 16, p.body.height));
                let offsets = w.monsters.iter().filter(|m| m.can_be_hit()).map(|m| (m.body.centre().0 - x, m.body.centre().1 - y));
                let near = offsets.into_iter().any(|(dx, dy)| dx.abs().max(dy.abs()) < 110 && clear(dx, dy));
                let (before, health, own, worth) = (w.coins.len(), p.health, w.players[0].health, w.treasure);
                w.step(&[Input { walk, fire: t % 40 < 8, ..Input::default() }, other]);
                let p = &w.players[1];
                seen += u32::from(near);
                fired += u32::from(near && p.reload == tuning::RELOAD);
                hurt += u32::from(health.saturating_sub(p.health));
                mine += u32::from(own.saturating_sub(w.players[0].health));
                if w.coins.len() < before {
                    if w.treasure > worth { coins += (before - w.coins.len()) as u32 } else { left += (before - w.coins.len()) as u32 }
                }
                w.players.iter_mut().for_each(|p| p.health = p.health.max(10));
                if w.finished.is_some() || w.over {
                    break;
                }
            }
            kills += u32::from(w.players[1].tally[Deed::Kill as usize]);
        }
        println!("wisdom {wisdom}: {fired} shots in {seen} ticks near monsters, {kills} kills, {coins} coins taken, {left} lost, hurt {hurt}, leader hurt {mine}, slowest {slowest:?}");
    }
}

const STILL: Input = Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None };

fn gunman(reach: u8) -> Object {
    Object { shot: 24, shot_speed: 6, shot_range: reach, reload: 40, ..walker(4) }
}

/// How far a monster is from the first person, between their middles along the longer side.
fn far(w: &World) -> i32 {
    let ((ax, ay), (bx, by)) = (w.players[0].body.centre(), w.monsters[0].body.centre());
    (ax - bx).abs().max((ay - by).abs())
}

/// Runs with somebody who cannot be killed; counts shots, hits, and the nearest it came.
fn stood_off(w: &mut World, ticks: u32) -> (u32, u32, i32) {
    let (mut shots, mut hits, mut nearest) = (0, 0, i32::MAX);
    for _ in 0..ticks {
        let (before, health) = (w.bullets.len(), 200);
        w.players[0].health = health;
        w.players[0].most = health;
        w.step(&[]);
        shots += u32::from(w.bullets.len() > before);
        hits += u32::from(w.players[0].health < health);
        nearest = nearest.min(far(w));
    }
    (shots, hits, nearest)
}

#[test]
fn what_shoots_stops_short_and_goes_on_shooting() {
    let rows = [WIDE; 24];
    for at in [(20, 10), (18, 4), (16, 17), (3, 3), (10, 2), (12, 11)] {
        let mut w = meeting(&rows, (10, 10), at, gunman(8));
        w.monsters[0].awake = true;
        let start = far(&w).min(tuning::KEEP_OFF);
        let (shots, hits, nearest) = stood_off(&mut w, 1000);
        assert!(nearest >= start.min(44), "{at:?} came to {nearest}");
        assert!(shots >= 14 && hits * 3 >= shots * 2, "{at:?} {shots} shots, {hits} hits");
    }
}

#[test]
fn a_short_reach_is_no_reason_to_miss() {
    let mut w = meeting(&[WIDE; 24], (10, 10), (18, 7), gunman(3));
    let (shots, hits, nearest) = stood_off(&mut w, 1000);
    assert!(nearest >= 24 && shots >= 14 && hits * 3 >= shots * 2, "{shots} shots, {hits} hits, {nearest}");
}

#[test]
fn a_thrower_keeps_away_too() {
    let thrower = Object { kind: 31, shot: 28, ..gunman(8) };
    let mut w = meeting(&[WIDE; 24], (10, 10), (18, 7), thrower);
    let (shots, _, nearest) = stood_off(&mut w, 1000);
    assert!(nearest >= 44 && shots >= 14, "{shots} shots, {nearest}");
}

#[test]
fn what_shoots_comes_after_whom_it_cannot_reach() {
    // Round a corner.
    let rows = ["............", ".########...", ".#......#...", ".#.####.....", "............"];
    let mut w = meeting(&rows, (3, 2), (10, 2), gunman(8));
    until(&mut w, 600, STILL, |w| w.players[0].health < 20);
    // And behind someone who walks off.
    let mut w = meeting(&[WIDE; 10], (10, 5), (6, 5), gunman(8));
    until(&mut w, 30, STILL, |w| w.monsters[0].awake);
    for _ in 0..200 {
        w.players[0].health = 20;
        w.step(&[Input { walk: Some(Dir8::E), ..STILL }]);
    }
    stood_off(&mut w, 200);
    assert!(far(&w) <= tuning::KEEP_OFF, "{}", far(&w));
}

#[test]
fn what_cannot_shoot_still_comes_all_the_way() {
    let mut w = meeting(&[WIDE; 24], (10, 10), (18, 7), walker(4));
    until(&mut w, 400, STILL, |w| w.players[0].health < 20);
}

/// The first player, a person, at one cell and a partner of this wisdom at another; and a coin.
fn with_coin(rows: &[&str], person: (i32, i32), partner: (i32, i32), wisdom: u8, coin: (i32, i32)) -> World {
    let mut w = World::open(&level(rows), 'A', contents((72, 40)), 0);
    w.add_player(Control::Partner);
    put(&mut w, 0, person.0, person.1);
    put(&mut w, 1, partner.0, partner.1);
    w.players[1].wisdom = wisdom;
    drop_coin(&mut w, coin);
    w
}

fn drop_coin(w: &mut World, cell: (i32, i32)) {
    w.coins.push(Coin { x: cell.0 * 16 + 8, y: cell.1 * 16 + 8, value: 10, ticks: 160 });
}

/// Ticks until the partners have fetched a coin.
fn fetched(w: &mut World, ticks: u32) -> Option<u32> {
    (0..ticks).find(|_| {
        let mut inputs = [STILL; 3];
        for i in 1..w.players.len() {
            inputs[i] = partner::think(w, i);
        }
        w.step(&inputs[..w.players.len()]);
        w.treasure > 0
    })
}

#[test]
fn a_partner_fetches_coins_and_comes_back() {
    let mut w = with_coin(&[WIDE; 24], (10, 10), (12, 10), 5, (14, 13));
    assert!(fetched(&mut w, 60).is_some());
    for _ in 0..120 {
        let input = partner::think(&w, 1);
        w.step(&[STILL, input]);
    }
    let (dx, dy) = (w.players[0].body.x - w.players[1].body.x, w.players[0].body.y - w.players[1].body.y);
    assert!(dx * dx + dy * dy <= tuning::FOLLOW_FAR.pow(2), "{dx} {dy}");
}

/// Wherever in its cell it lies, also in a corner between walls.
#[test]
fn a_partner_gets_hold_of_every_coin() {
    let mut nook = [WIDE; 24];
    (nook[9], nook[10]) = ("############..##########################", "############..##########################");
    nook[8] = "########################################";
    for (rows, y, far) in [([WIDE; 24], 10, 5), (nook, 11, 1)] {
        for off in 0..16 {
            let mut w = with_coin(&rows, (10, y), (13, y), far, (12, 10));
            (w.coins[0].x, w.coins[0].ticks) = (12 * 16 + off, 300);
            assert!(fetched(&mut w, 150).is_some(), "{y} {off}");
        }
    }
}

#[test]
fn a_wiser_partner_goes_further_for_coins() {
    let goes = |wisdom, away| fetched(&mut with_coin(&[WIDE; 24], (10, 10), (11, 10), wisdom, (11 + away, 10)), 150).is_some();
    assert_eq!([goes(0, 2), goes(0, 6), goes(10, 6)], [true, false, true]);
}

#[test]
fn a_partner_leaves_coins_that_are_out_of_the_way() {
    let wall = {
        let mut rows = vec![WIDE; 24];
        rows[12] = "##############################..........";
        rows
    };
    let still = |w: &mut World| fetched(w, 100).is_none() && w.players[1].body.x == at_cell(11, 10).0;
    assert!(still(&mut with_coin(&wall, (10, 10), (11, 10), 10, (11, 14))), "a long way round");
    let mut late = with_coin(&[WIDE; 24], (10, 10), (11, 10), 10, (16, 10));
    late.coins[0].ticks = 20;
    assert!(still(&mut late), "gone before he is there");
    // Off the person's screen.
    let mut w = with_coin(&[WIDE; 24], (10, 10), (10, 15), 10, (10, 19));
    assert!(fetched(&mut w, 100).is_none());
}

#[test]
fn a_partner_shoots_on_the_way_to_a_coin() {
    let mut w = with_coin(&[WIDE; 24], (10, 10), (11, 10), 10, (15, 10));
    let (x, y) = at_cell(17, 10);
    w.add_monster(x, y);
    (w.monsters[0].speed, w.monsters[0].health) = (0, 500);
    let ticks = fetched(&mut w, 100).expect("no coin");
    assert!(ticks < 60 && w.monsters[0].health <= 498, "{ticks} {}", w.monsters[0].health);
}

#[test]
fn only_a_fool_takes_a_coin_from_under_a_monster() {
    let goes = |wisdom| {
        let mut w = with_coin(&[WIDE; 24], (10, 10), (11, 10), wisdom, (13, 12));
        let (x, y) = at_cell(14, 12);
        w.add_monster(x, y);
        (w.monsters[0].speed, w.monsters[0].health) = (0, 5000);
        fetched(&mut w, 100).is_some()
    };
    assert_eq!([goes(0), goes(10)], [true, false]);
}

#[test]
fn one_of_two_partners_goes_for_a_coin() {
    let mut w = with_coin(&[WIDE; 24], (10, 10), (12, 10), 10, (15, 10));
    w.add_player(Control::Partner);
    put(&mut w, 2, 9, 10);
    w.players[2].wisdom = 10;
    let x = w.players[2].body.x;
    assert!(fetched(&mut w, 60).is_some());
    assert!((w.players[2].body.x - x).abs() < 16);
}

#[test]
fn a_partner_keeps_up_while_shooting() {
    let mut w = with_coin(&[WIDE; 24], (10, 10), (10, 10), 10, (30, 20));
    w.coins.clear();
    let (x, y) = at_cell(18, 10);
    w.add_monster(x, y);
    (w.monsters[0].speed, w.monsters[0].health) = (0, 5000);
    let mut both = 0;
    for t in 0..90 {
        let input = partner::think(&w, 1);
        both += u32::from(input.walk.is_some() && input.fire);
        w.step(&[Input { walk: Some(Dir8::W).filter(|_| t < 60), ..STILL }, input]);
    }
    assert!(both > 10, "{both}");
}

/// Hits on something that walks across, in so many ticks.
fn hits_across(wisdom: u8) -> u32 {
    let round = |c: &mut Contents| c.patrols = vec![vec![], [vec![(0, 3); 30], vec![(0, -3); 30]].concat()];
    let mut c = contents((72, 40));
    round(&mut c);
    let (x, y) = at_cell(17, 6);
    c.objects = vec![Object { x: x as u16, y: y as u16, patrol: 1, health: 250, ..walker(4) }];
    let mut w = World::open(&level_for(&[WIDE; 24], &c), 'A', c, 0);
    w.add_player(Control::Partner);
    put(&mut w, 0, 10, 10);
    put(&mut w, 1, 11, 10);
    w.players[1].wisdom = wisdom;
    let mut hits = 0;
    for _ in 0..900 {
        let input = partner::think(&w, 1);
        (w.monsters[0].awake, w.monsters[0].health) = (false, 250);
        w.step(&[STILL, input]);
        hits += u32::from(w.monsters[0].health < 250);
    }
    hits
}

#[test]
fn a_wise_partner_shoots_where_it_will_be() {
    let hits = [0, 5, 10].map(hits_across);
    assert!(hits[0] > 0 && hits[1] > hits[0] && hits[2] >= hits[1] && hits[2] >= 12, "{hits:?}");
}

#[test]
fn nobody_aims_ahead_of_what_is_frozen() {
    let mut w = with_coin(&[WIDE; 24], (10, 10), (11, 10), 10, (30, 20));
    w.coins.clear();
    let (x, y) = at_cell(17, 12);
    w.add_monster(x, y);
    (w.monsters[0].health, w.monsters[0].speed) = (5000, 4);
    for _ in 0..5 {
        w.step(&[]);
    }
    assert!(w.monsters[0].body.walking_ticks > 0);
    let start = w.monsters[0].health;
    for _ in 0..200 {
        w.spells.freeze = 100;
        let input = partner::think(&w, 1);
        w.step(&[STILL, input]);
    }
    assert!(start - w.monsters[0].health >= 12, "{}", start - w.monsters[0].health);
}

#[test]
fn a_partner_is_steady_beside_someone_who_pushes_a_wall() {
    let mut rows = vec![WIDE; 24];
    rows[9] = "##############..........................";
    let mut w = with_coin(&rows, (10, 10), (10, 10), 10, (30, 20));
    w.coins.clear();
    let (x, y) = at_cell(18, 14);
    w.add_monster(x, y);
    let (mut turns, mut fires, mut last) = (0, 0, None);
    for _ in 0..300 {
        (w.monsters[0].speed, w.monsters[0].health) = (0, 5000);
        let input = partner::think(&w, 1);
        fires += u32::from(input.fire);
        turns += u32::from(input.walk.is_some() && last.is_some() && input.walk != last);
        last = input.walk.or(last);
        w.step(&[Input { walk: Some(Dir8::N), ..STILL }, input]);
    }
    assert!(turns < 10 && fires > 200, "{turns} turns, {fires} firing");
}

/// Several of these in one place, as a den leaves them, awake.
fn band(rows: &[&str], objects: &[(Object, (i32, i32))]) -> World {
    let mut c = contents((72, 40));
    c.objects = objects
        .iter()
        .map(|&(o, (x, y))| {
            let (x, y) = at_cell(x, y);
            Object { x: x as u16, y: y as u16, ..o }
        })
        .collect();
    let mut w = World::open(&level_for(rows, &c), 'A', c, 0);
    put(&mut w, 0, 10, 10);
    w.monsters.iter_mut().for_each(|m| m.awake = true);
    w
}

#[test]
fn shooters_do_not_stand_in_each_other() {
    let mut w = band(&[WIDE; 24], &[(gunman(8), (14, 10)); 5]);
    let (shots, hits, nearest) = stood_off(&mut w, 400);
    let at: Vec<_> = w.monsters.iter().map(|m| (m.body.x, m.body.y)).collect();
    let close = (0..5).flat_map(|a| (0..a).map(move |b| (a, b)));
    let close = close.filter(|&(a, b): &(usize, usize)| (at[a].0 - at[b].0).abs().max((at[a].1 - at[b].1).abs()) < 10).count();
    assert!(close == 0 && shots > 20 && hits > 5 && nearest > 30, "{at:?} {shots} {hits} {nearest}");
    // And they come to rest.
    let mut moves = 0;
    for _ in 0..200 {
        let before: Vec<_> = w.monsters.iter().map(|m| (m.body.x, m.body.y)).collect();
        stood_off(&mut w, 1);
        moves += w.monsters.iter().zip(before).filter(|(m, b)| (m.body.x, m.body.y) != *b).count();
    }
    assert!(moves < 100, "{moves}");
}

#[test]
fn a_shooter_does_not_hold_up_a_fighter() {
    let mut passage = vec!["########################################"; 24];
    passage[10] = WIDE;
    for (rows, at) in [(&passage[..], (18, 10)), (&[WIDE; 24], (18, 10)), (&[WIDE; 24], (17, 11))] {
        let mut w = band(rows, &[(gunman(8), (14, 10)), (Object { damage: 200, ..walker(4) }, at)]);
        for t in 0.. {
            assert!(t < 300, "{at:?}");
            let (a, b) = (w.monsters[1].body.centre(), w.players[0].body.centre());
            if (a.0 - b.0).abs() < 16 && (a.1 - b.1).abs() < 14 {
                break;
            }
            w.players[0].health = 200;
            w.step(&[]);
        }
    }
}

#[test]
fn a_wise_partner_leaves_coins_in_steam() {
    let goes = |wisdom| {
        let mut w = with_coin(&[WIDE; 24], (10, 10), (11, 10), wisdom, (13, 12));
        let steam = Object { kind: 28, health: 1, reload: 30, x: 13 * 16, y: 11 * 16, ..Object::default() };
        w.monsters = vec![Monster::placed(&w.map, &steam, 0)];
        fetched(&mut w, 100).is_some()
    };
    assert_eq!([goes(0), goes(10)], [true, false]);
}

#[test]
fn shots_leave_the_gun_not_the_boots() {
    for dir in Dir8::ALL {
        let mut w = with_coin(&[WIDE; 24], (10, 10), (14, 14), 10, (30, 20));
        until(&mut w, 30, Input { aim: Some(dir), fire: true, ..STILL }, |w| !w.bullets.is_empty());
        let (b, (_, y)) = (&w.bullets[0], w.players[0].body.centre());
        // On the floor it goes from the middle; what shows is as high as the gun in the pictures.
        assert_eq!((b.y - y, b.rise()), (dir.step().1 * tuning::MUZZLE, 7), "{dir:?}");
    }
}

/// How far a charging monster gets in so many ticks, hit every so often.
fn charged(every: u32, ticks: u32) -> i32 {
    let mut w = meeting(&[WIDE; 24], (4, 10), (34, 10), Object { health: 255, ..walker(5) });
    w.monsters[0].awake = true;
    let start = w.monsters[0].body.x;
    for t in 0..ticks {
        if every > 0 && t % every == 0 {
            
            w.monsters[0].struck(0, 0);
        }
        w.step(&[STILL]);
    }
    start - w.monsters[0].body.x
}

#[test]
fn a_hit_makes_it_stagger_for_a_moment() {
    let free = charged(0, 12);
    let hit = charged(1000, 12);
    assert!(hit <= free * 3 / 4 && hit > 0, "{hit} of {free}");
    // Only for a moment.
    assert!(charged(0, 60) - charged(1000, 60) <= free - hit + 1);
}

#[test]
fn it_cannot_be_held_off_for_ever() {
    // One gun, and three at once: slower, but still coming.
    let free = charged(0, 120);
    let (one, many) = (charged(10, 120), charged(3, 120));
    assert!(one < free * 9 / 10 && many <= one && many > free * 6 / 10, "{one} {many} of {free}");
}

/// A person and a partner with so much stamina of 20 each, and food at a cell.
fn hungry(rows: &[&str], person: u8, partner: u8, wisdom: u8, food: (u16, u16)) -> World {
    let mut c = contents((72, 40));
    c.kinds = vec![PickupKind { effect: Effect::Food(5), score: 0 }];
    c.pickups = vec![Pickup { x: food.0, y: food.1, cell: 6 << 11 | 0x17C }];
    let mut w = World::open(&level_for(rows, &c), 'A', c, 0);
    w.add_player(Control::Partner);
    put(&mut w, 0, 10, 10);
    put(&mut w, 1, 11, 10);
    for (p, health) in w.players.iter_mut().zip([person, partner]) {
        (p.health, p.most) = (health, 20);
    }
    w.players[1].wisdom = wisdom;
    w
}

/// Whether the partner eats within this time.
fn eats(mut w: World) -> bool {
    let health = w.players[1].health;
    (0..150).any(|_| {
        let input = partner::think(&w, 1);
        w.step(&[STILL, input]);
        w.players[1].health > health
    })
}

#[test]
fn a_hurt_partner_goes_for_food_that_nobody_needs_more() {
    let rows = [WIDE; 24];
    let goes = |person, partner| eats(hungry(&rows, person, partner, 5, (16, 12)));
    assert!(goes(20, 19) && goes(20, 3), "the person needs nothing");
    assert!(!goes(20, 20), "nor does he");
    assert!(!goes(12, 14) && !goes(5, 6) && !goes(18, 15), "it is the person's");
    assert!(goes(18, 6), "he is much worse off");
}

#[test]
fn food_is_no_reason_to_get_lost_or_hurt() {
    let mut wall = vec![WIDE; 24];
    wall[12] = "##############################..........";
    assert!(!eats(hungry(&wall, 20, 5, 10, (11, 14))));
    assert!(!eats(hungry(&[WIDE; 24], 20, 5, 10, (30, 10))));
    let mut w = hungry(&[WIDE; 24], 20, 5, 10, (14, 13));
    let (x, y) = at_cell(15, 13);
    w.add_monster(x, y);
    (w.monsters[0].speed, w.monsters[0].health) = (0, 5000);
    assert!(!eats(w));
}

#[test]
fn of_two_partners_the_hurt_one_goes_for_food() {
    let mut w = hungry(&[WIDE; 24], 20, 20, 5, (15, 10));
    w.add_player(Control::Partner);
    put(&mut w, 2, 9, 11);
    (w.players[2].health, w.players[2].most, w.players[2].wisdom) = (10, 20, 5);
    for _ in 0..150 {
        let inputs = [STILL, partner::think(&w, 1), partner::think(&w, 2)];
        w.step(&inputs);
    }
    assert_eq!((w.players[1].health, w.players[2].health), (20, 15));
}
