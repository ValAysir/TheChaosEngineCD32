//! Games of two and of three on the real levels, without any window.

use crate::scene::Library;
use ce_data::GameData;
use ce_sim::{partner, Control, Dir8, Input, Interlude, Kit, Press, Run, Stock};
use std::rc::Rc;
use std::sync::Arc;

const NONE: Press = Press {
    input: Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None },
    ask: false,
    confirm: false,
    pause: false,
    undo: false,
    gone: false,
    back: false,
};
const FIRE: Press = Press { input: Input { fire: true, ..NONE.input }, ..NONE };

fn real() -> (Library, Arc<Stock>) {
    let dir = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = GameData::open(std::path::Path::new(&dir)).unwrap();
    let kit = |c: usize| Kit {
        stamina: data.stamina(c).unwrap(),
        growth: data.growth(c).unwrap(),
        abilities: data.abilities(c).unwrap(),
        weapon: data.weapon(c).unwrap(),
    };
    let stock = Stock { kits: std::array::from_fn(kit), prices: data.prices().unwrap(), lives: data.first_lives().unwrap() };
    (Library::new(Rc::new(data)), Arc::new(stock))
}

/// Everybody taps fire in turn until the first level has begun.
fn hired(run: &mut Run, count: usize, levels: &Library) {
    for t in 0..2000 {
        if run.play().is_some() {
            return;
        }
        let presses: Vec<Press> = (0..count).map(|i| if t % 20 == 0 && t / 20 % count == i { FIRE } else { NONE }).collect();
        run.step(&presses, levels);
    }
    panic!("nothing begins");
}

/// Plays over these levels by itself: people do what the computer would, and wander about.
fn played(run: &mut Run, count: usize, levels: &Library, legs: usize, ticks: u32) -> Vec<u64> {
    let mut sums = Vec::new();
    for leg in 0..legs {
        for t in 0..ticks {
            let presses: Vec<Press> = (0..count)
                .map(|i| {
                    let Some(play) = run.play().filter(|p| p.between.is_none()) else {
                        return NONE;
                    };
                    let mut input = partner::think(&play.world, i);
                    let way = (t as usize / 70 + 3 * i + leg) * 5 % 8;
                    input.walk = input.walk.or(Some(Dir8::ALL[way]).filter(|_| t / 35 % 2 == 0));
                    input.fire |= t == 20 && play.waits;
                    input.special |= (t + 90 * i as u32) % 400 == 0;
                    input.switch = t % 500 == 0;
                    Press { input, ask: t % 300 < 3, ..NONE }
                })
                .collect();
            run.step(&presses, levels);
        }
        sums.push(run.checksum());
        run.finish();
        // Through whatever comes between: everybody presses in turn, and walks about in the shop.
        for t in 0..6000usize {
            let Some((it, _)) = run.play().and_then(|p| p.between.as_ref()) else {
                break;
            };
            let _: &Interlude = it;
            let walk = Some(if t / 300 % 2 == 0 { Dir8::S } else { Dir8::E }).filter(|_| t % 10 == 0);
            let press = Press { input: Input { fire: t % 10 == 5, special: t % 1500 == 1499, walk, ..NONE.input }, ..NONE };
            let presses: Vec<Press> = (0..count).map(|_| press).collect();
            run.step(&presses, levels);
        }
        assert!(run.play().is_some_and(|p| p.between.is_none()), "the shop never ends");
        sums.push(run.checksum());
    }
    sums
}

/// A game of two goes as it did when these were taken: on purpose they change only with the rules.
#[test]
#[ignore]
fn a_game_of_two_is_unchanged() {
    let (levels, stock) = real();
    for (controls, known) in [([Control::Human; 2], TWO_PEOPLE), ([Control::Human, Control::Partner], ONE_PERSON)] {
        let mut run = Run::hire(controls, false, stock.clone());
        hired(&mut run, 2, &levels);
        let sums = played(&mut run, 2, &levels, 5, 3000);
        assert_eq!(sums, known);
    }
}

const TWO_PEOPLE: [u64; 10] = [
    0x8f7e_61a4_8489_141e,
    0x9f9e_2141_5e80_f236,
    0x7309_7099_838a_ed53,
    0xedf0_de8f_5e7e_beff,
    0x1f27_6455_6ffb_26b9,
    0x11ab_8fc4_fc7d_eb56,
    0x5bd5_bfd7_03c0_e49e,
    0xef0a_a05b_ca8a_4164,
    0x4865_a4af_14f2_df2f,
    0x6c5b_4c15_1511_872a,
];
const ONE_PERSON: [u64; 10] = [
    0xf463_3ac9_f263_9c46,
    0xcd48_2141_9b1f_488f,
    0x4980_087e_7707_28a0,
    0x7074_3ba6_f00a_2c33,
    0xdfda_4d33_987b_1475,
    0x996f_b930_8298_3419,
    0x7275_fca5_8a7e_7d4c,
    0x4bd6_a2d1_c341_604e,
    0x38d5_25d6_17df_5d7a,
    0x2230_3f89_70a5_4d6a,
];

/// All sixteen levels with everything between them, for each mix of people and computer.
#[test]
#[ignore]
fn three_go_through_the_whole_game() {
    use Control::{Human, Partner};
    let (levels, stock) = real();
    for controls in [[Human; 3], [Human, Partner, Human], [Human, Partner, Partner]] {
        let play = || {
            let mut run = Run::hire(controls, false, stock.clone());
            hired(&mut run, 3, &levels);
            let start = std::time::Instant::now();
            let sums = played(&mut run, 3, &levels, 15, 1200);
            (sums, start.elapsed(), run)
        };
        let (one, time, run) = play();
        let world = &run.play().unwrap().world;
        assert_eq!((run.play().unwrap().start.level, world.players().len()), ('P', 3));
        println!("{controls:?}: {time:?}");
        assert_eq!(one, play().0, "the same presses, the same run");
    }
}

/// Two computer characters look like two, on every level, with everything there going for them.
#[test]
#[ignore]
fn two_partners_are_seen_as_two() {
    use Control::{Human, Partner};
    let (levels, stock) = real();
    let mut run = Run::hire([Human, Partner, Partner], false, stock);
    hired(&mut run, 3, &levels);
    let (mut close, mut all, mut longest, mut now) = (0, 0, (0, 'A'), 0);
    for level in 0..16 {
        for t in 0..3000usize {
            let walk = Some(Dir8::ALL[(t / 90 * 3 + level) % 8]).filter(|_| t / 90 % 2 == 0);
            run.step(&[Press { input: Input { walk, ..NONE.input }, ..NONE }, NONE, NONE], &levels);
            let Some(play) = run.play().filter(|p| p.between.is_none() && p.pause.is_none()) else {
                break;
            };
            let [_, a, b] = play.world.players() else { panic!() };
            if a.standing() && b.standing() {
                all += 1;
                // Passing each other is no harm.
                let one = (a.body.x - b.body.x).abs().max((a.body.y - b.body.y).abs()) < 8;
                now = if one { now + 1 } else { 0 };
                longest = longest.max((now, play.start.level));
                close += u32::from(one);
            }
        }
        run.skip(1, &levels);
    }
    println!("{close} of {all}, longest {longest:?}");
    assert!(all > 15_000 && close * 30 < all && longest.0 < 300, "{close} of {all}, {longest:?}");
}
