//! The whole run as one state: the same presses, the same run.

use super::run::*;
use super::test_maps::*;
use super::tests_level::{contents, OPEN};
use super::*;
use ce_data::contents::Object;
use ce_data::shop::Prices;
use std::sync::Arc;

const PEOPLE: [Control; 2] = [Control::Human; 2];
const FIRE: Press = Press { input: Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None }, ..NONE };
const NONE: Press = Press {
    input: Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None },
    confirm: false,
    pause: false,
    undo: false,
    gone: false,
    back: false,
};
const PAUSE: Press = Press { pause: true, ..NONE };

struct Made;

impl Levels for Made {
    fn world(&self, start: &Start) -> Option<World> {
        if start.level > 'C' {
            return None;
        }
        let mut c = contents((40, 40));
        c.objects = vec![Object { x: 96, y: 64, kind: 3, health: 3, ..Object::default() }];
        let mut world = World::open(&level_for(&OPEN, &c), start.level, c, 0);
        for _ in 1..start.characters.len() {
            world.add_player(Control::Partner);
        }
        world.set_party(start.party);
        Some(world)
    }
}

fn stock() -> Arc<Stock> {
    let kit = Kit { stamina: 60, ..Kit::default() };
    let prices = Prices { life: 100, skill: 10, stamina: 10, speed: 10, wisdom: 10, weapon: 10, special: 10, abilities: [10; 14] };
    Arc::new(Stock { kits: std::array::from_fn(|_| kit.clone()), prices, lives: 3 })
}

/// Past "GET READY", with everything let go again.
fn begin(run: &mut Run, levels: &dyn Levels) {
    let who = run.controls().iter().position(|c| *c == Control::Human).unwrap();
    let mut presses = [NONE; 3];
    (0..30).for_each(|_| run.step(&presses, levels));
    presses[who] = FIRE;
    run.step(&presses, levels);
    run.step(&[NONE; 3], levels);
    assert!(!run.play().unwrap().waits);
}

fn steps<const N: usize>(run: &mut Run, presses: [Press; N], ticks: u32) {
    for _ in 0..ticks {
        run.step(&presses, &Made);
    }
}

/// Pressed and let go, by one of the two.
fn tap(run: &mut Run, who: usize, press: Press) {
    let mut presses = [NONE; 2];
    presses[who] = press;
    steps(run, presses, 1);
    steps(run, [NONE; 2], 20);
}

/// Both have chosen, and the first level goes on.
fn playing(apart: bool) -> Run {
    let mut run = Run::hire(PEOPLE, apart, stock());
    steps(&mut run, [NONE; 2], 20);
    tap(&mut run, 1, FIRE);
    assert!(matches!(run.stage(), Stage::Hire(h) if h.picks().is_empty()), "the first one chooses first");
    tap(&mut run, 0, FIRE);
    tap(&mut run, 1, FIRE);
    steps(&mut run, [FIRE, NONE], 1);
    assert_eq!((run.begun(), run.play().unwrap().start.level, run.play().unwrap().fresh), (1, 'A', true));
    begin(&mut run, &Made);
    run
}

#[test]
fn the_same_presses_make_the_same_run() {
    let play = |stray: Option<u32>| {
        let mut run = playing(true);
        let (mut seed, mut sums) = (7u32, Vec::new());
        let mut copy = None;
        for t in 0..3000u32 {
            let mut presses = [NONE; 2];
            for p in &mut presses {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                p.input.walk = Dir8::ALL.get((seed >> 16 & 15) as usize).copied();
                p.input.fire = seed >> 20 & 3 == 0;
                p.input.special = seed >> 22 & 31 == 0;
                p.pause = seed >> 10 & 255 == 0;
            }
            presses[0].input.lock = stray.is_some_and(|s| (s..s + 300).contains(&t));
            if t == 1000 || t == 1600 {
                run.finish();
            }
            run.step(&presses, &Made);
            sums.push(run.checksum());
            if t == 1500 {
                copy = Some(run.clone());
            }
            if let Some(copy) = copy.as_mut().filter(|_| t > 1500 && t != 1600) {
                copy.step(&presses, &Made);
                if t < 1600 {
                    assert_eq!(copy.checksum(), run.checksum(), "{t}");
                }
            }
        }
        assert!(run.begun() > 1);
        sums
    };
    let one = play(None);
    assert_eq!(one, play(None));
    let other = play(Some(500));
    assert_eq!(one[..500], other[..500]);
    assert_ne!(one[500..], other[500..]);
}

#[test]
fn every_part_counts_in_the_checksum() {
    let run = playing(true);
    let sum = |change: &dyn Fn(&mut Run)| {
        let mut other = run.clone();
        change(&mut other);
        other.checksum()
    };
    let plain = run.checksum();
    assert_eq!(sum(&|_| {}), plain);
    assert_ne!(sum(&|r| r.pause()), plain);
    assert_ne!(sum(&|r| _ = r.finish()), plain);
    let after = |r: &mut Run, presses| {
        r.finish();
        steps(r, [NONE; 2], 30);
        steps(r, presses, 1);
    };
    assert_ne!(sum(&|r| after(r, [NONE; 2])), sum(&|r| after(r, [FIRE, NONE])));
    let mut hire = Run::hire(PEOPLE, true, stock());
    let before = hire.checksum();
    hire.step(&[NONE; 2], &Made);
    assert_ne!(hire.checksum(), before);
}

#[test]
fn either_can_pause_and_go_on() {
    for (one, two) in [(0, 0), (0, 1), (1, 0)] {
        let mut run = playing(true);
        let paused = |r: &Run| r.play().unwrap().pause.is_some();
        tap(&mut run, one, PAUSE);
        assert!(paused(&run));
        let still = run.play().unwrap().world.checksum();
        steps(&mut run, [NONE; 2], 10);
        assert_eq!(run.play().unwrap().world.checksum(), still);
        tap(&mut run, two, PAUSE);
        assert!(!paused(&run));
        // Both at nearly the same time mean one pause.
        steps(&mut run, [PAUSE, NONE], 1);
        steps(&mut run, [NONE; 2], 4);
        steps(&mut run, [NONE, PAUSE], 1);
        assert!(paused(&run));
        steps(&mut run, [NONE; 2], 30);
        steps(&mut run, [PAUSE, PAUSE], 1);
        assert!(!paused(&run));
    }
}

fn leave(run: &mut Run, who: usize) {
    tap(run, who, PAUSE);
    let up = Press { input: Input { walk: Some(Dir8::N), ..NONE.input }, ..NONE };
    tap(run, who, up);
    tap(run, who, FIRE);
}

#[test]
fn one_who_leaves_from_afar_leaves_the_other_playing() {
    for who in 0..2 {
        let mut run = playing(true);
        leave(&mut run, who);
        assert!(run.play().unwrap().pause.is_none());
        assert_eq!((run.controls()[who], run.controls()[1 - who]), (Control::Partner, Control::Human));
        assert_eq!(run.play().unwrap().world.players()[who].control, Control::Partner);
        // The other now has it all: the computer follows, the shop is his, and he can end it.
        let mut going = NONE;
        going.input.walk = Some(Dir8::E);
        let mut presses = [NONE; 2];
        presses[1 - who] = going;
        presses[who] = PAUSE;
        steps(&mut run, presses, 100);
        assert!(run.play().unwrap().pause.is_none(), "whoever is gone presses nothing");
        run.finish();
        steps(&mut run, [NONE; 2], 60);
        tap(&mut run, 1 - who, FIRE);
        assert_eq!(run.play().unwrap().start.level, 'B');
        begin(&mut run, &Made);
        leave(&mut run, 1 - who);
        assert!(matches!(run.stage(), Stage::Over(End::Left)));
    }
    let mut run = playing(false);
    leave(&mut run, 1);
    assert!(matches!(run.stage(), Stage::Over(End::Left)), "at one machine that is the end for both");
}

#[test]
fn someone_who_is_cut_off_is_played_by_the_computer() {
    let mut run = playing(true);
    let gone = Press { gone: true, ..FIRE };
    steps(&mut run, [NONE, gone], 1);
    steps(&mut run, [NONE; 2], 1);
    assert_eq!(run.controls(), [Control::Human, Control::Partner]);
    // While hiring, whoever is left chooses for both.
    for who in 0..2 {
        let mut run = Run::hire(PEOPLE, true, stock());
        let mut presses = [NONE; 2];
        presses[who] = gone;
        steps(&mut run, presses, 20);
        for _ in 0..3 {
            tap(&mut run, 1 - who, FIRE);
        }
        assert_eq!(run.begun(), 1, "{who}");
    }
}

#[test]
fn a_level_that_cannot_be_read_ends_it() {
    let mut run = playing(true);
    run.skip(2, &Made);
    assert_eq!((run.play().unwrap().start.level, run.play().unwrap().fresh), ('C', false));
    run.skip(1, &Made);
    assert!(matches!(run.stage(), Stage::Over(End::Broken)));
    steps(&mut run, [PAUSE, FIRE], 3);
    run.pause();
    run.finish();
    run.skip(1, &Made);
}

/// All the characters on a wide level, one person.
struct Wide;

impl Levels for Wide {
    fn world(&self, start: &Start) -> Option<World> {
        let row = ".".repeat(80);
        let mut world = World::open(&level(&vec![row.as_str(); 80]), start.level, contents((640, 640)), 0);
        (1..start.characters.len()).for_each(|_| _ = world.add_player(Control::Partner));
        world.set_party(start.party);
        Some(world)
    }
}

/// One person and as many of the computer's, all with these three abilities, some way into a level.
fn able(computers: usize) -> Run {
    let kit = Kit { stamina: 60, abilities: vec![Ability::Bomb, Ability::Map, Ability::Shield], ..Kit::default() };
    let stock = Arc::new(Stock { kits: std::array::from_fn(|_| kit.clone()), ..(*stock()).clone() });
    let controls = Few::from_fn(1 + computers, |i| if i == 0 { Control::Human } else { Control::Partner });
    let mut run = Run::resume(Start { level: 'A', entrance: 0, characters: Few::from_fn(1 + computers, |i| i), party: Party::new([60; 3], 3) }, controls, false, stock, &Wide);
    let Stage::Play(play) = run.stage_mut() else { panic!() };
    for i in 0..1 + computers {
        play.world.set_kit(i, kit.clone());
        play.world.players[i].owned = 0b111;
    }
    begin(&mut run, &Wide);
    run
}

fn alone(run: &mut Run, press: Press, ticks: u32) {
    (0..ticks).for_each(|_| run.step(&[press, NONE, NONE], &Wide));
}

fn pad(way: Dir8) -> Press {
    Press { input: Input { pad: Some(way), ..NONE.input }, ..NONE }
}

fn ready_of(run: &Run) -> Vec<Ability> {
    let world = &run.play().unwrap().world;
    (0..world.players().len()).map(|i| world.ability(i).unwrap()).collect()
}

const CYCLE: Press = Press { input: Input { switch: true, ..NONE.input }, ..NONE };
const USE: Press = Press { input: Input { special: true, ..NONE.input }, ..NONE };

fn once(run: &mut Run, press: Press) {
    alone(run, press, 5);
    alone(run, NONE, 3);
}

/// Special power of everybody.
fn power(run: &mut Run, powers: &[u8]) {
    let Stage::Play(play) = run.stage_mut() else { panic!() };
    for (player, &n) in play.world.players.iter_mut().zip(powers) {
        player.special = n;
    }
}

fn powers(run: &Run) -> Vec<u8> {
    run.play().unwrap().world.players().iter().map(|p| p.special).collect()
}

#[test]
fn the_pad_is_for_the_computers_abilities() {
    use Ability::{Bomb, Map, Shield};
    // Left and up are for the first of them, right and down for the second.
    let mut run = able(2);
    let at = run.play().unwrap().world.players()[0].body.clone();
    let mut press = |way| {
        once(&mut run, pad(way));
        ready_of(&run)
    };
    assert_eq!(press(Dir8::W), [Bomb, Map, Bomb], "held for some ticks it is one press");
    assert_eq!(press(Dir8::E), [Bomb, Map, Map]);
    assert_eq!(press(Dir8::W), [Bomb, Shield, Map]);
    assert_eq!(press(Dir8::NW), [Bomb, Shield, Map], "between two it is neither");
    assert_eq!(press(Dir8::W), [Bomb, Bomb, Map]);
    // A thumb that slips.
    for (way, ticks) in [(Dir8::W, 4), (Dir8::SW, 4), (Dir8::W, 4)] {
        alone(&mut run, pad(way), ticks);
    }
    alone(&mut run, NONE, 3);
    assert_eq!(ready_of(&run), [Bomb, Map, Map]);
    assert_eq!(run.play().unwrap().world.players()[0].body, at, "it does not walk");
    once(&mut run, pad(Dir8::W));
    once(&mut run, pad(Dir8::E));
    power(&mut run, &[2, 2, 2]);
    once(&mut run, pad(Dir8::N));
    assert_eq!(powers(&run), [2, 1, 2]);
    once(&mut run, pad(Dir8::S));
    assert_eq!(powers(&run), [2, 1, 1]);
}

#[test]
fn with_one_computer_the_other_side_of_the_pad_does_nothing() {
    let mut run = able(1);
    power(&mut run, &[2, 2]);
    for way in [Dir8::E, Dir8::S] {
        once(&mut run, pad(way));
    }
    assert_eq!((ready_of(&run), powers(&run)), (vec![Ability::Bomb; 2], vec![2, 2]));
    once(&mut run, pad(Dir8::W));
    assert_eq!(ready_of(&run), [Ability::Bomb, Ability::Map]);
}

#[test]
fn going_through_abilities_goes_on_to_those_of_the_computer() {
    use Ability::{Bomb, Map, Shield};
    let mut run = able(2);
    let mut seen = Vec::new();
    for _ in 0..10 {
        seen.push(run.play().unwrap().world.ready(0).unwrap());
        once(&mut run, CYCLE);
    }
    assert_eq!(seen, [(0, Bomb), (0, Map), (0, Shield), (1, Bomb), (1, Map), (1, Shield), (2, Bomb), (2, Map), (2, Shield), (0, Bomb)]);
    // His own choice stays as it is.
    assert_eq!(ready_of(&run)[1..], [Bomb, Bomb]);
}

#[test]
fn a_borrowed_ability_takes_its_owners_power_and_is_used_where_the_borrower_is() {
    use Ability::{Bomb, Map, Shield};
    let mut run = able(1);
    power(&mut run, &[1, 1]);
    for _ in 0..2 {
        once(&mut run, CYCLE);
    }
    assert_eq!(run.play().unwrap().world.ready(0), Some((0, Shield)));
    once(&mut run, CYCLE);
    once(&mut run, USE);
    let world = &run.play().unwrap().world;
    assert_eq!((powers(&run), world.ready(0)), (vec![1, 0], Some((1, Bomb))), "it stays until the next change");
    assert_eq!(world.gadgets.last().map(|g| g.by), Some(0));
    once(&mut run, USE);
    assert_eq!(powers(&run), [1, 0], "his own is not used by mistake");
    once(&mut run, CYCLE);
    assert_eq!(run.play().unwrap().world.ready(0), Some((1, Map)));
    // Once a person plays that character, it is his.
    run.set_control(1, Control::Human);
    alone(&mut run, NONE, 2);
    assert_eq!(run.play().unwrap().world.ready(0), Some((0, Shield)));
    run.set_control(1, Control::Partner);
    alone(&mut run, NONE, 2);
    assert_eq!(run.play().unwrap().world.ready(0), Some((0, Shield)));
}

#[test]
fn a_borrowed_ability_outlasts_a_fall() {
    let mut run = able(1);
    for _ in 0..4 {
        once(&mut run, CYCLE);
    }
    let before = run.play().unwrap().world.ready(0);
    assert_eq!(before, Some((1, Ability::Map)));
    let Stage::Play(play) = run.stage_mut() else { panic!() };
    play.world.players[0].health = 1;
    play.world.harm(0, 9);
    alone(&mut run, NONE, 5);
    let world = &run.play().unwrap().world;
    assert_eq!((world.players()[0].lives, world.ready(0)), (2, before));
}

#[test]
fn the_pad_that_opens_a_map_closes_it() {
    let mut run = able(1);
    power(&mut run, &[0, 2]);
    once(&mut run, pad(Dir8::W));
    once(&mut run, pad(Dir8::N));
    assert!(run.play().unwrap().world.map_open());
    once(&mut run, pad(Dir8::N));
    assert_eq!((run.play().unwrap().world.map_open(), powers(&run)), (false, vec![0, 1]));
    once(&mut run, NONE);
    assert_eq!(powers(&run), [0, 1], "nor does it do anything later");
}

#[test]
fn nothing_is_borrowed_from_the_fallen() {
    let mut run = able(1);
    for _ in 0..3 {
        once(&mut run, CYCLE);
    }
    assert_eq!(run.play().unwrap().world.ready(0).unwrap().0, 1);
    let Stage::Play(play) = run.stage_mut() else { panic!() };
    play.world.players[1].out = true;
    alone(&mut run, NONE, 1);
    assert_eq!(run.play().unwrap().world.ready(0).unwrap().0, 0);
}

#[test]
fn two_people_have_their_own_pads_and_nobody_to_order() {
    let mut run = able(1);
    run.set_control(1, Control::Human);
    run.step(&[pad(Dir8::W), CYCLE], &Wide);
    alone(&mut run, NONE, 3);
    assert_eq!(ready_of(&run), [Ability::Bomb, Ability::Map]);
}

#[test]
fn in_menus_the_pad_moves_about() {
    let mut run = able(1);
    alone(&mut run, PAUSE, 1);
    alone(&mut run, NONE, 20);
    let line = |run: &Run| run.play().unwrap().pause.as_ref().unwrap().cursor;
    assert_eq!(line(&run), 0);
    alone(&mut run, pad(Dir8::S), 1);
    assert_eq!(line(&run), 1);
    // Closed with the pad still held, it does nothing until it is let go.
    alone(&mut run, NONE, 5);
    alone(&mut run, Press { pause: true, ..pad(Dir8::W) }, 1);
    alone(&mut run, pad(Dir8::W), 10);
    assert!(run.play().unwrap().pause.is_none());
    assert_eq!(ready_of(&run), [Ability::Bomb; 2]);
    alone(&mut run, NONE, 2);
    alone(&mut run, pad(Dir8::W), 2);
    assert_eq!(ready_of(&run), [Ability::Bomb, Ability::Map]);
    // Choosing characters, too.
    let mut run = Run::hire([Control::Human, Control::Partner], false, stock());
    steps(&mut run, [NONE; 2], 30);
    let at = |run: &Run| if let Stage::Hire(h) = run.stage() { h.cursor() } else { panic!() };
    let before = at(&run);
    steps(&mut run, [pad(Dir8::E), NONE], 1);
    assert_ne!(at(&run), before);
}

#[test]
fn a_level_waits_until_somebody_begins() {
    let start = Start { level: 'A', entrance: 0, characters: [0, 1].into(), party: Party::new([60; 2], 3) };
    for (who, press) in [(0, FIRE), (1, FIRE), (1, Press { confirm: true, ..NONE }), (0, Press { input: Input { special: true, ..NONE.input }, ..NONE })] {
        let mut run = Run::resume(start, PEOPLE, true, stock(), &Made);
        let mut presses = [NONE; 2];
        presses[who] = press;
        // Still held from before, and then nothing at all.
        if !press.confirm {
            steps(&mut run, presses, 40);
        }
        let still = run.play().unwrap().world.checksum();
        steps(&mut run, [NONE; 2], 500);
        assert!(run.play().unwrap().waits && run.play().unwrap().world.checksum() == still);
        steps(&mut run, presses, 1);
        assert_eq!((run.play().unwrap().waits, run.noises()), (false, &[Noise::Begin { all: true }][..]));
        // Held on it fires no shot.
        steps(&mut run, presses, 20);
        assert!(run.play().unwrap().world.bullets().is_empty());
        steps(&mut run, [NONE; 2], 2);
        steps(&mut run, [FIRE, NONE], 2);
        assert!(!run.play().unwrap().world.bullets().is_empty());
    }
    // Too soon to be meant; and it can be paused.
    let mut run = Run::resume(start, PEOPLE, true, stock(), &Made);
    steps(&mut run, [NONE; 2], 1);
    steps(&mut run, [FIRE, NONE], 1);
    assert!(run.play().unwrap().waits);
    tap(&mut run, 0, PAUSE);
    assert!(run.play().unwrap().pause.is_some());
}

#[test]
fn who_begins_alone_is_announced_alone() {
    let mut party = Party::new([60; 2], 3);
    party.members[1].lives = 0;
    let start = Start { level: 'A', entrance: 0, characters: [0, 1].into(), party };
    let mut run = Run::resume(start, [Control::Human, Control::Partner], false, stock(), &Made);
    steps(&mut run, [NONE; 2], 20);
    steps(&mut run, [FIRE, NONE], 1);
    assert_eq!(run.noises(), [Noise::Begin { all: false }]);
}

/// Three characters, all of them people's; the ones with the same number sit at one machine.
fn trio(homes: [u8; 3]) -> Run {
    let mut run = Run::hire([Control::Human; 3], true, stock()).at_homes(homes);
    for who in [0, 1, 2, 0] {
        steps(&mut run, [NONE; 3], 20);
        let mut presses = [NONE; 3];
        presses[who] = FIRE;
        steps(&mut run, presses, 1);
    }
    begin(&mut run, &Made);
    run
}

fn leave_of_three(run: &mut Run, who: usize) {
    let up = Press { input: Input { walk: Some(Dir8::N), ..NONE.input }, ..NONE };
    for press in [PAUSE, up, FIRE] {
        let mut presses = [NONE; 3];
        presses[who] = press;
        steps(run, presses, 1);
        steps(run, [NONE; 3], 20);
    }
}

#[test]
fn whoever_ends_it_at_one_machine_ends_it_for_all_who_sit_there() {
    use Control::{Human, Partner};
    for (homes, who, left) in [
        ([0, 0, 1], 0, [Partner, Partner, Human]),
        ([0, 0, 1], 1, [Partner, Partner, Human]),
        ([0, 0, 1], 2, [Human, Human, Partner]),
        ([0, 1, 1], 2, [Human, Partner, Partner]),
        ([0, 1, 2], 1, [Human, Partner, Human]),
    ] {
        let mut run = trio(homes);
        leave_of_three(&mut run, who);
        assert_eq!(run.controls(), left, "{homes:?} {who}");
        assert!(run.play().unwrap().pause.is_none());
    }
    // Those who are left at one machine end it all.
    let mut run = trio([0, 0, 1]);
    leave_of_three(&mut run, 2);
    leave_of_three(&mut run, 1);
    assert!(matches!(run.stage(), Stage::Over(End::Left)));
}

#[test]
fn one_of_two_at_a_machine_goes_and_comes_back() {
    use Control::{Human, Partner};
    let mut run = trio([0, 0, 1]);
    let press = |p| [NONE, p, NONE];
    let (gone, back) = (Press { gone: true, ..NONE }, Press { back: true, ..NONE });
    steps(&mut run, press(back), 3);
    assert_eq!(run.controls(), [Human; 3], "he is there already");
    steps(&mut run, press(gone), 3);
    assert_eq!(run.controls(), [Human, Partner, Human]);
    steps(&mut run, press(back), 3);
    assert_eq!(run.controls(), [Human; 3]);
    assert_eq!(run.play().unwrap().world.players()[1].control, Human);
    // Once nobody at that machine plays, nobody there can come back.
    leave_of_three(&mut run, 0);
    steps(&mut run, press(back), 3);
    assert_eq!(run.controls(), [Partner, Partner, Human]);
}
