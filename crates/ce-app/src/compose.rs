//! Builds one frame in memory.

use ce_data::gfx::{Image, Sprite, Tile};
use ce_data::{Palette, FIRST_PICKUP};

/// A page of the story. All pages are this wide, and what is written over a level lies on one as well.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 256;
/// Pages that are one of the original's pictures.
pub const LOW: usize = 200;
const TILE: i32 = 16;
const SPRITE: usize = 32;

/// A picture of any size, 0x00RRGGBB.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
    /// Where drawing counts from.
    origin: (i32, i32),
    /// Whether what is drawn lets half of what was there show through.
    pub faint: bool,
    /// What lies over it in finer dots than its own.
    pub cards: Vec<Card>,
}

/// 0xAARRGGBB; where it lies and how large it is, `plate` says.
pub struct Card {
    pub player: usize,
    pub pixels: Vec<u32>,
    pub faint: bool,
    pub dark: bool,
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Frame {
        Frame { width, height, pixels: vec![0; width * height], origin: (0, 0), faint: false, cards: Vec::new() }
    }

    /// Black, and of this size.
    pub fn clear(&mut self, (width, height): (usize, usize)) {
        self.cards.clear();
        self.pixels.clear();
        self.pixels.resize(width * height, 0);
        (self.width, self.height, self.origin, self.faint) = (width, height, (0, 0), false);
    }

    /// Drawing counts from the frame's own corner.
    pub fn whole(&mut self) {
        self.origin = (0, 0);
    }

    /// Drawing counts from the corner of a page in the middle.
    pub fn page(&mut self) {
        self.origin = ((self.width as i32 - WIDTH as i32) / 2, (self.height as i32 - HEIGHT as i32) / 2);
    }

    /// The same, but the page begins at the top.
    pub fn top(&mut self) {
        self.origin = ((self.width as i32 - WIDTH as i32) / 2, 0);
    }
}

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

/// `view` is the top-left of the picture in map pixels.
/// `cells` gives a map cell and the floor under it, which shows through a pickup.
pub fn frame(
    cells: impl Fn(i32, i32) -> (Option<u16>, Option<u16>),
    tiles: &[Tile],
    tile_pal: &Palette,
    view: (i32, i32),
    sprites: &mut [Drawn],
    out: &mut Frame,
) {
    let (cx, cy) = view;
    let tile = |cell: Option<u16>| cell.and_then(|c| tiles.get(usize::from(c & 0x1FF)));
    for row in cy.div_euclid(TILE)..=(cy + out.height as i32 - 1).div_euclid(TILE) {
        for column in cx.div_euclid(TILE)..=(cx + out.width as i32 - 1).div_euclid(TILE) {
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

pub fn set(out: &mut Frame, x: i32, y: i32, colour: u32) {
    let (x, y) = (x + out.origin.0, y + out.origin.1);
    if (0..out.width as i32).contains(&x) && (0..out.height as i32).contains(&y) {
        let pixel = &mut out.pixels[y as usize * out.width + x as usize];
        *pixel = if out.faint { (*pixel >> 1 & 0x7F_7F7F) + (colour >> 1 & 0x7F_7F7F) } else { colour };
    }
}

/// Draws at a screen position; colour 0 is see-through.
pub fn blit(drawn: &Drawn, (left, top): (i32, i32), out: &mut Frame) {
    for (i, &value) in drawn.pixels.iter().enumerate() {
        if value & 15 != 0 {
            let (x, y) = (left + (i % drawn.width) as i32, top + (i / drawn.width) as i32);
            set(out, x, y, drawn.palette.0[usize::from(value & 15)]);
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
        let mut out = Frame::new(WIDTH, HEIGHT);
        let drawn = Drawn::sprite(&sprite, (10, 20), &sprite_pal);
        frame(plain(0), &tiles, &tile_pal, (0, 0), &mut [drawn], &mut out);
        assert_eq!(out.pixels[20 * WIDTH + 10], 202);
        assert_eq!(out.pixels[20 * WIDTH + 11], 101);
        assert_eq!(out.pixels[WIDTH * HEIGHT - 1], 101);
    }

    #[test]
    fn lower_sprites_cover_higher_ones() {
        let (a, b) = (Sprite([1; 1024]), Sprite([2; 1024]));
        let pal = Palette(std::array::from_fn(|i| i as u32));
        let mut out = Frame::new(WIDTH, HEIGHT);
        let mut both = [
            Drawn::sprite(&a, (0, 10), &pal),
            Drawn::sprite(&b, (0, 0), &pal),
        ];
        frame(plain(0), &[], &pal, (0, 0), &mut both, &mut out);
        assert_eq!((out.pixels[0], out.pixels[20 * WIDTH]), (2, 1));
    }

    #[test]
    fn pickup_colour_zero_shows_the_floor() {
        let mut tiles = vec![Tile([1; 256]); FIRST_PICKUP + 1];
        tiles[FIRST_PICKUP] = Tile([0; 256]);
        tiles[FIRST_PICKUP].0[0] = 5;
        tiles[2] = Tile([0; 256]);
        let pal = Palette(std::array::from_fn(|i| 100 + i as u32));
        let mut out = Frame::new(WIDTH, HEIGHT);
        // A pickup in the first column, scenery with colour 0 elsewhere.
        let cells = |x, _| (Some(if x == 0 { FIRST_PICKUP as u16 } else { 2 }), Some(1));
        frame(cells, &tiles, &pal, (0, 0), &mut [], &mut out);
        assert_eq!((out.pixels[0], out.pixels[1], out.pixels[16]), (105, 101, 100));
    }

    #[test]
    fn view_may_start_inside_a_tile() {
        let mut tile = Tile([1; 256]);
        tile.0[17] = 7; // row 1, column 1
        let pal = Palette(std::array::from_fn(|i| i as u32));
        let mut out = Frame::new(WIDTH, HEIGHT);
        frame(plain(0), &[tile], &pal, (1, 1), &mut [], &mut out);
        assert_eq!((out.pixels[0], out.pixels[1], out.pixels[16], out.pixels[WIDTH * HEIGHT - 1]), (7, 1, 7, 1));
    }

    #[test]
    fn missing_tiles_and_small_maps_do_not_panic() {
        let two = |x, y| (Some(400).filter(|_| (0..2).contains(&x) && (0..2).contains(&y)), None);
        let sprite = Sprite([3; 1024]);
        let mut out = Frame::new(WIDTH, HEIGHT);
        let grey = Palette::grey();
        let drawn = Drawn::sprite(&sprite, (-16, -16), &grey);
        frame(two, &[], &grey, (0, 0), &mut [drawn], &mut out);
        assert_eq!(out.pixels[0], 0x33_3333);
        assert_eq!(out.pixels[WIDTH * HEIGHT - 1], 0);
    }
}
