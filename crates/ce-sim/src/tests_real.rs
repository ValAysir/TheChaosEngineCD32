//! Plays the real levels. Needs CHAOS_DATA; run with `--release`, it is slow otherwise.
//!
//! One person, moving with their real size, is somewhere on the level. They can go anywhere
//! that does not touch a live trigger, shoot whatever a bullet would really reach from there,
//! step on one of the triggers in reach, or take a teleporter. Monsters are left out,
//! except that one whose death matters can be shot.

use super::*;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shot {
    Node(usize),
    Scenery(i32, i32),
    Monster(usize),
}

/// What a person might do next, and where they would stand.
struct Choices {
    treads: Vec<Actor>,
    shots: Vec<(Shot, Actor)>,
    doors: Vec<(Exit, Actor)>,
}

fn live_triggers(w: &World) -> BTreeSet<(i32, i32)> {
    let cells = w.scenery.contents.triggers.iter().map(|t| (t.x.into(), t.y.into()));
    cells.filter(|&(x, y)| w.steps_on(x, y).is_some()).collect()
}

fn strikes(w: &World, from: &Actor, dir: Dir8) -> Option<Shot> {
    let ((cx, cy), (dx, dy)) = (from.centre(), dir.step());
    let close = (0..=tuning::MUZZLE).map(|d| (cx + dx * d, cy + dy * d));
    let flight = (1..i32::from(tuning::BULLET_LIFE)).map(|n| tuning::MUZZLE + n * tuning::BULLET_SPEED);
    for (x, y) in close.chain(flight.map(|d| (cx + dx * d, cy + dy * d))) {
        let wall = w.map.stops_shot(x, y, from.height);
        if let Some(i) = w.monsters.iter().position(|m| (m.event != 0 || m.kind == baron::BARON) && !(wall && m.moves()) && !m.is_beyond(from.height) && m.is_hit(x, y)) {
            return Some(Shot::Monster(i));
        }
        if wall {
            let target = w.scenery.target(&w.map, x, y, from.height);
            return target.map(|_| Shot::Scenery(x.div_euclid(16), y.div_euclid(16)));
        }
        if let Some(i) = w.nodes.iter().position(|n| !n.is_beyond(from.height) && n.is_hit(x, y)) {
            return Some(Shot::Node(i));
        }
    }
    None
}

fn choices(w: &World) -> Choices {
    let live = live_triggers(w);
    let start = w.players[0].body.clone();
    let (width, depth) = w.map.pixel_size();
    let index = |a: &Actor| (((a.y + 32) * (width + 64) + a.x + 32) * 4 + i32::from(a.height)) as usize;
    let mut seen = vec![false; ((width + 64) * (depth + 64) * 4) as usize];
    seen[index(&start)] = true;
    let mut todo = VecDeque::from([start]);
    let (mut treads, mut shots, mut doors) = (Vec::new(), Vec::new(), Vec::new());
    let mut trodden = BTreeSet::new();
    let mut struck = BTreeSet::new();
    while let Some(at) = todo.pop_front() {
        let on: Vec<_> = cells_under(&at, (0, 0)).into_iter().filter(|c| live.contains(c)).collect();
        let (left, top) = (at.x + 8, at.y + 16);
        if !on.is_empty() {
            if trodden.insert(on) {
                treads.push(at);
            }
            continue;
        }
        // Every eighth pixel is plenty for finding a line of fire.
        if (left + top) % 8 == 0 && top % 8 == 0 {
            for dir in Dir8::ALL {
                if let Some(shot) = strikes(w, &at, dir).filter(|&s| struck.insert(s)) {
                    shots.push((shot, at.clone()));
                }
            }
        }
        for dir in [Dir8::N, Dir8::E, Dir8::S, Dir8::W] {
            let mut next = at.clone();
            next.walk_while(&w.map, dir, 2, |from, to| node::clear_of(&w.nodes, from, to));
            if (next.x, next.y) == (at.x, at.y) {
                // Something in the way: perhaps a doorway.
                for (x, y) in cells_under(&at, dir.step()) {
                    if let Some(exit) = w.scenery.exit_at(&w.map, x, y) {
                        if doors.iter().all(|(e, _)| *e != exit) {
                            doors.push((exit, at.clone()));
                        }
                    }
                }
            }
            if !std::mem::replace(&mut seen[index(&next)], true) {
                todo.push_back(next);
            }
        }
    }
    Choices { treads, shots, doors }
}

/// Whether a monster is somewhere that a person can get to.
fn within(area: &BTreeSet<(i32, i32, u8)>, m: &Monster) -> bool {
    let (x, y, h) = m.body.cell();
    area.contains(&(x, y, h)) || area.contains(&(x - 1, y, h))
}

fn struck_not(c: &Choices, i: usize) -> bool {
    c.shots.iter().all(|(s, _)| *s != Shot::Monster(i))
}

/// Plays with choices made by `seed`. Careful people shoot all they can before moving on.
fn plays_through(mut w: World, mut seed: u32, careful: bool) -> bool {
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % n
    };
    // Going round and round by teleporter is no progress.
    let mut rides = 0;
    let mut log: Vec<String> = Vec::new();
    for _ in 0..600 {
        w.empty_dens();
        let here = w.players[0].body.cell();
        // Falling here must not mean coming back somewhere cut off from here.
        let mut fallen = w.clone();
        fallen.players[0].out = true;
        fallen.go_back();
        let back = fallen.players[0].body.cell();
        assert!(back == here || w.map.walkable(&fallen.players[0].body).contains(&here), "{back:?} to {here:?}");
        if w.won {
            return true;
        }
        let mut c = choices(&w);
        if c.doors.iter().any(|(e, _)| e.level > w.scenery.letter) {
            return true;
        }
        // Those that dens send out come by themselves, if there is a way.
        let area = w.map.walkable(&w.players[0].body);
        for (i, m) in w.monsters.iter().enumerate() {
            if m.den.is_some() && m.event != 0 && m.can_be_hit() && within(&area, m) && struck_not(&c, i) {
                c.shots.push((Shot::Monster(i), w.players[0].body.clone()));
            }
        }
        c.doors.retain(|(e, _)| e.level == w.scenery.letter && rides < 15);
        let others = if careful && !c.shots.is_empty() { 0 } else { c.treads.len() + c.doors.len() };
        if c.shots.len() + others == 0 {
            println!("  stuck at {here:?}, entrances {:?}: {}", w.scenery.visits, log.join(" "));
            return false;
        }
        let n = pick(c.shots.len() + others);
        if let Some((shot, at)) = c.shots.get(n) {
            log.push(format!("{shot:?}"));
            w.players[0].body = at.clone();
            match *shot {
                Shot::Node(i) => {
                    while !w.nodes[i].active() {
                        w.hit_node(i, None);
                    }
                }
                Shot::Scenery(x, y) => {
                    while let Some(target) = w.scenery.target(&w.map, x * 16, y * 16, at.height) {
                        w.hit_target(target, 1);
                    }
                }
                Shot::Monster(i) => w.monsters[i].health = 0,
            }
        } else if let Some(at) = c.treads.get(n - c.shots.len()) {
            log.push(format!("to {:?}", at.cell()));
            w.players[0].body = at.clone();
            w.tread();
        } else {
            rides += 1;
            log.push("by door".into());
            let (_, at) = &c.doors[n - c.shots.len() - c.treads.len()];
            w.players[0].body = at.clone();
            for dir in Dir8::ALL {
                w.leave(0, dir);
            }
        }
        w.bury();
        // The rest do not matter here.
        w.monsters.retain(|m| m.den.is_none() || m.event != 0 || m.kind == baron::BARON);
    }
    false
}

#[test]
#[ignore]
fn real_levels_can_be_played_through() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut never = Vec::new();
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let world = || World::open(&level, letter, contents.clone(), 0);
        // G has many ways to shut oneself out; people go about it with more sense.
        let tries = if letter == 'G' { 40 } else { 8 };
        let won = (0..tries).position(|n| plays_through(world(), n * 7919 + 1, n % 2 == 0));
        println!("{letter}: {won:?}");
        if won.is_none() {
            never.push(letter);
        }
    }
    assert_eq!(never, []);
}

/// A hard game has more monsters on every level, none of them stuck, and most of them get about.
#[test]
#[ignore]
fn a_hard_game_on_real_levels() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut slowest = std::time::Duration::ZERO;
    for letter in 'A'..='P' {
        let world = |difficulty| {
            let mut w = World::open(&data.level(letter).unwrap(), letter, data.contents(letter).unwrap(), 0);
            w.add_player(Control::Partner);
            w.add_player(Control::Partner);
            w.set_party(Party { difficulty, ..Party::new([200; 3], 3) });
            (0..3).for_each(|i| w.set_weapon(i, data.weapon(i).unwrap()));
            w
        };
        let count = |w: &World| (w.monsters.len(), w.dens.iter().filter_map(den::DenState::left).map(usize::from).sum::<usize>(), w.dens.iter().filter(|d| d.left().is_none()).count());
        let (normal, mut hard) = (world(Difficulty::Normal), world(Difficulty::Hard));
        println!("{letter}: {:?} {:?}", count(&normal), count(&hard));
        assert!(hard.monsters.len() > normal.monsters.len() || normal.monsters.iter().all(|m| !m.moves() || m.event != 0), "{letter}");
        for t in 0..3000 {
            hard.players.iter_mut().for_each(|p| p.health = 200);
            let mut inputs = [partner::think(&hard, 0), partner::think(&hard, 1), partner::think(&hard, 2)];
            inputs[0].walk = Some(Dir8::ALL[t / 50 * 5 % 8]);
            let start = std::time::Instant::now();
            hard.step(&inputs);
            slowest = slowest.max(start.elapsed());
            for m in hard.monsters.iter().filter(|m| m.moves()) {
                assert!(hard.map.fits(&m.body).is_some(), "{letter}: {m:?} is stuck in something");
            }
        }
    }
    println!("slowest tick {slowest:?}");
    assert!(slowest.as_millis() < 10);
}

/// What the monsters do to someone who walks and shoots like the computer's character,
/// and how long a tick takes at its worst.
#[test]
#[ignore]
fn monsters_on_real_levels() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut slowest = std::time::Duration::ZERO;
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let mut lines = Vec::new();
        for (n, object) in contents.objects.iter().enumerate().filter(|(_, o)| o.kind != NODE && o.health > 0) {
            // Someone stands near each monster in turn and fights it.
            let mut w = World::open(&level, letter, contents.clone(), 0);
            w.add_player(Control::Partner);
            w.set_party(Party::new([25, 25], 3));
            w.set_weapon(0, data.weapon(4).unwrap());
            w.set_weapon(1, data.weapon(0).unwrap());
            let Some(at) = w.monsters.iter().find(|m| (m.body.x - i32::from(object.x)).abs() < 24 && (m.body.y - i32::from(object.y)).abs() < 40) else {
                continue;
            };
            let mut place = at.body.clone();
            for dir in [Dir8::S, Dir8::SE, Dir8::W, Dir8::N] {
                place.walk(&w.map, dir, 40);
            }
            w.map.settle(&mut place);
            for p in &mut w.players {
                p.body = place.clone();
            }
            let before = w.monsters.len();
            let mut deaths = 0;
            for _ in 0..500 {
                let mut inputs = [partner::think(&w, 0), partner::think(&w, 1)];
                inputs[0].walk = None;
                let start = std::time::Instant::now();
                let lives = w.players[0].lives;
                w.step(&inputs);
                slowest = slowest.max(start.elapsed());
                deaths += u8::from(w.players[0].lives < lives);
                for m in w.monsters.iter().filter(|m| m.moves()) {
                    assert!(w.map.fits(&m.body).is_some(), "{letter} {n}: {m:?} is stuck in something");
                }
            }
            lines.push((object.kind, before - w.monsters.len(), deaths, w.players[0].health));
        }
        println!("{letter}: {lines:?}");
    }
    println!("slowest tick {slowest:?}");
}

/// Everything that hunts finds its way to someone who stands still.
#[test]
#[ignore]
fn monsters_find_people_on_real_levels() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let (mut tried, mut lost) = (0, 0);
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let whole = World::open(&level, letter, contents, 0);
        for i in 0..whole.monsters.len() {
            let hunter = whole.monsters[i].clone();
            if !matches!(hunter.kind, 0 | 3 | 11 | 16 | 20 | 21 | 23 | 27) || hunter.speed == 0 {
                continue;
            }
            // Places some way off, by the way it would have to come.
            let trail = trail::Trail::new(&whole.map, &whole.nodes, std::iter::once(&hunter.body));
            let (x, y, _) = hunter.body.cell();
            let around = (-14..=14).flat_map(|dy| (-14..=14).map(move |dx| (x + dx, y + dy)));
            let far = around.filter_map(|(x, y)| {
                let person = Actor::player(&whole.map, (x * 16 - tuning::BOX.0, y * 16 - tuning::BOX.1));
                let fits = whole.map.fits(&person).is_some() && !whole.nodes.iter().any(|n| n.blocks((person.x, person.y)));
                let steps = trail.from(&whole.map, person.cell()).filter(|_| fits)?;
                (8..=14).contains(&steps).then_some(person)
            });
            for person in far.step_by(9) {
                let mut w = whole.clone();
                w.monsters = vec![hunter.clone()];
                w.monsters[0].awake = true;
                w.players[0].body = person.clone();
                tried += 1;
                let there = (0..900).any(|_| {
                    w.step(&[]);
                    w.players[0].health < 20 || w.monsters.is_empty() || w.sights.iter().any(|s| s.kind == SightKind::Hit)
                });
                if !there {
                    lost += 1;
                    let m = &w.monsters[0].body;
                    println!("{letter} {i} kind {} at {:?} {:?} person {:?}", hunter.kind, (m.x, m.y), m.cell(), person.cell());
                }
            }
        }
    }
    println!("{lost} lost of {tried}");
    assert!(tried > 500 && lost * 200 < tried, "{lost} of {tried}");
}

/// Somebody stands by every den in turn, awake at once, and fights what comes out.
#[test]
#[ignore]
fn dens_on_real_levels() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut slowest = std::time::Duration::ZERO;
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let (mut fights, mut quiet, mut deaths, mut hurt, mut most) = (0, Vec::new(), 0, 0, 0);
        for thing in contents.things.iter().filter(|t| t.den.is_some()) {
            let mut w = World::open(&level, letter, contents.clone(), 0);
            w.add_player(Control::Partner);
            let member = |character| Member { power: (letter as u8 - b'A').min(9), ..Member::plain(data.stamina(character).unwrap(), 3) };
            w.set_party(Party { members: [member(4), member(0)].into(), treasure: 0, ..Party::default() });
            w.set_weapon(0, data.weapon(4).unwrap());
            w.set_weapon(1, data.weapon(0).unwrap());
            w.monsters.clear();
            let mut place = Actor::new(&w.map, (i32::from(thing.x) * 16 + 8, i32::from(thing.y) * 16 + 64));
            w.map.settle(&mut place);
            for p in &mut w.players {
                p.body = place.clone();
            }
            w.raise(thing.wakes_on);
            for p in &mut w.players {
                p.body = place.clone();
            }
            w.changed();
            fights += 1;
            let before = (w.next_id, w.nodes.len());
            let kind = thing.den.unwrap().sends.kind;
            let (mut came, mut lives) = (false, w.players[0].lives);
            for _ in 0..500 {
                let mut inputs = [partner::think(&w, 0), partner::think(&w, 1)];
                inputs[0].walk = None;
                let start = std::time::Instant::now();
                w.step(&inputs);
                slowest = slowest.max(start.elapsed());
                came |= w.next_id > before.0 || w.nodes.len() > before.1;
                deaths += i32::from(w.players[0].lives < lives);
                lives = w.players[0].lives;
                most = most.max(w.monsters.len());
                for m in w.monsters.iter().filter(|m| m.moves()) {
                    assert!(w.map.fits(&m.body).is_some(), "{letter}: {m:?} is stuck in something");
                }
            }
            hurt += i32::from(w.players[0].most - w.players[0].health);
            if !came {
                quiet.push((thing.x, thing.y, kind));
            }
        }
        println!("{letter}: {fights} dens, {deaths} falls, {hurt} stamina lost, {most} at most, quiet {quiet:?}");
    }
    println!("slowest tick {slowest:?}");
}

/// On his own level, to someone who keeps still at a distance.
#[test]
#[ignore]
fn the_baron_is_dangerous_on_his_level() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let world = World::open(&data.level('P').unwrap(), 'P', data.contents('P').unwrap(), 0);
    let (mut tried, mut safe) = (0, Vec::new());
    for (dx, dy) in (-8..=8).flat_map(|x| (-6..=6).map(move |y| (x * 16, y * 14))) {
        let mut w = world.clone();
        w.raise(16);
        w.players[0].body = Actor::player(&w.map, (34 * 16 + dx, 31 * 16 + dy));
        if w.map.fits(&w.players[0].body).is_none() || w.players[0].body.height != 3 {
            continue;
        }
        let place = w.players[0].body.clone();
        tried += 1;
        let hurt = (0..700).any(|_| {
            w.step(&[]);
            assert!(w.players[0].body.x == place.x || w.players[0].health < 20);
            w.players[0].health < 20
        });
        if !hurt {
            safe.push((dx, dy));
        }
    }
    println!("{} safe of {tried}: {safe:?}", safe.len());
    assert!(tried > 60 && safe.is_empty(), "{safe:?}");
}

/// Cells still showing a den's own pictures, though neither the map nor any event put them there.
fn left_behind(w: &World, thing: &ce_data::contents::Thing) -> Vec<(i32, i32)> {
    let c = &w.scenery.contents;
    let den = thing.den.unwrap();
    let shown = [den.open, den.shut].into_iter().flatten().filter_map(|l| match l {
        ce_data::contents::Broken::Stamp(n) => c.stamps.get(usize::from(n)),
        _ => None,
    });
    let mut left = Vec::new();
    for stamp in shown {
        for (n, cell) in stamp.iter().enumerate() {
            let (x, y) = (i32::from(thing.x) + n as i32 % 3, i32::from(thing.y) + n as i32 / 3);
            if cell.is_some() && w.map.cell(x, y) == *cell && w.scenery.laid().cell(x, y) != *cell && !left.contains(&(x, y)) {
                left.push((x, y));
            }
        }
    }
    left
}

#[test]
#[ignore]
fn dens_disappear_on_real_levels() {
    use ce_data::contents::Broken;
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut bad = Vec::new();
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let fresh = World::open(&level, letter, contents.clone(), 0);
        // All of them used up, in one go.
        let mut w = fresh.clone();
        for t in contents.things.iter() {
            w.raise(t.wakes_on);
            w.empty_dens();
        }
        for t in contents.things.iter().filter(|t| t.den.is_some_and(|d| d.spent == Some(Broken::Bare) && d.count.is_some())) {
            let left = left_behind(&w, t);
            if !left.is_empty() {
                bad.push(format!("{letter} spent {:?} left {left:?}", (t.x, t.y)));
            }
        }
        // Each broken at every moment of its work.
        for (i, t) in contents.things.iter().enumerate().filter(|(_, t)| t.den.is_some() && t.broken == Broken::Bare) {
            for ticks in [0, 5, 15, 30, 200] {
                let mut w = fresh.clone();
                w.players[0].body.x = i32::from(t.x) * 16 + 64;
                w.players[0].body.y = i32::from(t.y) * 16 + 64;
                w.map.settle(&mut w.players[0].body.clone());
                w.players[0].immune = 255;
                w.raise(t.wakes_on);
                for _ in 0..ticks {
                    w.tend_dens();
                }
                for _ in 0..t.strength {
                    w.hit_target(Target::Thing(i), 1);
                }
                w.tend_dens();
                let left = left_behind(&w, t);
                if !left.is_empty() {
                    bad.push(format!("{letter} broken after {ticks} {:?} left {left:?}", (t.x, t.y)));
                }
            }
        }
    }
    println!("{} left behind", bad.len());
    assert!(bad.is_empty(), "{:#?}", &bad[..bad.len().min(30)]);
}

fn real_kit(data: &ce_data::GameData, c: usize) -> Kit {
    Kit {
        stamina: data.stamina(c).unwrap(),
        growth: data.growth(c).unwrap(),
        abilities: data.abilities(c).unwrap(),
        weapon: data.weapon(c).unwrap(),
    }
}

/// From A to P with most of the money there is, buying all that it is good for.
#[test]
#[ignore]
fn money_lasts_through_the_game() {
    use crate::interlude::{Item, Phase};
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let prices = data.prices().unwrap();
    for people in [[0, 3], [1, 5], [4, 2]] {
        let kits = people.map(|c| real_kit(&data, c));
        let mut party = Party::of([&kits[0], &kits[1]], 3);
        for letter in 'A'..='O' {
            let mut w = World::open(&data.level(letter).unwrap(), letter, data.contents(letter).unwrap(), 0);
            w.add_player(Control::Partner);
            w.set_party(party);
            for (i, kit) in kits.iter().enumerate() {
                w.set_kit(i, kit.clone());
            }
            let contents = &w.scenery.contents;
            let worth = |cell: u16| match contents.kinds[usize::from(cell & 0x1FF) - ce_data::FIRST_PICKUP].effect {
                Effect::Treasure(n) => u32::from(n),
                _ => 0,
            };
            let lying: u32 = contents.pickups.iter().map(|p| worth(p.cell)).sum();
            let coins: u32 = w.monsters.iter().filter(|m| contents.leaves_coin[usize::from(m.kind)]).map(|m| if m.is_small() { 5 } else { 10 }).sum();
            w.treasure = (lying + coins) * 7 / 10;
            let mut it = Interlude::after(&w, letter, prices);
            let press = Input { fire: true, ..Input::default() };
            for t in 0..20_000 {
                if it.done() {
                    break;
                }
                let before = it.party();
                let money = |p: Party| p.members[0].money + p.members[1].money;
                let towards = match it.phase() {
                    Phase::Shop(_) if it.cursor() != Item::All && it.said().is_none() => Input { walk: Some(Dir8::S), ..Input::default() },
                    Phase::Shop(_) if it.said().is_some_and(|(_, r)| r.is_err()) => Input { back: true, ..Input::default() },
                    _ => press,
                };
                it.step(&[if t % 2 == 0 { towards } else { Input::default() }]);
                assert!(money(it.party()) <= money(before));
            }
            assert!(it.done(), "{letter}");
            party = it.party();
            println!("{people:?} {letter}: {} lying, {coins} in coins; {:?}", lying, party.members.map(|m| (m.skill, m.stamina, m.speed, m.power, m.money)));
        }
        let end = party.members;
        assert!(end.iter().all(|m| m.skill >= 4), "too poor: {end:?}");
        assert!(end.iter().any(|m| m.skill < 10 || m.money < 3000), "too rich: {end:?}");
    }
}

/// Every ability on every level, with people who press everything.
#[test]
#[ignore]
fn abilities_on_real_levels() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut seed = 7;
    let mut slowest = std::time::Duration::ZERO;
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let whole = World::open(&level, letter, contents, 0);
        let (mut ends, mut nodes) = (0, 0);
        for (n, ability) in Ability::ALL.into_iter().enumerate() {
            let mut w = whole.clone();
            w.add_player(Control::Partner);
            for i in 0..2 {
                let mut kit = real_kit(&data, (n + i) % 6);
                kit.abilities = vec![ability];
                w.set_kit(i, kit);
                (w.players[i].owned, w.players[i].most, w.players[i].health) = (1, 90, 90);
            }
            // Near something that matters, if there is any such.
            let place = w.nodes.get(n % w.nodes.len().max(1)).map(|n| (n.x - 8, n.y + 40));
            if let Some(at) = place {
                let mut body = Actor::new(&w.map, at);
                w.map.settle(&mut body);
                w.players[0].body = body.clone();
                w.players[1].body = body;
            }
            for t in 0..700u32 {
                for p in &mut w.players {
                    p.special = 3;
                }
                let r = chance::pick(&mut seed, 64);
                let walk = Dir8::ALL[(t / 40 + n as u32) as usize % 8];
                let person = Input { walk: (r < 50).then_some(walk), fire: r % 4 != 0, special: t % 90 < 3, switch: r == 9, ..Input::default() };
                let mut other = partner::think(&w, 1);
                other.special |= t % 110 == 50;
                let before = w.scenery.contents.triggers.len();
                let start = std::time::Instant::now();
                w.step(&[person, other]);
                slowest = slowest.max(start.elapsed());
                assert_eq!(before, w.scenery.contents.triggers.len());
                assert!(w.gadgets.len() <= tuning::MOST_GADGETS);
                for p in w.players.iter().filter(|p| p.standing()) {
                    assert!(w.map.fits(&p.body).is_some(), "{letter} {ability:?} {t}: {:?}", p.body);
                }
                for m in w.monsters.iter().filter(|m| m.moves()) {
                    assert!(w.map.fits(&m.body).is_some(), "{letter} {ability:?} {t}: {m:?}");
                }
            }
            ends += u8::from(w.finished.is_some() || w.over || w.won);
            nodes += w.nodes.iter().filter(|n| n.active()).count();
        }
        println!("{letter}: {ends} ended, {nodes} nodes started");
    }
    println!("slowest tick {slowest:?}");
}

/// Whichever way people go, in whatever order they shoot and pick things up, and by whichever
/// door they came: they can always still finish the level. DEAD_ENDS says how many tries per
/// door, LEVELS which levels.
#[test]
#[ignore]
fn real_levels_have_no_dead_ends() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let tries = std::env::var("DEAD_ENDS").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    let levels = std::env::var("LEVELS").unwrap_or_else(|_| ('A'..='P').collect());
    let mut lost = Vec::new();
    for letter in levels.chars() {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        let mut doors = BTreeSet::from([0]);
        if letter > 'A' {
            let before = data.contents((letter as u8 - 1) as char).unwrap();
            doors.extend(before.exits.iter().filter(|e| e.level == letter).map(|e| usize::from(e.entrance)));
        }
        for door in doors {
            let fails = (0..tries).filter(|n| !plays_through(World::open(&level, letter, contents.clone(), door), n * 7919 + 1, false)).count();
            println!("{letter} by door {door}: {fails} of {tries} lost");
            if fails > 0 {
                lost.push((letter, door));
            }
        }
    }
    assert_eq!(lost, []);
}

/// The first barrier of O: pylons on both sides until one of the targets in the room is hit.
#[test]
#[ignore]
fn the_first_barrier_of_the_third_level() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let mut w = World::open(&data.level('O').unwrap(), 'O', data.contents('O').unwrap(), 0);
    let pylons = |w: &World| w.monsters.iter().filter(|m| m.pylon().is_some()).map(|m| (m.body.y / 16, m.shot() > 0)).collect::<Vec<_>>();
    assert_eq!(pylons(&w).len(), 10);
    assert!(pylons(&w).iter().all(|p| p.1));
    // They stand in the way, whether they shoot or not, and there is room between them.
    let stands = |w: &World| {
        let at = |x: i32| w.map.fits(&Actor::player(&w.map, (x * 16, 56 * 16))).is_some();
        (25..34).filter(|&x| at(x)).collect::<Vec<_>>()
    };
    assert_eq!(stands(&w), [27, 28, 29, 30, 31]);
    let shut = |w: &World| w.map.cell(30, 56).unwrap() >> 9 & 3 == 0;
    let targets = |w: &World| [(12, 61), (10, 64), (10, 58), (7, 66), (7, 56), (4, 64), (4, 58), (2, 61)].iter().filter(|&&(x, y)| w.map.is_solid(x * 16, y * 16)).count();
    assert!(shut(&w) && targets(&w) == 0);
    w.players[0].body = Actor::player(&w.map, (7 * 16, 60 * 16));
    let mut most = 0;
    for _ in 0..400 {
        w.step(&[Input::default()]);
        most = most.max(targets(&w));
    }
    assert!(most > 0 && shut(&w), "{most}");
    let hit = loop {
        w.step(&[Input::default()]);
        if let Some(hit) = w.scenery.target(&w.map, 12 * 16 + 8, 61 * 16 + 8, 1) {
            break hit;
        }
    };
    for _ in 0..7 {
        w.hit_target(hit, 8);
    }
    assert!(!shut(&w) && targets(&w) == 0);
    assert_eq!(pylons(&w).iter().filter(|p| !p.1).count(), 2);
    assert_eq!(stands(&w), [27, 28, 29, 30, 31]);
    w.start_again();
    assert_eq!(stands(&w), [27, 28, 29, 30, 31]);
}

/// What people ran into: the last node of B seen from above, and the two blocks before the end
/// of D, of which either can be had but not both, and which bar the way till then.
#[test]
#[ignore]
fn blocks_and_a_sunken_node_on_real_levels() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    let open = |letter| World::open(&data.level(letter).unwrap(), letter, data.contents(letter).unwrap(), 0);
    let w = open('B');
    let node = w.nodes.iter().find(|n| (n.x / 16, n.y / 16) == (118, 13)).unwrap();
    assert!(!node.in_pit && node.is_beyond(2) && !node.is_beyond(1));
    for (first, other) in [(89, 92), (92, 89)] {
        let mut w = open('D');
        let north = |w: &World| {
            let at = Actor { height: 1, ..Actor::player(&w.map, (91 * 16, 23 * 16)) };
            w.map.walkable(&at).contains(&(91, 17, 1))
        };
        assert!(!north(&w), "neither block may be walked round");
        let shoot = |w: &mut World, x: i32| {
            for _ in 0..20 {
                if let Some(target) = w.scenery.target(&w.map, x * 16 + 8, 22 * 16 + 8, 1) {
                    w.hit_target(target, 1);
                }
            }
        };
        shoot(&mut w, first);
        assert!(north(&w), "{first} is gone");
        let before = w.map.cell(other, 22);
        shoot(&mut w, other);
        assert_eq!(w.map.cell(other, 22), before, "{other} is rock now");
    }
}
