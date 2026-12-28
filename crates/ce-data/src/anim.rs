//! Pictures of eight whole planes, and the changes that make them move: IFF ANIM, method 5.

use crate::gfx::{decode_whole_planes, Image};
use crate::DataError;

const ROW: usize = 40;
const HEIGHT: usize = 200;
const PLANE: usize = ROW * HEIGHT;
const PLANES: usize = 8;

/// A 320x200 picture and what changes in it, frame by frame.
#[derive(Debug, Clone)]
pub struct Film {
    /// Each frame changes the one before the last, as the original drew two in turn.
    pictures: [Vec<u8>; 2],
    start: Vec<u8>,
    changes: Vec<Vec<u8>>,
    next: usize,
}

impl Film {
    pub(crate) fn new(picture: Vec<u8>, animation: &[u8]) -> Result<Film, DataError> {
        if picture.len() != PLANE * PLANES {
            return Err(DataError::PartialRecord { what: "picture", len: picture.len(), record: PLANE * PLANES });
        }
        Ok(Film { pictures: [picture.clone(), picture.clone()], start: picture, changes: changes(animation)?, next: 0 })
    }

    pub fn frames(&self) -> usize {
        self.changes.len()
    }

    /// Draws the next frame; false when there is none. A damaged one is an error.
    pub fn advance(&mut self) -> Result<bool, DataError> {
        let Some(change) = self.changes.get(self.next) else {
            return Ok(false);
        };
        apply(change, &mut self.pictures[self.next % 2]).ok_or(DataError::BadAnimation)?;
        self.next += 1;
        Ok(true)
    }

    pub fn rewind(&mut self) {
        self.pictures = [self.start.clone(), self.start.clone()];
        self.next = 0;
    }

    /// The frame drawn last.
    pub fn image(&self) -> Image {
        let planes = &self.pictures[(self.next + 1) % 2];
        decode_whole_planes(planes, ROW * 8, PLANES).unwrap_or(Image { width: ROW * 8, pixels: vec![0; PLANE * 8] })
    }
}

/// The DLTA parts of a row of `FORM ILBM`s.
fn changes(mut data: &[u8]) -> Result<Vec<Vec<u8>>, DataError> {
    let part = |data: &[u8]| -> Option<([u8; 4], usize)> {
        let name = data.get(..4)?.try_into().ok()?;
        Some((name, u32::from_be_bytes(data.get(4..8)?.try_into().ok()?) as usize))
    };
    let mut all = Vec::new();
    while data.len() >= 8 {
        let (name, length) = part(data).ok_or(DataError::BadAnimation)?;
        let body = data.get(8..8 + length).filter(|_| &name == b"FORM").ok_or(DataError::BadAnimation)?;
        let mut rest = body.get(4..).ok_or(DataError::BadAnimation)?;
        while rest.len() >= 8 {
            let (name, length) = part(rest).ok_or(DataError::BadAnimation)?;
            let chunk = rest.get(8..8 + length).ok_or(DataError::BadAnimation)?;
            if &name == b"DLTA" {
                all.push(chunk.to_vec());
            }
            rest = rest.get(8 + length + length % 2..).unwrap_or_default();
        }
        data = data.get(8 + length + length % 2..).unwrap_or_default();
    }
    Ok(all)
}

/// Columns of bytes from the top: skip some, repeat one, or copy a few. `None` if that leads astray.
fn apply(change: &[u8], picture: &mut [u8]) -> Option<()> {
    for plane in 0..PLANES {
        let at = change.get(plane * 4..plane * 4 + 4)?;
        let mut at = u32::from_be_bytes(at.try_into().ok()?) as usize;
        if at == 0 {
            continue;
        }
        let mut take = || {
            at += 1;
            change.get(at - 1).copied()
        };
        for column in 0..ROW {
            let mut y = 0;
            for _ in 0..take()? {
                let op = take()?;
                let (count, same) = match op {
                    0 => (take()?, Some(take()?)),
                    1..=0x7F => {
                        y += usize::from(op);
                        continue;
                    }
                    _ => (op & 0x7F, None),
                };
                for _ in 0..count {
                    let byte = same.or_else(&mut take)?;
                    if y >= HEIGHT {
                        return None;
                    }
                    picture[plane * PLANE + y * ROW + column] = byte;
                    y += 1;
                }
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame whose first plane has these columns; the rest of the columns do nothing.
    fn film(columns: &[&[u8]]) -> Vec<u8> {
        let mut delta = vec![0u8; 64];
        delta[3] = 64;
        delta.extend(columns.concat());
        delta.extend(vec![0; ROW - columns.len()]);
        let mut form = b"ILBMANHD\0\0\0\x02\x05\0DLTA".to_vec();
        form.extend((delta.len() as u32).to_be_bytes());
        form.extend(&delta);
        form.extend(vec![0; delta.len() % 2]);
        [b"FORM".as_slice(), &(form.len() as u32).to_be_bytes(), &form].concat()
    }

    fn picture() -> Vec<u8> {
        vec![0; PLANE * PLANES]
    }

    #[test]
    fn skips_repeats_and_copies() {
        // Three down, 0x80 twice, then 0x01 and 0x02.
        let mut f = Film::new(picture(), &film(&[&[3, 3, 0, 2, 0x80, 0x82, 1, 2]])).unwrap();
        assert!(f.advance().unwrap());
        let i = f.image();
        let at = |x: usize, y: usize| i.pixels[y * 320 + x];
        assert_eq!([at(0, 2), at(0, 3), at(0, 4), at(7, 5), at(6, 6), at(0, 5)], [0, 1, 1, 1, 1, 0]);
        assert!(!f.advance().unwrap());
        f.rewind();
        assert_eq!(f.image().pixels[3 * 320], 0);
        assert!(f.advance().unwrap());
    }

    #[test]
    fn each_frame_changes_the_one_before_the_last() {
        let two = [film(&[&[1, 0x81, 0x80]]), film(&[&[2, 1, 0x81, 0x80]]), film(&[&[2, 2, 0x81, 0x80]])].concat();
        let mut f = Film::new(picture(), &two).unwrap();
        let mut lines = Vec::new();
        while f.advance().unwrap() {
            let i = f.image();
            lines.push((0..4).filter(|y| i.pixels[y * 320] == 1).collect::<Vec<_>>());
        }
        assert_eq!(lines, [vec![0], vec![1], vec![0, 2]]);
    }

    #[test]
    fn damaged_frames_are_errors() {
        let too_far = film(&[&[2, 127, 127, 0]]);
        assert!(Film::new(picture(), &too_far[..30]).is_err());
        assert!(Film::new(vec![0; 9], &too_far).is_err());
        for columns in [&[3, 127, 73, 0x81, 1][..], &[1, 0, 201, 7]] {
            assert!(Film::new(picture(), &film(&[columns])).unwrap().advance().is_err());
        }
        let mut lost = film(&[&[]]);
        lost[8 + 8 + 10 + 6..][..4].copy_from_slice(&[0, 0, 0xFF, 0]);
        assert!(Film::new(picture(), &lost).unwrap().advance().is_err());
    }
}
