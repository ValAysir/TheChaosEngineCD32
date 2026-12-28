use ce_data::level::{Cell, Level};
use std::collections::BTreeSet;

const TILE: i32 = 16;

/// The parts of a level that the rules need.
#[derive(Debug, Clone)]
pub struct Map {
    width: i32,
    height: i32,
    cells: Vec<Cell>,
}

impl Map {
    pub fn from_level(level: &Level) -> Map {
        let cells = level.cells.iter().map(|&w| Cell::new(w)).collect();
        Map { width: level.width.into(), height: level.height.into(), cells }
    }

    pub fn pixel_size(&self) -> (i32, i32) {
        (self.width * TILE, self.height * TILE)
    }

    /// The cell under a map pixel, or `None` off the map.
    pub fn at(&self, px: i32, py: i32) -> Option<Cell> {
        let (x, y) = (px.div_euclid(TILE), py.div_euclid(TILE));
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        self.cells.get((y * self.width + x) as usize).copied()
    }

    /// Whether something at `height` may move onto this pixel; if so, the height it then has.
    pub fn enter(&self, px: i32, py: i32, height: u8) -> Option<u8> {
        let cell = self.at(px, py)?;
        match cell.kind {
            1 | 3 | 5 => None,
            2 => Some(cell.height),
            0 | 6 => (cell.height == height).then_some(height),
            _ => Some(height),
        }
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
    fn area(&self, x: i32, y: i32) -> BTreeSet<(i32, i32)> {
        let mut cells = BTreeSet::new();
        let Some(first) = self.at(x * TILE, y * TILE) else {
            return cells;
        };
        let mut visited = BTreeSet::from([(x, y, first.height)]);
        let mut todo = vec![(x, y, first.height)];
        while let Some((x, y, height)) = todo.pop() {
            cells.insert((x, y));
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if let Some(h) = self.enter(nx * TILE, ny * TILE, height) {
                    if visited.insert((nx, ny, h)) {
                        todo.push((nx, ny, h));
                    }
                }
            }
        }
        cells
    }

    pub fn is_solid(&self, px: i32, py: i32) -> bool {
        self.at(px, py).is_none_or(|c| matches!(c.kind, 1 | 3 | 5))
    }
}
