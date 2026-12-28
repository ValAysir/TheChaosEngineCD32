//! `A1CHAOS.CAS` .. `P1CHAOS.CAS`.

use crate::DataError;

const SECTIONS: usize = 16;
/// One byte for each 4x4 cells.
const ZONES: usize = 6;
/// The upper seven bits of a cell are not yet understood.
const TILE_MASK: u16 = 0x1FF;

#[derive(Debug, Clone)]
pub struct Level {
    pub width: u16,
    pub height: u16,
    pub id: u16,
    pub cells: Vec<u16>,
    /// The raw bytes of each section; section 0 is the map.
    sections: Vec<Vec<u8>>,
}

/// One map square. See `docs/formats.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub tile: u16,
    /// 0 to 3.
    pub height: u8,
    /// The game's three movement bits.
    pub kind: u8,
    pub trigger: bool,
}

impl Cell {
    pub fn new(word: u16) -> Cell {
        Cell {
            tile: word & TILE_MASK,
            height: (word >> 9) as u8 & 3,
            kind: (word >> 11) as u8 & 7,
            trigger: word & 0x4000 != 0,
        }
    }
}

/// Sections 2 to 5: a record count, a record size, then the records.
pub fn records(section: &[u8]) -> Result<Vec<&[u8]>, DataError> {
    let word = |at: usize| section.get(at..at + 2).map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])));
    let (Some(count), Some(size)) = (word(0), word(2)) else {
        return Err(DataError::BadLevel);
    };
    let body = section.get(4..4 + count * size).ok_or(DataError::BadLevel)?;
    if size == 0 {
        return if count == 0 { Ok(Vec::new()) } else { Err(DataError::BadLevel) };
    }
    Ok(body.chunks_exact(size).collect())
}

impl Level {
    /// A bare map with no other sections.
    pub fn new(width: u16, height: u16, id: u16, cells: Vec<u16>) -> Level {
        Level { width, height, id, cells, sections: Vec::new() }
    }

    pub fn parse(data: &[u8]) -> Result<Level, DataError> {
        let table = data.get(..SECTIONS * 4).ok_or(DataError::BadLevel)?;
        let start = u32::from_be_bytes([table[0], table[1], table[2], table[3]]) as usize;
        let map = data.get(start..).ok_or(DataError::BadLevel)?;
        let mut words = map.chunks_exact(2).map(|w| u16::from_be_bytes([w[0], w[1]]));
        let mut next = || words.next().ok_or(DataError::BadLevel);
        let (width, height, id) = (next()?, next()?, next()?);
        let count = usize::from(width) * usize::from(height);
        if count == 0 {
            return Err(DataError::BadLevel);
        }
        let cells: Vec<u16> = words.take(count).collect();
        if cells.len() != count {
            return Err(DataError::BadLevel);
        }
        Ok(Level { width, height, id, cells, sections: split(data) })
    }

    /// Tile number at a cell, or `None` outside the map.
    pub fn tile_at(&self, x: u16, y: u16) -> Option<u16> {
        self.cell(x, y).map(|c| c.tile)
    }

    pub fn cell(&self, x: u16, y: u16) -> Option<Cell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = usize::from(y) * usize::from(self.width) + usize::from(x);
        self.cells.get(index).map(|&word| Cell::new(word))
    }

    /// Which part of the level is at a map pixel, for the music: 1 to 15, or 0 for no part.
    pub fn zone(&self, x: i32, y: i32) -> u8 {
        let across = i32::from(self.width) / 4;
        let (x, y) = (x.div_euclid(64), y.div_euclid(64));
        if !(0..across).contains(&x) || y < 0 {
            return 0;
        }
        self.section(ZONES).get((y * across + x) as usize).map_or(0, |b| b & 15)
    }

    /// Bytes of section `n`, empty if the file has none.
    pub fn section(&self, n: usize) -> &[u8] {
        self.sections.get(n).map_or(&[], Vec::as_slice)
    }
}

/// Each section runs from its offset to the next larger one.
fn split(data: &[u8]) -> Vec<Vec<u8>> {
    let offsets: Vec<usize> = data
        .chunks_exact(4)
        .take(SECTIONS)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .collect();
    offsets
        .iter()
        .map(|&start| {
            let end = offsets.iter().copied().filter(|&o| o > start).min().unwrap_or(data.len());
            data.get(start..end.min(data.len())).unwrap_or_default().to_vec()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16 section offsets, then width, height, id, cells.
    fn file(width: u16, height: u16, cells: &[u16]) -> Vec<u8> {
        let mut d = 64u32.to_be_bytes().to_vec();
        d.resize(64, 0);
        for v in [width, height, 7].iter().chain(cells) {
            d.extend(v.to_be_bytes());
        }
        d
    }

    #[test]
    fn reads_cells_and_masks_tile_number() {
        let l = Level::parse(&file(2, 1, &[0x0AA1, 0x0103])).unwrap();
        assert_eq!((l.width, l.height, l.id), (2, 1, 7));
        assert_eq!(l.cells, [0x0AA1, 0x0103]);
        assert_eq!(l.tile_at(0, 0), Some(0xA1));
        assert_eq!(l.tile_at(1, 0), Some(0x103));
        assert_eq!(l.tile_at(2, 0), None);
    }

    #[test]
    fn cell_attributes() {
        // Height 1 is bit 9, solid is kind 1 (bit 11), trigger bit 14.
        let l = Level::parse(&file(2, 1, &[0x0A05, 0x5405])).unwrap();
        assert_eq!(l.cell(0, 0), Some(Cell { tile: 5, height: 1, kind: 1, trigger: false }));
        assert_eq!(l.cell(1, 0), Some(Cell { tile: 5, height: 2, kind: 2, trigger: true }));
        assert_eq!(l.cell(2, 0), None);
    }

    #[test]
    fn section_records() {
        let body = [0, 2, 0, 4, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        assert_eq!(records(&body).unwrap(), [[1, 2, 3, 4], [5, 6, 7, 8]]);
        assert!(records(&body[..11]).is_err());
        assert!(records(&[0]).is_err());
        assert!(records(&[0, 1, 0, 0]).is_err());
    }

    #[test]
    fn short_or_empty_level_is_error() {
        assert!(Level::parse(&[0; 10]).is_err());
        assert!(Level::parse(&file(2, 2, &[1])).is_err());
        assert!(Level::parse(&file(0, 5, &[])).is_err());
        let mut far = file(1, 1, &[1]);
        far[0..4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Level::parse(&far).is_err());
    }
}
