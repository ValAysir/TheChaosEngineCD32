//! Eight-way input, matching the eight directions the sprites have.

use ce_sim::Dir8;
use std::collections::BTreeMap;

const DEAD_ZONE: f64 = 8000.0;

/// Stick position to direction, y downwards as SDL reports it.
pub fn dir8(x: i16, y: i16) -> Option<Dir8> {
    use Dir8::*;
    let (x, y) = (f64::from(x), f64::from(y));
    if x.hypot(y) < DEAD_ZONE {
        return None;
    }
    let octant = (y.atan2(x) / std::f64::consts::FRAC_PI_4).round() as i32;
    Some([E, SE, S, SW, W, NW, N, NE][octant.rem_euclid(8) as usize])
}

/// Connected controllers, by joystick instance id.
pub struct Pads<T>(BTreeMap<u32, T>);

impl<T> Default for Pads<T> {
    fn default() -> Self {
        Pads(BTreeMap::new())
    }
}

impl<T> Pads<T> {
    pub fn insert(&mut self, id: u32, pad: T) {
        self.0.insert(id, pad);
    }

    pub fn remove(&mut self, id: u32) {
        self.0.remove(&id);
    }

    /// Oldest connection first.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> {
        self.0.iter().map(|(&id, pad)| (id, pad))
    }

    /// The oldest of those that pass.
    pub fn first(&self, which: impl Fn(u32) -> bool) -> Option<u32> {
        self.0.keys().copied().find(|&id| which(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_to_eight_directions() {
        assert_eq!(dir8(0, 0), None);
        assert_eq!(dir8(5000, 5000), None);
        assert_eq!(dir8(32767, 0), Some(Dir8::E));
        assert_eq!(dir8(23000, -23000), Some(Dir8::NE));
        assert_eq!(dir8(0, 32767), Some(Dir8::S));
        assert_eq!(dir8(i16::MIN, 0), Some(Dir8::W));
        assert_eq!(dir8(i16::MIN, i16::MIN), Some(Dir8::NW));
    }

    #[test]
    fn a_replugged_controller_drives_again() {
        let mut pads = Pads::default();
        pads.insert(1, "first");
        pads.remove(1);
        assert_eq!(pads.iter().count(), 0);
        pads.insert(2, "replugged");
        assert_eq!(pads.iter().collect::<Vec<_>>(), [(2, &"replugged")]);
    }
}
