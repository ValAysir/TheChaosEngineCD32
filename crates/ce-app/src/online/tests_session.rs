//! Sessions over a made-up line, and one that goes back all the time.

use super::*;
use crate::scene::Library;
use ce_data::{GameData, CHARACTERS};
use ce_sim::{Kit, Party, Stock};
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
        // One who has gone is gone for good unless he sits beside somebody.
        let mut p = Press { gone: false, back: false, confirm: self.roll(300) == 0, pause: self.roll(1500) == 0, undo: self.roll(500) == 0, ..*before };
        if t % 9 == 0 {
            p.input.walk = Dir8::ALL.get(self.roll(10) as usize).copied();
            p.input.aim = Dir8::ALL.get(self.roll(30) as usize).copied();
            p.input.fire = self.roll(3) > 0;
            p.input.lock = self.roll(5) == 0;
            p.input.special = self.roll(9) == 0;
            p.input.back = p.input.special;
            self.roll(9);
            p.input.switch = self.roll(9) == 0;
            // Not from the dice. Some numbers make somebody leave by the menu, which ends these tests.
            p.input.pad = Dir8::ALL.get((t / 9 * 13 % 23) as usize).copied();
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

/// Three characters, of which the first few are people's.
fn trio(level: char, people: usize, stock: &Arc<Stock>, levels: &Library) -> Run {
    let mut party = Party::of([&stock.kits[0], &stock.kits[4], &stock.kits[2]], 9);
    party.treasure = 5000;
    let controls = ce_sim::Few::from_fn(3, |i| if i < people { Control::Human } else { Control::Partner });
    Run::resume(Start { level, entrance: 0, characters: [0, 4, 2].into(), party }, controls, true, stock.clone(), levels)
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
        p = Press { gone: t % 7 == 0, back: t % 5 == 0, ..dice.press(&p, t) };
        assert_eq!(Wire::new(&p).press(), p);
        let guess = Guess::predict(Wire::new(&p)).press();
        assert_eq!(guess, Press { confirm: false, pause: false, undo: false, gone: false, back: false, ..p });
    }
    for bits in (0..1 << 23).chain([u32::MAX]) {
        Wire(bits).press();
    }
}

#[test]
fn a_noise_played_again_is_heard_once() {
    let mut echo = Echo::default();
    assert_eq!(echo.fresh(10, &[Noise::Coin]), [Noise::Coin]);
    assert_eq!(echo.fresh(11, &[Noise::Coin, Noise::Spawn]), [Noise::Coin, Noise::Spawn], "a new one is a new one");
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
    let mut runs = vec![Run::hire(PEOPLE, true, stock.clone()), Run::hire([Control::Human; 3], true, stock.clone()), trio('D', 3, &stock, &levels)];
    runs.extend("AEHLP".chars().map(|l| at(l, &stock, &levels)));
    // Through the bonus and the shop to the next level.
    runs.extend("BDK".chars().map(|l| after(l, &stock, &levels)));
    for (n, mut run) in runs.into_iter().enumerate() {
        let count = run.controls().len();
        let mut test = SessionBuilder::<Terms>::new()
            .with_num_players(count)
            .unwrap()
            .with_max_prediction_window(8)
            .with_check_distance(7)
            .with_input_delay(1)
            .start_synctest_session()
            .unwrap();
        let (mut dice, mut presses) = (Dice(n as u32 + 1), vec![Press::default(); count]);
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
                    GgrsRequest::AdvanceFrame { inputs } => run.step(&inputs.iter().map(|i| i.0.press()).collect::<Vec<_>>(), &levels),
                }
            }
        }
        println!("{n}: {} levels begun, now {:?}", run.begun(), run.play().map(|p| (p.start.level, p.between.is_some())));
    }
}

/// Messages on their way, by the tick on which they arrive.
#[derive(Clone)]
enum Parcel {
    Game(u8, Message),
    Words(Vec<u8>),
}

#[derive(Default)]
struct Wires {
    now: u32,
    /// To each, with the sender.
    way: [Vec<(u32, Seat, Parcel)>; 3],
    dice: u32,
    delay: u32,
    uneven: u32,
    lost: u32,
    /// Between these two nothing passes any more, or from and to one at all.
    cut: Vec<(Seat, Seat)>,
    off: Vec<Seat>,
    /// Who has said goodbye.
    gone: Vec<Seat>,
    /// How often anything was said about how it goes on.
    words: usize,
}

impl Wires {
    fn passes(&self, a: Seat, b: Seat) -> bool {
        !self.off.contains(&a) && !self.off.contains(&b) && !self.cut.contains(&(a, b)) && !self.cut.contains(&(b, a))
    }
}

struct End {
    wires: Rc<RefCell<Wires>>,
    me: Seat,
    heard: [Instant; 3],
    game: Vec<(Seat, u8, Message)>,
    words: Vec<(Seat, Vec<u8>)>,
    late: Vec<Seat>,
}

impl End {
    fn new(wires: &Rc<RefCell<Wires>>, me: Seat) -> End {
        End { wires: wires.clone(), me, heard: [Instant::now(); 3], game: Vec::new(), words: Vec::new(), late: Vec::new() }
    }

    fn post(&self, to: Seat, parcel: Parcel) {
        let mut w = self.wires.borrow_mut();
        let mut dice = Dice(w.dice);
        if dice.roll(100) >= w.lost && w.passes(self.me, to) {
            for _ in 0..1 + u32::from(dice.roll(50) == 0) {
                let when = w.now + w.delay + dice.roll(w.uneven + 1);
                w.way[usize::from(to)].push((when, self.me, parcel.clone()));
            }
        }
        w.dice = dice.0;
    }

    /// As the line does: whoever is awake greets everybody all the time.
    fn poll(&mut self) {
        let mut w = self.wires.borrow_mut();
        let now = w.now;
        let all = std::mem::take(&mut w.way[usize::from(self.me)]);
        let (here, later): (Vec<_>, Vec<_>) = all.into_iter().partition(|(t, ..)| *t <= now);
        w.way[usize::from(self.me)] = later;
        for (_, from, parcel) in here {
            self.heard[usize::from(from)] = Instant::now();
            match parcel {
                Parcel::Game(epoch, m) => self.game.push((from, epoch, m)),
                Parcel::Words(b) => self.words.push((from, b)),
            }
        }
    }
}

impl Lines for End {
    fn send(&mut self, to: Seat, epoch: u8, message: &Message) {
        self.post(to, Parcel::Game(epoch, message.clone()));
    }

    fn receive(&mut self, epoch: u8, _: usize) -> Vec<(Seat, Message)> {
        let (now, other): (Vec<_>, Vec<_>) = self.game.drain(..).partition(|m| m.1 == epoch);
        self.late.extend(other.iter().filter(|m| m.1.wrapping_add(1) == epoch).map(|m| m.0));
        now.into_iter().map(|(s, _, m)| (s, m)).collect()
    }

    fn late(&mut self) -> Vec<Seat> {
        std::mem::take(&mut self.late)
    }

    fn silent(&self, who: Seat) -> Duration {
        self.heard[usize::from(who)].elapsed()
    }

    fn gone(&self, who: Seat) -> bool {
        self.wires.borrow().gone.contains(&who)
    }

    fn say(&mut self, to: Seat, words: &[u8]) {
        self.wires.borrow_mut().words += 1;
        self.post(to, Parcel::Words(words.to_vec()));
    }

    fn said(&mut self) -> Vec<(Seat, Vec<u8>)> {
        self.words.drain(..).collect()
    }
}

struct Group {
    wires: Rc<RefCell<Wires>>,
    ends: Vec<Rc<RefCell<End>>>,
    sides: Vec<Session>,
    dice: Vec<Dice>,
    /// For each player.
    presses: Vec<Press>,
    /// Who sits at each machine.
    here: Vec<Vec<usize>>,
    begun: Vec<Vec<char>>,
    noises: Vec<usize>,
    taken: Vec<u32>,
    gone: Vec<Vec<usize>>,
    back: Vec<Vec<usize>>,
    /// Nobody pauses, so that nobody leaves by the menu.
    calm: bool,
}

impl Group {
    /// As many machines as there are people.
    fn new(run: &Run, wires: Wires) -> Group {
        let homes: Vec<Option<Seat>> = run.controls().iter().enumerate().map(|(i, c)| (*c == Control::Human).then_some(i as Seat)).collect();
        Group::at(run, &homes, wires)
    }

    /// `homes`: the machine of each player.
    fn at(run: &Run, homes: &[Option<Seat>], wires: Wires) -> Group {
        let count = usize::from(homes.iter().flatten().copied().max().unwrap()) + 1;
        let here = (0..count).map(|m| (0..homes.len()).filter(|&i| homes[i] == Some(m as Seat)).collect()).collect();
        let wires = Rc::new(RefCell::new(wires));
        let ends: Vec<_> = (0..count as Seat).map(|me| Rc::new(RefCell::new(End::new(&wires, me)))).collect();
        let sides = ends.iter().enumerate().map(|(me, end)| Session::new(run.clone(), me as Seat, homes, 2, end.clone()).unwrap()).collect();
        Group {
            sides,
            ends,
            wires,
            here,
            dice: (0..homes.len() as u32).map(|n| Dice(11 * n + 11)).collect(),
            presses: vec![Press::default(); homes.len()],
            begun: vec![Vec::new(); count],
            noises: vec![0; count],
            taken: vec![0; count],
            gone: vec![Vec::new(); count],
            back: vec![Vec::new(); count],
            calm: false,
        }
    }

    fn step(&mut self, i: usize, presses: &[Press], levels: &Library) -> bool {
        self.ends[i].borrow_mut().poll();
        let tick = self.sides[i].tick(presses, levels);
        self.noises[i] += tick.noises.len();
        self.begun[i].extend(tick.begun.map(|s| s.level));
        self.gone[i].extend(tick.gone);
        self.back[i].extend(tick.back);
        tick.taken
    }

    /// `awake`: who plays on. Ticks go by faster than in play.
    fn tick(&mut self, awake: &[bool], idle: bool, levels: &Library) {
        self.wires.borrow_mut().now += 1;
        for i in 0..self.sides.len() {
            if awake[i] {
                let presses: Vec<Press> = self.here[i].iter().map(|&p| {
                    let press = if idle { Press::default() } else { self.presses[p] };
                    Press { pause: press.pause && !self.calm, ..press }
                }).collect();
                if self.step(i, &presses, levels) {
                    self.taken[i] += 1;
                    for &p in &self.here[i] {
                        self.presses[p] = self.dice[p].press(&self.presses[p], self.taken[i]);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_micros(700));
    }

    fn alike(&self) {
        assert!(self.sides.iter().all(|s| !s.differs()));
    }
}

#[test]
#[ignore]
fn machines_stay_alike_over_any_line() {
    let (levels, stock) = real();
    for (n, (delay, uneven, lost)) in [(0, 0, 0), (2, 1, 1), (4, 3, 5), (8, 6, 20), (0, 0, 0), (2, 1, 1), (4, 3, 5), (8, 6, 20)].into_iter().enumerate() {
        let run = match (n < 4, delay == 2) {
            (true, true) => after('D', &stock, &levels),
            (true, false) => Run::hire(PEOPLE, true, stock.clone()),
            (false, true) => {
                let mut run = trio('D', 3, &stock, &levels);
                run.finish();
                run
            }
            (false, false) => Run::hire([Control::Human; 3], true, stock.clone()),
        };
        let mut group = Group::new(&run, Wires { dice: 3, delay, uneven, lost, ..Wires::default() });
        let all = vec![true; group.sides.len()];
        for _ in 0..5000 {
            group.tick(&all, false, &levels);
            group.alike();
        }
        println!("{delay} {uneven} {lost}%: {:?} ticks, {:?} noises, {:?}", group.taken, group.noises, group.begun);
        let (least, most) = (group.taken.iter().min().unwrap(), group.taken.iter().max().unwrap());
        assert!(most - least < 20 && *least > 800, "{:?}", group.taken);
        if delay < 4 {
            assert!(*least > 4000, "a good line does not slow it down");
        }
        // Time to agree on the last of it.
        for _ in 0..150 {
            group.tick(&all, true, &levels);
        }
        assert!(group.begun.iter().all(|b| *b == group.begun[0] && !b.is_empty()));
        assert!(group.gone.iter().all(Vec::is_empty));
    }
}

#[test]
#[ignore]
fn one_stands_still_and_comes_back() {
    let (levels, stock) = real();
    let mut pair = Group::new(&at('A', &stock, &levels), Wires { delay: 2, ..Wires::default() });
    for _ in 0..300 {
        pair.tick(&[true; 2], false, &levels);
    }
    let before = pair.taken[0];
    let slept = Instant::now();
    while slept.elapsed() < Duration::from_millis(1500) {
        pair.tick(&[true, false], false, &levels);
    }
    assert!(pair.taken[0] - before <= AHEAD as u32 + 4);
    assert!(matches!(pair.sides[0].link(), Link::Waiting(1, t) if t > PATIENCE));
    for _ in 0..500 {
        pair.tick(&[true; 2], false, &levels);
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
            let mut pair = Group::new(&at('A', &stock, &levels), Wires { delay: 3, ..Wires::default() });
            for _ in 0..300 {
                pair.tick(&[true; 2], false, &levels);
            }
            let mut awake = [true; 2];
            awake[who] = false;
            let stays = 1 - who;
            let start = Instant::now();
            if cut {
                pair.wires.borrow_mut().off.push(who as Seat);
                while !pair.sides[stays].deserted() {
                    pair.tick(&awake, false, &levels);
                    assert!(start.elapsed() < GIVE_UP + Duration::from_secs(2));
                }
                assert!(start.elapsed() > GIVE_UP / 2);
            } else {
                pair.wires.borrow_mut().gone.push(who as Seat);
                pair.tick(&awake, false, &levels);
                assert!(pair.sides[stays].deserted());
            }
            assert_eq!(pair.sides[stays].run().controls()[who], Control::Partner);
        }
    }
}

/// One player presses this until it has been taken once, and then nothing for a while.
fn tap(group: &mut Group, who: usize, press: &Press, levels: &Library) {
    let mut taken = false;
    for _ in 0..40 {
        group.wires.borrow_mut().now += 1;
        for i in 0..group.sides.len() {
            let his = group.here[i].contains(&who);
            let now: Vec<Press> = group.here[i].iter().map(|&p| if p == who && !taken { *press } else { Press::default() }).collect();
            let went = group.step(i, &now, levels);
            taken |= his && went;
        }
        std::thread::sleep(Duration::from_micros(700));
    }
}

const FIRE: Press = Press {
    input: Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None },
    confirm: false,
    pause: false,
    undo: false,
    gone: false,
    back: false,
};

/// Out by the pause menu.
fn leave(group: &mut Group, who: usize, levels: &Library) {
    let up = Press { input: Input { walk: Some(Dir8::N), ..Input::default() }, ..Press::default() };
    for p in [Press { pause: true, ..Press::default() }, up, FIRE] {
        tap(group, who, &p, levels);
    }
}

#[test]
#[ignore]
fn a_long_line_does_not_keep_anybody_from_leaving() {
    let (levels, stock) = real();
    // Longer than presses are held back: the last ticks are guesses all the time.
    for (delay, count) in [(4, 2), (6, 2), (8, 2), (1, 3), (6, 3), (8, 3)] {
        let run = if count == 2 {
            after('C', &stock, &levels)
        } else {
            let mut run = trio('C', 3, &stock, &levels);
            run.finish();
            run
        };
        let mut group = Group::new(&run, Wires { delay, ..Wires::default() });
        while group.taken.iter().any(|&t| t < 100) {
            group.tick(&vec![true; count], true, &levels);
        }
        // Through the bonus screen, for a level that is saved.
        tap(&mut group, 0, &FIRE, &levels);
        tap(&mut group, 0, &Press::default(), &levels);
        assert!(group.begun.iter().all(|b| *b == ['D']), "{delay}: {:?}", group.begun);
        leave(&mut group, 0, &levels);
        for _ in 0..60 {
            group.tick(&vec![true; count], true, &levels);
        }
        assert!(group.sides[0].left(), "{delay} {count}");
        assert!(group.sides[1..].iter().all(|s| !s.left() && s.run().controls()[0] == Control::Partner));
        if count == 2 {
            assert!(group.sides[1].deserted() && !group.sides[0].left_out());
        } else {
            assert!(group.sides[1..].iter().all(|s| !s.deserted()) && group.gone[1..] == [[0], [0]]);
        }
    }
}

#[test]
#[ignore]
fn a_goodbye_is_understood_at_any_moment() {
    let (levels, stock) = real();
    for n in 0..40u32 {
        let mut pair = Group::new(&at('A', &stock, &levels), Wires { delay: n % 5, dice: n, uneven: n % 3, ..Wires::default() });
        // From the very beginning on.
        for _ in 0..n * 3 {
            pair.tick(&[true; 2], false, &levels);
        }
        pair.wires.borrow_mut().gone.push(1);
        for _ in 0..3 {
            pair.tick(&[true, false], false, &levels);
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
    let ends = [0, 1].map(|me| Rc::new(RefCell::new(End::new(&wires, me))));
    let side = |me: usize, level| Session::new(at(level, &stock, &levels), me as Seat, &[Some(0), Some(1)], 1, ends[me].clone()).unwrap();
    let mut sides = [side(0, 'A'), side(1, 'B')];
    for _ in 0..500 {
        wires.borrow_mut().now += 1;
        for (s, e) in sides.iter_mut().zip(&ends) {
            e.borrow_mut().poll();
            s.tick(&[Press::default()], &levels);
        }
        std::thread::sleep(Duration::from_micros(700));
    }
    assert!(sides[0].differs() && sides[1].differs());
}

/// Those who stay go on alike: they play on for a while, and the copies are the same.
fn go_on(group: &mut Group, stay: &[usize], levels: &Library, what: &str) {
    let awake: Vec<bool> = (0..3).map(|i| stay.contains(&i)).collect();
    let before = group.taken.clone();
    group.calm = true;
    let start = Instant::now();
    // The two shake hands again by the clock, not by ticks.
    while stay.iter().any(|&i| group.taken[i] - before[i] < 500) {
        group.tick(&awake, false, levels);
        assert!(start.elapsed() < Duration::from_secs(10), "{what}: {:?} {before:?}", group.taken);
    }
    for _ in 0..150 {
        group.tick(&awake, true, levels);
    }
    let [a, b] = stay else { panic!() };
    for &i in stay {
        let s = &group.sides[i];
        assert!(!s.deserted() && !s.differs() && s.epoch == 1 && s.members.len() == 2, "{what}: {i}");
        assert_eq!(group.gone[i].len(), 1, "{what}");
    }
    // At a tick of which both are sure.
    let (a, b) = (&group.sides[*a], &group.sides[*b]);
    let sure = a.sure.min(b.sure) + 1;
    let now = |s: &Session| (s.frame == sure).then(|| s.run.checksum());
    let sum = |s: &Session| s.states.iter().find(|(f, _)| *f == sure).map(|(_, r)| r.checksum()).or(now(s));
    assert!(sum(a).is_some() && sum(a) == sum(b), "{what}: not the same at {sure}: {:?} {:?}, {:?} {:?}", sum(a), sum(b), (a.sure, a.frame, a.over(), a.left()), (b.sure, b.frame, b.over(), b.left()));
}

#[test]
#[ignore]
fn when_one_of_three_goes_two_go_on_together() {
    let (levels, stock) = real();
    let mut dice = Dice(77);
    for n in 0..60u32 {
        let who = n as usize % 3;
        let mut run = match n % 5 {
            0 => Run::hire([Control::Human; 3], true, stock.clone()),
            1 | 2 => trio('A', 3, &stock, &levels),
            _ => trio('N', 3, &stock, &levels),
        };
        if n % 5 == 2 {
            // In the shop.
            run = trio('B', 3, &stock, &levels);
            run.finish();
        }
        let wires = Wires { dice: n, delay: dice.roll(8), uneven: dice.roll(5), lost: dice.roll(15), ..Wires::default() };
        let what = format!("{n}: {who} at {} {} {}%", wires.delay, wires.uneven, wires.lost);
        let mut group = Group::new(&run, wires);
        let ticks = 30 + dice.roll(400);
        for _ in 0..ticks {
            group.tick(&[true; 3], false, &levels);
        }
        // His last presses reach one and not the other.
        let stay: Vec<usize> = (0..3).filter(|&i| i != who).collect();
        group.wires.borrow_mut().cut.push((who as Seat, stay[n as usize / 3 % 2] as Seat));
        for _ in 0..dice.roll(12) {
            group.tick(&[true; 3], false, &levels);
        }
        {
            let mut w = group.wires.borrow_mut();
            w.off.push(who as Seat);
            w.gone.push(who as Seat);
        }
        go_on(&mut group, &stay, &levels, &what);
    }
}

#[test]
#[ignore]
fn one_of_three_is_cut_off_without_a_word() {
    let (levels, stock) = real();
    for who in 0..3 {
        let mut group = Group::new(&trio('E', 3, &stock, &levels), Wires { delay: 3, uneven: 2, lost: 5, ..Wires::default() });
        for _ in 0..300 {
            group.tick(&[true; 3], false, &levels);
        }
        let mut awake = [true; 3];
        // The first of them stands still, while everything still comes to him; the others are awake
        // and only hear nothing.
        awake[who] = who != 0;
        if who != 0 {
            group.wires.borrow_mut().off.push(who as Seat);
        }
        let (start, stay) = (Instant::now(), (0..3).filter(|&i| i != who).collect::<Vec<_>>());
        while group.sides[stay[0]].epoch == 0 || group.sides[stay[1]].epoch == 0 {
            group.tick(&awake, false, &levels);
            assert!(start.elapsed() < GIVE_UP + Duration::from_secs(3), "{who}");
        }
        assert!(start.elapsed() > GIVE_UP - Duration::from_secs(1));
        go_on(&mut group, &stay, &levels, &format!("{who}"));
        // He is there again: he hears that they have gone on, or has given them up himself.
        group.wires.borrow_mut().off.clear();
        for _ in 0..200 {
            group.tick(&[true; 3], true, &levels);
        }
        assert!(group.sides[who].deserted() && (who != 0 || group.sides[who].left_out()), "{who}");
        assert_eq!(group.sides[who].run().controls().iter().filter(|c| **c == Control::Human).count(), 1);
    }
}

#[test]
#[ignore]
fn all_the_others_go_one_after_the_other_or_at_once() {
    let (levels, stock) = real();
    for at_once in [false, true] {
        let mut group = Group::new(&trio('A', 3, &stock, &levels), Wires { delay: 3, ..Wires::default() });
        for _ in 0..200 {
            group.tick(&[true; 3], false, &levels);
        }
        group.wires.borrow_mut().gone.push(1);
        if !at_once {
            for _ in 0..2 {
                group.tick(&[true, false, true], false, &levels);
            }
        }
        // The other one goes in the middle of settling it.
        group.wires.borrow_mut().gone.push(2);
        for _ in 0..20 {
            group.tick(&[true, false, false], false, &levels);
        }
        assert!(group.sides[0].deserted());
        assert_eq!(group.sides[0].run().controls(), [Control::Human, Control::Partner, Control::Partner]);
    }
}

#[test]
#[ignore]
fn two_who_do_not_hear_each_other_do_not_split_three() {
    let (levels, stock) = real();
    let mut group = Group::new(&trio('A', 3, &stock, &levels), Wires { delay: 2, ..Wires::default() });
    for _ in 0..200 {
        group.tick(&[true; 3], false, &levels);
    }
    group.wires.borrow_mut().cut.push((0, 1));
    let start = Instant::now();
    while start.elapsed() < GIVE_UP + Duration::from_secs(3) {
        group.tick(&[true; 3], false, &levels);
    }
    // The third one goes on with one of them, and the other one alone.
    let alone: Vec<usize> = (0..3).filter(|&i| group.sides[i].deserted()).collect();
    assert_eq!(alone.len(), 1);
    assert!(alone[0] < 2);
    assert!((0..3).filter(|i| !alone.contains(i)).all(|i| group.sides[i].epoch == 1 && !group.sides[i].differs()));
}

#[test]
#[ignore]
fn made_up_words_do_nothing() {
    let (levels, stock) = real();
    let mut group = Group::new(&trio('A', 3, &stock, &levels), Wires { delay: 1, ..Wires::default() });
    let mut dice = Dice(5);
    for t in 0..2000 {
        group.tick(&[true; 3], false, &levels);
        // Not from a player: a player can end his part in the game in any case.
        let bytes: Vec<u8> = (0..dice.roll(40)).map(|_| dice.roll(256) as u8).collect();
        group.ends[t % 3].borrow_mut().words.push((dice.roll(3) as Seat, [&[0, 255][..], &bytes].concat()));
    }
    assert!(group.sides.iter().all(|s| s.epoch == 0 && !s.deserted() && !s.differs()));
    assert!(group.taken.iter().all(|&t| t > 1500), "{:?}", group.taken);
}

#[test]
#[ignore]
fn one_who_slept_hears_that_the_others_went_on() {
    let (levels, stock) = real();
    let mut group = Group::new(&trio('A', 3, &stock, &levels), Wires { delay: 2, ..Wires::default() });
    for _ in 0..200 {
        group.tick(&[true; 3], false, &levels);
    }
    group.wires.borrow_mut().off.push(2);
    let start = Instant::now();
    while group.sides[..2].iter().any(|s| s.epoch == 0) {
        group.tick(&[true, true, false], false, &levels);
        assert!(start.elapsed() < GIVE_UP * 2);
    }
    // Nothing of what they settled has come to him; but he hears them again as he wakes.
    group.wires.borrow_mut().off.clear();
    group.ends[2].borrow_mut().heard = [Instant::now(); 3];
    let woke = Instant::now();
    while !group.sides[2].deserted() {
        group.tick(&[true; 3], false, &levels);
        // As greetings do.
        group.ends[2].borrow_mut().heard = [Instant::now(); 3];
        assert!(woke.elapsed() < Duration::from_secs(2), "he waits for them");
    }
    assert!(group.sides[2].left_out() && !group.sides[2].left());
}

#[test]
#[ignore]
fn whoever_chose_to_leave_has_left_however_late_he_hears_of_it() {
    let (levels, stock) = real();
    for count in [2, 3] {
        for hitch in [0, 1, 3, 6, 12] {
            let run = if count == 2 { at('A', &stock, &levels) } else { trio('A', 3, &stock, &levels) };
            let mut group = Group::new(&run, Wires { delay: 1, ..Wires::default() });
            for _ in 0..100 {
                group.tick(&vec![true; count], true, &levels);
            }
            let who = count - 1;
            let up = Press { input: Input { walk: Some(Dir8::N), ..Input::default() }, ..Press::default() };
            tap(&mut group, who, &Press { pause: true, ..Press::default() }, &levels);
            tap(&mut group, who, &up, &levels);
            // Pressed, and then he stands still for a moment.
            while !group.step(who, &[FIRE], &levels) {
                group.tick(&vec![true; count], true, &levels);
            }
            let mut awake = vec![true; count];
            awake[who] = false;
            for _ in 0..hitch {
                group.tick(&awake, true, &levels);
                // Those who are alone then say goodbye.
                if count == 2 && group.sides[0].deserted() {
                    group.wires.borrow_mut().gone.push(0);
                }
            }
            for _ in 0..60 {
                group.tick(&vec![true; count], true, &levels);
                if count == 2 && group.sides[0].deserted() {
                    group.wires.borrow_mut().gone.push(0);
                }
            }
            assert!(group.sides[who].left(), "{count} {hitch}: {} {}", group.sides[who].deserted(), group.sides[who].left_out());
        }
    }
}

#[test]
#[ignore]
fn once_it_is_settled_nobody_talks_about_it() {
    let (levels, stock) = real();
    let mut group = Group::new(&trio('A', 3, &stock, &levels), Wires { delay: 4, uneven: 3, ..Wires::default() });
    for _ in 0..200 {
        group.tick(&[true; 3], false, &levels);
    }
    group.wires.borrow_mut().gone.push(2);
    for _ in 0..1000 {
        group.tick(&[true, true, false], false, &levels);
    }
    assert!(group.sides[..2].iter().all(|s| s.epoch == 1));
    // Something that was said before comes late, to each of them.
    for i in 0..2 {
        let old = group.sides[1 - i].settled.as_ref().unwrap().write();
        group.ends[i].borrow_mut().words.push((1 - i as Seat, old));
    }
    for _ in 0..100 {
        group.tick(&[true, true, false], false, &levels);
    }
    let said = |g: &Group| g.wires.borrow().words;
    let before = said(&group);
    for _ in 0..500 {
        group.tick(&[true, true, false], false, &levels);
    }
    assert_eq!(said(&group), before);
}

/// Two at one machine and one at another, either way round.
const PAIRS: [[Option<Seat>; 3]; 2] = [[Some(0), Some(0), Some(1)], [Some(0), Some(1), Some(1)]];

#[test]
#[ignore]
fn a_pair_and_a_friend_stay_alike_over_any_line() {
    let (levels, stock) = real();
    for (n, (delay, uneven, lost)) in [(0, 0, 0), (2, 1, 1), (4, 3, 5), (8, 6, 20)].into_iter().enumerate() {
        for homes in PAIRS {
            let run = if n % 2 == 0 {
                Run::hire([Control::Human; 3], true, stock.clone())
            } else {
                let mut run = trio('D', 3, &stock, &levels);
                run.finish();
                run
            };
            let mut group = Group::at(&run, &homes, Wires { dice: 3 + n as u32, delay, uneven, lost, ..Wires::default() });
            // The second one of the pair goes and comes all the time.
            let second = if homes[1] == Some(0) { 1 } else { 2 };
            for t in 0..5000 {
                group.presses[second].gone = t / 200 % 5 == 3;
                group.presses[second].back = t / 200 % 5 == 4;
                group.tick(&[true; 2], false, &levels);
                group.alike();
            }
            println!("{homes:?} {delay} {uneven} {lost}%: {:?} ticks, {:?}, {:?} {:?}", group.taken, group.begun, group.gone, group.back);
            let (least, most) = (group.taken.iter().min().unwrap(), group.taken.iter().max().unwrap());
            assert!(most - least < 20 && *least > if delay < 4 { 4000 } else { 800 }, "{:?}", group.taken);
            for _ in 0..150 {
                group.tick(&[true; 2], true, &levels);
            }
            assert!(group.begun[0] == group.begun[1] && !group.begun[0].is_empty());
            assert!(group.gone[0] == group.gone[1] && group.back[0] == group.back[1]);
            assert!(group.gone[0].len() > 3 && group.gone[0].iter().chain(&group.back[0]).all(|&p| p == second));
            assert!(group.sides.iter().all(|s| !s.left() && !s.deserted()));
        }
    }
}

#[test]
#[ignore]
fn whoever_is_left_of_a_pair_and_a_friend_plays_on() {
    use Control::{Human, Partner};
    let (levels, stock) = real();
    for homes in PAIRS {
        for (goes, cut) in [(0, false), (1, false), (0, true), (1, true)] {
            let mut group = Group::at(&trio('A', 3, &stock, &levels), &homes, Wires { delay: 3, ..Wires::default() });
            for _ in 0..200 {
                group.tick(&[true; 2], false, &levels);
            }
            if cut {
                group.wires.borrow_mut().off.push(goes);
            } else {
                group.wires.borrow_mut().gone.push(goes);
            }
            let stays = usize::from(1 - goes);
            let awake = [goes != 0, goes != 1];
            let start = Instant::now();
            while !group.sides[stays].deserted() {
                group.tick(&awake, false, &levels);
                assert!(start.elapsed() < GIVE_UP + Duration::from_secs(2));
            }
            let left: Vec<Control> = homes.iter().map(|h| if *h == Some(goes) { Partner } else { Human }).collect();
            assert_eq!(group.sides[stays].run().controls()[..], left[..], "{homes:?} {goes} {cut}");
        }
    }
}

#[test]
#[ignore]
fn a_pair_leaves_together() {
    use Control::{Human, Partner};
    let (levels, stock) = real();
    for homes in PAIRS {
        for who in 0..3 {
            let mut group = Group::at(&trio('A', 3, &stock, &levels), &homes, Wires { delay: 2, ..Wires::default() });
            for _ in 0..100 {
                group.tick(&[true; 2], true, &levels);
            }
            tap(&mut group, who, &FIRE, &levels);
            leave(&mut group, who, &levels);
            for _ in 0..60 {
                group.tick(&[true; 2], true, &levels);
            }
            let gone = usize::from(homes[who].unwrap());
            assert!(group.sides[gone].left() && !group.sides[1 - gone].left() && group.sides[1 - gone].deserted(), "{homes:?} {who}");
            let left: Vec<Control> = homes.iter().map(|h| if *h == homes[who] { Partner } else { Human }).collect();
            assert_eq!(group.sides[1 - gone].run().controls()[..], left[..]);
        }
    }
}
