//! Builds one 320x256 frame in memory.

use ce_data::gfx::{Sprite, Tile};
use ce_data::level::Level;
use ce_data::Palette;

/// The original's visible area is not yet verified.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 256;
const TILE: i32 = 16;
const SPRITE: i32 = 32;

fn map_size(level: &Level) -> (i32, i32) {
    (i32::from(level.width) * TILE, i32::from(level.height) * TILE)
}

/// Top-left of the view, centred on the sprite and kept on the map.
pub fn camera(level: &Level, pos: (i32, i32)) -> (i32, i32) {
    let (w, h) = map_size(level);
    let clamp = |want: i32, map: i32, view: usize| want.clamp(0, (map - view as i32).max(0));
    (
        clamp(pos.0 + SPRITE / 2 - WIDTH as i32 / 2, w, WIDTH),
        clamp(pos.1 + SPRITE / 2 - HEIGHT as i32 / 2, h, HEIGHT),
    )
}

/// A sprite to draw, its top-left in map pixels.
pub struct Drawn<'a> {
    pub sprite: &'a Sprite,
    pub pos: (i32, i32),
    pub palette: &'a Palette,
}

/// The view follows `view`. `out` is WIDTH * HEIGHT of 0x00RRGGBB.
pub fn frame(
    level: &Level,
    tiles: &[Tile],
    tile_pal: &Palette,
    view: (i32, i32),
    sprites: &mut [Drawn],
    out: &mut [u32],
) {
    let (cx, cy) = camera(level, view);
    for (i, pixel) in out.iter_mut().enumerate().take(WIDTH * HEIGHT) {
        let (mx, my) = ((i % WIDTH) as i32 + cx, (i / WIDTH) as i32 + cy);
        let tile = level
            .tile_at((mx / TILE) as u16, (my / TILE) as u16)
            .and_then(|n| tiles.get(usize::from(n)));
        *pixel = tile.map_or(0, |t| tile_pal.0[usize::from(t.0[((my % TILE) * TILE + mx % TILE) as usize] & 15)]);
    }
    // Lower on the screen is nearer, so draw it later.
    sprites.sort_by_key(|d| d.pos.1);
    for drawn in sprites.iter() {
        let (left, top) = (drawn.pos.0 - cx, drawn.pos.1 - cy);
        for (i, &value) in drawn.sprite.0.iter().enumerate() {
            let (x, y) = (left + i as i32 % SPRITE, top + i as i32 / SPRITE);
            let colour = value & 15;
            if colour != 0 && (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
                out[y as usize * WIDTH + x as usize] = drawn.palette.0[usize::from(colour)];
            }
        }
    }
}

/// A 4x4 mark centred on a map pixel, until the original bullet graphics are decoded.
pub fn dot(level: &Level, view: (i32, i32), at: (i32, i32), out: &mut [u32]) {
    let (cx, cy) = camera(level, view);
    for (dx, dy) in (-2..2).flat_map(|dy| (-2..2).map(move |dx| (dx, dy))) {
        let (x, y) = (at.0 - cx + dx, at.1 - cy + dy);
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            let inner = (-1..1).contains(&dx) && (-1..1).contains(&dy);
            out[y as usize * WIDTH + x as usize] = if inner { 0xFF_FFFF } else { 0xFF_B000 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(width: u16, height: u16, tile: u16) -> Level {
        Level::new(width, height, 0, vec![tile; usize::from(width) * usize::from(height)])
    }

    #[test]
    fn camera_stays_on_the_map() {
        let l = level(66, 84, 0);
        assert_eq!(camera(&l, (0, 0)), (0, 0));
        assert_eq!(camera(&l, (9999, 9999)), (66 * 16 - 320, 84 * 16 - 256));
        assert_eq!(camera(&l, (500, 600)), (500 + 16 - 160, 600 + 16 - 128));
        assert_eq!(camera(&level(4, 4, 0), (50, 50)), (0, 0)); // map smaller than view
    }

    #[test]
    fn sprite_zero_is_transparent() {
        let l = level(20, 16, 0);
        let tiles = [Tile([1; 256])];
        let mut px = [0u8; 1024];
        px[0] = 2;
        let sprite = Sprite(px);
        let tile_pal = Palette(std::array::from_fn(|i| 100 + i as u32));
        let sprite_pal = Palette(std::array::from_fn(|i| 200 + i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        let drawn = Drawn { sprite: &sprite, pos: (10, 20), palette: &sprite_pal };
        frame(&l, &tiles, &tile_pal, (10, 20), &mut [drawn], &mut out);
        assert_eq!(out[20 * WIDTH + 10], 202);
        assert_eq!(out[20 * WIDTH + 11], 101);
        assert_eq!(out[WIDTH * HEIGHT - 1], 101);
    }

    #[test]
    fn lower_sprites_cover_higher_ones() {
        let l = level(20, 16, 0);
        let (a, b) = (Sprite([1; 1024]), Sprite([2; 1024]));
        let pal = Palette(std::array::from_fn(|i| i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        let mut both = [
            Drawn { sprite: &a, pos: (0, 10), palette: &pal },
            Drawn { sprite: &b, pos: (0, 0), palette: &pal },
        ];
        frame(&l, &[], &pal, (0, 0), &mut both, &mut out);
        assert_eq!((out[0], out[20 * WIDTH]), (2, 1));
    }

    #[test]
    fn dots_are_clipped_to_the_view() {
        let l = level(20, 16, 0);
        let mut out = vec![0; WIDTH * HEIGHT];
        dot(&l, (0, 0), (0, 0), &mut out);
        dot(&l, (0, 0), (-40, 500), &mut out);
        assert_eq!(out[0], 0xFF_FFFF);
        assert_eq!(out.iter().filter(|&&p| p != 0).count(), 4);
    }

    #[test]
    fn missing_tiles_and_small_maps_do_not_panic() {
        let l = level(2, 2, 400);
        let sprite = Sprite([3; 1024]);
        let mut out = vec![7; WIDTH * HEIGHT];
        let grey = Palette::grey();
        let drawn = Drawn { sprite: &sprite, pos: (-16, -16), palette: &grey };
        frame(&l, &[], &grey, (-16, -16), &mut [drawn], &mut out);
        assert_eq!(out[0], 0x33_3333);
        assert_eq!(out[WIDTH * HEIGHT - 1], 0);
    }
}
