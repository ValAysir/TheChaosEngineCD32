//! The last boss. He stays in the middle of his platform and turns two lines of lightning about
//! him. The original has one round of this; here there are three, and between them he is shielded
//! until everything that he calls for is dead.

use crate::chance::pick;
use crate::monster::{heading, picture_of, Monster};
use crate::tuning::{self, BEAMS, BEAM_EDGE, BEAM_INNER, BEAM_WIDTH, BOMBS, UNFOLDS, VOLLEYS};
use crate::{Actor, Bullet, Difficulty, Dir8, Noise, SightKind, World};
use ce_data::contents::{Object, NODE};

pub(crate) const BARON: u16 = 41;
/// The glowing globes that bounce about his level.
pub(crate) const GLOBE: u16 = 35;
/// What `Beam::turn` counts to.
pub const WHOLE_TURN: u16 = 4096;
/// What the others of the level fire, and what they throw.
const BOLT: u8 = 36;
const THROWN: u8 = 28;
const BOMB: u8 = 33;

/// How his fight goes: he fights while `stage` is even, and is shielded while it is odd.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Reign {
    pub stage: u8,
    /// Ticks that this has lasted, up to a point.
    pub since: u16,
    /// How many are still to be sent.
    pub coming: u8,
    /// Where the first line points.
    turn: u16,
    /// His health to begin with; never changes, nor does what follows.
    pub whole: u16,
    pub difficulty: Difficulty,
}

impl Reign {
    fn round(&self) -> usize {
        usize::from(self.stage / 2).min(2)
    }

    /// He is not hurt beyond this before the next stage.
    fn floor(&self) -> u16 {
        [self.whole * 2 / 3, self.whole / 3, 0][self.round()]
    }

    pub fn words(&self) -> [i64; 4] {
        [self.stage.into(), self.since.into(), self.coming.into(), self.turn.into()]
    }
}

/// One line of his lightning, from his middle outwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beam {
    /// Clockwise from up.
    pub turn: u16,
    pub length: i32,
    from: (i32, i32),
}

/// The sine of a turn, in parts of 1024.
fn sine(turn: u16) -> i32 {
    let half = i64::from(WHOLE_TURN / 2);
    let t = i64::from(turn % WHOLE_TURN);
    let (t, sign) = if t < half { (t, 1) } else { (t - half, -1) };
    // Bhaskara's rule, which is off by less than two parts in a thousand.
    let p = t * (half - t);
    (sign * 1024 * 16 * p / (5 * half * half - 4 * p)) as i32
}

/// The way that a turn points, y downwards, in parts of 1024.
fn points(turn: u16) -> (i32, i32) {
    (sine(turn), -sine(turn + WHOLE_TURN / 4))
}

impl Beam {
    fn new(from: (i32, i32), turn: u16, reach: i32) -> Beam {
        let (x, y) = points(turn);
        // The platform is not round, and a little of its edge is left out all the way.
        let across = BEAM_EDGE.0 * 1024 / x.abs().max(1);
        let down = BEAM_EDGE.1 * 1024 / y.abs().max(1);
        Beam { turn, from, length: reach.min(across).min(down) }
    }

    /// The middles of the pieces that it is drawn with, from its very end inwards.
    pub fn pieces(&self) -> impl Iterator<Item = (i32, i32)> {
        let ((x, y), (dx, dy)) = (self.from, points(self.turn));
        (BEAM_INNER..=self.length - 7).rev().step_by(14).map(move |d| (x + dx * d / 1024, y + dy * d / 1024))
    }

    fn touches(&self, (x, y): (i32, i32)) -> bool {
        let ((x, y), (dx, dy)) = ((x - self.from.0, y - self.from.1), points(self.turn));
        let (along, beside) = ((x * dx + y * dy) / 1024, (x * dy - y * dx) / 1024);
        (BEAM_INNER - 14..=self.length + 4).contains(&along) && beside.abs() < BEAM_WIDTH
    }
}

impl Monster {
    /// Nothing hurts him, and he does nothing.
    pub fn sealed(&self) -> bool {
        self.kind == BARON && self.reign.stage % 2 == 1
    }

    /// His shield: where its middle is, and for how long it has been up.
    pub fn shield(&self) -> Option<((i32, i32), u16)> {
        self.sealed().then(|| (self.above(), self.reign.since))
    }

    fn above(&self) -> (i32, i32) {
        let (x, y) = self.body.centre();
        (x, y - 6)
    }

    /// The lines of his lightning: they grow out of him, and turn against the clock.
    pub fn beams(&self) -> Vec<Beam> {
        self.beams_in(0)
    }

    /// The same as they will be after so many ticks.
    pub(crate) fn beams_in(&self, ticks: u16) -> Vec<Beam> {
        if self.kind != BARON || self.young > 0 || self.sealed() {
            return Vec::new();
        }
        let reign = &self.reign;
        let reach = BEAMS[reign.round()].0 * i32::from((reign.since + ticks).min(UNFOLDS)) / i32::from(UNFOLDS);
        let turn = reign.turn + WHOLE_TURN - self.turns() * ticks % WHOLE_TURN;
        [0, WHOLE_TURN / 2].map(|more| Beam::new(self.above(), (turn + more) % WHOLE_TURN, reach)).to_vec()
    }

    /// How far the lines turn in a tick.
    fn turns(&self) -> u16 {
        let pace = BEAMS[self.reign.round()].1;
        if self.slow { pace * u16::from(tuning::EASY_PACE.0) / u16::from(tuning::EASY_PACE.1) } else { pace }
    }

    pub(crate) fn beam_touches(&self, person: &Actor) -> bool {
        self.beam_will_touch(person.centre(), 0)
    }

    pub(crate) fn beam_will_touch(&self, at: (i32, i32), ticks: u16) -> bool {
        self.beams_in(ticks).iter().any(|b| b.touches(at))
    }

    /// He has been hit. The next stage begins as soon as he is down to its health.
    pub(crate) fn weaken(&mut self, damage: u8) {
        let reign = &mut self.reign;
        let left = self.health.saturating_sub(damage.into());
        self.health = left.max(reign.floor().min(self.health));
        if reign.stage < 4 && self.health <= reign.floor() {
            (reign.stage, reign.since) = (reign.stage + 1, 0);
            let all = [tuning::GLOBES, tuning::GUARDS][usize::from(reign.stage / 2)];
            reign.coming = all[reign.difficulty as usize];
        }
    }

    pub(crate) fn rule(&mut self, shots: &[Object], to: (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        if self.sealed() {
            return Vec::new();
        }
        self.reign.turn = (self.reign.turn + WHOLE_TURN - self.turns()) % WHOLE_TURN;
        // His lines come first.
        if self.reign.since < UNFOLDS || shots.is_empty() {
            return Vec::new();
        }
        for wait in &mut self.waits {
            *wait = wait.saturating_sub(1);
        }
        let mut bullets = self.fire(shots, to, seed);
        if self.reign.round() > 0 {
            bullets.extend(self.volley(shots, to, seed));
            bullets.extend(self.bombs(shots, to, seed));
        }
        bullets
    }

    /// The original's shots, one at a time.
    fn fire(&mut self, shots: &[Object], (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        // In the later rounds there is enough else.
        let mine = if self.reign.round() == 0 { shots.len().min(3) } else { 0 };
        let far = dx.abs().max(dy.abs());
        let ready = |n: &usize| self.waits[*n] == 0 && far <= i32::from(shots[*n].shot_range) * 16;
        let Some(n) = (0..mine).find(ready) else {
            return Vec::new();
        };
        for wait in &mut self.waits {
            *wait = (*wait).max(tuning::BETWEEN);
        }
        self.waits[n] = tuning::BETWEEN + shots[n].reload + pick(seed, 16) as u16;
        let bolts = self.shoot_as(&shots[n], heading(dx, dy).unwrap_or(Dir8::S), (dx, dy), seed);
        aimed(bolts, (dx, dy), &[0])
    }

    /// Several of what the others of the level fire, spread a little.
    fn volley(&mut self, shots: &[Object], to: (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        if self.waits[0] > 0 {
            return Vec::new();
        }
        let (least, most, wait) = VOLLEYS[self.reign.round() - 1];
        self.waits[0] = wait + pick(seed, 16) as u16;
        let many = least + pick(seed, (most - least + 1) as u32) as i32;
        let bolt = Object { shot: BOLT, ..shots[shots.len().min(2) - 1] };
        let way = heading(to.0, to.1).unwrap_or(Dir8::S);
        let ways: Vec<i32> = (0..many).map(|n| (2 * n - many + 1) * tuning::SPREAD / 2).collect();
        let bolts = (0..many).flat_map(|_| self.shoot_as(&bolt, way, to, seed)).collect();
        aimed(bolts, to, &ways)
    }

    /// Bombs all over the platform, and one for whoever is nearest.
    fn bombs(&mut self, shots: &[Object], to: (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        if self.waits[1] > 0 {
            return Vec::new();
        }
        let (many, wait) = BOMBS[self.reign.round() - 1];
        self.waits[1] = wait + pick(seed, 16) as u16;
        let many = many + self.reign.difficulty as i32 - 1;
        let bomb = Object { shot: THROWN, ..shots[shots.len().min(3) - 1] };
        (0..many)
            .flat_map(|n| {
                let mut near = |most: i32| pick(seed, 2 * most as u32) as i32 - most;
                let place = if n == 0 { to } else { (near(tuning::ARENA.0 - 16), near(tuning::ARENA.1 - 16)) };
                let mut thrown = self.shoot_as(&bomb, Dir8::S, place, seed);
                thrown.iter_mut().for_each(|b| b.look = picture_of(BOMB));
                thrown
            })
            .collect()
    }
}

/// Sends shots straight at somebody, each so far to one side in parts of a turn, and over the
/// edge of his sunken throne.
fn aimed(mut bolts: Vec<Bullet>, (dx, dy): (i32, i32), ways: &[i32]) -> Vec<Bullet> {
    let far = dx.abs().max(dy.abs()).max(1);
    for (bolt, &way) in bolts.iter_mut().zip(ways) {
        let speed = bolt.speed.0.abs().max(bolt.speed.1.abs());
        let (x, y) = (dx * speed / far, dy * speed / far);
        let turn = way.rem_euclid(WHOLE_TURN.into()) as u16;
        let (sin, cos) = (sine(turn), sine(turn + WHOLE_TURN / 4));
        bolt.speed = ((x * cos - y * sin) / 1024, (x * sin + y * cos) / 1024);
        bolt.height = tuning::BARON_REACH;
    }
    bolts
}

impl World {
    /// The last boss comes with more than one round's health, and with more against more people.
    pub(crate) fn crown(&self, monster: &mut Monster) {
        if monster.kind == BARON {
            let difficulty = self.difficulty();
            let armour = tuning::BARON_ARMOUR[difficulty as usize] * if self.players().len() > 2 { 3 } else { 2 } / 2;
            monster.health *= armour;
            monster.reign = Reign { whole: monster.health, difficulty, ..Reign::default() };
        }
    }

    /// Where something can stand on the platform around his middle: the highest floor there is.
    pub(crate) fn arena(&self, (x, y): (i32, i32)) -> Vec<Actor> {
        let (across, down) = tuning::ARENA;
        let rows = (-down..=down).step_by(16);
        let all = rows.flat_map(|dy| (-across..=across).step_by(16).map(move |dx| (x + dx, y + dy)));
        let spots: Vec<Actor> = all
            .map(|(x, y)| Actor::new(self.map(), (x, y)).on_cell(self.map(), x.div_euclid(16), y.div_euclid(16)))
            .filter(|a| self.map().fits(a).is_some())
            .collect();
        let top = spots.iter().map(|a| a.height).max().unwrap_or(0);
        spots.into_iter().filter(|a| a.height == top).collect()
    }

    /// Goes on with the fight: sends out guards, keeps them near, and drops the shield after them.
    pub(crate) fn tend_baron(&mut self) {
        let Some(him) = self.monsters.iter().position(|m| m.kind == BARON && m.health > 0) else {
            return;
        };
        let middle = self.monsters[him].body.centre();
        let guards = self.monsters.iter().filter(|m| m.guard && m.health > 0).count();
        let reign = &mut self.monsters[him].reign;
        reign.since = reign.since.saturating_add(1).min(tuning::LONG);
        let now = *reign;
        if now.stage % 2 == 1 && now.since == 1 {
            self.shake = tuning::SHAKES;
            self.noise(Noise::Large);
        }
        if now.coming > 0 && now.since >= tuning::SENDS && guards < tuning::MOST_GUARDS && !self.frozen() {
            let reign = &mut self.monsters[him].reign;
            // `since` goes on from here, so that they come one after another.
            (reign.since, reign.coming) = (if now.stage % 2 == 1 { tuning::SENDS - tuning::SEND_GAP } else { now.since }, now.coming - 1);
            if !self.send_guard(middle, now) {
                self.monsters[him].reign.coming = 0;
            }
        } else if now.stage % 2 == 1 && now.coming == 0 && guards == 0 {
            let reign = &mut self.monsters[him].reign;
            (reign.stage, reign.since) = (now.stage + 1, 0);
            reign.coming = if reign.stage == 4 { tuning::LAST_GLOBES } else { 0 };
            self.monsters[him].waits = [tuning::BETWEEN, tuning::BETWEEN, tuning::BETWEEN];
            self.shake = tuning::SHAKES;
            self.show(SightKind::Return, middle);
            self.noise(Noise::Node);
        }
        self.keep_guards(middle);
    }

    /// One of the level's monsters, somewhere on the platform; false if it has none.
    fn send_guard(&mut self, middle: (i32, i32), reign: Reign) -> bool {
        let contents = self.scenery.contents.clone();
        let globe = reign.stage != 3;
        let mut kinds: Vec<Object> = Vec::new();
        for den in contents.things.iter().filter_map(|t| t.den) {
            let sends = den.sends;
            let known = kinds.iter().any(|k| k.kind == sends.kind);
            if !known && sends.kind != BARON && sends.kind != NODE && globe == (sends.kind == GLOBE) {
                let sent = Monster::placed(&self.map, &sends, 0);
                if sent.moves() && sent.can_be_hit() {
                    kinds.push(Object { event: 0, gone_on: 0, patrol: 0, ..sends });
                }
            }
        }
        let spots = self.arena(middle);
        if kinds.is_empty() || spots.is_empty() {
            return false;
        }
        let far = |a: &Actor, (x, y): (i32, i32)| (a.centre().0 - x).abs().max((a.centre().1 - y).abs());
        let people: Vec<(i32, i32)> = self.players().iter().filter(|p| p.standing()).map(|p| p.body.centre()).collect();
        let taken: Vec<(i32, i32)> = self.monsters.iter().map(|m| m.body.centre()).collect();
        // Any of the places that are well away from everybody, if there is one.
        let room = |a: &&Actor| people.iter().all(|&p| far(a, p) >= 56) && taken.iter().all(|&m| far(a, m) >= 24);
        let good: Vec<&Actor> = spots.iter().filter(room).collect();
        let from = if good.is_empty() { spots.iter().collect() } else { good };
        let body = from[pick(&mut self.seed, from.len() as u32) as usize].clone();
        let mut guard = Monster::placed(&self.map, &kinds[usize::from(reign.coming) % kinds.len()], self.next_id);
        self.next_id += 1;
        (guard.body, guard.guard) = (body, true);
        guard.send_out(tuning::GRACE);
        guard.awake = true;
        let at = guard.body.centre();
        self.monsters.push(guard);
        self.show(SightKind::Return, at);
        self.noise(Noise::Spawn);
        true
    }

    /// Whoever got off the platform is put back: out of reach they would keep his shield up.
    fn keep_guards(&mut self, middle: (i32, i32)) {
        let (across, down) = tuning::ARENA;
        let near = |a: &Actor| (a.centre().0 - middle.0).abs() <= across + 16 && (a.centre().1 - middle.1).abs() <= down + 16;
        if self.monsters.iter().all(|m| !m.guard) {
            return;
        }
        let spots = self.arena(middle);
        let Some(top) = spots.first().map(|a| a.height) else {
            return;
        };
        for guard in self.monsters.iter_mut().filter(|m| m.guard && !(near(&m.body) && m.body.height == top)) {
            let at = guard.body.centre();
            let far = |a: &&Actor| (a.centre().0 - at.0).pow(2) + (a.centre().1 - at.1).pow(2);
            if let Some(spot) = spots.iter().min_by_key(far) {
                guard.body = Actor { facing: guard.body.facing, walking_ticks: guard.body.walking_ticks, ..spot.clone() };
            }
        }
    }
}
