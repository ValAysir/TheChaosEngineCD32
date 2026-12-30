//! Pickups, stamina, lives and coming back.

use super::test_maps::*;
use super::tests_level::{contents, put, OPEN};
use super::*;
use ce_data::contents::{Change, Exit, Object, Pickup, Trigger, When};
use ce_data::pickups::Effect;

/// The floor under these is cell 0, so `None` in the map below means taken.
fn lying(w: &World, x: i32, y: i32) -> bool {
    w.map().cell(x, y) != Some(0)
}

/// Two characters far from a pickup of this kind at cell (8, 8).
fn with_pickup(effect: Effect, second: Control) -> World {
    let mut c = contents((40, 40));
    let tile = c.kinds.iter().position(|k| k.effect == effect).expect("not among the test kinds");
    c.pickups = vec![Pickup { x: 8, y: 8, cell: 6 << 11 | (0x17C + tile as u16) }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    w.add_player(second);
    w
}

fn fell(w: &mut World, i: usize) {
    w.players[i].health = 1;
    w.players[i].immune = 0;
    let body = w.players[i].body.clone();
    w.monsters.push(Monster::new(&w.map, body.x, body.y));
    w.step(&[]);
    w.monsters.pop();
}

#[test]
fn treasure_goes_to_the_party() {
    for i in 0..2 {
        let mut w = with_pickup(Effect::Treasure(5), Control::Partner);
        put(&mut w, i, 8, 8);
        w.step(&[]);
        assert_eq!((w.treasure(), lying(&w, 8, 8)), (5, false));
    }
}

#[test]
fn each_pickup_is_taken_once() {
    let mut w = with_pickup(Effect::Treasure(5), Control::Human);
    put(&mut w, 0, 8, 8);
    put(&mut w, 1, 8, 8);
    w.step(&[]);
    w.step(&[]);
    assert_eq!(w.treasure(), 5);
}

#[test]
fn food_heals_up_to_the_most() {
    let mut w = with_pickup(Effect::Food(5), Control::Human);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert!(lying(&w, 8, 8), "not needed yet");
    w.players[0].health = 17;
    w.step(&[]);
    assert_eq!((w.players()[0].health, lying(&w, 8, 8)), (20, false));
}

#[test]
fn extra_life_stops_at_31() {
    let mut w = with_pickup(Effect::Life, Control::Human);
    put(&mut w, 0, 8, 8);
    w.players[0].lives = 31;
    w.step(&[]);
    assert_eq!((w.players()[0].lives, lying(&w, 8, 8)), (31, true));
    w.players[0].lives = 3;
    w.step(&[]);
    assert_eq!((w.players()[0].lives, w.players()[1].lives, lying(&w, 8, 8)), (4, 3, false));
}

#[test]
fn special_power_stops_at_six() {
    let mut w = with_pickup(Effect::SpecialPower, Control::Human);
    put(&mut w, 0, 8, 8);
    w.players[0].special = 6;
    w.step(&[]);
    assert!(lying(&w, 8, 8));
    w.players[0].special = 5;
    w.step(&[]);
    assert_eq!((w.players()[0].special, lying(&w, 8, 8)), (6, false));
}

#[test]
fn alone_the_computer_carries_spare_special_power() {
    let mut w = with_pickup(Effect::SpecialPower, Control::Partner);
    put(&mut w, 0, 8, 8);
    w.players[0].special = 6;
    w.step(&[]);
    assert_eq!((w.players()[0].special, w.players()[1].special), (6, 1));
}

#[test]
fn full_stamina_is_for_both() {
    let mut w = with_pickup(Effect::FullStamina, Control::Human);
    put(&mut w, 0, 8, 8);
    w.players[0].health = 20;
    w.players[1].health = 3;
    w.step(&[]);
    assert_eq!((w.players()[0].health, w.players()[1].health), (20, 20));
    assert_eq!(w.players()[0].score, 50);
}

#[test]
fn bring_moves_the_other_here() {
    let mut w = with_pickup(Effect::Bring, Control::Human);
    put(&mut w, 0, 8, 8);
    put(&mut w, 1, 17, 8);
    w.step(&[]);
    assert!((w.players()[1].body.x - w.players()[0].body.x).abs() <= 24);
    assert!(!lying(&w, 8, 8));
}

#[test]
fn keys_and_tokens_score() {
    for (effect, score) in [(Effect::Key, 75), (Effect::Token, 100)] {
        let mut w = with_pickup(effect, Control::Human);
        put(&mut w, 1, 8, 8);
        w.step(&[]);
        assert_eq!((w.players()[0].score, w.players()[1].score, lying(&w, 8, 8)), (0, score, false));
    }
}

#[test]
fn the_computer_leaves_what_people_need() {
    for effect in [Effect::Food(5), Effect::Life, Effect::SpecialPower, Effect::FullStamina, Effect::Bring] {
        let mut w = with_pickup(effect, Control::Partner);
        put(&mut w, 1, 8, 8);
        w.players[0].health = 10;
        w.step(&[]);
        assert!(lying(&w, 8, 8), "{effect:?}");
    }
    let mut w = with_pickup(Effect::Food(5), Control::Partner);
    put(&mut w, 1, 8, 8);
    w.players[1].health = 10;
    w.step(&[]);
    assert_eq!((w.players()[1].health, lying(&w, 8, 8)), (15, false));
}

#[test]
fn power_that_no_weapon_can_take_stays_on_the_floor() {
    let mut w = with_pickup(Effect::WeaponPower, Control::Human);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert!(lying(&w, 8, 8));
}

#[test]
fn fallen_waits_for_a_token() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    put(&mut w, 1, 14, 3);
    fell(&mut w, 1);
    assert_eq!((w.players()[1].standing(), w.players()[1].lives), (false, 2));
    for _ in 0..400 {
        w.step(&[]);
    }
    assert!(!w.players()[1].standing());
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    let (a, b) = (&w.players()[0], &w.players()[1]);
    assert!(b.standing() && (a.body.x - b.body.x).abs() <= 24 && a.body.y == b.body.y);
    assert_eq!((a.lives, b.lives, b.health), (3, 2, 20));
    assert!(b.immune > 90, "safe for a moment");
}

#[test]
fn both_down_return_at_the_last_token_and_the_level_is_not_reset() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    put(&mut w, 0, 15, 3);
    put(&mut w, 1, 3, 10);
    fell(&mut w, 0);
    assert!(!w.players()[0].standing());
    fell(&mut w, 1);
    assert!(w.players().iter().all(|p| p.standing() && p.lives == 2 && p.health == 20));
    assert!((w.players()[0].body.x - at_cell(8, 8).0).abs() <= 2);
    assert!(!lying(&w, 8, 8), "the token stays taken");
}

#[test]
fn both_falling_at_once_lose_one_life_each() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    put(&mut w, 0, 5, 5);
    put(&mut w, 1, 5, 5);
    w.players[1].health = 1;
    w.players[1].immune = 0;
    fell(&mut w, 0);
    assert!(w.players().iter().all(|p| p.standing() && p.lives == 2));
    let start = w.scenery.start(0);
    assert!((w.players()[0].body.x - start.0).abs() <= 16);
}

#[test]
fn no_lives_means_no_return() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    w.players[1].lives = 1;
    fell(&mut w, 1);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    assert_eq!((w.players()[1].standing(), w.players()[1].lives), (false, 0));
    fell(&mut w, 0);
    assert_eq!((w.players()[0].standing(), w.players()[1].standing()), (true, false));
    assert!(!w.game_over());
}

#[test]
fn alone_the_computer_goes_back_too() {
    let mut w = with_pickup(Effect::Token, Control::Partner);
    put(&mut w, 0, 15, 9);
    put(&mut w, 1, 16, 9);
    fell(&mut w, 0);
    assert!(w.players().iter().all(Player::standing));
    assert_eq!((w.players()[0].lives, w.players()[1].lives), (2, 3));
    let (a, b) = (&w.players()[0].body, &w.players()[1].body);
    assert!(a.x < 100 && (a.x - b.x).abs() <= 24);
}

#[test]
fn a_person_without_lives_takes_one_from_the_computer() {
    let mut w = with_pickup(Effect::Token, Control::Partner);
    w.players[0].lives = 1;
    fell(&mut w, 0);
    assert!(w.players()[0].standing() && !w.game_over());
    assert_eq!((w.players()[0].lives, w.players()[1].lives), (1, 2));
    // Also its last one; it is out after that.
    w.players[1].lives = 1;
    fell(&mut w, 0);
    assert!(!w.game_over());
    assert_eq!((w.players()[0].lives, w.players()[1].lives, w.players()[1].standing()), (1, 0, false));
    fell(&mut w, 0);
    assert!(w.game_over());
}

#[test]
fn unplugging_does_not_end_a_game_with_a_life_left() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    w.players[0].lives = 1;
    w.players[1].lives = 1;
    fell(&mut w, 0);
    w.set_control(1, Control::Partner);
    w.step(&[]);
    assert!(!w.game_over() && w.players()[0].standing());
}

/// A wall right across the level comes down at row 6 once somebody steps on (8, 8).
fn closing_behind() -> World {
    let mut c = contents((40, 40));
    c.stamps.push([Some(1 << 11); 9]);
    c.triggers = vec![Trigger { x: 8, y: 9, event: 4, condition: 0 }];
    c.changes = (0..7).map(|n| Change { x: n * 3, y: 5, when: When::Event(4), stamp: -3 }).collect();
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    w.add_player(Control::Partner);
    w
}

#[test]
fn nobody_comes_back_behind_a_way_that_has_closed() {
    let mut w = closing_behind();
    put(&mut w, 0, 8, 9);
    put(&mut w, 1, 9, 9);
    w.step(&[]);
    assert!(w.map().is_solid(8 * 16, 6 * 16));
    put(&mut w, 0, 12, 10);
    fell(&mut w, 0);
    assert!(w.players()[0].body.y > 7 * 16, "{:?}", w.players()[0].body);
    // Starting again still starts at the start.
    w.start_again();
    assert!(w.players()[0].body.y < 5 * 16);
}

#[test]
fn a_teleporter_moves_the_place_to_come_back_to() {
    let mut c = contents((40, 40));
    c.starts.push((272, 150));
    c.exits = vec![Exit { level: 'A', entrance: 1 }];
    c.changes = vec![Change { x: 10, y: 3, when: When::Nodes { needed: 0, exit: 0 }, stamp: -2 }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    put(&mut w, 0, 8, 3);
    while w.players()[0].body.y < 100 {
        w.step(&[Input { walk: Some(Dir8::E), ..Input::default() }]);
    }
    put(&mut w, 0, 5, 10);
    fell(&mut w, 0);
    assert!((w.players()[0].body.x - 240).abs() < 32, "{:?}", w.players()[0].body);
}

#[test]
fn the_view_stays_with_the_last_to_fall() {
    let row = ".".repeat(80);
    let mut w = World::open(&level(&vec![row.as_str(); 40]), 'A', contents((40, 40)), 0);
    w.add_player(Control::Human);
    w.players[0].lives = 1;
    w.players[1].lives = 1;
    fell(&mut w, 1);
    put(&mut w, 0, 70, 30);
    let view = w.view();
    fell(&mut w, 0);
    assert!(w.game_over());
    assert_eq!(w.view(), view);
}

#[test]
fn the_picture_ends_where_the_map_does() {
    let row = ".".repeat(40);
    let mut w = World::open(&level(&vec![row.as_str(); 40]), 'A', contents((40, 40)), 0);
    put(&mut w, 0, 20, 39);
    assert_eq!(w.view().1 + tuning::SEEN.1, 40 * 16);
    assert_eq!(w.view_of(tuning::ROOM).1 + tuning::ROOM.1, 40 * 16);
}

#[test]
fn checksum_covers_what_was_brought() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    let before = w.checksum();
    w.brought.members[1].score = 5;
    assert_ne!(w.checksum(), before);
}

#[test]
fn game_over_when_nobody_has_a_life() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    w.players[0].lives = 1;
    w.players[1].lives = 1;
    fell(&mut w, 1);
    assert!(!w.game_over());
    let view = w.view();
    fell(&mut w, 0);
    assert!(w.game_over());
    assert_eq!(w.view(), view, "the picture stays where it was");
    for _ in 0..60 {
        w.step(&[]);
    }
    let still = w.checksum();
    w.step(&[Input { walk: Some(Dir8::E), ..Input::default() }]);
    assert_eq!(w.checksum(), still);
}

#[test]
fn lives_and_score_stay_with_the_character() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    w.players[1].score = 70;
    fell(&mut w, 1);
    w.set_control(1, Control::Partner);
    w.step(&[]);
    w.set_control(1, Control::Human);
    w.step(&[]);
    let p = &w.players()[1];
    assert_eq!((p.standing(), p.lives, p.score), (false, 2, 70));
}

#[test]
fn unplugging_while_the_other_person_is_out() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    fell(&mut w, 0);
    assert!(!w.players()[0].standing());
    w.set_control(1, Control::Partner);
    w.step(&[]);
    assert!(w.players()[0].standing(), "nobody else is there to touch a token");
    assert_eq!(w.players()[0].lives, 2);
}

#[test]
fn finishing_brings_back_the_fallen() {
    let mut w = with_pickup(Effect::Treasure(5), Control::Human);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    w.players[0].score = 9;
    w.players[0].special = 4;
    fell(&mut w, 1);
    let party = w.leave_with();
    assert_eq!(party.treasure, 5);
    assert_eq!(party.members[0], Member { special: 4, score: 9, ..Member::plain(20, 3) });
    assert_eq!(party.members[1].lives, 2);
    // Without a life left, one has to be bought before they play again.
    w.players[1].lives = 0;
    let party = w.leave_with();
    assert_eq!(party.members[1].lives, 0);
    w.set_party(party);
    assert_eq!((w.players()[0].standing(), w.players()[1].standing()), (true, false));
    w.start_again();
    assert!(!w.players()[1].standing());
}

#[test]
fn starting_again_gives_back_what_you_came_with() {
    let mut w = with_pickup(Effect::Treasure(5), Control::Human);
    let mut party = Party::new([30, 25], 4);
    party.treasure = 12;
    party.members[1].score = 33;
    w.set_party(party);
    assert_eq!((w.players()[0].most, w.players()[0].health, w.players()[1].health), (30, 30, 25));
    let fresh = w.clone();
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    fell(&mut w, 0);
    fell(&mut w, 1);
    assert_eq!(w.treasure(), 17);
    w.start_again();
    assert_eq!((w.treasure(), w.players()[0].lives, w.players()[1].score), (12, 4, 33));
    assert!(lying(&w, 8, 8));
    assert_eq!(w.players()[0].body, fresh.players()[0].body);
    // Also after the end.
    w.players[0].lives = 1;
    w.players[1].lives = 1;
    fell(&mut w, 0);
    fell(&mut w, 1);
    assert!(w.game_over());
    w.start_again();
    assert!(!w.game_over() && w.players().iter().all(Player::standing));
}

#[test]
fn changing_character_changes_the_most_stamina() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    let kit = |stamina| Kit { stamina, ..Kit::default() };
    w.set_kit(0, kit(20));
    w.change_character(0, kit(30));
    assert_eq!((w.players()[0].most, w.players()[0].health), (30, 20));
    w.players[0].health = 30;
    w.change_character(0, kit(25));
    assert_eq!((w.players()[0].most, w.players()[0].health), (25, 25));
    w.start_again();
    assert_eq!(w.players()[0].most, 25, "still the same character");
}

#[test]
fn return_place_survives_the_ground_changing() {
    let mut w = with_pickup(Effect::Token, Control::Human);
    put(&mut w, 0, 8, 8);
    w.step(&[]);
    for (x, y) in [(8, 8), (7, 8), (9, 8)] {
        w.map.set(x, y, 1 << 11);
    }
    put(&mut w, 0, 2, 2);
    fell(&mut w, 0);
    fell(&mut w, 1);
    assert!(w.players().iter().all(|p| p.standing() && w.map().fits(&p.body).is_some()));
}

#[test]
fn leaving_with_someone_out_works_through_a_door() {
    let mut c = contents((40, 40));
    c.exits = vec![Exit { level: 'B', entrance: 0 }];
    c.changes = vec![Change { x: 10, y: 8, when: When::Nodes { needed: 0, exit: 0 }, stamp: -2 }];
    c.objects = vec![Object { x: 200, y: 20, kind: 7, health: 9, event: 0, ..Object::default() }];
    let mut w = World::open(&level_for(&OPEN, &c), 'A', c, 0);
    w.add_player(Control::Human);
    fell(&mut w, 1);
    put(&mut w, 0, 8, 8);
    for _ in 0..40 {
        w.step(&[Input { walk: Some(Dir8::E), ..Input::default() }]);
    }
    assert!(w.finished().is_some());
    assert_eq!(w.leave_with().members[1].lives, 2);
}

#[test]
fn a_partner_that_some_windows_do_not_show_is_fetched() {
    let row = ".".repeat(80);
    // To the left and right, and above and below, of someone in the middle of a large field.
    for (dx, dy) in [(-240, 0), (240, 0), (0, -140), (0, 140)] {
        let mut w = World::open(&level(&vec![row.as_str(); 80]), 'A', contents((40, 40)), 0);
        w.add_player(Control::Partner);
        put(&mut w, 0, 40, 40);
        let lead = w.players[0].body.clone();
        (w.players[1].body.x, w.players[1].body.y) = (lead.x + dx, lead.y + dy);
        for _ in 0..tuning::LOST_TICKS {
            // Without orders it stands where it is.
            w.step(&[]);
        }
        let b = &w.players[1].body;
        assert!((b.x - lead.x).abs() < 60 && (b.y - lead.y).abs() < 60, "{dx} {dy}: {} {}", b.x - lead.x, b.y - lead.y);
    }
}
