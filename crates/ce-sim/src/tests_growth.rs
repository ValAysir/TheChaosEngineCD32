//! What skill, speed and wisdom do.

use super::test_maps::*;
use super::tests_level::{contents, put, OPEN};
use super::*;
use ce_data::contents::Pickup;
use ce_data::shop::{Ability, Growth};

const EAST: Input = Input { walk: Some(Dir8::E), aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None };

pub(super) fn kit(abilities: &[Ability]) -> Kit {
    let growth = (0..11).map(|n| Growth { power: n, abilities: 1 + n / 3, stamina: 25 + 5 * n, speed: 7 + n / 4, wisdom: 2 + n / 2 });
    Kit { stamina: 25, growth: growth.collect(), abilities: abilities.to_vec(), weapon: vec![weapon::PLAIN; 11] }
}

fn two() -> World {
    let mut w = World::open(&level(&OPEN), 'A', contents((40, 40)), 0);
    w.add_player(Control::Partner);
    w
}

#[test]
fn speed_sets_the_pace() {
    let gone = |speed| {
        let mut w = two();
        w.players[0].speed = speed;
        put(&mut w, 0, 2, 5);
        let from = w.players[0].body.x;
        for _ in 0..50 {
            w.step(&[EAST]);
        }
        w.players[0].body.x - from
    };
    assert_eq!(gone(7), 100, "as it always was");
    assert!((85..100).contains(&gone(6)) && gone(8) > 100 && (120..150).contains(&gone(10)), "{:?}", [6, 8, 10].map(gone));
}

#[test]
fn power_from_pickups_goes_past_skill() {
    let mut c = contents((40, 40));
    c.pickups = vec![Pickup { x: 8, y: 8, cell: 6 << 11 | (0x17C + 12) }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    w.set_kit(0, kit(&[Ability::Bomb]));
    assert_eq!(w.players[0].skill, 0);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!(w.players[0].power, 1);
}

/// Ticks until a partner of this wisdom first shoots at something that is there.
fn reacts(wisdom: u8) -> u32 {
    let mut w = two();
    w.players[1].wisdom = wisdom;
    put(&mut w, 0, 2, 2);
    put(&mut w, 1, 2, 4);
    let (x, y) = at_cell(8, 4);
    w.add_monster(x, y);
    w.monsters[0].speed = 0;
    (0..200).find(|_| {
        let input = partner::think(&w, 1);
        w.step(&[Input::default(), input]);
        !w.bullets.is_empty()
    }).unwrap()
}

#[test]
fn a_wiser_partner_reacts_sooner() {
    let ticks = [1, 5, 10].map(reacts);
    assert!(ticks[0] > ticks[1] && ticks[1] > ticks[2] && ticks[2] <= 1 && ticks[0] < 30, "{ticks:?}");
}

#[test]
fn a_wiser_partner_sees_further() {
    let sees = |wisdom| {
        let mut w = two();
        w.players[1].wisdom = wisdom;
        put(&mut w, 0, 2, 2);
        put(&mut w, 1, 2, 4);
        let (x, y) = at_cell(13, 4);
        w.add_monster(x, y);
        partner::think(&w, 1).fire
    };
    assert_eq!((sees(1), sees(10)), (false, true));
}

#[test]
fn attributes_are_kept_between_levels() {
    let mut w = two();
    w.set_kit(0, kit(&[Ability::Bomb, Ability::Map]));
    let member = Member { stamina: 45, skill: 4, speed: 8, wisdom: 3, owned: 0b11, chosen: 1, ..w.players[0].member() };
    let mut party = w.leave_with();
    party.members[0] = member;
    w.set_party(party);
    assert_eq!((w.players[0].speed, w.players[0].most, w.ability(0)), (8, 45, Some(Ability::Map)));
    assert_eq!(w.leave_with().members[0], member);
    w.start_again();
    assert_eq!(w.players[0].member(), member);
}

#[test]
fn another_character_keeps_what_was_bought() {
    let mut w = two();
    let (mut slow, quick) = (kit(&[Ability::Dynamite]), kit(&[Ability::Bomb, Ability::Map]));
    slow.stamina = 30;
    slow.growth.iter_mut().for_each(|g| (g.speed, g.wisdom) = (g.speed - 1, g.wisdom - 1));
    w.set_kit(0, quick.clone());
    let mut party = w.leave_with();
    party.members[0] = Member { skill: 5, ..quick.member(3) };
    let bought = &mut party.members[0];
    (bought.stamina, bought.speed, bought.owned, bought.chosen, bought.power) = (35, 9, 0b11, 1, 4);
    let bought = *bought;
    w.set_party(party);
    w.change_character(0, slow);
    let p = &w.players[0];
    assert_eq!((p.most, p.speed, p.skill, p.power, w.ability(0)), (40, 8, 5, 4, Some(Ability::Dynamite)));
    w.change_character(0, quick);
    assert_eq!(w.players[0].member(), bought);
    assert_eq!(w.brought.members[0], bought, "also when the level starts again");
}

#[test]
fn a_kit_starts_with_its_first_ability() {
    let m = kit(&[Ability::Shield, Ability::Bomb]).member(3);
    assert_eq!((m.stamina, m.speed, m.wisdom, m.skill, m.owned, m.lives), (25, 7, 2, 0, 1, 3));
}
