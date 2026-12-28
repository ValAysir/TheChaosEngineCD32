//! `A1CHAOS.CAS` .. `P1CHAOS.CAS`.

use crate::DataError;

const SECTIONS: usize = 16;
/// The upper seven bits of a cell are not yet understood.
const TILE_MASK: u16 = 0x1FF;

#[derive(Debug, Clone)]
pub struct Level {
    pub width: u16,
    pub height: u16,
    pub id: u16,
    pub cells: Vec<u16>,
}

impl Level {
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
        Ok(Level { width, height, id, cells })
    }

    /// Tile number at a cell, or `None` outside the map.
    pub fn tile_at(&self, x: u16, y: u16) -> Option<u16> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = usize::from(y) * usize::from(self.width) + usize::from(x);
        self.cells.get(index).map(|cell| cell & TILE_MASK)
    }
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
    fn short_or_empty_level_is_error() {
        assert!(Level::parse(&[0; 10]).is_err());
        assert!(Level::parse(&file(2, 2, &[1])).is_err());
        assert!(Level::parse(&file(0, 5, &[])).is_err());
        let mut far = file(1, 1, &[1]);
        far[0..4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Level::parse(&far).is_err());
    }
}
