//! The whole run as one state: the same presses, the same run.

use super::run::*;
use super::test_maps::*;
use super::tests_level::{contents, OPEN};
use super::*;
use ce_data::contents::Object;
use ce_data::shop::Prices;
use std::sync::Arc;

const PEOPLE: [Control; 2] = [Control::Human; 2];
const FIRE: Press = Press { input: Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false }, ..NONE };
const NONE: Press = Press {
    input: Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false },
    ask: false,
    confirm: false,
    pause: false,
    undo: false,
    gone: false,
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
        let mut world = World::open(&level(&OPEN), start.level, c, 0);
        world.add_player(Control::Partner);
        world.set_party(start.party);
        Some(world)
    }
}

fn stock() -> Arc<Stock> {
    let kit = Kit { stamina: 60, ..Kit::default() };
    let prices = Prices { life: 100, skill: 10, stamina: 10, speed: 10, wisdom: 10, weapon: 10, special: 10, abilities: [10; 14] };
    Arc::new(Stock { kits: std::array::from_fn(|_| kit.clone()), prices, lives: 3 })
}

fn steps(run: &mut Run, presses: [Press; 2], ticks: u32) {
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
    steps(&mut run, [NONE; 2], 60);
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
    assert_ne!(sum(&|r| r.finish()), plain);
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
        steps(&mut run, [NONE; 2], 60);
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

/// Three characters on a level, one person.
struct Wide;

impl Levels for Wide {
    fn world(&self, start: &Start) -> Option<World> {
        let row = ".".repeat(80);
        let mut world = World::open(&level(&vec![row.as_str(); 80]), start.level, contents((640, 640)), 0);
        world.add_player(Control::Partner);
        world.add_player(Control::Partner);
        world.set_party(start.party);
        Some(world)
    }
}

#[test]
fn an_order_stays_with_the_one_it_was_meant_for() {
    let controls = [Control::Human, Control::Partner, Control::Partner];
    let start = Start { level: 'A', entrance: 0, characters: [0, 1, 2].into(), party: Party::new([60; 3], 3) };
    let mut run = Run::resume(start, controls, false, stock(), &Wide);
    let go = |run: &mut Run, press: Press, ticks: u32| (0..ticks).for_each(|_| run.step(&[press, NONE, NONE], &Wide));
    go(&mut run, NONE, 80);
    let first = run.play().unwrap().ordered().unwrap();
    let hold = Press { ask: true, ..NONE };
    go(&mut run, hold, 5);
    go(&mut run, Press { input: Input { switch: true, ..NONE.input }, ..hold }, 5);
    // Now the other one comes nearer.
    let mut there = |i: usize, by: i32| {
        let Stage::Play(play) = run.stage_mut() else { panic!() };
        let lead = play.world.players[0].body.clone();
        play.world.players[i].body.x = lead.x + by;
        play.world.players[i].body.y = lead.y;
    };
    there(first, 60);
    there(3 - first, 20);
    go(&mut run, NONE, 10);
    assert_eq!(run.play().unwrap().ordered(), Some(first), "the tap that follows is for him, too");
    go(&mut run, NONE, 150);
    let after = run.play().unwrap();
    assert_eq!(after.ordered(), after.world.ordered(0));
}
