use ce_data::level::{Cell, Level};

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

    pub fn is_solid(&self, px: i32, py: i32) -> bool {
        self.at(px, py).is_none_or(|c| matches!(c.kind, 1 | 3 | 5))
    }
}
