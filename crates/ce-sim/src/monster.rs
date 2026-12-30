use crate::baron::{Reign, BARON};
use crate::bullet::{Look, Pictures, FINE};
use crate::chance::pick;
use crate::node::clear_of;
use crate::trail::Trail;
use crate::tuning::{self, BOX, MONSTER_HEALTH, STEP_TICKS, WAKE_DISTANCE};
use crate::{Actor, Bullet, Dir8, Map, Node};
use ce_data::contents::Object;

const LIZARD: u16 = 21;
const FROG: u16 = 20;
const GUARD: u16 = 23;
const BLOB: u16 = 10;
const THUMPER: u16 = 13;
const STEAM: u16 = 28;
const FACE: u16 = 29;
/// Fire that shoots up out of the floor, with nothing to be seen before.
const FIRE: u16 = 39;
/// Pipes that spray sparks across a doorway until something shuts them off.
pub(crate) const PIPE: u16 = 8;
/// Looks like one of the players.
pub(crate) const COPY: u16 = 42;

/// Ticks that something stands still to shoot, and to look at after shooting.
const AIMING: u16 = 14;
/// How many pixels beside a line still count: for a first try, and for what stands and shoots.
const NEARLY: (i32, i32) = (10, 14);
const ON_TARGET: (i32, i32) = (5, 6);
/// What shoots comes at least as near as this; and for how long it goes on when it cannot shoot from where it is.
const NEAR_ENOUGH: i32 = 28;
const SEEKING: u8 = 16;
/// Nearer than this it would walk into people.
const BESIDE: i32 = 20;
/// A frog sits, then leaps, for this long.
const SIT: u16 = 26;
const LEAP: u16 = 22;
/// The blob gathers itself, then leaps up and comes down.
const BLOB_REST: u16 = 90;
const BLOB_LEAP: u16 = 48;
/// How far down it blows.
const MOST_STEAM: i32 = 80;
/// Hidden fire flickers for this long before it shoots.
const WARNING: u16 = 24;
/// Steam blows for this long. Its first four images are of the shut valve.
const STEAM_BLOWS: u16 = 96;

/// The ways monsters behave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Walker,
    Leaper,
    /// Stays where it is.
    Turret,
    Bouncer,
    Blob,
    Steam,
    Boss,
}

fn family(kind: u16) -> Family {
    match kind {
        FROG => Family::Leaper,
        9 | THUMPER | 14 | 17 | FACE | 30 | FIRE | 40 | PIPE => Family::Turret,
        BARON => Family::Boss,
        19 | 25 | 33 | 35 => Family::Bouncer,
        BLOB => Family::Blob,
        STEAM => Family::Steam,
        _ => Family::Walker,
    }
}

/// From the top-left of its pictures to that of a 32x32 sprite with its feet in the same place.
fn origin(kind: u16) -> (i32, i32) {
    match kind {
        3 | 12 | THUMPER | 16 | 18 | 22 | STEAM | 34 | FIRE | 40 => (8, 16),
        BLOB => (8, 0),
        17 => (0, -16),
        // As tall as a node, and it sprays from the foot.
        PIPE => (8, -18),
        _ => (0, 0),
    }
}

/// What a monster can see and bump into.
pub(crate) struct Around<'a> {
    pub map: &'a Map,
    pub nodes: &'a [Node],
    /// Whom to go for, which may be a decoy; and who is really there.
    pub people: Vec<Actor>,
    pub standing: Vec<Actor>,
    /// Whether people are to be run from.
    pub repel: bool,
    /// Whether monsters are slower than they were meant to be.
    pub slow: bool,
    pub trail: Trail,
    /// The last boss's shots.
    pub baron: &'a [Object],
    pub patrols: &'a [Vec<(i8, i8)>],
    /// The other monsters that move, by number, and whether they keep their distance to shoot.
    pub others: Vec<(u32, (i32, i32), bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monster {
    pub body: Actor,
    pub kind: u16,
    pub health: u16,
    /// Set once somebody has come near.
    pub awake: bool,
    /// Ticks for which it still shows that it was hit.
    pub hurt: u8,
    /// Ticks until it can stagger again; it does so for the first few of them.
    reels: u8,
    /// Ticks for which it does no harm yet, having only just come out.
    pub(crate) young: u8,
    /// The den it came from.
    pub(crate) den: Option<usize>,
    /// For the last boss: ticks until each of his shots.
    pub(crate) waits: [u16; 3],
    pub(crate) id: u32,
    /// Raised when it dies; 0 for none.
    pub(crate) event: u16,
    /// Takes it away; 0 for none.
    pub(crate) gone_on: u16,
    pub(crate) damage: u8,
    pub(crate) points: u16,
    /// The player who hit it last.
    pub(crate) hit_by: Option<usize>,
    /// Half pixels per tick, and the half left over from the last.
    pub(crate) speed: u8,
    half: u8,
    /// The round it walks, and how far along it is, in ticks.
    patrol: u8,
    along: u16,
    shot: u8,
    reload: u16,
    /// Ticks until it can shoot again.
    wait: u16,
    shot_speed: u8,
    shot_range: u8,
    /// Ticks for which it goes on standing still.
    rest: u16,
    /// Ticks it has been doing what it does.
    pub(crate) clock: u16,
    /// Ticks for which it still goes by the trail instead of straight at someone.
    round: u8,
    /// Ticks for which it comes nearer although it could shoot, having found no good place.
    seeks: u8,
    drift: Dir8,
    /// Goes slower than it was meant to, as all of them do in an easy game.
    pub(crate) slow: bool,
    /// For the last boss: how his fight goes. And whether he called for it.
    pub(crate) reign: Reign,
    pub(crate) guard: bool,
}

impl Monster {
    /// A lizard man with nothing special about it.
    pub(crate) fn new(map: &Map, x: i32, y: i32) -> Monster {
        Monster {
            body: Actor::new(map, (x, y)),
            kind: LIZARD,
            health: MONSTER_HEALTH,
            awake: false,
            hurt: 0,
            reels: 0,
            young: 0,
            den: None,
            waits: [60, 90, 120],
            id: 0,
            event: 0,
            gone_on: 0,
            damage: 1,
            points: 0,
            hit_by: None,
            speed: 2,
            half: 0,
            patrol: 0,
            along: 0,
            shot: 0,
            reload: 0,
            wait: 0,
            shot_speed: 0,
            shot_range: 0,
            rest: 0,
            clock: 0,
            round: 0,
            seeks: 0,
            drift: Dir8::SE,
            slow: false,
            reign: Reign::default(),
            guard: false,
        }
    }

    pub(crate) fn placed(map: &Map, object: &Object, id: u32) -> Monster {
        let (dx, dy) = origin(object.kind);
        let mut monster = Monster {
            kind: object.kind,
            // Pipes have none of their own.
            health: object.health.max(1).into(),
            id,
            event: object.event.into(),
            gone_on: object.gone_on.into(),
            damage: share(object.damage),
            points: object.points,
            speed: object.speed.min(tuning::FASTEST),
            patrol: object.patrol,
            shot: object.shot,
            reload: object.reload.max(if object.kind == PIPE { 8 } else { tuning::SOONEST_RELOAD }),
            shot_speed: object.shot_speed,
            shot_range: object.shot_range,
            // So that a row of them does not do everything in step.
            clock: (id * 13 % 60) as u16,
            drift: [Dir8::SE, Dir8::SW, Dir8::NW, Dir8::NE][id as usize % 4],
            ..Monster::new(map, i32::from(object.x) - dx, i32::from(object.y) - dy)
        };
        if monster.gunner() {
            monster.reload = (monster.reload * tuning::EAGER.0 / tuning::EAGER.1).max(tuning::SOONEST_RELOAD);
        }
        match monster.family() {
            Family::Turret if monster.patrol > 0 => monster.body.facing = Dir8::ALL[usize::from(monster.patrol - 1) % 8],
            Family::Steam => monster.shot = 0,
            Family::Turret | Family::Boss => {}
            _ => map.settle(&mut monster.body),
        }
        monster
    }

    /// Another one like it.
    pub(crate) fn twin(&self, id: u32) -> Monster {
        let (clock, drift) = ((id * 13 % 60) as u16, [Dir8::SE, Dir8::SW, Dir8::NW, Dir8::NE][id as usize % 4]);
        Monster { id, clock, drift, ..self.clone() }
    }

    /// Whether it walks and shoots.
    pub(crate) fn gunner(&self) -> bool {
        self.shot != 0 && self.family() == Family::Walker
    }

    fn family(&self) -> Family {
        family(self.kind)
    }

    /// Whether changes of the scenery push it aside. Some are part of a wall.
    pub(crate) fn moves(&self) -> bool {
        !matches!(self.family(), Family::Turret | Family::Steam | Family::Boss)
    }

    /// Which way it is walking, and how fast in half pixels per tick.
    pub(crate) fn goes(&self) -> (i32, i32) {
        let way = if self.family() == Family::Bouncer && self.patrol == 0 { self.drift } else { self.body.facing };
        let (x, y) = if self.body.walking_ticks > 0 { way.step() } else { (0, 0) };
        (x * i32::from(self.speed), y * i32::from(self.speed))
    }

    /// Steam and hidden fire cannot be shot.
    pub fn can_be_hit(&self) -> bool {
        !matches!(self.kind, STEAM | FIRE | PIPE)
    }

    /// Has come out of a den: it knows where everyone is, unless it has a round to walk.
    pub(crate) fn send_out(&mut self, grace: u8) {
        self.young = grace;
        self.wait = self.wait.max(grace.into());
        self.awake = self.patrol == 0 || !self.moves();
    }

    /// Which of the players it looks like, if it is a copy of one.
    pub fn copy_of(&self) -> Option<usize> {
        (self.kind == COPY).then_some(self.id as usize % 2)
    }

    /// The type of its shots; 0 if it has none.
    pub(crate) fn shot(&self) -> u8 {
        self.shot
    }

    pub(crate) fn is_small(&self) -> bool {
        origin(self.kind).0 != 0
    }

    /// Machines and the last boss do not.
    pub fn freezes(&self) -> bool {
        self.can_be_hit() && self.kind != BARON
    }

    pub(crate) fn act(&mut self, around: &Around, seed: &mut u32) -> Vec<Bullet> {
        self.slow = around.slow;
        self.hurt = self.hurt.saturating_sub(1);
        self.reels = self.reels.saturating_sub(1);
        self.young = self.young.saturating_sub(1);
        let (x, y) = self.body.centre();
        let offset = |p: &Actor| (p.centre().0 - x, p.centre().1 - y);
        // He is not so easily fooled.
        let people = if self.kind == BARON { &around.standing } else { &around.people };
        let Some((dx, dy)) = people.iter().map(offset).min_by_key(|&(dx, dy)| dx * dx + dy * dy) else {
            self.body.walking_ticks = 0;
            return Vec::new();
        };
        let far = dx.abs().max(dy.abs());
        // Far off the screen everything stands still.
        if far > tuning::STIRS && !self.awake {
            return Vec::new();
        }
        self.clock = self.clock.wrapping_add(1);
        self.wait = self.wait.saturating_sub(1);
        if !self.awake && dx * dx + dy * dy <= WAKE_DISTANCE * WAKE_DISTANCE {
            self.awake = self.sees(around.map, dx, dy) || around.trail.from(around.map, self.body.cell()).is_some();
            // Not at once: there must be time to see it.
            self.wait = self.reload / 2;
        }
        if around.repel && far < tuning::REPEL_REACH && self.moves() && self.family() != Family::Blob {
            self.flee(around, (dx, dy));
            return Vec::new();
        }
        match self.family() {
            Family::Walker | Family::Leaper => self.hunt(around, (dx, dy), seed),
            Family::Turret => self.stand(around, (dx, dy), seed),
            Family::Bouncer => self.bounce(around, (dx, dy), seed),
            Family::Boss => {
                if self.young > 0 { Vec::new() } else { self.rule(around.baron, (dx, dy), seed) }
            }
            Family::Blob => {
                if self.awake || self.clock > BLOB_REST {
                    self.clock %= BLOB_REST + BLOB_LEAP;
                } else {
                    self.clock = 0;
                }
                let lands = self.clock == BLOB_REST + BLOB_LEAP - 1;
                if lands { self.shoot(Dir8::S, (dx, dy), seed) } else { Vec::new() }
            }
            Family::Steam => {
                self.clock %= self.reload * 4 + STEAM_BLOWS;
                Vec::new()
            }
        }
    }

    /// Whether nothing solid lies between it and that offset. It may look out of its own wall.
    fn sees(&self, map: &Map, dx: i32, dy: i32) -> bool {
        self.sees_by(map, dx, dy, 4)
    }

    /// The same, looking at every so many pixels.
    fn sees_by(&self, map: &Map, dx: i32, dy: i32, step: usize) -> bool {
        let (x, y) = self.body.centre();
        let far = dx.abs().max(dy.abs()).max(1);
        let stops = |i: &i32| map.stops_shot(x + dx * i / far, y + dy * i / far, self.body.height);
        let out = if self.moves() { 0 } else { (0..far.min(40)).take_while(stops).count() as i32 };
        (out..=far).step_by(step).all(|i| !stops(&i))
    }

    /// Whether its whole box could be moved straight to that offset.
    fn has_room(&self, around: &Around, dx: i32, dy: i32) -> bool {
        let (left, top) = (self.body.x + BOX.0, self.body.y + BOX.1);
        let corners = [(0, 0), (BOX.2 - 1, 0), (0, BOX.3 - 1), (BOX.2 - 1, BOX.3 - 1)];
        let far = dx.abs().max(dy.abs()).max(1);
        (0..=far).step_by(4).all(|i| {
            let (x, y) = (left + dx * i / far, top + dy * i / far);
            let free = |n: &Node| !n.blocks((x - BOX.0, y - BOX.1));
            around.nodes.iter().all(free)
                && corners.iter().all(|(cx, cy)| around.map.enter(x + cx, y + cy, self.body.height, false).is_some())
        })
    }

    /// Away from somebody, as well as the walls allow.
    fn flee(&mut self, around: &Around, (dx, dy): (i32, i32)) {
        let pixels = self.pixels(self.speed.max(2));
        let way = heading(-dx, -dy).unwrap_or(Dir8::N);
        let goes = |m: &mut Monster, turn: &usize| m.go(around, Dir8::ALL[(way.index() + turn) % 8], pixels);
        if pixels == 0 || [0, 1, 7, 2, 6].iter().any(|turn| goes(self, turn)) {
            self.body.facing = way;
            self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
        } else {
            self.body.walking_ticks = 0;
        }
    }

    fn hunt(&mut self, around: &Around, (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        if self.rest > 0 {
            self.rest -= 1;
            self.body.walking_ticks = 0;
            return Vec::new();
        }
        if !self.awake {
            self.walk_round(around);
            return Vec::new();
        }
        if let Some(dir) = self.aim(around.map, dx, dy) {
            self.body.facing = dir;
            self.rest = AIMING;
            self.body.walking_ticks = 0;
            return self.shoot(dir, (dx, dy), seed);
        }
        if self.keeps_off(around, dx, dy) {
            return Vec::new();
        }
        let mut speed = self.speed;
        if self.family() == Family::Leaper {
            self.clock %= SIT + LEAP;
            if self.clock < SIT {
                self.body.walking_ticks = 0;
                return Vec::new();
            }
            speed = speed * 5 / 4;
        }
        self.round = self.round.saturating_sub(1);
        let straight = self.round == 0 && self.has_room(around, dx, dy);
        // In the same cell, the last few pixels are walked straight. The last boss's platform is
        // larger than the trail is long.
        let near = dx.abs() < 20 && dy.abs() < 20;
        let round = if straight { None } else { self.follow(around) };
        let way = round.or_else(|| heading(dx, dy).filter(|_| straight || near || self.guard));
        let pixels = self.pixels(speed);
        let Some(way) = way else {
            self.body.walking_ticks = 0;
            return Vec::new();
        };
        if pixels > 0 && !self.go(around, way, pixels) {
            // Something is in the way: round it on one side or the other.
            self.round = 24;
            let turn = if self.id % 2 == 0 { [1, 7, 2, 6] } else { [7, 1, 6, 2] };
            if !turn.iter().any(|t| self.go(around, Dir8::ALL[(way.index() + t) % 8], pixels)) {
                self.body.walking_ticks = 0;
                return Vec::new();
            }
        } else {
            self.body.facing = way;
        }
        self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
        Vec::new()
    }

    /// What shoots does not walk into people: near enough, it gets them in line and waits there
    /// until it can shoot again. False if it has to come nearer first.
    fn keeps_off(&mut self, around: &Around, dx: i32, dy: i32) -> bool {
        self.seeks = self.seeks.saturating_sub(1);
        let far = dx.abs().max(dy.abs());
        // Right beside somebody there is nothing to be gained by going on.
        if !self.gunner() || self.seeks > 0 && far > BESIDE {
            return false;
        }
        let lobbed = pattern(self.shot).lobbed;
        let reach = (i32::from(self.shot_range) * 12).clamp(NEAR_ENOUGH, tuning::KEEP_OFF);
        if far > reach || !(lobbed || self.sees(around.map, dx, dy)) {
            return false;
        }
        if self.makes_room(around, (dx, dy), reach) {
            return true;
        }
        if !lobbed && !in_line(dx, dy, ON_TARGET) {
            // Along the shorter side, onto a straight line or out to a diagonal: that is never nearer.
            let shorter = if dx.abs() < dy.abs() { (dx, 0) } else { (0, dy) };
            let out = if dx.abs().min(dy.abs()) * 2 > far || self.lane_taken(around, dx, dy) { -1 } else { 1 };
            let pixels = self.pixels(self.speed);
            let way = Dir8::toward(shorter.0 * out, shorter.1 * out);
            let before = (self.body.x, self.body.y);
            if let Some(way) = way.filter(|&way| pixels == 0 || self.go(around, way, pixels)) {
                // Out of sight that way: it would only come back.
                if !self.sees(around.map, dx + before.0 - self.body.x, dy + before.1 - self.body.y) {
                    self.seeks = SEEKING;
                }
                self.body.facing = way;
                self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
                return true;
            }
            // No room for that. Where it is may do, or somebody else is there and shoots.
            let taken = way.is_some_and(|way| self.free(around, way.step().0, way.step().1));
            if far > BESIDE && !taken && !in_line(dx, dy, NEARLY) {
                self.seeks = SEEKING;
                return false;
            }
        }
        let way = heading(dx, dy).unwrap_or(self.body.facing);
        // A shot is not aimed as exactly as it sees: it may catch on a corner.
        let (x, y) = way.step();
        if !lobbed && far > BESIDE && !self.sees_by(around.map, x * far, y * far, 1) {
            self.seeks = SEEKING;
            return false;
        }
        self.body.facing = way;
        self.body.walking_ticks = 0;
        true
    }

    /// Whether another shooter already stands where it would get by going onto the straight line.
    fn lane_taken(&self, around: &Around, dx: i32, dy: i32) -> bool {
        let (x, y) = if dx.abs() < dy.abs() { (self.body.x + dx, self.body.y) } else { (self.body.x, self.body.y + dy) };
        let there = |(ox, oy): (i32, i32)| (ox - x).abs().max((oy - y).abs()) < tuning::ELBOW_ROOM;
        around.others.iter().any(|&(id, at, stands)| stands && id < self.id && there(at))
    }

    /// Of two that stand in each other one steps back, or aside, but not out of reach.
    fn makes_room(&mut self, around: &Around, (dx, dy): (i32, i32), reach: i32) -> bool {
        let at = (self.body.x, self.body.y);
        let close = |(x, y): (i32, i32)| (x - at.0).abs().max((y - at.1).abs()) < tuning::ELBOW_ROOM;
        if !around.others.iter().any(|&(id, other, stands)| stands && id < self.id && close(other)) {
            return false;
        }
        let back = heading(-dx, -dy).unwrap_or(Dir8::N).index();
        let pixels = self.pixels(self.speed);
        let turns = if self.id % 2 == 0 { [0, 1, 7, 2, 6] } else { [0, 7, 1, 6, 2] };
        let mut ways = turns.iter().map(|turn| Dir8::ALL[(back + turn) % 8]).filter(|way| {
            let (sx, sy) = way.step();
            (dx - sx * pixels).abs().max((dy - sy * pixels).abs()) <= reach
        });
        if pixels > 0 && !ways.any(|way| self.go(around, way, pixels)) {
            return false;
        }
        self.body.facing = heading(dx, dy).unwrap_or(self.body.facing);
        self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
        true
    }

    /// The next steps along its round, until it is disturbed.
    fn walk_round(&mut self, around: &Around) {
        let moves = around.patrols.get(usize::from(self.patrol)).map_or(&[][..], Vec::as_slice);
        // Each of its steps lasts two ticks.
        let Some(&step) = moves.get(usize::from(self.along / 2)) else {
            self.body.walking_ticks = 0;
            return;
        };
        // A slow one now and then stands still for a tick: shorter steps would make another round.
        let (part, whole) = tuning::EASY_PACE;
        if self.slow && self.clock % u16::from(whole) >= part.into() {
            return;
        }
        self.along = (self.along + 1) % (moves.len() * 2) as u16;
        let slow = std::mem::take(&mut self.slow);
        self.half %= 2;
        let pixels = self.pixels(self.speed);
        self.slow = slow;
        match Dir8::toward(step.0.into(), step.1.into()) {
            Some(way) => {
                self.body.facing = way;
                self.go(around, way, pixels);
                self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
            }
            None => self.body.walking_ticks = 0,
        }
    }

    fn pixels(&mut self, mut speed: u8) -> i32 {
        if self.reels > tuning::STAGGER_AGAIN - tuning::STAGGER {
            speed = speed.div_ceil(4);
            // Its feet drag, too.
            self.body.walking_ticks = self.body.walking_ticks.saturating_sub(1);
        }
        if self.slow {
            // Counted in parts of a half.
            let (part, whole) = tuning::EASY_PACE;
            let owed = self.half + speed * part;
            self.half = owed % (2 * whole);
            return i32::from(owed / (2 * whole));
        }
        let owed = self.half + speed;
        self.half = owed % 2;
        i32::from(owed / 2)
    }

    /// Walks if it can; false if it did not get anywhere.
    fn go(&mut self, around: &Around, way: Dir8, pixels: i32) -> bool {
        let before = (self.body.x, self.body.y);
        let close: Vec<(i32, i32)> = around
            .others
            .iter()
            // What fights with its body goes past those that stand and shoot.
            .filter(|&&(_, _, stands)| self.gunner() || !stands)
            .filter(|&&(id, (x, y), _)| id != self.id && (x - before.0).abs() < 24 && (y - before.1).abs() < 24)
            .map(|&(_, at, _)| at)
            .collect();
        let apart = |(ax, ay): (i32, i32), (bx, by): (i32, i32)| (ax - bx).abs().max((ay - by).abs());
        self.body.walk_while(around.map, way, pixels, |from, to| {
            clear_of(around.nodes, from, to)
                && close.iter().all(|&o| apart(to, o) >= tuning::ELBOW_ROOM || apart(to, o) >= apart(from, o))
        });
        (self.body.x, self.body.y) != before
    }

    /// The way along the trail to somebody, keeping its box in line with gaps.
    fn follow(&self, around: &Around) -> Option<Dir8> {
        let (x, y) = around.trail.next(around.map, self.body.cell())?;
        let (dx, dy) = (x * 16 - BOX.0 - self.body.x, y * 16 - BOX.1 - self.body.y);
        // First get in line, then go.
        match (dx.abs() > dy.abs(), dx.abs(), dy.abs()) {
            (true, _, 1..) => Dir8::toward(0, dy).filter(|_| !self.free(around, dx.signum(), 0)),
            (false, 1.., _) => Dir8::toward(dx, 0).filter(|_| !self.free(around, 0, dy.signum())),
            _ => None,
        }
        .or_else(|| if dx.abs() > dy.abs() { Dir8::toward(dx, 0) } else { Dir8::toward(0, dy) })
    }

    fn free(&self, around: &Around, dx: i32, dy: i32) -> bool {
        let mut trial = self.body.clone();
        let Some(way) = Dir8::toward(dx, dy) else {
            return false;
        };
        trial.walk_while(around.map, way, 1, |from, to| clear_of(around.nodes, from, to));
        (trial.x, trial.y) != (self.body.x, self.body.y)
    }

    /// The direction to shoot in, once it is ready and has somebody in line.
    fn aim(&self, map: &Map, dx: i32, dy: i32) -> Option<Dir8> {
        let far = dx.abs().max(dy.abs());
        let reach = (i32::from(self.shot_range) * 16).max(64);
        if self.shot == 0 || self.wait > 0 || self.kind == FROG || far > reach {
            return None;
        }
        if pattern(self.shot).lobbed {
            return Dir8::toward(dx, dy);
        }
        (in_line(dx, dy, NEARLY) && self.sees(map, dx, dy)).then(|| heading(dx, dy)).flatten()
    }

    fn stand(&mut self, around: &Around, (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        if self.kind == PIPE {
            return if self.shot != 0 && self.wait == 0 { self.shoot(self.body.facing, (dx, dy), seed) } else { Vec::new() };
        }
        if !self.awake {
            return Vec::new();
        }
        let toward = heading(dx, dy).unwrap_or(self.body.facing);
        if self.kind == FACE {
            // It looks out of the wall, downwards.
            if dy <= 0 {
                return Vec::new();
            }
            self.body.facing = match toward {
                Dir8::E | Dir8::SE => Dir8::SE,
                Dir8::W | Dir8::SW => Dir8::SW,
                _ => Dir8::S,
            };
        } else if self.patrol == 0 {
            self.body.facing = toward;
        }
        let far = dx.abs().max(dy.abs());
        let reach = (i32::from(self.shot_range) * 16).max(96);
        let clear = pattern(self.shot).lobbed || self.patrol > 0 || self.sees(around.map, dx, dy);
        if self.shot == 0 || self.wait > 0 || far > reach || !clear {
            self.rest = 0;
            return Vec::new();
        }
        if self.kind == FIRE {
            // It gives itself away first.
            self.rest += 1;
            if self.rest < WARNING {
                return Vec::new();
            }
            self.rest = 0;
        }
        self.shoot(self.body.facing, (dx, dy), seed)
    }

    fn bounce(&mut self, around: &Around, (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        self.body.walking_ticks = self.body.walking_ticks.wrapping_add(1);
        if self.patrol > 0 {
            let ticks = self.body.walking_ticks;
            self.walk_round(around);
            self.body.walking_ticks = ticks;
            return Vec::new();
        }
        for _ in 0..self.pixels(self.speed) {
            let (sx, sy) = self.drift.step();
            for (sx, sy) in [(sx, 0), (0, sy)] {
                let before = (self.body.x, self.body.y);
                if let Some(way) = Dir8::toward(sx, sy) {
                    self.body.walk_while(around.map, way, 1, |from, to| clear_of(around.nodes, from, to));
                    if (self.body.x, self.body.y) == before {
                        let (ox, oy) = self.drift.step();
                        self.drift = Dir8::toward(ox - 2 * sx, oy - 2 * sy).unwrap_or(self.drift);
                    }
                }
            }
        }
        if self.shot == 0 || self.wait > 0 || !self.awake || !self.sees(around.map, dx, dy) {
            return Vec::new();
        }
        // It flings things about without looking.
        let way = Dir8::ALL[pick(seed, 8) as usize];
        let shots = self.shoot(way, (dx, dy), seed);
        self.wait += pick(seed, 60) as u16;
        shots
    }

    fn shoot(&mut self, way: Dir8, (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        self.wait = self.reload;
        let own = Object { shot: self.shot, shot_speed: self.shot_speed, shot_range: self.shot_range, ..Object::default() };
        let mut shots = self.shoot_as(&own, way, (dx, dy), seed);
        for shot in &mut shots {
            shot.damage = self.damage;
        }
        shots
    }

    /// One shot, or several at once, of the type, speed, range and damage given.
    pub(crate) fn shoot_as(&self, shot: &Object, way: Dir8, (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        let pattern = pattern(shot.shot);
        let ways = if pattern.around { Dir8::ALL.to_vec() } else { vec![way] };
        let (x, y) = self.body.centre();
        // Its speed is in pixels for each of the original's steps, of two ticks.
        let speed = (i32::from(shot.shot_speed).clamp(4, 8) * FINE * tuning::SHOT_PACE.0) / (2 * tuning::SHOT_PACE.1);
        let speed = if self.slow { speed * i32::from(tuning::EASY_PACE.0) / i32::from(tuning::EASY_PACE.1) } else { speed };
        let range = i32::from(shot.shot_range).max(2) * 16 * FINE;
        ways.into_iter()
            .map(|dir| {
                let (sx, sy) = dir.step();
                let mut bullet = Bullet {
                    x,
                    y,
                    rest: (0, 0),
                    speed: (sx * speed, sy * speed),
                    dir,
                    height: self.body.height,
                    life: (range / speed).clamp(10, 250) as u8,
                    age: 0,
                    by: None,
                    damage: share(shot.damage),
                    look: pattern.look,
                    pierces: false,
                    through: Vec::new(),
                    inside: true,
                    lob: None,
                    over: false,
                    dropped: false,
                };
                if pattern.lobbed {
                    // Where they are now, or near it.
                    let miss = |seed: &mut u32| pick(seed, 25) as i32 - 12;
                    let (tx, ty) = (dx + miss(seed), dy + miss(seed));
                    let ticks = (tx.abs().max(ty.abs()) / 3).clamp(30, 80);
                    let ticks = if self.slow { ticks * i32::from(tuning::EASY_PACE.1) / i32::from(tuning::EASY_PACE.0) } else { ticks };
                    bullet.speed = (tx * FINE / ticks, ty * FINE / ticks);
                    bullet.life = ticks as u8;
                    bullet.lob = Some(ticks as u8);
                }
                bullet
            })
            .collect()
    }

    /// A pylon stays where it is when its event comes, but its shooting stops. False for all others.
    pub(crate) fn switch_off(&mut self) -> bool {
        if self.kind == PIPE {
            (self.shot, self.gone_on) = (0, 0);
        }
        self.kind == PIPE
    }

    /// For a pylon: which of the node pictures it shows, with its top-left in map pixels.
    pub fn pylon(&self) -> Option<(usize, (i32, i32))> {
        let (dx, dy) = origin(self.kind);
        let picture = match (self.shot, self.gone_on) {
            (0, 0) => 3,
            // On the last level they are shut until their event.
            (0, _) => 0,
            _ => [3, 4, 5, 6, 5, 4][usize::from(self.clock / 4 % 6)],
        };
        (self.kind == PIPE).then_some((picture, (self.body.x + dx, self.body.y + dy)))
    }

    /// Whether shots from this height go over it. In the original that is so for all; here only
    /// for those whose death changes the level, which must wait until somebody gets there.
    pub(crate) fn is_beyond(&self, height: u8) -> bool {
        self.event != 0 && self.den.is_none() && self.moves() && self.body.height != height
    }

    /// Whether a bullet at this map pixel strikes it; taller than the collision box.
    pub(crate) fn is_hit(&self, px: i32, py: i32) -> bool {
        if !self.can_be_hit() {
            return false;
        }
        let (x, y) = (px - self.body.x, py - self.body.y);
        let top = match self.kind {
            _ if self.kind != BLOB && self.is_small() => 14,
            17 => -8,
            _ => 4,
        };
        // Those in a wall are hit through its edge.
        let bottom = BOX.1 + BOX.3 + if self.kind == FACE { 12 } else { 0 };
        (BOX.0..BOX.0 + BOX.2).contains(&x) && (top..bottom).contains(&y)
    }

    pub(crate) fn touches(&self, other: &Actor) -> bool {
        let (dx, dy) = (other.x - self.body.x, other.y - self.body.y);
        match self.kind {
            FIRE | PIPE => false,
            BARON => !self.sealed() && dx.abs() < 20 && dy.abs() < 18 || self.beam_touches(other),
            STEAM => {
                let length = 16 * self.steam().len() as i32;
                self.blows() && dx.abs() < 14 && dy > -10 && dy < length
            }
            // Under it while it is up in the air is safe.
            BLOB if (BLOB_REST + 12..BLOB_REST + BLOB_LEAP - 8).contains(&self.clock) => false,
            _ => dx.abs() < BOX.2 && dy.abs() < BOX.3,
        }
    }

    /// Whether someone at that map pixel would soon be hurt by it: it is within this distance, or
    /// below it if it blows steam.
    pub(crate) fn endangers(&self, (x, y): (i32, i32), near: i32) -> bool {
        let (dx, dy) = (x - self.body.centre().0, y - self.body.centre().1);
        let down = if self.kind == STEAM { MOST_STEAM } else { 0 };
        (self.moves() || !self.can_be_hit()) && dx.abs() < near && dy > -near && dy < near + down
    }

    /// Player `by` has hit it.
    pub(crate) fn struck(&mut self, by: usize, damage: u8) {
        if self.sealed() {
            return;
        }
        match self.kind {
            BARON => self.weaken(damage),
            _ => self.health = self.health.saturating_sub(damage.into()),
        }
        (self.hit_by, self.hurt, self.awake) = (Some(by), tuning::HURT_SHOWS, true);
        if self.reels == 0 {
            self.reels = tuning::STAGGER_AGAIN;
        }
    }

    /// What it does to somebody it touches.
    pub(crate) fn hurts(&self, other: &Actor) -> u8 {
        self.damage * if self.beam_touches(other) { tuning::BEAM_DAMAGE } else { 1 }
    }

    /// Having hurt someone it stops for a moment.
    pub(crate) fn pause(&mut self) {
        self.rest = self.rest.max(tuning::PAUSE);
    }

    fn blows(&self) -> bool {
        self.clock >= self.reload * 4
    }

    /// The pictures of steam, one below the other.
    fn steam(&self) -> &'static [u8] {
        const SHUT: [&[u8]; 4] = [&[0], &[1], &[2], &[3]];
        const STARTS: [&[u8]; 4] = [&[4, 8], &[5, 12, 9], &[6, 13, 17, 10], &[7, 14, 18, 22, 11]];
        const FULL: [&[u8]; 4] = [&[4, 12, 16, 20, 24], &[5, 13, 17, 21, 25], &[6, 14, 18, 22, 26], &[7, 15, 19, 23, 27]];
        match self.clock.checked_sub(self.reload * 4) {
            None => SHUT[usize::from(self.clock / 8 % 4)],
            Some(t @ 0..16) => STARTS[usize::from(t / 4)],
            Some(t) if t >= STEAM_BLOWS - 16 => STARTS[usize::from((STEAM_BLOWS - 1 - t.min(STEAM_BLOWS - 1)) / 4)],
            Some(t) => FULL[usize::from(t / 4 % 4)],
        }
    }

    /// Which of its pictures to show, each with its top-left in map pixels.
    pub fn pictures(&self) -> Vec<(usize, (i32, i32))> {
        let (dx, dy) = origin(self.kind);
        let (x, y) = (self.body.x + dx, self.body.y + dy);
        let d = self.body.facing.index();
        let step = (self.body.walking_ticks / STEP_TICKS % 4) as usize;
        let ago = self.reload.saturating_sub(self.wait);
        let just_shot = self.wait > 0 && ago < AIMING;
        let spin = |n: u32| (self.body.walking_ticks / 3 % n) as usize;
        let clock = usize::from(self.clock);
        let image = match self.kind {
            STEAM => return self.steam().iter().enumerate().map(|(i, &n)| (n.into(), (x, y + 16 * i as i32))).collect(),
            FIRE | PIPE => return Vec::new(),
            COPY => 8 + 4 * d + step,
            BARON => [0, 1, 2, 1, 3, 4, 5, 6][clock / 24 % 8],
            3 | 12 => 3 * d + [0, 1, 2, 1][step],
            FROG => match self.clock.checked_sub(SIT).filter(|_| self.awake && self.body.walking_ticks > 0) {
                Some(t) => 5 * d + 1 + usize::from(t.min(LEAP) * 4 / LEAP).min(3),
                None => 5 * d,
            },
            36 => 5 * d + step,
            GUARD => 7 * (d / 2) + if self.rest > 0 && just_shot { 4 + usize::from(ago / 5).min(2) } else { step },
            9 => d % 2,
            BLOB => match self.clock.checked_sub(BLOB_REST) {
                None => [0, 1][clock / 12 % 2],
                Some(t) => [2, 3, 4, 5, 6, 6, 5, 7, 8][usize::from(t * 9 / BLOB_LEAP).min(8)],
            },
            THUMPER => if just_shot { usize::from(ago / 4).min(3) } else { 0 },
            14 => clock / 8 % 4,
            17 => d + if just_shot { 8 } else { 0 },
            FACE => {
                let side = [Dir8::SW, Dir8::S, Dir8::SE].iter().position(|&s| s == self.body.facing).unwrap_or(1);
                3 * side + if just_shot { 2 } else { usize::from(self.awake && self.wait < 20) }
            }
            19 | 33 => spin(16),
            35 => spin(17),
            25 => spin(20),
            40 => clock / 4 % 15,
            30 => 0,
            _ => 4 * d + step,
        };
        vec![(image, (x, y))]
    }

    /// Where fire is about to come out of the floor, and for how long that has shown.
    pub fn smoulders(&self) -> Option<((i32, i32), u16)> {
        (self.kind == FIRE && self.rest > 0).then(|| (self.body.centre(), self.rest))
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        let own = [self.id.into(), i64::from(self.health), self.awake.into(), self.hurt.into(), self.reels.into(), self.half.into()];
        let doing = [self.along, self.wait, self.rest, self.clock, self.round.into(), self.seeks.into()].map(i64::from);
        let more = [self.young.into(), self.den.map_or(-1, |i| i as i64)];
        let more = more.into_iter().chain(self.waits.map(i64::from));
        let hit = [self.hit_by.map_or(-1, |i| i as i64), self.drift.index() as i64];
        self.body.words().into_iter().chain(own).chain(doing).chain(more).chain(hit).chain(self.reign.words())
    }
}

/// Damage as it is here, from the original's.
fn share(damage: u8) -> u8 {
    (damage.saturating_add(1) / tuning::DAMAGE_SHARE).max(1)
}

/// Whether a shot in one of the eight directions would get there, or near it.
fn in_line(dx: i32, dy: i32, (straight, diagonal): (i32, i32)) -> bool {
    dx.abs() <= straight || dy.abs() <= straight || (dx.abs() - dy.abs()).abs() <= diagonal
}

/// The nearest of the eight directions to an offset.
pub(crate) fn heading(dx: i32, dy: i32) -> Option<Dir8> {
    let (ax, ay) = (dx.abs(), dy.abs());
    // tan 22.5 degrees is about 5/12.
    let small = |a: i32, b: i32| a * 12 <= b * 5;
    Dir8::toward(if small(ax, ay) { 0 } else { dx }, if small(ay, ax) { 0 } else { dy })
}

#[derive(Clone, Copy)]
struct Pattern {
    look: Look,
    /// All eight directions at once.
    around: bool,
    /// Thrown high, over walls, to where somebody stands.
    lobbed: bool,
}

/// What a type of shot looks like.
pub(crate) fn picture_of(shot: u8) -> Look {
    pattern(shot).look
}

/// What each of the original's shot types is like.
fn pattern(shot: u8) -> Pattern {
    use Pictures::{Large, Shell, Small};
    let look = match shot {
        11 => Look::new(Small, 17, 1),
        12 => Look::turning(Small, 40),
        13 | 19 => Look::new(Large, 92, 4),
        14 | 30 => Look::turning(Shell, 0),
        15 => Look::new(Large, 72, 5),
        16 => Look::new(Pictures::Monster(THUMPER), 4, 4),
        18 => Look::new(Large, 12, 2),
        22 => Look::new(Large, 65, 4),
        24 => Look::new(Large, 32, 4),
        25 => Look::new(Large, 77, 1),
        28 => Look::new(Large, 36, 1),
        29 => Look { tail: [Some(6), Some(7), None, None], gap: 6, ..Look::new(Small, 5, 1) },
        1 | 27 => Look::new(Small, 1, 1),
        31 => Look::new(Small, 143, 4),
        33 => Look::new(Large, 44, 8),
        34 => Look::new(Small, 147, 4),
        35 => Look::new(Small, 151, 4),
        36 => Look::new(Large, 32, 4),
        37 => Look::new(Large, 77, 2),
        38 => Look::new(Small, 5, 1),
        39 => Look::turning(Shell, 0),
        _ => Look::new(Large, 61, 4),
    };
    Pattern { look, around: matches!(shot, 13 | 19 | 25), lobbed: matches!(shot, 16 | 28) }
}
