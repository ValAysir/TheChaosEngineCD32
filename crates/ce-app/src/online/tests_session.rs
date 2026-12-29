//! Two sessions over a made-up line, and one that goes back all the time.

use super::*;
use crate::scene::Library;
use ce_data::{GameData, CHARACTERS};
use ce_sim::{Kit, Party, Stock};
use ggrs::Message;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const PEOPLE: [Control; 2] = [Control::Human; 2];

struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % sides
    }

    /// Somebody who walks about and presses everything.
    fn press(&mut self, before: &Press, t: u32) -> Press {
        let mut p = Press { confirm: self.roll(300) == 0, pause: self.roll(1500) == 0, undo: self.roll(500) == 0, ..*before };
        if t % 9 == 0 {
            p.input.walk = Dir8::ALL.get(self.roll(10) as usize).copied();
            p.input.aim = Dir8::ALL.get(self.roll(30) as usize).copied();
            p.input.fire = self.roll(3) > 0;
            p.input.lock = self.roll(5) == 0;
            p.input.special = self.roll(9) == 0;
            p.input.switch = self.roll(9) == 0;
            p.ask = self.roll(9) == 0;
        }
        p
    }
}

fn real() -> (Library, Arc<Stock>) {
    let folder = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
    let data = Rc::new(GameData::open(std::path::Path::new(&folder)).unwrap());
    let kit = |c: usize| Kit { stamina: data.stamina(c).unwrap(), growth: data.growth(c).unwrap(), abilities: data.abilities(c).unwrap(), weapon: data.weapon(c).unwrap() };
    assert_eq!(CHARACTERS.len(), 6);
    let stock = Stock { kits: std::array::from_fn(kit), prices: data.prices().unwrap(), lives: data.first_lives().unwrap() };
    (Library::new(data), Arc::new(stock))
}

/// A run at the start of a level, rich enough for the shop.
fn at(level: char, stock: &Arc<Stock>, levels: &Library) -> Run {
    let mut party = Party::of([&stock.kits[0], &stock.kits[4]], 9);
    party.treasure = 5000;
    Run::resume(Start { level, entrance: 0, characters: [0, 4].into(), party }, PEOPLE, true, stock.clone(), levels)
}

fn after(level: char, stock: &Arc<Stock>, levels: &Library) -> Run {
    let mut run = at(level, stock, levels);
    run.finish();
    run
}

#[test]
fn presses_survive_the_wire() {
    let mut dice = Dice(5);
    let mut p = Press::default();
    assert_eq!(Wire::new(&p), Wire::default());
    for t in 0..2000 {
        p = dice.press(&p, t);
        assert_eq!(Wire::new(&p).press(), p);
        let guess = Guess::predict(Wire::new(&p)).press();
        assert_eq!(guess, Press { confirm: false, pause: false, undo: false, ..p });
    }
    for bits in 0..=u16::MAX {
        Wire(bits).press();
    }
}

#[test]
fn a_noise_played_again_is_heard_once() {
    let mut echo = Echo::default();
    assert_eq!(echo.fresh(10, &[Noise::Coin]), [Noise::Coin]);
    assert_eq!(echo.fresh(11, &[Noise::Coin, Noise::Clang]), [Noise::Coin, Noise::Clang], "a new one is a new one");
    // Back to 9: the coin came a tick earlier, and somebody was hit instead.
    assert_eq!(echo.fresh(9, &[Noise::Coin]), []);
    assert_eq!(echo.fresh(10, &[Noise::Struck]), [Noise::Struck]);
    assert_eq!(echo.fresh(11, &[]), []);
    assert_eq!(echo.fresh(12, &[Noise::Struck]), [Noise::Struck]);
    for f in 13..1000 {
        echo.fresh(f, &[Noise::Coin]);
    }
    assert!(echo.heard.len() < 50);
}

#[test]
#[ignore]
fn going_back_all_the_time_changes_nothing() {
    let (levels, stock) = real();
    let mut runs = vec![Run::hire(PEOPLE, true, stock.clone())];
    runs.extend("AEHLP".chars().map(|l| at(l, &stock, &levels)));
    // Through the bonus and the shop to the next level.
    runs.extend("BDK".chars().map(|l| after(l, &stock, &levels)));
    for (n, mut run) in runs.into_iter().enumerate() {
        let mut test = SessionBuilder::<Terms>::new()
            .with_num_players(2)
            .unwrap()
            .with_max_prediction_window(8)
            .with_check_distance(7)
            .with_input_delay(1)
            .start_synctest_session()
            .unwrap();
        let (mut dice, mut presses) = (Dice(n as u32 + 1), [Press::default(); 2]);
        for t in 0..5000 {
            for (i, p) in presses.iter_mut().enumerate() {
                *p = dice.press(p, t);
                test.add_local_input(i, Wire::new(p)).unwrap();
            }
            // It compares every tick with the first time that it was played.
            for request in test.advance_frame().expect("in step") {
                match request {
                    GgrsRequest::SaveGameState { cell, frame } => cell.save(frame, Some(run.clone()), Some(run.checksum().into())),
                    GgrsRequest::LoadGameState { cell, .. } => run = cell.load().unwrap(),
                    GgrsRequest::AdvanceFrame { inputs } => run.step(&[inputs[0].0.press(), inputs[1].0.press()], &levels),
                }
            }
        }
        println!("{n}: {} levels begun, now {:?}", run.begun(), run.play().map(|p| (p.start.level, p.between.is_some())));
    }
}

/// Messages on their way, by the tick on which they arrive.
#[derive(Default)]
struct Wires {
    now: u32,
    way: [Vec<(u32, Message)>; 2],
    dice: u32,
    delay: u32,
    uneven: u32,
    lost: u32,
    cut: bool,
}

struct End {
    wires: Rc<RefCell<Wires>>,
    me: usize,
}

impl NonBlockingSocket<Seat> for End {
    fn send_to(&mut self, msg: &Message, _: &Seat) {
        let mut w = self.wires.borrow_mut();
        let mut dice = Dice(w.dice);
        if dice.roll(100) >= w.lost && !w.cut {
            for _ in 0..1 + u32::from(dice.roll(50) == 0) {
                let when = w.now + w.delay + dice.roll(w.uneven + 1);
                w.way[1 - self.me].push((when, msg.clone()));
            }
        }
        w.dice = dice.0;
    }

    fn receive_all_messages(&mut self) -> Vec<(Seat, Message)> {
        let mut w = self.wires.borrow_mut();
        let now = w.now;
        let (here, later) = std::mem::take(&mut w.way[self.me]).into_iter().partition(|(t, _)| *t <= now);
        w.way[self.me] = later;
        let here: Vec<(u32, Message)> = here;
        here.into_iter().map(|(_, m)| ((1 - self.me) as Seat, m)).collect()
    }
}

struct Pair {
    wires: Rc<RefCell<Wires>>,
    sides: [Session; 2],
    dice: [Dice; 2],
    presses: [Press; 2],
    begun: [Vec<char>; 2],
    noises: [usize; 2],
    taken: [u32; 2],
}

impl Pair {
    fn new(run: &Run, wires: Wires) -> Pair {
        let wires = Rc::new(RefCell::new(wires));
        let side = |me| Session::new(run.clone(), me, 2, End { wires: wires.clone(), me }).unwrap();
        Pair { sides: [side(0), side(1)], wires, dice: [Dice(11), Dice(22)], presses: Default::default(), begun: Default::default(), noises: [0; 2], taken: [0; 2] }
    }

    /// `who` is awake. Ticks go by faster than in play.
    fn tick(&mut self, who: [bool; 2], idle: bool, levels: &Library) {
        self.wires.borrow_mut().now += 1;
        for i in 0..2 {
            if who[i] {
                let press = if idle { Press::default() } else { self.presses[i] };
                let tick = self.sides[i].tick(&press, levels);
                if tick.taken {
                    self.taken[i] += 1;
                    self.presses[i] = self.dice[i].press(&self.presses[i], self.taken[i]);
                }
                self.noises[i] += tick.noises.len();
                self.begun[i].extend(tick.begun.map(|s| s.level));
            }
        }
        std::thread::sleep(Duration::from_micros(700));
    }

    fn alike(&self) {
        assert!(!self.sides[0].differs() && !self.sides[1].differs());
    }
}

#[test]
#[ignore]
fn two_machines_stay_alike_over_any_line() {
    let (levels, stock) = real();
    for (delay, uneven, lost) in [(0, 0, 0), (2, 1, 1), (4, 3, 5), (8, 6, 20)] {
        let run = if delay == 2 { after('D', &stock, &levels) } else { Run::hire(PEOPLE, true, stock.clone()) };
        let mut pair = Pair::new(&run, Wires { dice: 3, delay, uneven, lost, ..Wires::default() });
        for _ in 0..6000 {
            pair.tick([true; 2], false, &levels);
            pair.alike();
        }
        println!("{delay} {uneven} {lost}%: {:?} ticks, {:?} noises, {:?}", pair.taken, pair.noises, pair.begun);
        assert!(pair.taken[0].abs_diff(pair.taken[1]) < 20 && pair.taken[0] > 1000, "{:?}", pair.taken);
        // Time to agree on the last of it.
        for _ in 0..100 {
            pair.tick([true; 2], true, &levels);
        }
        assert_eq!(pair.begun[0], pair.begun[1]);
        assert!(!pair.begun[0].is_empty());
        if delay < 4 {
            assert!(pair.taken[0] > 5000, "a good line does not slow it down");
        }
    }
}

#[test]
#[ignore]
fn one_stands_still_and_comes_back() {
    let (levels, stock) = real();
    let mut pair = Pair::new(&at('A', &stock, &levels), Wires { delay: 2, ..Wires::default() });
    for _ in 0..300 {
        pair.tick([true; 2], false, &levels);
    }
    let before = pair.taken[0];
    let slept = Instant::now();
    while slept.elapsed() < Duration::from_millis(1500) {
        pair.tick([true, false], false, &levels);
    }
    assert!(pair.taken[0] - before <= AHEAD as u32 + 4);
    assert!(matches!(pair.sides[0].link(), Link::Waiting(t) if t > PATIENCE));
    for _ in 0..500 {
        pair.tick([true; 2], false, &levels);
    }
    assert!(pair.taken[0] - before > 300 && pair.sides[0].link() == Link::Good);
    pair.alike();
}

#[test]
#[ignore]
fn one_goes_and_the_other_plays_on() {
    let (levels, stock) = real();
    for who in 0..2 {
        for cut in [false, true] {
            let mut pair = Pair::new(&at('A', &stock, &levels), Wires { delay: 3, ..Wires::default() });
            for _ in 0..300 {
                pair.tick([true; 2], false, &levels);
            }
            let mut awake = [true; 2];
            awake[who] = false;
            let stays = 1 - who;
            if cut {
                pair.wires.borrow_mut().cut = true;
                let start = Instant::now();
                while !pair.sides[stays].deserted() {
                    pair.tick(awake, false, &levels);
                    assert!(start.elapsed() < GIVE_UP + Duration::from_secs(2));
                }
                assert!(start.elapsed() > GIVE_UP / 2);
            } else {
                pair.sides[stays].part();
                for _ in 0..20 {
                    pair.tick(awake, false, &levels);
                }
                assert!(pair.sides[stays].deserted());
            }
            assert_eq!(pair.sides[stays].run().controls()[who], Control::Partner);
        }
    }
}

#[test]
#[ignore]
fn a_long_line_does_not_keep_anybody_from_leaving() {
    let (levels, stock) = real();
    // Longer than presses are held back: the last ticks are guesses all the time.
    for delay in [4, 6, 8] {
        let mut pair = Pair::new(&after('C', &stock, &levels), Wires { delay, ..Wires::default() });
        while pair.taken.iter().any(|&t| t < 100) {
            pair.tick([true; 2], true, &levels);
        }
        // Through the bonus screen, for a level that is saved.
        let press = |fire| Press { input: Input { fire, ..Input::default() }, ..Press::default() };
        pair.presses[0] = press(true);
        for fire in [true, false] {
            let p = press(fire);
            for _ in 0..40 {
                pair.wires.borrow_mut().now += 1;
                for i in 0..2 {
                    let mine = if i == 0 { p } else { Press::default() };
                    let tick = pair.sides[i].tick(&mine, &levels);
                    pair.begun[i].extend(tick.begun.map(|s| s.level));
                }
                std::thread::sleep(Duration::from_micros(700));
            }
        }
        assert_eq!(pair.begun, [vec!['D'], vec!['D']], "{delay}");
        // Out by the pause menu.
        let up = Press { input: Input { walk: Some(Dir8::N), ..Input::default() }, ..Press::default() };
        for p in [Press { pause: true, ..Press::default() }, up, press(true)] {
            let mut taken = false;
            for _ in 0..40 {
                pair.wires.borrow_mut().now += 1;
                taken |= pair.sides[0].tick(&if taken { Press::default() } else { p }, &levels).taken;
                pair.sides[1].tick(&Press::default(), &levels);
                std::thread::sleep(Duration::from_micros(700));
            }
        }
        assert!(pair.sides[0].left() && pair.sides[1].deserted(), "{delay}");
        assert!(!pair.sides[0].deserted() && !pair.sides[1].left());
    }
}

#[test]
#[ignore]
fn a_goodbye_is_understood_at_any_moment() {
    let (levels, stock) = real();
    for n in 0..40u32 {
        let mut pair = Pair::new(&at('A', &stock, &levels), Wires { delay: n % 5, dice: n, uneven: n % 3, ..Wires::default() });
        // From the very beginning on.
        for _ in 0..n * 3 {
            pair.tick([true; 2], false, &levels);
        }
        pair.sides[0].part();
        for _ in 0..3 {
            pair.tick([true, false], false, &levels);
        }
        assert!(pair.sides[0].deserted());
        let mut run = pair.sides[0].run().clone();
        run.at_one_machine();
        for _ in 0..50 {
            run.step(&[Press::default(); 2], &levels);
        }
        assert_eq!(run.controls(), [Control::Human, Control::Partner]);
    }
}

#[test]
#[ignore]
fn a_difference_is_noticed() {
    let (levels, stock) = real();
    let wires = Rc::new(RefCell::new(Wires { delay: 1, ..Wires::default() }));
    let side = |me: usize, level| Session::new(at(level, &stock, &levels), me, 1, End { wires: wires.clone(), me }).unwrap();
    let mut sides = [side(0, 'A'), side(1, 'B')];
    for _ in 0..500 {
        wires.borrow_mut().now += 1;
        for s in &mut sides {
            s.tick(&Press::default(), &levels);
        }
        std::thread::sleep(Duration::from_micros(700));
    }
    assert!(sides[0].differs() && sides[1].differs());
}
