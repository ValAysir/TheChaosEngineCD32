//! What a level holds besides its map. See `docs/formats.md`.

use crate::level::{records, Level};
use crate::DataError;

/// 3x3 cells, row by row; `None` leaves the map as it is.
pub type Stamp = [Option<u16>; 9];

/// Stepping on the cell raises the event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trigger {
    pub x: u16,
    pub y: u16,
    pub event: u16,
    pub condition: u16,
}

/// When a block of scenery changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Event(u16),
    /// An exit, which opens once this many nodes are active.
    Nodes { needed: u8, exit: u8 },
    /// Nothing in the level changes it.
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub x: u16,
    pub y: u16,
    pub when: When,
    /// From zero up: drawn at the start and taken away by the change. Below: `-n` is drawn by it.
    pub stamp: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pickup {
    pub x: u16,
    pub y: u16,
    pub cell: u16,
}

/// Something placed on the level; `x`, `y` is its sprite's top-left in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Object {
    pub x: u16,
    pub y: u16,
    /// 7 is a node.
    pub kind: u16,
    pub health: u8,
    /// Raised when it is destroyed; 0 for none.
    pub event: u8,
}

pub const NODE: u16 = 7;

/// Where an exit leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub level: char,
    pub entrance: u16,
}

#[derive(Debug, Clone, Default)]
pub struct Contents {
    pub stamps: Vec<Stamp>,
    pub triggers: Vec<Trigger>,
    pub changes: Vec<Change>,
    pub pickups: Vec<Pickup>,
    pub objects: Vec<Object>,
    /// Where people arrive, by entrance: between the two characters, in pixels.
    pub starts: Vec<(u16, u16)>,
    pub exits: Vec<Exit>,
}

fn word(data: &[u8], at: usize) -> Result<u16, DataError> {
    let bytes = data.get(at..at + 2).ok_or(DataError::BadLevel)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn long(data: &[u8], at: usize) -> Result<usize, DataError> {
    Ok(usize::from(word(data, at)?) << 16 | usize::from(word(data, at + 2)?))
}

fn byte(data: &[u8], at: usize) -> Result<u8, DataError> {
    data.get(at).copied().ok_or(DataError::BadLevel)
}

/// Entry `n` of `SNGARC.BIN`, still packed. Runs to the end of the file.
pub fn archive_entry(archive: &[u8], n: usize) -> Result<&[u8], DataError> {
    archive.get(long(archive, n * 4)?..).ok_or(DataError::BadLevel)
}

/// `levels` is `LEVSDAT.BIN`, `placed` the level's object list, `index` 0 for level A.
pub fn parse(level: &Level, levels: &[u8], placed: &[u8], index: usize) -> Result<Contents, DataError> {
    let table = long(levels, 0)?;
    let about = long(levels, table + index * 4)?;
    let (kinds, starts, exits) = (long(levels, about)?, long(levels, about + 4)?, long(levels, about + 8)?);
    let mut contents = Contents {
        stamps: stamps(level.section(1))?,
        triggers: triggers(level.section(3))?,
        changes: changes(level.section(4))?,
        pickups: pickups(level.section(5))?,
        objects: objects(placed, levels, kinds)?,
        ..Contents::default()
    };
    // Neither table has a length: read as many exits as the level uses,
    // and as many starts as lie between the two tables.
    let used = contents.changes.iter().filter_map(|c| match c.when {
        When::Nodes { exit, .. } => Some(usize::from(exit) + 1),
        _ => None,
    });
    for n in 0..used.max().unwrap_or(0) {
        let at = exits + n * 6;
        // Upper or lower case, by the game's own rule.
        let level = char::from((word(levels, at)? & 0xDF) as u8);
        if !('A'..='P').contains(&level) {
            return Err(DataError::BadLevel);
        }
        contents.exits.push(Exit { level, entrance: word(levels, at + 2)? });
    }
    for n in 0..exits.saturating_sub(starts) / 4 {
        contents.starts.push((word(levels, starts + n * 4)?, word(levels, starts + n * 4 + 2)?));
    }
    Ok(contents)
}

fn stamps(section: &[u8]) -> Result<Vec<Stamp>, DataError> {
    if section.is_empty() {
        return Ok(Vec::new());
    }
    (0..usize::from(word(section, 0)?))
        .map(|n| {
            let mut stamp = [None; 9];
            for (i, cell) in stamp.iter_mut().enumerate() {
                *cell = Some(word(section, 2 + n * 18 + i * 2)?).filter(|c| c & 0x8000 == 0);
            }
            Ok(stamp)
        })
        .collect()
}

fn triggers(section: &[u8]) -> Result<Vec<Trigger>, DataError> {
    records_of(section)?
        .into_iter()
        .map(|r| Ok(Trigger { x: word(r, 0)?, y: word(r, 2)?, event: word(r, 4)?, condition: word(r, 6)? }))
        .collect()
}

fn changes(section: &[u8]) -> Result<Vec<Change>, DataError> {
    records_of(section)?
        .into_iter()
        .map(|r| {
            let code = word(r, 26)?;
            let when = if code & 0x8000 != 0 {
                When::Nodes { needed: code as u8, exit: (code >> 8) as u8 & 31 }
            } else if code & 0x2000 != 0 {
                When::Event((code | 0xC000).wrapping_neg())
            } else {
                When::Never
            };
            Ok(Change { x: word(r, 0)?, y: word(r, 2)?, when, stamp: byte(r, 29)? as i8 })
        })
        .collect()
}

fn pickups(section: &[u8]) -> Result<Vec<Pickup>, DataError> {
    records_of(section)?
        .into_iter()
        .map(|r| Ok(Pickup { x: word(r, 0)?, y: word(r, 2)?, cell: word(r, 6)? }))
        .collect()
}

fn records_of(section: &[u8]) -> Result<Vec<&[u8]>, DataError> {
    if section.is_empty() {
        Ok(Vec::new())
    } else {
        records(section)
    }
}

fn objects(placed: &[u8], levels: &[u8], kinds: usize) -> Result<Vec<Object>, DataError> {
    let length = usize::from(word(placed, 0)?);
    let list = placed.get(2..2 + length).ok_or(DataError::BadLevel)?;
    list.chunks_exact(20)
        .filter(|r| r[..4] != [0; 4])
        .map(|r| {
            let kind = word(levels, kinds + usize::from(r[11]) * 20)?;
            Ok(Object { x: word(r, 0)?, y: word(r, 2)?, kind, health: r[4], event: r[17] })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(words: &[u16]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_be_bytes()).collect()
    }

    #[test]
    fn stamp_cells_with_the_top_bit_are_gaps() {
        let mut words = vec![1, 0xFFFE];
        words.extend([5; 8]);
        let s = stamps(&bytes(&words)).unwrap();
        assert_eq!((s.len(), s[0][0], s[0][1]), (1, None, Some(5)));
        assert!(stamps(&bytes(&words[..6])).is_err());
    }

    #[test]
    fn trigger_fields() {
        let t = triggers(&bytes(&[1, 8, 3, 4, 10, 2])).unwrap();
        assert_eq!(t, [Trigger { x: 3, y: 4, event: 10, condition: 2 }]);
        assert!(triggers(&bytes(&[1, 4, 3, 4])).is_err());
    }

    #[test]
    fn changes_by_event_and_by_nodes() {
        let record = |code: u16, stamp: u16| {
            let mut r = vec![7, 9];
            r.resize(13, 0);
            r.extend([code, stamp]);
            r
        };
        let mut words = vec![3, 30];
        words.extend(record(0x3FF1, 0xFB05));
        words.extend(record(0x8203, 0x00F3));
        words.extend(record(0, 0));
        let c = changes(&bytes(&words)).unwrap();
        assert_eq!(c[0], Change { x: 7, y: 9, when: When::Event(15), stamp: 5 });
        assert_eq!(c[1], Change { x: 7, y: 9, when: When::Nodes { needed: 3, exit: 2 }, stamp: -13 });
        assert_eq!(c[2].when, When::Never);
    }

    #[test]
    fn pickup_and_missing_sections() {
        assert_eq!(pickups(&bytes(&[1, 8, 3, 4, 512, 900])).unwrap(), [Pickup { x: 3, y: 4, cell: 900 }]);
        assert!(pickups(&[]).unwrap().is_empty());
        assert!(stamps(&[]).unwrap().is_empty());
    }

    #[test]
    fn objects_take_their_kind_from_the_level_table() {
        let mut record = bytes(&[100, 200]);
        record.extend([4, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 6, 0, 0]);
        let mut placed = bytes(&[40]);
        placed.extend(&record);
        placed.extend([0; 20]);
        let mut levels = vec![0; 20];
        levels.extend(bytes(&[7]));
        let o = objects(&placed, &levels, 0).unwrap();
        assert_eq!(o, [Object { x: 100, y: 200, kind: NODE, health: 4, event: 6 }]);
        assert!(objects(&placed[..30], &levels, 0).is_err());
        assert!(objects(&placed, &levels[..10], 0).is_err());
    }

    #[test]
    fn archive_entry_out_of_range_is_error() {
        assert!(archive_entry(&[0, 0, 1, 0], 0).is_err());
        assert!(archive_entry(&[0, 0], 0).is_err());
        assert_eq!(archive_entry(&[0, 0, 0, 4, 9], 0).unwrap(), [9]);
    }
}
