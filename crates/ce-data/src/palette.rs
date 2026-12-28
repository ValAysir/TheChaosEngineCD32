//! Sixteen-colour palettes, 0x00RRGGBB, read from the game program.

use crate::DataError;

/// Offset of the palette pointer table in the unpacked program.
const TABLE: usize = 0x222D8;

/// Bank `bank` (16 colours) of palette number `index`. Each table entry points
/// to a u16 colour count followed by that many R,G,B byte triples.
pub(crate) fn from_program(program: &[u8], index: u8, bank: u8) -> Result<Palette, DataError> {
    let bad = || DataError::BadPalette { index, bank };
    let slot = TABLE + usize::from(index) * 4;
    let entry = program.get(slot..slot + 4).ok_or_else(bad)?;
    let start = u32::from_be_bytes([entry[0], entry[1], entry[2], entry[3]]) as usize;
    if start == 0 {
        return Err(bad());
    }
    let table = program.get(start..).ok_or_else(bad)?;
    let count = table.get(..2).map(|c| usize::from(u16::from_be_bytes([c[0], c[1]]))).ok_or_else(bad)?;
    let first = usize::from(bank) * 16;
    if first + 16 > count {
        return Err(bad());
    }
    let rgb = table.get(2 + first * 3..2 + (first + 16) * 3).ok_or_else(bad)?;
    Ok(Palette(std::array::from_fn(|i| u32::from_be_bytes([0, rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]]))))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette(pub [u32; 16]);

impl Palette {
    /// Stand-in until the real colours are read.
    pub fn grey() -> Palette {
        Palette(std::array::from_fn(|i| i as u32 * 0x11_1111))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program image holding one 32-colour table as palette number 2.
    fn program() -> Vec<u8> {
        let mut x = vec![0u8; TABLE + 4 * 4];
        let at = x.len() as u32;
        x[TABLE + 8..TABLE + 12].copy_from_slice(&at.to_be_bytes());
        x.extend(32u16.to_be_bytes());
        for i in 0..32u8 {
            x.extend([i, 0x80, 0xFF - i]);
        }
        x
    }

    #[test]
    fn reads_a_bank_of_sixteen() {
        let pal = from_program(&program(), 2, 1).unwrap();
        assert_eq!(pal.0[0], 0x10_80EF);
        assert_eq!(pal.0[15], 0x1F_80E0);
    }

    #[test]
    fn bad_index_or_bank_is_an_error() {
        assert!(from_program(&program(), 0, 0).is_err()); // null entry
        assert!(from_program(&program(), 2, 2).is_err()); // past the table
        assert!(from_program(&program(), 250, 0).is_err());
        assert!(from_program(&[], 2, 0).is_err());
    }
}
