//! What is different, or could go wrong, with three characters.

use super::interlude::{Item, Phase};
use super::test_maps::*;
use super::tests_level::{contents, put};
use super::*;
use ce_data::shop::Prices;
use Control::{Human, Partner};

const NOTHING: Input = Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None };
const FIRE: Input = Input { fire: true, ..NOTHING };
const BACK: Input = Input { special: true, ..NOTHING };

fn field(controls: [Control; 3]) -> World {
    let row = ".".repeat(80);
    let mut w = World::open(&level(&vec![row.as_str(); 80]), 'B', contents((40, 40)), 0);
    w.add_player(controls[1]);
    w.add_player(controls[2]);
    w.set_party(Party::new([60, 60, 60], 3));
    w.set_control(0, controls[0]);
    put(&mut w, 0, 40, 40);
    put(&mut w, 1, 42, 40);
    put(&mut w, 2, 44, 40);
    w
}

fn thinking(w: &World, people: [Input; 3]) -> [Input; 3] {
    std::array::from_fn(|i| if w.players()[i].control == Partner { partner::think(w, i) } else { people[i] })
}

fn offset(w: &World, a: usize, b: usize) -> (i32, i32) {
    let (a, b) = (&w.players()[a].body, &w.players()[b].body);
    (a.x - b.x, a.y - b.y)
}

#[test]
fn there_are_never_four() {
    let mut w = field([Human; 3]);
    assert_eq!((w.add_player(Partner), w.players().len()), (None, 3));
}

#[test]
fn three_people_stay_on_one_screen() {
    let mut w = field([Human; 3]);
    let go = |dir| Input { walk: Some(dir), ..NOTHING };
    let mut seed = 5u32;
    for t in 0..6000 {
        if t % 40 == 0 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        }
        let way = |i: u32| go(Dir8::ALL[(seed >> (8 + 4 * i) & 7) as usize]);
        w.step(&[way(0), way(1), way(2)]);
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let (x, y) = offset(&w, a, b);
            assert!(x.abs() <= tuning::MAX_APART.0 && y.abs() <= tuning::MAX_APART.1, "{t}: {x} {y}");
        }
        let (vx, vy) = w.view_of(tuning::ROOM);
        for p in w.players() {
            assert!((-8..=tuning::ROOM.0 - 24).contains(&(p.body.x - vx)) && (-16..=tuning::ROOM.1 - 32).contains(&(p.body.y - vy)), "{t}");
        }
    }
}

#[test]
fn two_partners_share_the_work() {
    let mut w = field([Human, Partner, Partner]);
    put(&mut w, 1, 36, 40);
    put(&mut w, 2, 44, 40);
    // One monster beside each.
    let y = w.players()[0].body.y;
    w.add_monster(31 * 16, y);
    w.add_monster(49 * 16, y);
    let [_, one, two] = thinking(&w, [NOTHING; 3]);
    assert_eq!((one.aim, two.aim), (Some(Dir8::W), Some(Dir8::E)));
    // With one monster only, both go for it.
    w.monsters.pop();
    let [_, one, two] = thinking(&w, [NOTHING; 3]);
    assert_eq!((one.aim, two.aim.is_some() || two.walk.is_some()), (Some(Dir8::W), true));
}

#[test]
fn partners_do_not_stand_in_each_other() {
    let mut w = field([Human, Partner, Partner]);
    let mut together = 0;
    for t in 0..2000 {
        // Round a square, with a rest at each corner.
        let walk = Some([Dir8::E, Dir8::S, Dir8::W, Dir8::N][t / 200 % 4]).filter(|_| t % 200 < 100);
        let inputs = thinking(&w, [Input { walk, ..NOTHING }, NOTHING, NOTHING]);
        w.step(&inputs);
        let near = |a, b| offset(&w, a, b).0.abs().max(offset(&w, a, b).1.abs());
        if t % 200 == 199 {
            for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                assert!(near(a, b) >= 12 && near(a, b) < 140, "{t}: {a} {b} {}", near(a, b));
            }
        }
        together += u32::from(near(1, 2) < 8);
    }
    assert!(together < 200, "{together} ticks in one place");
}

#[test]
fn an_order_goes_to_the_nearer_one_with_power() {
    let mut w = field([Human, Partner, Partner]);
    assert_eq!(w.ordered(0), Some(1), "the nearer, if neither has any");
    w.players[2].special = 1;
    assert_eq!(w.ordered(0), Some(2));
    w.players[1].special = 1;
    assert_eq!(w.ordered(0), Some(1));
    w.players[1].out = true;
    assert_eq!(w.ordered(0), Some(2));
    w.players[2].out = true;
    assert_eq!(w.ordered(0), None);
}

#[test]
fn whoever_is_left_goes_on() {
    let fall = |w: &mut World, i: usize| {
        (w.players[i].immune, w.players[i].health) = (0, 1);
        w.harm(i, 5);
        w.step(&[]);
    };
    // The one person has no life left; a partner gives one.
    let mut w = field([Human, Partner, Partner]);
    w.players[0].lives = 1;
    fall(&mut w, 0);
    assert!(!w.game_over());
    assert_eq!(w.players().iter().map(|p| p.lives).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(w.players().iter().all(Player::standing));
    // Two people have fallen and wait; the third one goes on, and the picture with them.
    let mut w = field([Human; 3]);
    fall(&mut w, 0);
    fall(&mut w, 1);
    assert_eq!(w.players().iter().map(Player::standing).collect::<Vec<_>>(), [false, false, true]);
    let (vx, _) = w.view();
    assert_eq!(vx + tuning::SEEN.0 / 2, w.players()[2].body.x + 16);
    // Nobody is left.
    let mut w = field([Human; 3]);
    for i in 0..3 {
        w.players[i].lives = 1;
    }
    for i in 0..3 {
        assert!(!w.game_over(), "{i}");
        fall(&mut w, i);
    }
    assert!(w.game_over());
}

const PRICES: Prices = Prices { life: 500, skill: 10, stamina: 10, speed: 10, wisdom: 10, weapon: 10, special: 10, abilities: [10; 14] };

/// After a level on which that much was found, and nobody has done anything.
fn between(controls: [Control; 3], treasure: u32, change: impl Fn(&mut Party)) -> Interlude {
    let mut w = field(controls);
    let mut party = Party::new([25; 3], 3);
    party.treasure = treasure;
    change(&mut party);
    w.set_party(party);
    let mut it = Interlude::after(&w, 'B', PRICES);
    wait(&mut it);
    it
}

fn wait(it: &mut Interlude) {
    for _ in 0..60 {
        it.step(&[NOTHING; 3]);
    }
}

fn press(it: &mut Interlude, who: usize, input: Input) {
    let mut inputs = [NOTHING; 3];
    inputs[who] = input;
    it.step(&inputs);
    wait(it);
}

#[test]
fn each_of_three_gets_what_each_of_two_would() {
    let it = between([Human, Partner, Partner], 100, |_| {});
    assert_eq!((it.treasure(), it.shares()), (150, [50, 50, 50].into()));
    let it = between([Human, Partner, Partner], 101, |_| {});
    assert_eq!((it.treasure(), it.shares()), (151, [51, 50, 50].into()));
}

#[test]
fn three_people_share_by_what_they_did() {
    let mut w = field([Human; 3]);
    w.treasure = 100;
    for (i, score) in [100, 0, 200].into_iter().enumerate() {
        w.players[i].score = score;
    }
    let it = Interlude::after(&w, 'B', PRICES);
    assert_eq!(it.shares(), [50, 0, 100]);
}

#[test]
fn several_are_bought_back_one_by_one() {
    let mut it = between([Human, Partner, Partner], 0, |p| {
        (p.members[1].lives, p.members[2].lives) = (0, 0);
        (p.members[0].money, p.members[1].money, p.members[2].money) = (700, 100, 450);
    });
    press(&mut it, 0, FIRE);
    assert_eq!(it.phase(), Phase::Revive(1));
    press(&mut it, 0, FIRE);
    // His own hundred, then four hundred from whoever had most.
    assert_eq!([0, 1, 2].map(|i| it.member(i).money), [300, 0, 450]);
    assert_eq!(it.phase(), Phase::Revive(2));
    press(&mut it, 0, FIRE);
    assert_eq!([0, 1, 2].map(|i| (it.member(i).money, it.member(i).lives)), [(250, 3), (0, 1), (0, 1)]);
    for i in 0..3 {
        assert_eq!(it.phase(), Phase::Shop(i));
        press(&mut it, 0, BACK);
    }
    assert!(it.done());
}

#[test]
fn everyone_shops_for_themselves() {
    let mut it = between([Human, Partner, Human], 0, |p| p.members.iter_mut().for_each(|m| m.money = 100));
    press(&mut it, 2, FIRE);
    assert_eq!((it.phase(), it.cursor()), (Phase::Shop(0), Item::Skill));
    press(&mut it, 2, BACK);
    press(&mut it, 0, BACK);
    assert_eq!((it.phase(), it.driver(1)), (Phase::Shop(1), 0), "the first person shops for the computer");
    press(&mut it, 0, BACK);
    press(&mut it, 0, BACK);
    assert_eq!(it.phase(), Phase::Shop(2));
    // Whoever it was has gone: somebody else can end it.
    it.set_control(2, Partner);
    wait(&mut it);
    press(&mut it, 0, BACK);
    assert!(it.done());
}

#[test]
fn three_are_picked_in_turn() {
    let picked = |controls: [Control; 3], who: [usize; 3]| {
        let mut h = Hire::new(controls);
        let tap = |h: &mut Hire, who: usize, input: Input| {
            for _ in 0..20 {
                h.step(&[NOTHING; 3]);
            }
            let mut inputs = [NOTHING; 3];
            inputs[who] = input;
            h.step(&inputs);
        };
        for (n, &who) in who.iter().enumerate() {
            assert_eq!((h.driver(), h.turn()), (who, Some((n, controls[n]))));
            tap(&mut h, (who + 1) % 3, FIRE);
            assert_eq!(h.picks().len(), n, "not their turn");
            tap(&mut h, who, FIRE);
        }
        assert!(h.full() && h.driver() == 0 && h.chosen().is_none());
        // One back, and again.
        tap(&mut h, 0, BACK);
        assert_eq!(h.picks().len(), 2);
        tap(&mut h, who[2], FIRE);
        tap(&mut h, 0, FIRE);
        h.chosen().unwrap()
    };
    assert_eq!(picked([Human; 3], [0, 1, 2]), [0, 1, 2]);
    assert_eq!(picked([Human, Partner, Human], [0, 0, 2]), [0, 1, 2]);
    assert_eq!(picked([Human, Partner, Partner], [0, 0, 0]), [0, 1, 2]);
}

/// Three arrive on every level by every way in, all where they can walk to each other.
#[test]
#[ignore]
fn three_arrive_everywhere() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    for letter in 'A'..='P' {
        let (level, contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        for entrance in 0..contents.starts.len() {
            let mut w = World::open(&level, letter, contents.clone(), entrance);
            w.add_player(Partner);
            w.add_player(Partner);
            for again in [false, true] {
                if again {
                    w.start_again();
                }
                let area = w.map.walkable(BTreeSet::from([w.players[0].body.cell()]));
                for (i, p) in w.players.iter().enumerate() {
                    assert!(w.map.fits(&p.body).is_some() && area.contains(&p.body.cell()), "{letter} {entrance} {i}");
                    let near = |q: &Player| (q.body.x - p.body.x).abs().max((q.body.y - p.body.y).abs()) < 8;
                    assert!(!w.players[..i].iter().any(near), "{letter} {entrance}: {i} stands in another");
                }
            }
        }
    }
}

/// People wander off in three directions, and then want to meet again.
#[test]
#[ignore]
fn three_people_always_find_together_again() {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = ce_data::GameData::open(std::path::Path::new(&dir)).unwrap();
    for letter in 'A'..='P' {
        let (level, mut contents) = (data.level(letter).unwrap(), data.contents(letter).unwrap());
        // Nothing but the way matters here.
        contents.objects.clear();
        let mut w = World::open(&level, letter, contents, 0);
        w.add_player(Human);
        w.add_player(Human);
        w.set_party(Party::new([200; 3], 31));
        let mut seed = letter as u32;
        for round in 0..40 {
            for t in 0..400 {
                if t % 50 == 0 {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                }
                w.monsters.clear();
                let way = |i: u32| Input { walk: Some(Dir8::ALL[(seed >> (8 + 4 * i) & 7) as usize]), ..NOTHING };
                w.step(&[way(0), way(1), way(2)]);
            }
            if w.finished().is_some() {
                break;
            }
            // A long way round may need another one of them to come.
            let met = (0..6000).any(|t| {
                w.monsters.clear();
                let who = t / 500 % 3;
                let goal = w.players[who].body.clone();
                let to = |i: usize| {
                    let walk = path::next_step(&w.map, &w.nodes, &w.players[i].body, &goal).filter(|_| i != who);
                    Input { walk, ..NOTHING }
                };
                w.step(&[to(0), to(1), to(2)]);
                [1, 2].iter().all(|&i| offset(&w, 0, i).0.abs().max(offset(&w, 0, i).1.abs()) < 48)
            });
            assert!(met, "{letter} {round}: {:?} {:?}", offset(&w, 0, 1), offset(&w, 0, 2));
        }
    }
}

/// How far apart two are, along the longer side.
fn apart(w: &World, a: usize, b: usize) -> i32 {
    offset(w, a, b).0.abs().max(offset(w, a, b).1.abs())
}

#[test]
fn partners_keep_apart_in_a_fight() {
    let mut w = field([Human, Partner, Partner]);
    put(&mut w, 1, 42, 42);
    put(&mut w, 2, 42, 42);
    // Something that is seen and cannot be killed.
    let (x, y) = (w.players()[0].body.x + 90, w.players()[0].body.y - 37);
    w.add_monster(x, y);
    let mut close = 0;
    for t in 0..1500 {
        (w.monsters[0].health, w.monsters[0].body.x, w.monsters[0].body.y) = (100, x, y);
        w.players.iter_mut().for_each(|p| p.health = p.most);
        let inputs = thinking(&w, [NOTHING; 3]);
        w.step(&inputs);
        close += u32::from(t > 100 && apart(&w, 1, 2) < 10);
    }
    assert!(close < 30, "{close}");
}

#[test]
fn partners_come_to_rest() {
    let mut seed = 3u32;
    for n in 0..500 {
        let mut w = field([Human, Partner, Partner]);
        let lead = w.players()[0].body.clone();
        for i in 1..3 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let part = |shift: u32| (seed >> shift & 63) as i32 - 32;
            (w.players[i].body.x, w.players[i].body.y) = (lead.x + part(8), lead.y + part(18));
        }
        for _ in 0..200 {
            let inputs = thinking(&w, [NOTHING; 3]);
            w.step(&inputs);
        }
        let inputs = thinking(&w, [NOTHING; 3]);
        assert!(inputs.iter().all(|i| i.walk.is_none()), "{n}: {:?} {:?}", offset(&w, 1, 0), offset(&w, 2, 0));
    }
}

#[test]
fn a_third_person_joins_inside_the_picture() {
    for below in [90, 195] {
        let mut w = field([Human, Human, Partner]);
        let first = w.players()[0].body.clone();
        (w.players[1].body.x, w.players[1].body.y) = (first.x, first.y - 200);
        (w.players[2].body.x, w.players[2].body.y) = (first.x, first.y + below);
        w.set_control(2, Human);
        let (_, vy) = w.view_of(tuning::ROOM);
        for p in w.players() {
            assert!((0..=tuning::ROOM.1 - 32).contains(&(p.body.y - vy)), "{below}: {}", p.body.y - vy);
        }
    }
}

#[test]
fn whoever_is_shown_pays() {
    let mut it = between([Human, Partner, Partner], 0, |p| {
        p.members[2].lives = 0;
        p.members.iter_mut().for_each(|m| m.money = 300);
    });
    press(&mut it, 0, FIRE);
    assert_eq!((it.phase(), it.payer(2)), (Phase::Revive(2), Some(0)));
    press(&mut it, 0, FIRE);
    assert_eq!([0, 1, 2].map(|i| it.member(i).money), [100, 300, 0]);
    // Those who have fallen as well pay last.
    let mut it = between([Human, Partner, Partner], 0, |p| {
        (p.members[1].lives, p.members[2].lives) = (0, 0);
        (p.members[0].money, p.members[1].money, p.members[2].money) = (200, 0, 900);
    });
    press(&mut it, 0, FIRE);
    assert_eq!(it.payer(1), Some(0));
    press(&mut it, 0, FIRE);
    assert_eq!([0, 1, 2].map(|i| it.member(i).money), [0, 0, 600]);
}

#[test]
fn power_goes_to_a_partner_who_is_there() {
    let mut w = field([Human, Partner, Partner]);
    w.players[0].special = tuning::MOST_SPECIAL;
    (w.players[1].lives, w.players[1].out) = (0, true);
    assert_eq!(w.special_store(0), Some(2));
}
