//! Eight-way input, matching the eight directions the sprites have.

use std::collections::BTreeMap;

const DEAD_ZONE: f64 = 8000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir8 {
    E,
    SE,
    S,
    SW,
    W,
    NW,
    N,
    NE,
}

impl Dir8 {
    /// Unit step, y downwards.
    pub fn step(self) -> (i32, i32) {
        use Dir8::*;
        match self {
            E => (1, 0),
            SE => (1, 1),
            S => (0, 1),
            SW => (-1, 1),
            W => (-1, 0),
            NW => (-1, -1),
            N => (0, -1),
            NE => (1, -1),
        }
    }
}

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

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.0.values()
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
        assert_eq!(pads.values().count(), 0);
        pads.insert(2, "replugged");
        assert_eq!(pads.values().collect::<Vec<_>>(), [&"replugged"]);
    }
}
