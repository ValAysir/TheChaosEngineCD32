//! Section 2 of a level: what is placed where.

use crate::level::{records, Level};
use crate::DataError;

/// A placed monster or generator. `x`, `y` are in cells; `kind` is not yet decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spawn {
    pub x: u16,
    pub y: u16,
    pub kind: u16,
}

pub fn parse(level: &Level) -> Result<Vec<Spawn>, DataError> {
    records(level.section(2))?
        .into_iter()
        .map(|r| {
            let word = |n: usize| r.get(n * 2..n * 2 + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
            match (word(0), word(1), word(6)) {
                (Some(x), Some(y), Some(kind)) => Ok(Spawn { x, y, kind }),
                _ => Err(DataError::BadLevel),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(record: &[u16]) -> Level {
        let mut d = Vec::new();
        for offset in [64u32, 72, 72] {
            d.extend(offset.to_be_bytes());
        }
        d[4..8].copy_from_slice(&0u32.to_be_bytes());
        d.resize(64, 0);
        for v in [1u16, 1, 0, 0] {
            d.extend(v.to_be_bytes());
        }
        for v in [1, record.len() as u16 * 2].iter().chain(record) {
            d.extend(v.to_be_bytes());
        }
        Level::parse(&d).unwrap()
    }

    #[test]
    fn reads_position_and_kind() {
        let l = level(&[13, 72, 9, 9, 9, 9, 6, 0]);
        assert_eq!(parse(&l).unwrap(), [Spawn { x: 13, y: 72, kind: 6 }]);
    }

    #[test]
    fn short_record_is_error() {
        assert!(parse(&level(&[13, 72])).is_err());
    }
}
