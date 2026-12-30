//! Things that send monsters out, one after another.

use crate::baron::BARON;
use crate::monster::Monster;
use crate::trail::Trail;
use crate::tuning::{DEN_GAP, DEN_NEAR, GRACE, MORE, MOST_SENT, MOST_SENT_AT_THREE, SEEN};
use crate::{Actor, Control, Map, Node, Noise, SightKind, World};
use ce_data::contents::{Broken, Contents, Den, NODE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Shut,
    /// Open; something is about to come out.
    Opening,
    /// It has come out.
    Closing,
}

/// What a den has drawn over one cell of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cover {
    under: u16,
    drawn: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DenState {
    /// Its place in the level's list of things.
    pub thing: usize,
    /// How many are still to come; `None` for no end.
    left: Option<u8>,
    phase: Phase,
    /// Ticks until it does the next thing.
    wait: u16,
    covers: [Option<Cover>; 9],
    /// Finished, and cleared away.
    done: bool,
}

impl DenState {
    pub fn all(contents: &Contents, laid: &Map) -> Vec<DenState> {
        let dens = contents.things.iter().enumerate().filter_map(|(i, t)| Some((i, t, t.den?)));
        dens.map(|(i, t, den)| {
            let mut covers = [None; 9];
            if let Some(stamp) = t.idle.and_then(|n| contents.stamps.get(usize::from(n))) {
                for (n, cover) in covers.iter_mut().enumerate() {
                    let (x, y) = (i32::from(t.x) + n as i32 % 3, i32::from(t.y) + n as i32 / 3);
                    *cover = stamp[n].and_then(|drawn| Some(Cover { under: laid.cell(x, y)?, drawn }));
                }
            }
            DenState { thing: i, left: den.count, phase: Phase::Shut, wait: den.first, covers, done: false }
        })
        .collect()
    }

    /// For a hard game; but only of those that are nothing but in the way.
    pub fn send_more(&mut self, contents: &Contents) {
        let common = contents.things[self.thing].den.is_some_and(|d| d.sends.event == 0 && ![NODE, BARON].contains(&d.sends.kind));
        if let Some(left) = self.left.as_mut().filter(|_| common) {
            *left = (usize::from(*left) * MORE.0).div_ceil(MORE.1).min(u8::MAX.into()) as u8;
        }
    }

    #[cfg(test)]
    pub fn left(&self) -> Option<u8> {
        self.left
    }

    pub fn words(&self) -> impl Iterator<Item = i64> + '_ {
        let covers = self.covers.iter().map(|c| c.map_or(-1, |c| i64::from(c.under) << 16 | i64::from(c.drawn)));
        [self.left.map_or(-1, i64::from), self.phase as i64, self.wait.into(), self.done.into()].into_iter().chain(covers)
    }
}

impl World {
    /// Draws a den's stamp, or puts back what was there unless it has changed since.
    fn paint(&mut self, i: usize, look: Option<Broken>) {
        let contents = self.scenery.contents.clone();
        let thing = &contents.things[self.dens[i].thing];
        for n in 0..9 {
            let (x, y) = (i32::from(thing.x) + n % 3, i32::from(thing.y) + n / 3);
            let n = n as usize;
            let Some(now) = self.map.cell(x, y) else {
                continue;
            };
            match look {
                Some(Broken::Stamp(stamp)) => {
                    if let Some(drawn) = contents.stamps.get(usize::from(stamp)).and_then(|s| s[n]) {
                        let under = self.under(x, y, now);
                        self.dens[i].covers[n] = Some(Cover { under, drawn });
                        self.map.set(x, y, drawn);
                    }
                }
                Some(Broken::Bare) => {
                    if let Some(c) = self.dens[i].covers[n].take().filter(|c| c.drawn == now) {
                        self.map.set(x, y, c.under);
                    }
                }
                Some(Broken::AsItWas) | None => {}
            }
        }
    }

    /// What is beneath whatever dens have drawn at a cell. Some dens share a place.
    fn under(&self, x: i32, y: i32, now: u16) -> u16 {
        let shown = self.dens.iter().filter_map(|d| {
            let thing = &self.scenery.contents.things[d.thing];
            let (dx, dy) = (x - i32::from(thing.x), y - i32::from(thing.y));
            let inside = (0..3).contains(&dx) && (0..3).contains(&dy);
            d.covers[if inside { (dy * 3 + dx) as usize } else { return None }]
        });
        shown.filter(|c| c.drawn == now).map(|c| c.under).next().unwrap_or(now)
    }

    /// A den that was broken takes everything it had drawn with it, whatever it was doing.
    fn clear_broken(&mut self, i: usize) {
        if self.dens[i].done || !self.scenery.is_finished(self.dens[i].thing) {
            return;
        }
        self.dens[i].done = true;
        let contents = self.scenery.contents.clone();
        let thing = &contents.things[self.dens[i].thing];
        if thing.broken != Broken::AsItWas || self.dens[i].phase != Phase::Shut {
            self.paint(i, Some(Broken::Bare));
            self.changed_at((i32::from(thing.x) * 16, i32::from(thing.y) * 16));
        }
        self.dens[i].phase = Phase::Shut;
    }

    /// Lets every den near the screen do its next thing.
    pub(crate) fn tend_dens(&mut self) {
        let contents = self.scenery.contents.clone();
        let (vx, vy) = self.view();
        for i in 0..self.dens.len() {
            let state = &self.dens[i];
            let thing = &contents.things[state.thing];
            let Some(den) = thing.den else {
                continue;
            };
            let (x, y) = (i32::from(thing.x) * 16, i32::from(thing.y) * 16);
            let near = (vx - DEN_NEAR..vx + SEEN.0).contains(&x) && (vy - DEN_NEAR..vy + SEEN.1).contains(&y);
            if !self.scenery.is_awake(state.thing) {
                self.clear_broken(i);
                continue;
            }
            if !near {
                continue;
            }
            if state.wait > 0 {
                self.dens[i].wait -= 1;
                continue;
            }
            match state.phase {
                Phase::Shut => {
                    let person = |p: &Actor| {
                        let (px, py) = p.centre();
                        (x..x + 48).contains(&px) && (y..y + 48).contains(&py)
                    };
                    let people = self.players.iter().filter(|p| p.standing() && p.control == Control::Human);
                    if people.map(|p| &p.body).any(person) || self.too_many(i, &den) {
                        continue;
                    }
                    self.dens[i].phase = Phase::Opening;
                    self.dens[i].wait = DEN_GAP;
                    self.paint(i, den.open);
                    self.changed_at((x, y));
                    self.show(SightKind::Puff, (x + 24, y + 24));
                    self.scenery_noise(0, den.sound);
                }
                Phase::Opening => {
                    self.send(i, &den);
                    self.noise(Noise::Spawn);
                    self.dens[i].left = self.dens[i].left.map(|n| n.saturating_sub(1));
                    self.dens[i].phase = Phase::Closing;
                    self.dens[i].wait = DEN_GAP;
                }
                Phase::Closing => {
                    self.dens[i].phase = Phase::Shut;
                    self.dens[i].wait = den.pause;
                    self.paint(i, den.shut);
                    self.scenery_noise(0, den.sound);
                    if self.dens[i].left == Some(0) {
                        self.retire(i, &den);
                    }
                    self.changed_at((x, y));
                }
            }
        }
    }

    fn retire(&mut self, i: usize, den: &Den) {
        self.dens[i].done = true;
        self.scenery.retire(self.dens[i].thing);
        self.paint(i, den.spent);
        self.raise(den.spent_event);
    }

    /// Those that matter for getting on always come. The rest wait while there is a crowd,
    /// and one without end until the last one it sent is dead, or of two in a hard game one.
    fn too_many(&self, i: usize, den: &Den) -> bool {
        if den.sends.event != 0 || den.sends.kind == NODE {
            return false;
        }
        let (vx, vy) = self.view();
        let near = |m: &&Monster| (m.body.x - vx - SEEN.0 / 2).abs() < 480 && (m.body.y - vy - SEEN.1 / 2).abs() < 400;
        let sent = self.monsters.iter().filter(|m| m.den.is_some()).filter(near).count();
        // Those on their way out count as well.
        let sent = sent + self.dens.iter().filter(|d| d.phase == Phase::Opening).count();
        let most = if self.players.len() > 2 { MOST_SENT_AT_THREE } else { MOST_SENT };
        let hard = self.difficulty().hard();
        let most = if hard { most * MORE.0 / MORE.1 } else { most };
        let own = self.monsters.iter().filter(|m| m.den == Some(i)).count();
        sent >= most || den.count.is_none() && own > usize::from(hard)
    }

    fn send(&mut self, i: usize, den: &Den) {
        if den.sends.kind == NODE {
            self.nodes.push(Node::new(&self.map, &den.sends));
            return;
        }
        let mut monster = Monster::placed(&self.map, &den.sends, self.next_id);
        self.next_id += 1;
        if monster.moves() {
            monster.body = self.way_out(&monster.body);
        }
        self.crown(&mut monster);
        monster.den = Some(i);
        monster.send_out(GRACE);
        self.monsters.push(monster);
    }

    /// The nearest place with room, if there is one from which somebody can be reached.
    fn way_out(&self, at: &Actor) -> Actor {
        let people = self.players.iter().filter(|p| p.standing()).map(|p| &p.body);
        let trail = Trail::new(&self.map, &self.nodes, people);
        let (cx, cy, _) = at.cell();
        let around = (-4..=4).flat_map(|dy| (-4..=4).map(move |dx| (cx + dx, cy + dy)));
        let places = around.map(|(x, y)| at.on_cell(&self.map, x, y));
        let far = |a: &Actor| (a.x - at.x).pow(2) + (a.y - at.y).pow(2);
        std::iter::once(at.clone())
            .chain(places)
            .filter(|a| self.map.fits(a).is_some() && !self.nodes.iter().any(|n| n.blocks((a.x, a.y))))
            .min_by_key(|a| (trail.from(&self.map, a.cell()).is_none(), far(a), a.y, a.x))
            .unwrap_or_else(|| at.clone())
    }

    /// For tests: everything that awake dens still have to send, at once.
    #[cfg(test)]
    pub(crate) fn empty_dens(&mut self) {
        let contents = self.scenery.contents.clone();
        for i in 0..self.dens.len() {
            let Some(den) = contents.things[self.dens[i].thing].den else {
                continue;
            };
            while self.scenery.is_awake(self.dens[i].thing) && self.dens[i].left.is_some_and(|n| n > 0) {
                self.paint(i, den.open);
                self.changed();
                self.send(i, &den);
                self.dens[i].left = self.dens[i].left.map(|n| n - 1);
                self.paint(i, den.shut);
                if self.dens[i].left == Some(0) {
                    self.retire(i, &den);
                }
                self.changed();
            }
        }
    }
}
