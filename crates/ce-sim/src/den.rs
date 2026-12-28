//! Things that send monsters out, one after another.

use crate::monster::Monster;
use crate::trail::Trail;
use crate::tuning::{DEN_GAP, DEN_NEAR, GRACE, MOST_SENT, VIEW};
use crate::{Actor, Control, Map, Node, SightKind, World};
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
            DenState { thing: i, left: den.count, phase: Phase::Shut, wait: den.first, covers }
        })
        .collect()
    }

    /// Draws a stamp, or puts back what was there unless it has changed since.
    fn paint(&mut self, map: &mut Map, contents: &Contents, look: Option<Broken>) {
        let thing = &contents.things[self.thing];
        for (n, cover) in self.covers.iter_mut().enumerate() {
            let (x, y) = (i32::from(thing.x) + n as i32 % 3, i32::from(thing.y) + n as i32 / 3);
            let Some(now) = map.cell(x, y) else {
                continue;
            };
            match look {
                Some(Broken::Stamp(stamp)) => {
                    if let Some(drawn) = contents.stamps.get(usize::from(stamp)).and_then(|s| s[n]) {
                        *cover = Some(Cover { under: cover.filter(|c| c.drawn == now).map_or(now, |c| c.under), drawn });
                        map.set(x, y, drawn);
                    }
                }
                Some(Broken::Bare) => {
                    if let Some(c) = cover.take().filter(|c| c.drawn == now) {
                        map.set(x, y, c.under);
                    }
                }
                Some(Broken::AsItWas) | None => {}
            }
        }
    }

    pub fn words(&self) -> impl Iterator<Item = i64> + '_ {
        let covers = self.covers.iter().map(|c| c.map_or(-1, |c| i64::from(c.under) << 16 | i64::from(c.drawn)));
        [self.left.map_or(-1, i64::from), self.phase as i64, self.wait.into()].into_iter().chain(covers)
    }
}

impl World {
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
            let near = (vx - DEN_NEAR..vx + VIEW.0).contains(&x) && (vy - DEN_NEAR..vy + VIEW.1).contains(&y);
            if !self.scenery.is_awake(state.thing) {
                // Shot to pieces while it stood open.
                if state.phase != Phase::Shut {
                    self.dens[i].phase = Phase::Shut;
                    self.dens[i].paint(&mut self.map, &contents, Some(Broken::Bare));
                    self.changed_at((x, y));
                }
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
                    self.dens[i].paint(&mut self.map, &contents, den.open);
                    self.changed_at((x, y));
                    self.show(SightKind::Puff, (x + 24, y + 24));
                }
                Phase::Opening => {
                    self.send(i, &den);
                    self.dens[i].left = self.dens[i].left.map(|n| n.saturating_sub(1));
                    self.dens[i].phase = Phase::Closing;
                    self.dens[i].wait = DEN_GAP;
                }
                Phase::Closing => {
                    self.dens[i].phase = Phase::Shut;
                    self.dens[i].wait = den.pause;
                    self.dens[i].paint(&mut self.map, &contents, den.shut);
                    if self.dens[i].left == Some(0) {
                        self.retire(i, &contents, &den);
                    }
                    self.changed_at((x, y));
                }
            }
        }
    }

    fn retire(&mut self, i: usize, contents: &Contents, den: &Den) {
        self.scenery.retire(self.dens[i].thing);
        self.dens[i].paint(&mut self.map, contents, den.spent);
        self.raise(den.spent_event);
    }

    /// Those that matter for getting on always come. The rest wait while there is a crowd,
    /// and one without end until the last one it sent is dead.
    fn too_many(&self, i: usize, den: &Den) -> bool {
        if den.sends.event != 0 || den.sends.kind == NODE {
            return false;
        }
        let (vx, vy) = self.view();
        let near = |m: &&Monster| (m.body.x - vx - 160).abs() < 400 && (m.body.y - vy - 116).abs() < 400;
        let sent = self.monsters.iter().filter(|m| m.den.is_some()).filter(near).count();
        // Those on their way out count as well.
        let sent = sent + self.dens.iter().filter(|d| d.phase == Phase::Opening).count();
        sent >= MOST_SENT || den.count.is_none() && self.monsters.iter().any(|m| m.den == Some(i))
    }

    fn send(&mut self, i: usize, den: &Den) {
        if den.sends.kind == NODE {
            self.nodes.push(Node::new(&den.sends));
            return;
        }
        let mut monster = Monster::placed(&self.map, &den.sends, self.next_id);
        self.next_id += 1;
        if monster.moves() {
            monster.body = self.way_out(&monster.body);
        }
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
        let places = around.map(|(x, y)| Actor { facing: at.facing, ..Actor::on_cell(&self.map, x, y) });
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
                self.dens[i].paint(&mut self.map, &contents, den.open);
                self.changed();
                self.send(i, &den);
                self.dens[i].left = self.dens[i].left.map(|n| n - 1);
                self.dens[i].paint(&mut self.map, &contents, den.shut);
                if self.dens[i].left == Some(0) {
                    self.retire(i, &contents, &den);
                }
                self.changed();
            }
        }
    }
}
