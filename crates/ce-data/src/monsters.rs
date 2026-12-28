//! Which file holds each kind of object's pictures, from a table in the program.

use crate::gfx::{decode_images, decode_pieces, Image};
use crate::{DataError, Palette};

const TABLE: usize = 0x216C6;
const RECORD: usize = 30;
/// Kinds in the table.
const KINDS: u16 = 43;

/// All pictures of one kind of monster.
pub struct Sheet {
    pub images: Vec<Image>,
    pub palette: Palette,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub file: String,
    pub bank: u8,
    size: u16,
}

/// Where the pictures of `kind` are; `None` if it has none of its own.
pub(crate) fn entry(program: &[u8], kind: u16) -> Result<Option<Entry>, DataError> {
    if kind >= KINDS {
        return Err(DataError::BadMonsters);
    }
    let bytes = |at: usize, n: usize| program.get(at..at + n).ok_or(DataError::BadMonsters);
    let at = bytes(TABLE + usize::from(kind) * RECORD + 8, 4)?;
    let at = u32::from_be_bytes([at[0], at[1], at[2], at[3]]) as usize;
    if at == 0 {
        return Ok(None);
    }
    let about = bytes(at, 8)?;
    let name: Vec<u8> = program[at + 8..].iter().copied().take(13).take_while(|&b| b != 0).collect();
    let file = String::from_utf8(name).map_err(|_| DataError::BadMonsters)?;
    // No bank of its own: the scenery's.
    let bank = if about[7] == 0xFF { 0 } else { about[7] };
    Ok(Some(Entry { file, bank, size: u16::from_be_bytes([about[0], about[1]]) }))
}

impl Entry {
    pub fn decode(&self, data: &[u8]) -> Result<Vec<Image>, DataError> {
        // Some files have a few bytes over.
        let whole = |size: usize| &data[..data.len() / size * size];
        match self.size {
            3 => decode_images(whole(128), 16, 16),
            4 => decode_pieces(whole(512), 32, 32),
            5 => decode_images(whole(256), 16, 32),
            8 => decode_pieces(whole(768), 32, 48),
            _ => Err(DataError::BadMonsters),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_table_to_the_file() {
        let mut p = vec![0u8; TABLE + RECORD * 43];
        let at = p.len() as u32;
        p[TABLE + RECORD * 3 + 8..][..4].copy_from_slice(&at.to_be_bytes());
        p.extend([0, 3, 0, 2, 0, 9, 11, 11]);
        p.extend(b"bug.bin\0");
        let e = entry(&p, 3).unwrap().unwrap();
        assert_eq!((e.file.as_str(), e.bank), ("bug.bin", 11));
        assert_eq!(e.decode(&[0; 260]).unwrap().len(), 2);
        assert_eq!(entry(&p, 4).unwrap(), None);
        assert!(entry(&p, 99).is_err());
        assert!(entry(&p[..TABLE], 3).is_err());
    }
}
