//! The parts of a level that change while it is played.

use crate::tuning::ARRIVE;
use crate::Map;
use ce_data::contents::{Broken, Change, Contents, Exit, When};
use ce_data::level::Level;
use ce_data::FIRST_PICKUP;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Pickup tiles that are silver or gold keys, plain and half hidden.
const KEYS: [usize; 4] = [6, 8, 26, 28];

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
    /// By thing: the shooting it can still take.
    strength: Vec<u16>,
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
            strength: vec![0; contents.things.len()],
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
        self.done.fill(false);
        self.visits.fill(0);
        self.arrive(self.first_entrance);
        let mut map = Map::clone(&self.laid);
        for change in self.contents.changes.iter().filter(|c| c.stamp >= 0) {
            self.draw(&mut map, change, false);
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

    /// The thing, if any, that a shot into this pixel strikes.
    pub fn thing_at(&self, map: &Map, px: i32, py: i32) -> Option<usize> {
        if map.at(px, py)?.kind != 3 {
            return None;
        }
        let (x, y) = (px.div_euclid(16), py.div_euclid(16));
        (0..self.contents.things.len()).find(|&i| {
            let thing = &self.contents.things[i];
            let (dx, dy) = (x - i32::from(thing.x), y - i32::from(thing.y));
            self.can_break(i) && (0..3).contains(&dx) && (0..3).contains(&dy)
        })
    }

    /// One shot at a thing. Gives its event once it breaks.
    pub fn hit(&mut self, map: &mut Map, i: usize) -> Option<u16> {
        self.strength[i] = self.strength[i].saturating_sub(1);
        (self.strength[i] == 0).then(|| self.shatter(map, i))
    }

    fn shatter(&mut self, map: &mut Map, i: usize) -> u16 {
        self.strength[i] = 0;
        let thing = self.contents.things[i];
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

    /// Makes an event happen, once, with everything that follows from it.
    /// True if any scenery may have changed.
    pub fn raise(&mut self, map: &mut Map, event: u16) -> bool {
        let mut todo = vec![event];
        let mut any = false;
        while let Some(event) = todo.pop() {
            if event == 0 || !self.fired.insert(event) {
                continue;
            }
            any = true;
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
        any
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

    /// Someone is on this cell: takes a key there, and gives the event that this sets off.
    pub fn tread(&self, map: &mut Map, x: i32, y: i32) -> Option<u16> {
        let tile = usize::from(map.cell(x, y)? & 0x1FF);
        if tile.checked_sub(FIRST_PICKUP).is_some_and(|n| KEYS.contains(&n)) {
            if let Some(under) = self.bare.cell(x, y) {
                map.set(x, y, under);
            }
        }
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
        if map.cell(x, y).map(|c| c >> 11 & 7) != Some(5) {
            return None;
        }
        let changes = self.contents.changes.iter().zip(&self.done);
        changes.filter(|&(_, &done)| done).find_map(|(c, _)| match c.when {
            When::Nodes { exit, .. } => {
                let (dx, dy) = (x - i32::from(c.x), y - i32::from(c.y));
                let inside = (0..3).contains(&dx) && (0..3).contains(&dy);
                // Two exits' blocks may overlap; each owns only the cells it changed.
                let stamp = self.contents.stamps.get(usize::from(c.stamp.unsigned_abs()))?;
                (inside && stamp[(dy * 3 + dx) as usize].is_some())
                    .then(|| self.contents.exits.get(usize::from(exit)).copied())?
            }
            _ => None,
        })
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

    #[cfg(test)]
    pub fn fired_count(&self) -> usize {
        self.fired.len()
    }

    pub fn words(&self) -> impl Iterator<Item = i64> + '_ {
        let fired = self.fired.iter().map(|&e| e.into());
        let strength = self.strength.iter().map(|&s| s.into());
        fired.chain(strength).chain(self.done.iter().map(|&d| d.into())).chain(self.visits.iter().map(|&v| v.into()))
    }
}
