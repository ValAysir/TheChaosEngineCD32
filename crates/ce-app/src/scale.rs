//! Where the 320x256 frame goes in the window.

use crate::compose::{HEIGHT, WIDTH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// Largest whole-number scale that fits, centred. Below 1x the frame is cropped.
pub fn fit(win_w: u32, win_h: u32) -> Option<Viewport> {
    if win_w == 0 || win_h == 0 {
        return None;
    }
    let scale = (win_w / WIDTH as u32).min(win_h / HEIGHT as u32).max(1);
    let (w, h) = (WIDTH as u32 * scale, HEIGHT as u32 * scale);
    Some(Viewport { x: (win_w as i32 - w as i32) / 2, y: (win_h as i32 - h as i32) / 2, w, h })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp(x: i32, y: i32, w: u32, h: u32) -> Option<Viewport> {
        Some(Viewport { x, y, w, h })
    }

    #[test]
    fn whole_number_scaling() {
        assert_eq!(fit(1920, 1080), vp(320, 28, 1280, 1024));
        assert_eq!(fit(320, 256), vp(0, 0, 320, 256));
        assert_eq!(fit(300, 200), vp(-10, -28, 320, 256)); // cropped, 1x
        assert_eq!(fit(0, 0), None);
        assert_eq!(fit(800, 0), None);
    }
}
