//! Eight-way input, matching the eight directions the sprites have.

use ce_sim::{Dir8, Input};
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

    pub fn first(&self) -> Option<u32> {
        self.0.keys().next().copied()
    }
}

/// The button for the computer's ability: tapping it uses that, and holding it while pressing
/// "switch" gives him his next one.
#[derive(Default)]
pub struct Orders {
    held: bool,
    switched: bool,
    /// The press of "switch" was for him until it is let go.
    his: bool,
}

impl Orders {
    /// Takes his part out of `mine` and adds it to `order`.
    pub fn read(&mut self, held: bool, mine: &mut Input, order: &mut Input) {
        self.his &= mine.switch;
        if held && mine.switch {
            (self.his, self.switched) = (true, true);
        }
        order.switch = self.his;
        mine.switch &= !self.his;
        if !held {
            order.special |= self.held && !self.switched;
            self.switched = false;
        }
        self.held = held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shoulder and switch, frame by frame: how often each player's ability changes, and orders to use his.
    fn played(frames: &[(bool, bool)]) -> (u32, u32, bool) {
        let (mut orders, mut order, mut last, mut count) = (Orders::default(), Input::default(), [false; 2], [0; 2]);
        for &(held, switch) in frames {
            let mut mine = Input { switch, ..Input::default() };
            orders.read(held, &mut mine, &mut order);
            for (i, now) in [mine.switch, order.switch].into_iter().enumerate() {
                count[i] += u32::from(now && !last[i]);
                last[i] = now;
            }
        }
        (count[0], count[1], order.special)
    }

    #[test]
    fn a_tap_uses_his_ability() {
        assert_eq!(played(&[(true, false), (true, false), (false, false)]), (0, 0, true));
    }

    #[test]
    fn holding_it_switches_his_and_only_his() {
        // Whichever of the two is let go first.
        assert_eq!(played(&[(true, false), (true, true), (false, true), (false, true), (false, false)]), (0, 1, false));
        assert_eq!(played(&[(true, false), (true, true), (true, false), (true, true), (true, false), (false, false)]), (0, 2, false));
        assert_eq!(played(&[(false, true), (false, false)]), (1, 0, false));
    }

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
