use crate::tuning::BOX;
use crate::Actor;
use ce_data::level::{Cell, Level};
use std::collections::BTreeSet;

const TILE: i32 = 16;

/// The parts of a level that the rules need.
#[derive(Debug, Clone)]
pub struct Map {
    width: i32,
    height: i32,
    cells: Vec<u16>,
}

impl Map {
    pub fn from_level(level: &Level) -> Map {
        Map { width: level.width.into(), height: level.height.into(), cells: level.cells.clone() }
    }

    pub fn pixel_size(&self) -> (i32, i32) {
        (self.width * TILE, self.height * TILE)
    }

    /// The cell under a map pixel, or `None` off the map.
    pub fn at(&self, px: i32, py: i32) -> Option<Cell> {
        self.cell(px.div_euclid(TILE), py.div_euclid(TILE)).map(Cell::new)
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let inside = x >= 0 && y >= 0 && x < self.width && y < self.height;
        inside.then_some((y * self.width + x) as usize)
    }

    /// The raw word of a cell, by its column and row.
    pub fn cell(&self, x: i32, y: i32) -> Option<u16> {
        self.cells.get(self.index(x, y)?).copied()
    }

    pub(crate) fn set(&mut self, x: i32, y: i32, word: u16) {
        if let Some(cell) = self.index(x, y).and_then(|i| self.cells.get_mut(i)) {
            *cell = word;
        }
    }

    /// The height at which someone can stand here, or `None` if they are in something solid
    /// or across a step.
    pub(crate) fn fits(&self, actor: &Actor) -> Option<u8> {
        let ([left, middle, right], top) = (actor.columns(), actor.y + BOX.1);
        let bottom = top + BOX.3 - 1;
        let (mut floor, mut first, mut stairs, mut step) = (None, None, false, false);
        for (px, py) in [(left, top), (middle, top), (right, top), (left, bottom), (middle, bottom), (right, bottom)] {
            let cell = self.at(px, py).filter(|c| !matches!(c.kind, 1 | 3 | 5))?;
            stairs |= cell.kind == 2;
            if matches!(cell.kind, 0 | 6) {
                // On stairs it may touch both levels, and keeps the one it has.
                match floor {
                    Some(h) if h != cell.height => floor = Some(actor.height),
                    _ => floor = Some(cell.height),
                }
                step |= first.replace(cell.height).is_some_and(|h| h != cell.height);
            }
        }
        if step && !stairs {
            return None;
        }
        Some(floor.unwrap_or(actor.height))
    }

    /// Puts right someone whose surroundings have changed: moved to the nearest cell with room.
    pub(crate) fn settle(&self, actor: &mut Actor) {
        if let Some(height) = self.fits(actor) {
            actor.height = height;
            return;
        }
        self.settle_at(actor, |_| true);
    }

    /// Someone who arrives at the height of this pixel, as near to where they are as there is room.
    pub(crate) fn settle_level(&self, actor: &mut Actor, (px, py): (i32, i32)) {
        let height = self.at(px, py).map(|c| c.height);
        if self.fits(actor) == height {
            actor.height = height.unwrap_or(actor.height);
        } else if !self.settle_at(actor, |h| Some(h) == height) {
            self.settle(actor);
        }
    }

    /// Moves someone to the nearest cell with room at a height that will do, if there is one.
    fn settle_at(&self, actor: &mut Actor, will_do: impl Fn(u8) -> bool) -> bool {
        let nearest = (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .map(|(x, y)| actor.on_cell(self, x, y))
            .map(|at| (at.x, at.y))
            .filter(|&(x, y)| self.fits(&Actor { x, y, ..actor.clone() }).is_some_and(&will_do))
            .min_by_key(|&(x, y)| ((x - actor.x).pow(2) + (y - actor.y).pow(2), y, x));
        if let Some((x, y)) = nearest {
            (actor.x, actor.y) = (x, y);
            actor.height = self.fits(actor).unwrap_or(actor.height);
        }
        nearest.is_some()
    }

    /// Whether something at `height` may move onto this pixel; if so, the height it then has.
    /// From stairs, floor of any height can be stepped onto.
    pub fn enter(&self, px: i32, py: i32, height: u8, from_stairs: bool) -> Option<u8> {
        let cell = self.at(px, py)?;
        match cell.kind {
            1 | 3 | 5 => None,
            2 => Some(cell.height),
            0 | 6 => (from_stairs || cell.height == height).then_some(cell.height),
            _ => Some(height),
        }
    }

    pub(crate) fn is_stairs(&self, px: i32, py: i32) -> bool {
        self.at(px, py).is_some_and(|c| c.kind == 2)
    }

    /// From one cell to a neighbour, by column and row.
    pub(crate) fn step(&self, from: (i32, i32), to: (i32, i32), height: u8) -> Option<u8> {
        self.enter(to.0 * TILE, to.1 * TILE, height, self.is_stairs(from.0 * TILE, from.1 * TILE))
    }

    /// The same for someone who takes up that cell, or if `wide` that and the next.
    pub(crate) fn stride(&self, wide: bool, from: (i32, i32), to: (i32, i32), height: u8) -> Option<u8> {
        if !wide {
            return self.step(from, to, height);
        }
        let stairs = to.1 != from.1 && self.is_stairs((from.0 + 1) * TILE, from.1 * TILE);
        let new = match to.0 - from.0 {
            1 => 1..2,
            -1 => 0..1,
            _ => 0..2,
        };
        let (mut after, mut floor) = (height, None);
        for n in new {
            let (x, y) = ((to.0 + n) * TILE, to.1 * TILE);
            let h = self.enter(x, y, height, stairs)?;
            if self.is_stairs(x, y) { after = h } else { floor = Some(h) }
        }
        Some(floor.unwrap_or(after))
    }

    /// How many cells can be walked to from this one.
    pub fn reach(&self, x: i32, y: i32) -> usize {
        self.area(x, y).len()
    }

    /// The plain floor cell nearest the middle of the largest walkable area.
    pub fn open_start(&self) -> Option<(i32, i32)> {
        let mut seen = BTreeSet::new();
        let mut largest = BTreeSet::new();
        for y in 0..self.height {
            for x in 0..self.width {
                if self.is_floor(x, y) && !seen.contains(&(x, y)) {
                    let area = self.area(x, y);
                    seen.extend(area.iter().copied());
                    if area.len() > largest.len() {
                        largest = area;
                    }
                }
            }
        }
        let (mx, my) = (self.width / 2, self.height / 2);
        largest
            .into_iter()
            .filter(|&(x, y)| self.is_floor(x, y))
            .min_by_key(|&(x, y)| ((x - mx).pow(2) + (y - my).pow(2), y, x))
    }

    fn is_floor(&self, x: i32, y: i32) -> bool {
        self.at(x * TILE, y * TILE).is_some_and(|c| c.kind == 0)
    }

    /// Cells reachable by stepping between neighbours under the movement rule.
    pub(crate) fn area(&self, x: i32, y: i32) -> BTreeSet<(i32, i32)> {
        let mut cells = BTreeSet::new();
        let Some(first) = self.at(x * TILE, y * TILE) else {
            return cells;
        };
        let mut visited = BTreeSet::from([(x, y, first.height)]);
        let mut todo = vec![(x, y, first.height)];
        while let Some((x, y, height)) = todo.pop() {
            cells.insert((x, y));
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if let Some(h) = self.step((x, y), (nx, ny), height) {
                    if visited.insert((nx, ny, h)) {
                        todo.push((nx, ny, h));
                    }
                }
            }
        }
        cells
    }

    /// Everywhere that this one can walk to, as `Actor::cell`.
    pub(crate) fn walkable(&self, from: &Actor) -> BTreeSet<(i32, i32, u8)> {
        let mut visited = BTreeSet::from([from.cell()]);
        let mut todo = vec![from.cell()];
        while let Some((x, y, height)) = todo.pop() {
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if let Some(h) = self.stride(from.wide, (x, y), (nx, ny), height) {
                    if visited.insert((nx, ny, h)) {
                        todo.push((nx, ny, h));
                    }
                }
            }
        }
        visited
    }

    pub fn is_solid(&self, px: i32, py: i32) -> bool {
        self.at(px, py).is_none_or(|c| matches!(c.kind, 1 | 3 | 5))
    }

    /// Whether a shot flying at this height is stopped here. Lower ground, even if it
    /// cannot be walked on, is flown over; higher ground stops it.
    pub(crate) fn stops_shot(&self, px: i32, py: i32, height: u8) -> bool {
        self.at(px, py).is_none_or(|c| c.height > height || c.height == height && matches!(c.kind, 1 | 3 | 5))
    }

    pub(crate) fn words(&self) -> impl Iterator<Item = i64> + '_ {
        self.cells.iter().map(|&c| c.into())
    }
}
