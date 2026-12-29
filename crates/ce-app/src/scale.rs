//! How large the picture is in the window, and how much of a level it shows.

use crate::compose::{LOW, WIDTH};
use ce_sim::tuning::{ROOM, SEEN};

/// The shape in which a level is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shape {
    /// As the window is.
    #[default]
    Auto,
    Wide,
    Tall,
}

impl Shape {
    pub fn next(self) -> Shape {
        match self {
            Shape::Auto => Shape::Wide,
            Shape::Wide => Shape::Tall,
            Shape::Tall => Shape::Auto,
        }
    }

    /// The largest part of a window that has this shape.
    fn within(self, (w, h): (u32, u32)) -> (u32, u32) {
        let of = |a: u32, b: u32| if w / a * b + w % a * b / a <= h { (w, w / a * b + w % a * b / a) } else { (h / b * a + h % b * a / b, h) };
        match self {
            Shape::Auto => (w, h),
            Shape::Wide => of(16, 9),
            Shape::Tall => of(16, 10),
        }
    }
}

/// A picture of this size, each of its pixels shown as `scale` by `scale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub scale: u32,
    pub size: (usize, usize),
}

impl Fit {
    /// Left, top, width and height in the window. What sticks out is cut off evenly.
    pub fn place(&self, (w, h): (u32, u32)) -> (i32, i32, u32, u32) {
        let (across, down) = (self.size.0 as u32 * self.scale, self.size.1 as u32 * self.scale);
        ((w as i32 - across as i32) / 2, (h as i32 - down as i32) / 2, across, down)
    }
}

/// A page has one size, and is shown as large as whole numbers allow.
pub fn page(window: (u32, u32), size: (usize, usize)) -> Fit {
    let scale = (window.0 / size.0 as u32).min(window.1 / size.1 as u32).max(1);
    Fit { scale, size }
}

/// A level shows more or less of itself, so that the window is full; but never less than the
/// part in which people are, nor more than what the rules take for the screen.
pub fn level(window: (u32, u32), shape: Shape) -> Fit {
    let (w, h) = shape.within(window);
    let (most, least) = ((SEEN.0 as u32, SEEN.1 as u32), (ROOM.0 as u32, ROOM.1 as u32));
    let fills = w.div_ceil(most.0).max(h.div_ceil(most.1));
    let fits = (w / least.0).min(h / least.1);
    let scale = fills.min(fits).max(1);
    let part = |window: u32, least: u32, most: u32| window.div_ceil(scale).clamp(least, most) as usize;
    Fit { scale, size: (part(w, least.0, most.0), part(h, least.1, most.1)) }
}

/// Room left for the window's title bar and borders.
const DECORATION: u32 = 48;

/// Size of the opening window, given the desktop area not used by taskbars.
pub fn opening(usable_w: u32, usable_h: u32) -> (u32, u32) {
    let h = usable_h.saturating_sub(DECORATION);
    let Fit { scale, size } = level((usable_w, h), Shape::Wide);
    let full = (size.0 as u32 * scale, size.1 as u32 * scale);
    let least = (WIDTH as u32, LOW as u32);
    (full.0.min(usable_w).max(least.0), full.1.min(h).max(least.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(scale: u32, w: usize, h: usize) -> Fit {
        Fit { scale, size: (w, h) }
    }

    #[test]
    fn a_level_fills_the_usual_screens() {
        assert_eq!(level((1920, 1080), Shape::Auto), fit(4, 480, 270));
        assert_eq!(level((3840, 2160), Shape::Auto), fit(8, 480, 270));
        assert_eq!(level((2560, 1440), Shape::Auto), fit(6, 427, 240));
        assert_eq!(level((1366, 768), Shape::Auto), fit(3, 456, 256));
        let deck = level((1280, 800), Shape::Auto);
        assert_eq!((deck, deck.place((1280, 800))), (fit(3, 427, 267), (0, 0, 1281, 801)));
    }

    #[test]
    fn the_other_shape_leaves_black() {
        assert_eq!(level((1280, 800), Shape::Wide), fit(3, 427, 240));
        assert_eq!(level((1920, 1080), Shape::Tall), fit(4, 432, 270));
        assert_eq!(level((1920, 1080), Shape::Wide), level((1920, 1080), Shape::Auto));
    }

    #[test]
    fn odd_windows_still_show_everybody() {
        for window in [(0, 0), (1, 1), (300, 200), (3440, 1440), (600, 2000), (1024, 768), (7680, 4320), (5120, 1440)] {
            for shape in [Shape::Auto, Shape::Wide, Shape::Tall] {
                let Fit { scale, size: (w, h) } = level(window, shape);
                assert!(scale >= 1 && (424..=480).contains(&w) && (240..=270).contains(&h), "{window:?}");
                assert!(scale == 1 || 424 * scale <= window.0 && 240 * scale <= window.1, "{window:?}");
            }
        }
    }

    #[test]
    fn pages_are_as_large_as_they_can_be() {
        assert_eq!(page((1280, 800), (320, 200)), fit(4, 320, 200));
        assert_eq!(page((1920, 1080), (320, 200)).place((1920, 1080)), (160, 40, 1600, 1000));
        assert_eq!(page((1920, 1080), (320, 256)).scale, 4);
        assert_eq!(page((300, 100), (320, 200)).place((300, 100)), (-10, -50, 320, 200));
        assert_eq!(page((0, 0), (320, 200)).scale, 1);
    }

    #[test]
    fn the_opening_window_fits_the_desktop() {
        assert_eq!(opening(1920, 1040), (1764, 992)); // 1080p less a taskbar
        for desktop in [(1366, 728), (1280, 752), (2560, 1400), (200, 100)] {
            let (w, h) = opening(desktop.0, desktop.1);
            assert!(w <= desktop.0.max(320) && h <= desktop.1.max(200), "{desktop:?} {w} {h}");
        }
    }
}
