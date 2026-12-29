use crate::tuning::{MAX_APART, SEEN};
use crate::{Control, Player, World};

/// Half a sprite, to aim at its middle.
const MIDDLE: i32 = 16;

impl World {
    /// Top-left of what counts as the screen, in map pixels.
    pub fn view(&self) -> (i32, i32) {
        self.view_of(SEEN)
    }

    /// Top-left of a picture of this size: everybody is in the middle, unless the map ends there.
    pub fn view_of(&self, size: (i32, i32)) -> (i32, i32) {
        let standing = |control| self.players().iter().filter(move |p| p.standing() && p.control == control);
        let mut focus: Vec<&Player> = standing(Control::Human).collect();
        if focus.is_empty() {
            focus = standing(Control::Partner).collect();
        }
        if focus.is_empty() {
            // The game is over; stay with the last to fall.
            focus = self.players().get(self.last_fallen).into_iter().collect();
        }
        let (map_w, map_h) = self.map().pixel_size();
        let along = |at: fn(&Player) -> i32, view: i32, map: i32| {
            let low = focus.iter().map(|p| at(p)).min().unwrap_or(0);
            let high = focus.iter().map(|p| at(p)).max().unwrap_or(0);
            ((low + high) / 2 + MIDDLE - view / 2).clamp(0, (map - view).max(0))
        };
        (along(|p| p.body.x, size.0, map_w), along(|p| p.body.y, size.1, map_h))
    }
}

/// Whether moving from `from` to `to` keeps within a screen of `other`, or at least closes in.
pub(crate) fn keeps_together(from: (i32, i32), to: (i32, i32), other: (i32, i32)) -> bool {
    let ok = |from: i32, to: i32, other: i32, max: i32| (to - other).abs() <= max.max((from - other).abs());
    ok(from.0, to.0, other.0, MAX_APART.0) && ok(from.1, to.1, other.1, MAX_APART.1)
}
