//! Builds one 320x256 frame in memory.

use ce_data::gfx::{Image, Sprite, Tile};
use ce_data::{Palette, FIRST_PICKUP};
use ce_sim::tuning::PLAYER_HEALTH;

/// The original's visible area is not yet verified.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 256;
const TILE: i32 = 16;
const SPRITE: usize = 32;

/// A sprite to draw, its top-left in map pixels.
pub struct Drawn<'a> {
    pub pixels: &'a [u8],
    pub width: usize,
    pub pos: (i32, i32),
    /// Its lowest line in map pixels: lower on the screen is nearer, so is drawn later.
    pub foot: i32,
    pub palette: &'a Palette,
}

impl<'a> Drawn<'a> {
    pub fn sprite(sprite: &'a Sprite, pos: (i32, i32), palette: &'a Palette) -> Drawn<'a> {
        Drawn { pixels: &sprite.0, width: SPRITE, pos, foot: pos.1 + SPRITE as i32, palette }
    }

    pub fn image(image: &'a Image, pos: (i32, i32), palette: &'a Palette) -> Drawn<'a> {
        let foot = pos.1 + (image.pixels.len() / image.width) as i32;
        Drawn { pixels: &image.pixels, width: image.width, pos, foot, palette }
    }
}

/// `view` is the top-left of the screen in map pixels. `out` is WIDTH * HEIGHT of 0x00RRGGBB.
/// `cells` gives a map cell and the floor under it, which shows through a pickup.
pub fn frame(
    cells: impl Fn(i32, i32) -> (Option<u16>, Option<u16>),
    tiles: &[Tile],
    tile_pal: &Palette,
    view: (i32, i32),
    sprites: &mut [Drawn],
    out: &mut [u32],
) {
    let (cx, cy) = view;
    let tile = |cell: Option<u16>| cell.and_then(|c| tiles.get(usize::from(c & 0x1FF)));
    for row in cy.div_euclid(TILE)..=(cy + HEIGHT as i32 - 1).div_euclid(TILE) {
        for column in cx.div_euclid(TILE)..=(cx + WIDTH as i32 - 1).div_euclid(TILE) {
            let (cell, floor) = cells(column, row);
            let pickup = cell.is_some_and(|c| usize::from(c & 0x1FF) >= FIRST_PICKUP);
            let (top, under) = (tile(cell), tile(floor).filter(|_| pickup));
            for i in 0..TILE * TILE {
                let (x, y) = (column * TILE + i % TILE - cx, row * TILE + i / TILE - cy);
                let index = top.map(|t| t.0[i as usize]);
                let index = if index == Some(0) { under.map(|t| t.0[i as usize]).or(index) } else { index };
                set(out, x, y, index.map_or(0, |n| tile_pal.0[usize::from(n & 15)]));
            }
        }
    }
    sprites.sort_by_key(|d| d.foot);
    for drawn in sprites.iter() {
        blit(drawn, (drawn.pos.0 - cx, drawn.pos.1 - cy), out);
    }
}

fn set(out: &mut [u32], x: i32, y: i32, colour: u32) {
    if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
        out[y as usize * WIDTH + x as usize] = colour;
    }
}

/// Draws at a screen position; colour 0 is see-through.
fn blit(drawn: &Drawn, (left, top): (i32, i32), out: &mut [u32]) {
    for (i, &value) in drawn.pixels.iter().enumerate() {
        if value & 15 != 0 {
            let (x, y) = (left + (i % drawn.width) as i32, top + (i / drawn.width) as i32);
            set(out, x, y, drawn.palette.0[usize::from(value & 15)]);
        }
    }
}

/// First digit among the small images.
const DIGITS: usize = 18;

/// How many nodes are left, in the middle at the top; nothing at 0.
pub fn nodes_left(count: u8, small: &[Image], palette: &Palette, out: &mut [u32]) {
    let digits = count.to_string();
    if count == 0 {
        return;
    }
    let left = (WIDTH - digits.len() * 8) / 2;
    for (i, digit) in digits.bytes().enumerate() {
        if let Some(image) = small.get(DIGITS + usize::from(digit - b'0')) {
            blit(&Drawn::image(image, (0, 0), palette), ((left + i * 8) as i32, 4), out);
        }
    }
}

const BAR: u32 = 0x40_E040;
const BAR_EMPTY: u32 = 0x60_2020;

/// A health bar in the top left (`player` 0) or top right corner.
pub fn health_bar(player: usize, health: u8, out: &mut [u32]) {
    const PER_POINT: usize = 3;
    let full = usize::from(PLAYER_HEALTH) * PER_POINT;
    let left = if player == 0 { 4 } else { WIDTH - 4 - full };
    for y in 4..8 {
        for x in 0..full {
            let filled = x < usize::from(health) * PER_POINT;
            out[y * WIDTH + left + x] = if filled { BAR } else { BAR_EMPTY };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same tile everywhere.
    fn plain(tile: u16) -> impl Fn(i32, i32) -> (Option<u16>, Option<u16>) {
        move |_, _| (Some(tile), Some(tile))
    }

    #[test]
    fn sprite_zero_is_transparent() {
        let tiles = [Tile([1; 256])];
        let mut px = [0u8; 1024];
        px[0] = 2;
        let sprite = Sprite(px);
        let tile_pal = Palette(std::array::from_fn(|i| 100 + i as u32));
        let sprite_pal = Palette(std::array::from_fn(|i| 200 + i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        let drawn = Drawn::sprite(&sprite, (10, 20), &sprite_pal);
        frame(plain(0), &tiles, &tile_pal, (0, 0), &mut [drawn], &mut out);
        assert_eq!(out[20 * WIDTH + 10], 202);
        assert_eq!(out[20 * WIDTH + 11], 101);
        assert_eq!(out[WIDTH * HEIGHT - 1], 101);
    }

    #[test]
    fn lower_sprites_cover_higher_ones() {
        let (a, b) = (Sprite([1; 1024]), Sprite([2; 1024]));
        let pal = Palette(std::array::from_fn(|i| i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        let mut both = [
            Drawn::sprite(&a, (0, 10), &pal),
            Drawn::sprite(&b, (0, 0), &pal),
        ];
        frame(plain(0), &[], &pal, (0, 0), &mut both, &mut out);
        assert_eq!((out[0], out[20 * WIDTH]), (2, 1));
    }

    #[test]
    fn pickup_colour_zero_shows_the_floor() {
        let mut tiles = vec![Tile([1; 256]); FIRST_PICKUP + 1];
        tiles[FIRST_PICKUP] = Tile([0; 256]);
        tiles[FIRST_PICKUP].0[0] = 5;
        tiles[2] = Tile([0; 256]);
        let pal = Palette(std::array::from_fn(|i| 100 + i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        // A pickup in the first column, scenery with colour 0 elsewhere.
        let cells = |x, _| (Some(if x == 0 { FIRST_PICKUP as u16 } else { 2 }), Some(1));
        frame(cells, &tiles, &pal, (0, 0), &mut [], &mut out);
        assert_eq!((out[0], out[1], out[16]), (105, 101, 100));
    }

    #[test]
    fn view_may_start_inside_a_tile() {
        let mut tile = Tile([1; 256]);
        tile.0[17] = 7; // row 1, column 1
        let pal = Palette(std::array::from_fn(|i| i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        frame(plain(0), &[tile], &pal, (1, 1), &mut [], &mut out);
        assert_eq!((out[0], out[1], out[16], out[WIDTH * HEIGHT - 1]), (7, 1, 7, 1));
    }

    #[test]
    fn node_count_is_drawn() {
        let small: Vec<Image> = (0..40).map(|n| Image { width: 8, pixels: vec![(n % 16) as u8; 64] }).collect();
        let pal = Palette(std::array::from_fn(|i| i as u32));
        let mut out = vec![0; WIDTH * HEIGHT];
        nodes_left(0, &small, &pal, &mut out);
        assert!(out.iter().all(|&p| p == 0));
        nodes_left(12, &small, &pal, &mut out);
        let row = &out[4 * WIDTH..5 * WIDTH];
        assert_eq!((row[152], row[160]), (19 % 16, 20 % 16));
        assert_eq!(row.iter().filter(|&&p| p != 0).count(), 16);
    }

    #[test]
    fn health_bars_are_drawn() {
        let mut out = vec![0; WIDTH * HEIGHT];
        health_bar(0, 20, &mut out);
        health_bar(1, 10, &mut out);
        let row = &out[5 * WIDTH..6 * WIDTH];
        assert_eq!(row.iter().filter(|&&p| p == BAR).count(), 60 + 30);
        assert_eq!(row.iter().filter(|&&p| p == BAR_EMPTY).count(), 30);
        assert_eq!((row[4], row[WIDTH - 5]), (BAR, BAR_EMPTY));
    }

    #[test]
    fn missing_tiles_and_small_maps_do_not_panic() {
        let two = |x, y| (Some(400).filter(|_| (0..2).contains(&x) && (0..2).contains(&y)), None);
        let sprite = Sprite([3; 1024]);
        let mut out = vec![7; WIDTH * HEIGHT];
        let grey = Palette::grey();
        let drawn = Drawn::sprite(&sprite, (-16, -16), &grey);
        frame(two, &[], &grey, (0, 0), &mut [drawn], &mut out);
        assert_eq!(out[0], 0x33_3333);
        assert_eq!(out[WIDTH * HEIGHT - 1], 0);
    }
}
