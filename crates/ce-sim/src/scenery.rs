//! The parts of a level that change while it is played.

use crate::tuning::ARRIVE;
use crate::Map;
use ce_data::contents::{Broken, Change, Contents, Exit, When};
use ce_data::level::Level;
use ce_data::pickups::{Effect, PickupKind};
use ce_data::FIRST_PICKUP;
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) struct Scenery {
    pub letter: char,
    /// Never changes, so copies of the world share it.
    pub contents: Arc<Contents>,
    /// The map with pickups laid out but nothing drawn over it.
    laid: Arc<Map>,
    /// The bare map.
    bare: Arc<Map>,
    /// Events that have happened.
    fired: BTreeSet<u16>,
    /// By change: whether it has been made.
    done: Vec<bool>,
    /// By change: the shooting that a barrier can still take.
    wear: Vec<u16>,
    /// By thing: the shooting it can still take.
    strength: Vec<u16>,
    /// Nodes that broken things have started, for the world to see to.
    pub nodes_due: u8,
    /// Things that have just broken, for the world to be heard.
    pub broke: Vec<usize>,
    /// How often each entrance has been used.
    pub visits: Vec<u8>,
    pub first_entrance: usize,
}

impl Scenery {
    /// Also gives the map as it is at the start.
    pub fn new(level: &Level, letter: char, contents: Contents, entrance: usize) -> (Scenery, Map) {
        let bare = Map::from_level(level);
        let mut laid = bare.clone();
        for p in &contents.pickups {
            let (x, y) = (p.x.into(), p.y.into());
            if let Some(under) = bare.cell(x, y) {
                laid.set(x, y, under & 0x4600 | p.cell & !0x4600);
            }
        }
        let mut scenery = Scenery {
            letter,
            done: vec![false; contents.changes.len()],
            wear: vec![0; contents.changes.len()],
            strength: vec![0; contents.things.len()],
            nodes_due: 0,
            broke: Vec::new(),
            visits: vec![0; contents.starts.len()],
            contents: Arc::new(contents),
            laid: Arc::new(laid),
            bare: Arc::new(bare),
            fired: BTreeSet::new(),
            first_entrance: entrance,
        };
        let map = scenery.reset();
        (scenery, map)
    }

    /// Back to how the level begins; returns that map.
    pub fn reset(&mut self) -> Map {
        self.fired.clear();
        self.nodes_due = 0;
        self.broke.clear();
        self.done.fill(false);
        self.visits.fill(0);
        self.arrive(self.first_entrance);
        let mut map = Map::clone(&self.laid);
        for change in self.contents.changes.iter().filter(|c| c.stamp >= 0) {
            self.draw(&mut map, change, false);
        }
        for (left, change) in self.wear.iter_mut().zip(&self.contents.changes) {
            *left = if let When::Shots(n) = change.when { n } else { 0 };
        }
        for (left, thing) in self.strength.iter_mut().zip(&self.contents.things) {
            // One without strength cannot be shot at all, only broken by an event.
            *left = thing.strength.max(1);
        }
        for thing in &self.contents.things {
            let look = if thing.wakes_on == 0 { thing.awake.or(thing.idle) } else { thing.idle };
            if let Some(stamp) = look {
                self.stamp(&mut map, thing.x, thing.y, stamp, false);
            }
        }
        map
    }

    /// Sprite position of the first character arriving here.
    pub fn start(&self, entrance: usize) -> (i32, i32) {
        let starts = &self.contents.starts;
        let (x, y) = starts.get(entrance).or(starts.first()).copied().unwrap_or_default();
        (i32::from(x) + ARRIVE.0, i32::from(y) + ARRIVE.1)
    }

    pub fn arrive(&mut self, entrance: usize) {
        if let Some(count) = self.visits.get_mut(entrance) {
            *count = count.saturating_add(1);
        }
    }

    /// Draws a stamp, or with `restore` the map as it was under it.
    fn stamp(&self, map: &mut Map, x: u16, y: u16, stamp: u8, restore: bool) {
        let Some(stamp) = self.contents.stamps.get(usize::from(stamp)) else {
            return;
        };
        for (i, cell) in (0..).zip(stamp) {
            let (x, y) = (i32::from(x) + i % 3, i32::from(y) + i / 3);
            let new = if restore { cell.and(self.laid.cell(x, y)) } else { *cell };
            if let Some(new) = new {
                map.set(x, y, new);
            }
        }
    }

    fn draw(&self, map: &mut Map, change: &Change, restore: bool) {
        self.stamp(map, change.x, change.y, change.stamp.unsigned_abs(), restore);
    }

    /// Whether shots count against this thing: it is whole and awake.
    pub fn can_break(&self, i: usize) -> bool {
        let thing = &self.contents.things[i];
        self.strength[i] > 0 && thing.strength > 0 && (thing.wakes_on == 0 || self.fired.contains(&thing.wakes_on))
    }

    /// What a shot that is stopped at this pixel strikes, if it can be broken.
    pub fn target(&self, map: &Map, px: i32, py: i32, height: u8) -> Option<Target> {
        let cell = map.at(px, py).filter(|c| c.height == height)?;
        let (x, y) = (px.div_euclid(16), py.div_euclid(16));
        let covers = |left: u16, top: u16| in_block(left, top, x, y).is_some();
        match cell.kind {
            3 => {
                let mut things = self.contents.things.iter().enumerate();
                things.find(|&(i, t)| self.can_break(i) && covers(t.x, t.y)).map(|(i, _)| Target::Thing(i))
            }
            5 => {
                let mut changes = self.contents.changes.iter().enumerate();
                changes.find(|&(i, c)| self.wear[i] > 0 && covers(c.x, c.y)).map(|(i, _)| Target::Barrier(i))
            }
            _ => None,
        }
    }

    /// One shot at something. Gives its event once it breaks; that may be 0.
    pub fn hit(&mut self, map: &mut Map, target: Target) -> Option<u16> {
        match target {
            Target::Thing(i) if self.can_break(i) => {
                self.strength[i] -= 1;
                (self.strength[i] == 0).then(|| self.shatter(map, i))
            }
            Target::Barrier(i) if self.wear[i] > 0 => {
                self.wear[i] -= 1;
                (self.wear[i] == 0).then(|| {
                    self.make(map, i);
                    0
                })
            }
            _ => None,
        }
    }

    /// Breaks a thing; gives its event.
    fn shatter(&mut self, map: &mut Map, i: usize) -> u16 {
        self.strength[i] = 0;
        let thing = self.contents.things[i];
        self.broke.push(i);
        self.nodes_due += u8::from(thing.starts_node);
        match thing.broken {
            Broken::AsItWas => {}
            Broken::Stamp(n) => self.stamp(map, thing.x, thing.y, n, false),
            Broken::Bare => {
                for n in thing.idle.into_iter().chain(thing.awake) {
                    self.stamp(map, thing.x, thing.y, n, true);
                }
            }
        }
        thing.event
    }

    fn make(&mut self, map: &mut Map, index: usize) {
        let change = self.contents.changes[index];
        self.done[index] = true;
        self.draw(map, &change, change.stamp >= 0);
    }

    /// Whether this thing is whole, and awake.
    pub fn is_awake(&self, i: usize) -> bool {
        let wakes_on = self.contents.things[i].wakes_on;
        self.strength[i] > 0 && (wakes_on == 0 || self.fired.contains(&wakes_on))
    }

    /// Shot to pieces, or done with.
    pub fn is_finished(&self, i: usize) -> bool {
        self.strength[i] == 0
    }

    /// A den that has sent out its last can no longer be shot either.
    pub fn retire(&mut self, i: usize) {
        self.strength[i] = 0;
    }

    /// The map with pickups, before anything is drawn over it.
    pub fn laid(&self) -> &Map {
        &self.laid
    }

    /// Whether raising this would do nothing; 0 stands for no event.
    pub fn has_happened(&self, event: u16) -> bool {
        event == 0 || self.fired.contains(&event)
    }

    /// Makes an event happen, once, with everything that follows from it; gives all of them.
    pub fn raise(&mut self, map: &mut Map, event: u16) -> Vec<u16> {
        let (mut todo, mut all) = (vec![event], Vec::new());
        while let Some(event) = todo.pop() {
            if event == 0 || !self.fired.insert(event) {
                continue;
            }
            all.push(event);
            for i in self.not_done(|when| when == When::Event(event)) {
                self.make(map, i);
            }
            for i in 0..self.contents.things.len() {
                let thing = self.contents.things[i];
                if self.strength[i] == 0 {
                    continue;
                }
                if thing.breaks_on == event {
                    todo.push(self.shatter(map, i));
                } else if thing.wakes_on == event {
                    if let Some(stamp) = thing.awake {
                        self.stamp(map, thing.x, thing.y, stamp, false);
                    }
                }
            }
        }
        all
    }

    /// Opens every exit that needs no more than this many nodes.
    pub fn open_exits(&mut self, map: &mut Map, active: u8) -> bool {
        let made = self.not_done(|when| matches!(when, When::Nodes { needed, .. } if needed <= active));
        for &i in &made {
            self.make(map, i);
        }
        !made.is_empty()
    }

    fn not_done(&self, wanted: impl Fn(When) -> bool) -> Vec<usize> {
        let changes = self.contents.changes.iter().enumerate();
        changes.filter(|&(i, c)| !self.done[i] && wanted(c.when)).map(|(i, _)| i).collect()
    }

    /// What lies on this cell to be picked up.
    pub fn pickup(&self, map: &Map, x: i32, y: i32) -> Option<PickupKind> {
        let tile = usize::from(map.cell(x, y)? & 0x1FF);
        let kind = *self.contents.kinds.get(tile.checked_sub(FIRST_PICKUP)?)?;
        (kind.effect != Effect::None).then_some(kind)
    }

    pub fn take(&self, map: &mut Map, x: i32, y: i32) {
        if let Some(under) = self.bare.cell(x, y) {
            map.set(x, y, under);
        }
    }

    /// The event, if any, that stepping on this cell sets off.
    pub fn tread(&self, x: i32, y: i32) -> Option<u16> {
        // Only the first trigger on a cell counts, as in the original.
        let trigger = self.contents.triggers.iter().find(|t| (i32::from(t.x), i32::from(t.y)) == (x, y))?;
        let used = |entrance: u16| self.visits.get(usize::from(entrance)).copied().unwrap_or(0);
        let ready = match trigger.condition {
            n @ 1..=8 => used(n - 1) > 0,
            n @ 9..=16 => u16::from(used(1)) == n - 9,
            _ => true,
        };
        (ready && !self.fired.contains(&trigger.event)).then_some(trigger.event)
    }

    /// Where an open doorway on this cell leads.
    pub fn exit_at(&self, map: &Map, x: i32, y: i32) -> Option<Exit> {
        let doorway = |x, y| map.cell(x, y).is_some_and(|c| c >> 11 & 7 == 5);
        if !doorway(x, y) {
            return None;
        }
        // As in the original: doorways are two cells wide and deep at most, and the exit is
        // the one placed at their top left.
        let left = if doorway(x - 1, y) { x - 1 } else { x };
        let top = if doorway(left, y - 1) { y - 1 } else { y };
        let open = || {
            let changes = self.contents.changes.iter().zip(&self.done).filter(|&(_, &done)| done);
            changes.filter_map(|(c, _)| match c.when {
                When::Nodes { exit, .. } => Some((c, *self.contents.exits.get(usize::from(exit))?)),
                _ => None,
            })
        };
        let placed = open().find(|(c, _)| (i32::from(c.x), i32::from(c.y)) == (left, top));
        // Failing that, any whose block takes in the doorway.
        placed.or_else(|| open().find(|(c, _)| in_block(c.x, c.y, x, y).is_some())).map(|(_, exit)| exit)
    }

    /// Nodes still to activate before the next way out opens; 0 when none is left to open.
    pub fn nodes_left(&self, active: u8) -> u8 {
        let shut = self.contents.changes.iter().zip(&self.done).filter(|&(_, &done)| !done);
        shut.filter_map(|(c, _)| match c.when {
            When::Nodes { needed, exit } => {
                let out = self.contents.exits.get(usize::from(exit))?.level != self.letter;
                out.then(|| needed.saturating_sub(active))
            }
            _ => None,
        })
        .min()
        .unwrap_or(0)
    }

    /// The map without its pickups.
    pub fn floor(&self, x: i32, y: i32) -> Option<u16> {
        self.bare.cell(x, y)
    }

    pub fn words(&self) -> impl Iterator<Item = i64> + '_ {
        let fired = self.fired.iter().map(|&e| e.into());
        let strength = self.strength.iter().map(|&s| s.into());
        let wear = self.wear.iter().map(|&s| s.into());
        fired.chain(strength).chain(wear).chain(self.done.iter().map(|&d| d.into())).chain(self.visits.iter().map(|&v| v.into()))
    }
}

/// Something breakable, by its place in the level's lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Thing(usize),
    Barrier(usize),
}

/// A cell's place, 0 to 8, in the 3x3 block at `left`, `top`.
fn in_block(left: u16, top: u16, x: i32, y: i32) -> Option<usize> {
    let (dx, dy) = (x - i32::from(left), y - i32::from(top));
    ((0..3).contains(&dx) && (0..3).contains(&dy)).then_some((dy * 3 + dx) as usize)
}
