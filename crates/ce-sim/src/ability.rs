//! The special abilities, and the things that they leave about.

use crate::baron::BARON;
use crate::bullet::{Look, Pictures, FINE};
use crate::tuning::{self, SEEN};
use crate::{Actor, Bullet, Control, Dir8, Effect, Noise, SightKind, World};
use crate::weapon;
use ce_data::shop::Ability;

/// Whatever an ability puts on the level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GadgetKind {
    Bomb,
    Molotov,
    /// One of the fires that a molotov leaves.
    Flame,
    Dynamite,
    /// On its way to a node.
    Seeker,
    /// Goes straight up before it bursts.
    Rocket,
    Decoy,
    Mine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gadget {
    pub kind: GadgetKind,
    /// Its place on the floor, in map pixels.
    pub x: i32,
    pub y: i32,
    pub(crate) height: u8,
    pub dir: Dir8,
    /// Ticks since it was put there.
    pub age: u16,
    /// For whoever used it.
    pub(crate) by: usize,
    /// Where it is thrown from and to, and for how long it flies.
    from: (i32, i32),
    to: (i32, i32),
    flight: u16,
}

/// Ticks for which something still works, for everyone at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Spells {
    pub freeze: u16,
    pub repel: u16,
    pub shield: u16,
    pub power: u16,
}

impl Gadget {
    /// How high it is drawn above its place.
    pub fn rise(&self) -> i32 {
        let (t, all) = (i32::from(self.age.min(self.flight)), i32::from(self.flight).max(1));
        match self.kind {
            GadgetKind::Bomb | GadgetKind::Molotov | GadgetKind::Dynamite => t * (all - t) * 160 / (all * all),
            GadgetKind::Rocket => t * 3,
            GadgetKind::Seeker => 12,
            _ => 0,
        }
    }

    /// Whether it is still in the air.
    pub fn flies(&self) -> bool {
        self.age < self.flight
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> {
        let places = [self.x, self.y, self.from.0, self.from.1, self.to.0, self.to.1].map(i64::from);
        let rest = [self.kind as i64, self.height.into(), self.dir.index() as i64, self.age.into(), self.by as i64, self.flight.into()];
        places.into_iter().chain(rest)
    }
}

impl World {
    pub fn gadgets(&self) -> &[Gadget] {
        &self.gadgets
    }

    /// Whether the map of the level is shown; everything waits for that.
    pub fn map_open(&self) -> bool {
        self.map_open
    }

    pub fn frozen(&self) -> bool {
        self.spells.freeze > 0
    }

    pub fn shielded(&self) -> bool {
        self.spells.shield > 0
    }

    pub fn powered(&self) -> bool {
        self.spells.power > 0
    }

    /// Ticks for which the screen is still lit up by an explosion.
    pub fn flash(&self) -> u8 {
        self.flash
    }

    /// Ticks for which the ground still shakes from a bomb.
    pub fn shake(&self) -> u8 {
        self.shake
    }

    /// Player `i` asks for their ability.
    pub(crate) fn use_ability(&mut self, i: usize) {
        let Some((from, ability)) = self.ready(i).filter(|&(from, a)| self.players[from].special > 0 && self.has_use(a)) else {
            return;
        };
        self.players[from].special -= 1;
        self.players[from].rested = tuning::COMPOSED;
        self.noise(Noise::Ability(ability));
        self.invoke(ability, i, true);
    }

    /// Whether this would do anything now, so that nobody wastes one.
    pub(crate) fn has_use(&self, ability: Ability) -> bool {
        match ability {
            Ability::DestroyNodes => {
                // One for each that nothing is on its way to yet.
                let off = self.nodes.iter().filter(|n| !n.active()).count();
                off > self.gadgets.iter().filter(|g| g.kind == GadgetKind::Seeker).count()
            }
            Ability::FirstAid => self.players.iter().any(|p| p.standing() && p.health < p.most),
            _ => self.gadgets.len() < tuning::MOST_GADGETS,
        }
    }

    /// Makes the next ability ready, one after another and round again; for a person those of the
    /// computer's characters come after their own.
    pub(crate) fn switch_ability(&mut self, i: usize) {
        let others = (0..self.players.len()).filter(|&j| self.players[i].control == Control::Human && self.obeys(j));
        let has = |&(j, n): &(usize, usize)| self.players[j].member().owns(n) && self.kits.get(j).is_some_and(|k| n < k.abilities.len());
        let all: Vec<(usize, usize)> = std::iter::once(i).chain(others).flat_map(|j| (0..8).map(move |n| (j, n))).filter(has).collect();
        let ready = self.ready(i);
        let now = match self.players[i].borrowed.filter(|_| self.lent(i).is_some()) {
            Some((from, n)) => (from.into(), n.into()),
            None => all.iter().copied().find(|&(j, n)| ready == Some((j, self.kits[j].abilities[n]))).unwrap_or_default(),
        };
        let at = all.iter().position(|&a| a == now).map_or(0, |at| at + 1);
        let Some(&(from, n)) = all.get(at % all.len().max(1)) else {
            return;
        };
        if from == i {
            (self.players[i].chosen, self.players[i].borrowed) = (n as u8, None);
        } else {
            self.players[i].borrowed = Some((from as u8, n as u8));
        }
    }

    /// `thrown` or going off right here, as those that lie on the floor do.
    pub(crate) fn invoke(&mut self, ability: Ability, i: usize, thrown: bool) {
        let body = self.players[i].body.clone();
        let at = body.centre();
        match ability {
            Ability::Bomb => self.throw(GadgetKind::Bomb, i, thrown),
            Ability::Molotov => self.throw(GadgetKind::Molotov, i, thrown),
            Ability::Dynamite => self.throw(GadgetKind::Dynamite, i, thrown),
            Ability::ShotBurst => self.burst(i, &body, false),
            Ability::Map => self.map_open = true,
            Ability::DestroyNodes => self.put(GadgetKind::Seeker, i, at),
            Ability::AirBurst => {
                self.put(GadgetKind::Rocket, i, at);
                if let Some(rocket) = self.gadgets.last_mut() {
                    rocket.flight = tuning::ROCKET;
                }
            }
            Ability::DistractMonsters => self.put(GadgetKind::Decoy, i, at),
            Ability::GroundMine => self.put(GadgetKind::Mine, i, at),
            Ability::RepelMonsters => self.spells.repel = tuning::REPEL,
            Ability::FreezeMonsters => self.spells.freeze = tuning::FREEZE,
            Ability::Shield => self.spells.shield = tuning::SHIELD,
            Ability::PartyPower => self.spells.power = tuning::PARTY_POWER,
            Ability::FirstAid => {
                for p in self.players.iter_mut().filter(|p| p.standing()) {
                    p.health = p.health.saturating_add(p.most.div_ceil(3)).min(p.most);
                }
            }
        }
        if matches!(ability, Ability::RepelMonsters | Ability::FreezeMonsters | Ability::Shield | Ability::PartyPower | Ability::FirstAid) {
            let people: Vec<_> = self.players.iter().filter(|p| p.standing()).map(|p| p.body.centre()).collect();
            for at in people {
                self.show(SightKind::Return, at);
            }
        }
    }

    pub(crate) fn put(&mut self, kind: GadgetKind, by: usize, at: (i32, i32)) {
        let (height, dir) = (self.players[by].body.height, self.players[by].body.facing);
        if self.gadgets.len() < tuning::MOST_GADGETS {
            self.gadgets.push(Gadget { kind, x: at.0, y: at.1, height, dir, age: 0, by, from: at, to: at, flight: 0 });
        }
    }

    /// Ahead of someone, but not into or past a wall.
    fn throw(&mut self, kind: GadgetKind, by: usize, thrown: bool) {
        let body = &self.players[by].body;
        let (at, (dx, dy)) = (body.centre(), body.facing.step());
        let place = |n: i32| (at.0 + dx * n, at.1 + dy * n);
        let free = |n: &i32| {
            let (x, y) = place(n + 8);
            !self.map.stops_shot(x, y, body.height)
        };
        let to = place((0..tuning::THROW).take_while(free).last().unwrap_or(0));
        self.put(kind, by, at);
        if let Some(gadget) = self.gadgets.last_mut().filter(|_| thrown) {
            (gadget.to, gadget.flight) = (to, tuning::THROW_TICKS);
        }
    }

    pub(crate) fn tend_spells(&mut self) {
        for left in [&mut self.spells.freeze, &mut self.spells.repel, &mut self.spells.shield, &mut self.spells.power] {
            *left = left.saturating_sub(1);
        }
        self.flash = self.flash.saturating_sub(1);
        self.shake = self.shake.saturating_sub(1);
    }

    pub(crate) fn tend_gadgets(&mut self) {
        for mut gadget in std::mem::take(&mut self.gadgets) {
            gadget.age = gadget.age.saturating_add(1);
            if self.tend(&mut gadget) {
                self.gadgets.push(gadget);
            }
        }
    }

    /// Whether it goes on.
    fn tend(&mut self, g: &mut Gadget) -> bool {
        if g.flight > 0 {
            let (t, all) = (i32::from(g.age.min(g.flight)), i32::from(g.flight));
            (g.x, g.y) = (g.from.0 + (g.to.0 - g.from.0) * t / all, g.from.1 + (g.to.1 - g.from.1) * t / all);
        }
        let at = (g.x, g.y);
        match g.kind {
            _ if g.flies() => return true,
            GadgetKind::Bomb => {
                self.blast(at, tuning::BOMB_REACH, tuning::BOMB_DAMAGE, g.by);
                let ring = Dir8::ALL.map(|dir| dir.step());
                for (dx, dy) in ring {
                    let far = tuning::BOMB_RING * if dx != 0 && dy != 0 { 7 } else { 10 } / 10;
                    self.show(SightKind::Burst, (at.0 + dx * far, at.1 + dy * far));
                }
                self.shake = tuning::SHAKES;
                self.stars(g);
            }
            GadgetKind::Rocket => {
                self.show(SightKind::Blast, (at.0, at.1 - g.rise()));
                self.noise(Noise::Large);
                let mut from = self.players[g.by].body.clone();
                let (x, y) = from.centre();
                (from.x, from.y, from.height) = (from.x + at.0 - x, from.y + at.1 - y, g.height);
                self.burst(g.by, &from, true);
            }
            GadgetKind::Molotov => {
                self.show(SightKind::Burst, at);
                self.noise(Noise::Middle);
                for (n, dir) in Dir8::ALL.into_iter().enumerate() {
                    let (dx, dy) = dir.step();
                    let far = if n % 2 == 0 { 22 } else { 15 };
                    let place = (at.0 + dx * far, at.1 + dy * far);
                    if !self.map.stops_shot(place.0, place.1, g.height) {
                        self.put(GadgetKind::Flame, g.by, place);
                    }
                }
            }
            GadgetKind::Flame => {
                if g.age % tuning::FLAME_EVERY == 1 {
                    self.wound(tuning::FLAME_DAMAGE, g.by, |m| near(m.body.centre(), at, tuning::FLAME_REACH));
                }
                return g.age < tuning::FLAME;
            }
            GadgetKind::Dynamite => {
                if g.age == g.flight.max(1) {
                    self.noise(Noise::Fuse);
                }
                if g.age < g.flight + tuning::FUSE {
                    return true;
                }
                self.clear_screen(g.by);
                self.show(SightKind::Blast, at);
                self.noise(Noise::Large);
            }
            GadgetKind::Decoy => {
                if g.age < tuning::DECOY {
                    return true;
                }
                self.show(SightKind::Puff, at);
            }
            GadgetKind::Mine => {
                let steps_on = |m: &crate::Monster| m.can_be_hit() && near(m.body.centre(), at, tuning::MINE_TOUCH);
                if !self.monsters.iter().any(steps_on) {
                    return true;
                }
                self.blast(at, tuning::MINE_REACH, tuning::MINE_DAMAGE, g.by);
            }
            GadgetKind::Seeker => return self.seek(g),
        }
        false
    }

    /// Towards the nearest node that is still off, whichever that is by now.
    fn seek(&mut self, g: &mut Gadget) -> bool {
        let off = self.nodes.iter().enumerate().filter(|(_, n)| !n.active());
        let offsets = off.map(|(i, n)| (n.x + 8 - g.x, n.y + 28 - g.y, i));
        let Some((dx, dy, i)) = offsets.min_by_key(|&(dx, dy, _)| dx * dx + dy * dy) else {
            self.show(SightKind::Spark, (g.x, g.y));
            return false;
        };
        g.dir = crate::monster::heading(dx, dy).unwrap_or(g.dir);
        let step = |d: i32| d.clamp(-tuning::SEEKER_SPEED, tuning::SEEKER_SPEED);
        let far = dx.abs().max(dy.abs()).max(1);
        if far > tuning::SEEKER_SPEED {
            // In a straight line; the last pixel of rounding does not matter as it looks again each time.
            let part = |d: i32| if d == 0 { 0 } else { step(d * tuning::SEEKER_SPEED / far + d.signum() * i32::from(d.abs() * tuning::SEEKER_SPEED < far)) };
            (g.x, g.y) = (g.x + part(dx), g.y + part(dy));
            return true;
        }
        self.nodes[i].health = 1;
        self.hit_node(i, Some(g.by));
        false
    }

    /// The best that player `i`'s weapon can ever do, eight ways at once, however good it is now;
    /// over everything if it comes from above.
    fn burst(&mut self, i: usize, from: &Actor, over: bool) {
        let best = self.kits.get(i).and_then(|k| k.weapon.last()).copied().unwrap_or(weapon::PLAIN);
        for dir in Dir8::ALL {
            let from = Actor { facing: dir, ..from.clone() };
            let shots = weapon::fire(&best, &from, i, &self.map, &mut self.seed);
            self.bullets.extend(shots.into_iter().map(|b| Bullet { over, dropped: over, pierces: b.pierces || over, ..b }));
        }
    }

    /// Eight stars fly off, through everyone in their way.
    fn stars(&mut self, g: &Gadget) {
        for dir in Dir8::ALL {
            let (dx, dy) = dir.step();
            self.bullets.push(Bullet {
                x: g.x,
                y: g.y,
                rest: (0, 0),
                speed: (dx * tuning::STAR_SPEED * FINE, dy * tuning::STAR_SPEED * FINE),
                dir,
                height: g.height,
                life: tuning::STAR_LIFE,
                age: 0,
                by: Some(g.by),
                damage: tuning::STAR_DAMAGE,
                look: Look::new(Pictures::Small, 28, 3),
                pierces: true,
                through: Vec::new(),
                inside: false,
                lob: None,
                over: false,
                dropped: true,
            });
        }
    }

    /// Hurts monsters around a place.
    fn blast(&mut self, at: (i32, i32), reach: i32, damage: u8, by: usize) {
        self.show(SightKind::Blast, at);
        self.noise(Noise::Large);
        self.wound(damage, by, |m| near(m.body.centre(), at, reach));
    }

    /// Everything on the screen except the last boss.
    fn clear_screen(&mut self, by: usize) {
        let (vx, vy) = self.view();
        self.flash = tuning::FLASH_TICKS;
        self.wound(tuning::DYNAMITE_DAMAGE, by, |m| {
            let (x, y) = m.body.centre();
            m.kind != BARON && (vx..vx + SEEN.0).contains(&x) && (vy..vy + SEEN.1).contains(&y)
        });
    }

    fn wound(&mut self, damage: u8, by: usize, who: impl Fn(&crate::Monster) -> bool) {
        for m in self.monsters.iter_mut().filter(|m| m.health > 0 && m.can_be_hit() && who(m)) {
            m.struck(by, damage);
        }
    }

    /// Where monsters think that people are.
    pub(crate) fn lures(&self) -> Vec<Actor> {
        let decoys = self.gadgets.iter().filter(|g| g.kind == GadgetKind::Decoy);
        decoys.map(|g| Actor { height: g.height, ..Actor::new(&self.map, (g.x - 16, g.y - 23)) }).collect()
    }

    /// For the computer: whether to use its ability without being told.
    pub(crate) fn in_trouble(&self, i: usize) -> bool {
        let me = &self.players[i];
        if me.special == 0 || me.rested > 0 || me.held[0] || me.control != Control::Partner {
            return false;
        }
        // The wiser, the sooner.
        let weak = |p: &crate::Player| u32::from(p.health) * 20 < u32::from(p.most) * (3 + u32::from(self.wisdom(i)) / 2);
        match self.ability(i) {
            None | Some(Ability::Map | Ability::DestroyNodes) => false,
            Some(Ability::FirstAid) => self.players.iter().any(|p| p.standing() && weak(p)),
            Some(_) => {
                let at = me.body.centre();
                let close = self.monsters.iter().filter(|m| m.awake && m.can_be_hit() && near(m.body.centre(), at, tuning::TROUBLE));
                weak(me) && close.count() >= 2 && !self.frozen() && !self.shielded()
            }
        }
    }

    pub(crate) fn pick_up(&mut self, i: usize, effect: Effect) {
        if let Effect::Special(ability) = effect {
            // A molotov is thrown all the same; bombs and dynamite go off at once.
            self.invoke(ability, i, ability == Ability::Molotov);
        }
    }
}

fn near((ax, ay): (i32, i32), (bx, by): (i32, i32), reach: i32) -> bool {
    (ax - bx).pow(2) + (ay - by).pow(2) <= reach * reach
}
