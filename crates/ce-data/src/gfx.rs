//! Tiles and character sprites, as colour indices 0..15, row-major.

use crate::DataError;

/// 16x16.
#[derive(Clone)]
pub struct Tile(pub [u8; 256]);

/// 32x32.
#[derive(Clone)]
pub struct Sprite(pub [u8; 1024]);

/// Any size.
#[derive(Clone)]
pub struct Image {
    pub width: usize,
    pub pixels: Vec<u8>,
}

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
            px.copy_from_slice(&planar(raw, 16, 4));
            Tile(px)
        })
        .collect())
}

/// The same planes at another size; `width` is a multiple of eight.
pub fn decode_images(data: &[u8], width: usize, height: usize) -> Result<Vec<Image>, DataError> {
    decode_deep(data, width, height, 4)
}

/// The same again with another number of planes.
pub fn decode_deep(data: &[u8], width: usize, height: usize, planes: usize) -> Result<Vec<Image>, DataError> {
    let size = width / 8 * height * planes;
    Ok(records(data, size, "images")?.map(|raw| Image { width, pixels: planar(raw, width, planes) }).collect())
}

/// One plane after the other, each of them whole.
pub fn decode_whole_planes(data: &[u8], width: usize, planes: usize) -> Result<Image, DataError> {
    let pixels = data.len() / planes * 8;
    if data.len() % planes != 0 || pixels % width != 0 {
        return Err(DataError::PartialRecord { what: "picture", len: data.len(), record: width / 8 * planes });
    }
    let bit = |i: usize, plane: usize| (data[plane * pixels / 8 + i / 8] >> (7 - i % 8) & 1) << plane;
    Ok(Image { width, pixels: (0..pixels).map(|i| (0..planes).map(|p| bit(i, p)).sum()).collect() })
}

fn planar(raw: &[u8], width: usize, planes: usize) -> Vec<u8> {
    let mut px = vec![0u8; raw.len() * 8 / planes];
    for (row, planes) in raw.chunks_exact(width / 8 * planes).enumerate() {
        for (plane, bytes) in planes.chunks_exact(width / 8).enumerate() {
            for x in 0..width {
                px[row * width + x] |= ((bytes[x / 8] >> (7 - x % 8)) & 1) << plane;
            }
        }
    }
    px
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

/// Images stored like sprites: two pixels per byte.
pub fn decode_pieces(data: &[u8], width: usize, height: usize) -> Result<Vec<Image>, DataError> {
    let pixels = |raw: &[u8]| raw.iter().flat_map(|b| [b >> 4, b & 15]).collect();
    Ok(records(data, width * height / 2, "pieces")?.map(|raw| Image { width, pixels: pixels(raw) }).collect())
}

/// Joins images of one size from left to right.
pub fn side_by_side(pieces: &[Image]) -> Image {
    let width = pieces.iter().map(|p| p.width).sum();
    let rows = pieces.iter().map(|p| p.pixels.len() / p.width).min().unwrap_or(0);
    let pixels = (0..rows)
        .flat_map(|y| pieces.iter().flat_map(move |p| &p.pixels[y * p.width..(y + 1) * p.width]))
        .copied()
        .collect();
    Image { width, pixels }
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
    fn small_images() {
        let mut d = [0u8; 64];
        d[32] = 0x01; // second image, plane 0, last pixel of the first row
        d[35] = 0x01; // plane 3
        let i = decode_images(&d, 8, 8).unwrap();
        assert_eq!((i.len(), i[1].width, i[1].pixels.len(), i[1].pixels[7]), (2, 8, 64, 9));
    }

    #[test]
    fn five_planes_by_line_or_whole() {
        let i = decode_deep(&[0x80, 0, 0, 0, 0x81], 8, 1, 5).unwrap();
        assert_eq!((i[0].pixels[0], i[0].pixels[7]), (17, 16));
        let whole = decode_whole_planes(&[0x80, 0, 0, 0x01], 8, 2).unwrap();
        assert_eq!((whole.pixels[0], whole.pixels[15], whole.pixels.len()), (1, 2, 16));
        assert!(decode_whole_planes(&[0; 3], 8, 2).is_err());
    }

    #[test]
    fn pieces_join_side_by_side() {
        let p = decode_pieces(&[0x12, 0x34, 0x56, 0x78], 2, 2).unwrap();
        let joined = side_by_side(&p);
        assert_eq!((joined.width, joined.pixels), (4, vec![1, 2, 5, 6, 3, 4, 7, 8]));
        assert!(decode_pieces(&[0; 3], 2, 2).is_err());
    }

    #[test]
    fn partial_record_is_error() {
        assert!(decode_tiles(&[0; 127]).is_err());
        assert!(decode_sprites(&[0; 511]).is_err());
    }
}
