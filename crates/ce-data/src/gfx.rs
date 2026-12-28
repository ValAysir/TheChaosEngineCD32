//! Tiles and character sprites, as colour indices 0..15, row-major.

use crate::DataError;

/// 16x16.
#[derive(Clone)]
pub struct Tile(pub [u8; 256]);

/// 32x32.
#[derive(Clone)]
pub struct Sprite(pub [u8; 1024]);

fn records<'a>(data: &'a [u8], record: usize, what: &'static str) -> Result<std::slice::ChunksExact<'a, u8>, DataError> {
    if data.len() % record != 0 {
        return Err(DataError::PartialRecord { what, len: data.len(), record });
    }
    Ok(data.chunks_exact(record))
}

/// Four bitplanes interleaved by line; plane 0 is bit 0, leftmost pixel is the top bit.
pub fn decode_tiles(data: &[u8]) -> Result<Vec<Tile>, DataError> {
    Ok(records(data, 128, "tiles")?
        .map(|raw| {
            let mut px = [0u8; 256];
            for (row, planes) in raw.chunks_exact(8).enumerate() {
                for (plane, bytes) in planes.chunks_exact(2).enumerate() {
                    let bits = u16::from_be_bytes([bytes[0], bytes[1]]);
                    for x in 0..16 {
                        px[row * 16 + x] |= ((bits >> (15 - x)) as u8 & 1) << plane;
                    }
                }
            }
            Tile(px)
        })
        .collect())
}

/// Two pixels per byte, high nibble on the left.
pub fn decode_sprites(data: &[u8]) -> Result<Vec<Sprite>, DataError> {
    Ok(records(data, 512, "sprites")?
        .map(|raw| {
            let mut px = [0u8; 1024];
            for (pair, &byte) in px.chunks_exact_mut(2).zip(raw) {
                pair[0] = byte >> 4;
                pair[1] = byte & 15;
            }
            Sprite(px)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_planes() {
        let mut d = [0u8; 128];
        d[0] = 0x80;
        d[6] = 0x80; // planes 0 and 3, pixel 0
        let t = decode_tiles(&d).unwrap();
        assert_eq!((t[0].0[0], t[0].0[1]), (9, 0));
    }

    #[test]
    fn sprite_nibbles() {
        let mut d = [0u8; 512];
        d[0] = 0xAE;
        let s = decode_sprites(&d).unwrap();
        assert_eq!((s[0].0[0], s[0].0[1]), (10, 14));
    }

    #[test]
    fn partial_record_is_error() {
        assert!(decode_tiles(&[0; 127]).is_err());
        assert!(decode_sprites(&[0; 511]).is_err());
    }
}
