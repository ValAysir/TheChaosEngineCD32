//! The status panel's pictures. See `docs/formats.md`.

use crate::gfx::{decode_images, Image};
use crate::DataError;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 24;
/// Where each character's part begins; its face is to the left of that.
pub const PARTS: [usize; 2] = [24, 224];

const STRIP: usize = 192;
const STRIPS: usize = 12;
const DIGITS: usize = 0xC00;
const PIPS: usize = 0xE30;
const LARGE_DIGITS: usize = 0xE68;
const ABILITIES: usize = 0x1138;

#[derive(Clone)]
pub struct Panel {
    /// The whole width, without faces and numbers.
    pub back: Image,
    /// 0 to 9, 8x7 and 8x9.
    pub digits: Vec<Image>,
    pub large_digits: Vec<Image>,
    /// 8x2, full and empty.
    pub pips: Vec<Image>,
    /// 16x16, by `Ability::index`.
    pub abilities: Vec<Image>,
}

pub(crate) fn parse(data: &[u8]) -> Result<Panel, DataError> {
    let part = |at: usize, len: usize| data.get(at..at + len).ok_or(DataError::BadPanel);
    // In the small pictures only every second byte holds anything.
    let narrow = |at: usize, count: usize, height: usize| {
        let bytes: Vec<u8> = part(at, count * height * 8)?.iter().step_by(2).copied().collect();
        decode_images(&bytes, 8, height)
    };
    let strips = decode_images(part(0, STRIPS * STRIP)?, 16, HEIGHT)?;
    let mut back = vec![0; WIDTH * HEIGHT];
    let places = (0..STRIPS).map(|n| (n, PARTS[0] + n * 16)).chain((0..STRIPS / 2).map(|n| (n, PARTS[1] + n * 16)));
    for (n, left) in places {
        for (y, row) in strips[n].pixels.chunks_exact(16).enumerate() {
            back[y * WIDTH + left..][..16].copy_from_slice(row);
        }
    }
    Ok(Panel {
        back: Image { width: WIDTH, pixels: back },
        digits: narrow(DIGITS, 10, 7)?,
        large_digits: narrow(LARGE_DIGITS, 10, 9)?,
        pips: narrow(PIPS, 2, 2)?,
        abilities: decode_images(part(ABILITIES, 14 * 128)?, 16, 16)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_and_digits_find_their_places() {
        let mut d = vec![0u8; 0x1838];
        d[0] = 0x80; // strip 0, first pixel
        d[STRIP * 11] = 0x80; // the last strip
        d[DIGITS + 56 + 2] = 0x80; // digit 1, first pixel, second plane
        d[LARGE_DIGITS + 72 * 9] = 0x80; // large 9
        d[PIPS + 16] = 0x80; // the empty pip
        d[ABILITIES + 14 * 128 - 7] = 1; // the last picture's last pixel
        let p = parse(&d).unwrap();
        assert_eq!((p.back.pixels[24], p.back.pixels[224], p.back.pixels[24 + 176]), (1, 1, 1));
        assert_eq!((p.digits.len(), p.digits[1].pixels[0], p.digits[1].pixels.len()), (10, 2, 56));
        assert_eq!((p.large_digits[9].pixels[0], p.large_digits[9].pixels.len()), (1, 72));
        assert_eq!((p.pips.len(), p.pips[1].pixels[0]), (2, 1));
        assert_eq!((p.abilities.len(), p.abilities[13].pixels[255]), (14, 1));
        assert!(parse(&d[..0x1800]).is_err());
    }
}
