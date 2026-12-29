use super::*;
use crate::tests_growth::kit;
use ce_data::shop::Ability;

const PRICES: Prices =
    Prices { life: 500, skill: 300, stamina: 75, speed: 250, wisdom: 80, weapon: 250, special: 150, abilities: [500; 14] };
const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };
const NOTHING: Input = Input { fire: false, ..FIRE };
const BACK: Input = Input { special: true, ..NOTHING };
const HUMAN: [Control; 2] = [Control::Human; 2];
const ALONE: [Control; 2] = [Control::Human, Control::Partner];

fn start(treasure: u32, made: [u32; 2], controls: [Control; 2], shop: bool) -> Interlude {
    let kits = [kit(&[Ability::Bomb, Ability::Map, Ability::Shield]), kit(&[Ability::Molotov, Ability::AirBurst])];
    let party = Party { treasure, ..Party::of([&kits[0], &kits[1]], 3) };
    Interlude::new(party, made.into(), kits.to_vec(), controls.into(), shop, PRICES)
}

/// Presses and lets go.
fn press(it: &mut Interlude, who: usize, input: Input) {
    let mut inputs = [NOTHING; 2];
    // A screen that has only just come up does not listen yet.
    for _ in 0..=SETTLE {
        it.step(&inputs);
    }
    inputs[who] = input;
    it.step(&inputs);
}

/// In the shop, with this much money for each.
fn shopping(money: [u32; 2], controls: [Control; 2]) -> Interlude {
    let mut it = start(0, [0, 0], controls, true);
    for (m, money) in it.party.members.iter_mut().zip(money) {
        m.money = money;
    }
    for _ in 0..60 {
        it.step(&[]);
    }
    press(&mut it, 0, FIRE);
    assert_eq!(it.phase(), Phase::Shop(0));
    it
}

fn go_to(it: &mut Interlude, who: usize, item: Item) {
    // Breadth first over what the directions lead to.
    let Phase::Shop(i) = it.phase() else { panic!("not in the shop") };
    let count = it.kits[i].abilities.len();
    let mut ways = vec![(it.cursor(), vec![])];
    let mut n = 0;
    while ways[n].0 != item {
        let (at, way) = ways[n].clone();
        for dir in [Dir8::N, Dir8::E, Dir8::S, Dir8::W] {
            let next = at.next(dir, count);
            if !ways.iter().any(|(i, _)| *i == next) {
                ways.push((next, [way.clone(), vec![dir]].concat()));
            }
        }
        n += 1;
        assert!(n < ways.len(), "no way to {item:?}");
    }
    for dir in ways[n].1.clone() {
        press(it, who, Input { walk: Some(dir), ..NOTHING });
    }
    assert_eq!(it.cursor(), item);
}

#[test]
fn split_equally_for_one_person() {
    assert_eq!(start(101, [900, 100], ALONE, false).shares(), [51, 50]);
}

#[test]
fn split_by_score_for_two() {
    assert_eq!(start(101, [900, 100], HUMAN, false).shares(), [90, 11]);
    assert_eq!(start(100, [0, 0], HUMAN, false).shares(), [50, 50]);
    assert_eq!(start(100, [0, 7], HUMAN, false).shares(), [0, 100]);
    let huge = start(u32::MAX, [u32::MAX, 1], HUMAN, false);
    assert_eq!(huge.shares()[0].checked_add(huge.shares()[1]), Some(u32::MAX));
}

#[test]
fn money_is_kept_and_the_pot_is_emptied() {
    let it = start(100, [1, 1], ALONE, false);
    assert_eq!((it.party().treasure, it.member(0).money, it.treasure()), (0, 50, 100));
}

#[test]
fn shop_after_every_second_level() {
    let open: String = ('A'..='P').filter(|&l| shop_after(l)).collect();
    assert_eq!(open, "BDFHJLNP");
    let mut it = start(10, [0, 0], ALONE, false);
    for _ in 0..60 {
        it.step(&[]);
    }
    press(&mut it, 0, FIRE);
    assert!(it.done());
}

#[test]
fn the_bonus_waits_for_a_fresh_press() {
    let mut it = start(10, [0, 0], ALONE, false);
    for _ in 0..200 {
        it.step(&[FIRE, FIRE]);
    }
    assert_eq!(it.phase(), Phase::Bonus);
    press(&mut it, 1, FIRE);
    assert_eq!(it.phase(), Phase::Bonus, "the computer has no say");
    press(&mut it, 0, FIRE);
    assert!(it.done());
}

#[test]
fn every_item_can_be_reached() {
    let items = [Item::Life, Item::Skill, Item::Stamina, Item::Speed, Item::Wisdom, Item::All, Item::WeaponPower];
    for item in items.into_iter().chain([Item::SpecialPower, Item::Exit]).chain((0..3).map(Item::Ability)) {
        go_to(&mut shopping([0, 0], ALONE), 0, item);
    }
}

#[test]
fn skill_opens_the_rest() {
    let mut it = shopping([5000, 0], ALONE);
    assert_eq!(it.check(0, Item::WeaponPower), Err(Refusal::Skill));
    assert_eq!(it.check(0, Item::Ability(1)), Err(Refusal::Skill));
    press(&mut it, 0, FIRE);
    assert_eq!((it.member(0).skill, it.member(0).money), (1, 4700));
    assert_eq!(it.check(0, Item::Skill), Err(Refusal::NotReady), "the rest first");
    go_to(&mut it, 0, Item::WeaponPower);
    press(&mut it, 0, FIRE);
    assert_eq!((it.member(0).power, it.member(0).money, it.said()), (1, 4450, Some((Item::WeaponPower, Ok(())))));
    assert_eq!(it.check(0, Item::WeaponPower), Err(Refusal::Skill));
}

#[test]
fn cannot_buy_past_a_limit_or_without_money() {
    let mut it = shopping([74, 0], ALONE);
    it.party.members[0].skill = 10;
    go_to(&mut it, 0, Item::Stamina);
    press(&mut it, 0, FIRE);
    assert_eq!((it.member(0).stamina, it.member(0).money, it.said()), (25, 74, Some((Item::Stamina, Err(Refusal::Money)))));
    // Everything there is, for a rich man.
    it.party.members[0].money = 100_000;
    let all = [Item::Life, Item::Skill, Item::Stamina, Item::Speed, Item::WeaponPower, Item::SpecialPower];
    for item in all.into_iter().chain((0..4).map(Item::Ability)) {
        while it.buy(0, item).is_ok() {}
        assert_eq!(it.buy(0, item), Err(Refusal::Most), "{item:?}");
    }
    let m = it.member(0);
    assert_eq!((m.lives, m.stamina, m.speed, m.power, m.special, m.owned), (31, 75, 9, 10, 6, 0b111));
}

#[test]
fn stamina_stops_at_the_limit_between_steps() {
    let mut it = shopping([1000, 0], ALONE);
    it.party.members[0].stamina = 23;
    it.buy(0, Item::Stamina).unwrap();
    assert_eq!(it.member(0).stamina, 25);
}

#[test]
fn wisdom_is_for_the_computer() {
    let it = shopping([5000, 5000], ALONE);
    assert_eq!(it.check(0, Item::Wisdom), Err(Refusal::Computer));
    assert_eq!(it.check(1, Item::Wisdom), Err(Refusal::Skill));
}

#[test]
fn all_buys_attributes_only() {
    let mut it = shopping([5000, 0], ALONE);
    go_to(&mut it, 0, Item::All);
    press(&mut it, 0, FIRE);
    let m = *it.member(0);
    assert!(m.skill >= 2 && m.stamina > 25 && m.power > 0, "{m:?}");
    assert_eq!((m.lives, m.special, m.owned), (3, 0, 1));
    assert_eq!(it.said(), Some((Item::All, Ok(()))));
    press(&mut it, 0, FIRE);
    assert!(matches!(it.said(), Some((Item::All, Err(_)))));
}

fn lost(money: [u32; 2], controls: [Control; 2]) -> Interlude {
    let mut it = start(0, [0, 0], controls, true);
    it.party.members[1].lives = 0;
    for (m, money) in it.party.members.iter_mut().zip(money) {
        m.money = money;
    }
    for _ in 0..60 {
        it.step(&[]);
    }
    press(&mut it, 0, FIRE);
    assert_eq!(it.phase(), Phase::Revive(1));
    it
}

#[test]
fn reviving_takes_his_money_first() {
    let mut it = lost([400, 300], ALONE);
    press(&mut it, 0, BACK);
    assert_eq!(it.phase(), Phase::Revive(1), "alone you cannot do without");
    press(&mut it, 0, FIRE);
    assert_eq!((it.member(1).lives, it.member(0).money, it.member(1).money), (1, 200, 0));
    assert_eq!(it.phase(), Phase::Shop(0));
}

#[test]
fn reviving_can_be_refused_by_two_or_impossible() {
    let mut it = lost([400, 300], HUMAN);
    press(&mut it, 1, BACK);
    assert_eq!((it.member(1).lives, it.member(0).money, it.phase()), (0, 400, Phase::Shop(0)));
    press(&mut it, 0, BACK);
    assert!(it.done(), "there is nobody to shop for");
    let mut it = lost([100, 300], ALONE);
    press(&mut it, 0, FIRE);
    assert_eq!((it.member(1).lives, it.member(0).money, it.member(1).money), (0, 100, 300));
    assert_eq!(it.phase(), Phase::Shop(0));
}

#[test]
fn yes_or_no_can_be_pointed_at() {
    let mut it = lost([400, 300], HUMAN);
    assert!(it.yes());
    press(&mut it, 1, Input { walk: Some(Dir8::E), ..NOTHING });
    assert!(!it.yes());
    press(&mut it, 0, FIRE);
    assert_eq!((it.member(1).lives, it.phase()), (0, Phase::Shop(0)));
    let mut it = lost([400, 300], ALONE);
    press(&mut it, 0, Input { walk: Some(Dir8::E), ..NOTHING });
    assert!(it.yes());
}

#[test]
fn deeds_are_counted_for_whoever_did_them() {
    use crate::tests_level::{contents, put, OPEN};
    let mut c = contents((40, 40));
    let at = |x, tile: u16| ce_data::contents::Pickup { x, y: 8, cell: 6 << 11 | (0x17C + tile) };
    c.pickups = vec![at(4, 15), at(8, 8), at(12, 15)];
    let mut w = World::open(&crate::test_maps::level(&OPEN), 'B', c, 0);
    w.add_player(Control::Human);
    put(&mut w, 0, 4, 8);
    put(&mut w, 1, 8, 8);
    w.step(&[]);
    w.step(&[]);
    let it = Interlude::after(&w, 'B', PRICES);
    let (tally, to_do) = it.tally();
    assert_eq!((tally[0], tally[1], to_do), ([1, 0, 0, 0, 0, 0], [0, 0, 1, 0, 0, 0], [2, 0, 1, 0, 0, 0]));
    assert_eq!((it.made(), it.treasure()), ([w.players()[0].score, 75].into(), 5));
}

#[test]
fn each_shops_in_turn() {
    let mut it = shopping([1000, 1000], HUMAN);
    press(&mut it, 1, FIRE);
    assert_eq!(it.member(0).skill, 0, "not theirs yet");
    press(&mut it, 0, BACK);
    assert_eq!(it.phase(), Phase::Shop(1));
    press(&mut it, 0, BACK);
    assert_eq!(it.phase(), Phase::Shop(1));
    press(&mut it, 1, FIRE);
    assert_eq!((it.member(0).skill, it.member(1).skill), (0, 1));
    go_to(&mut it, 1, Item::Exit);
    press(&mut it, 1, FIRE);
    assert!(it.done());
    it.step(&[FIRE]);
    assert!(it.done());
}

#[test]
fn can_always_be_left() {
    // Alone, one person shops for both.
    let mut it = shopping([0, 0], ALONE);
    press(&mut it, 0, BACK);
    assert_eq!(it.phase(), Phase::Shop(1));
    press(&mut it, 0, BACK);
    assert!(it.done());
    // The second one's controller goes in the middle of it.
    let mut it = shopping([0, 0], HUMAN);
    press(&mut it, 0, BACK);
    it.set_control(1, Control::Partner);
    press(&mut it, 0, BACK);
    assert!(it.done());
    // Somebody joins while the first person shops for the computer.
    let mut it = shopping([0, 0], ALONE);
    press(&mut it, 0, BACK);
    it.set_control(1, Control::Human);
    press(&mut it, 1, BACK);
    assert!(it.done());
}

#[test]
fn holding_a_direction_moves_on() {
    let mut it = shopping([0, 0], ALONE);
    for _ in 0..60 {
        it.step(&[Input { walk: Some(Dir8::S), ..NOTHING }]);
    }
    assert_eq!(it.cursor(), Item::SpecialPower);
}

#[test]
fn what_was_bought_comes_into_the_level() {
    let mut it = shopping([100_000, 0], ALONE);
    press(&mut it, 0, FIRE);
    let mut w = World::new(crate::test_maps::map(&["....", "....", "...."]), (0, 0));
    w.set_party(it.party());
    assert_eq!((w.players()[0].skill, w.players()[0].money), (1, 99_700));
}

#[test]
fn tapping_past_the_bonus_buys_nothing() {
    let mut it = shopping([1000, 0], ALONE);
    for t in 0..SETTLE {
        it.step(&[if t % 4 < 2 { FIRE } else { BACK }]);
    }
    assert_eq!((it.member(0).money, it.phase()), (1000, Phase::Shop(0)));
}

#[test]
fn what_cannot_be_killed_is_not_asked_for() {
    use crate::tests_level::{contents, OPEN};
    let mut w = World::open(&crate::test_maps::level(&OPEN), 'B', contents((40, 40)), 0);
    w.add_player(Control::Partner);
    w.add_monster(100, 100);
    w.add_monster(150, 100);
    w.monsters[1].kind = 28;
    w.spawned[1].kind = 28;
    w.next_id = 2;
    assert_eq!(Interlude::after(&w, 'B', PRICES).tally().1[4], 1);
}
