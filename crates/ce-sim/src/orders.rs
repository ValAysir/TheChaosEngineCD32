//! What a person tells the computer to do.

use crate::{Dir8, Input};

/// The button for the computer's ability: tapping it uses that, and holding it while pressing
/// "switch" gives him his next one.
#[derive(Debug, Clone, Default, Hash)]
pub(crate) struct Orders {
    held: bool,
    switched: bool,
    /// The press of "switch" was for him until it is let go.
    his: bool,
}

impl Orders {
    /// Takes his part out of `mine` and adds it to `order`.
    pub(crate) fn read(&mut self, held: bool, mine: &mut Input, order: &mut Input) {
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

/// A pad that is pressed one way at a time.
#[derive(Debug, Clone, Copy, Default, Hash)]
pub(crate) struct Pad(Option<Dir8>);

impl Pad {
    /// The way that has just been pressed. A thumb that slips to a corner has pressed nothing new.
    pub(crate) fn pressed(&mut self, now: Option<Dir8>) -> Option<Dir8> {
        if now.is_some_and(|way| way.index() % 2 == 1) {
            return None;
        }
        let before = std::mem::replace(&mut self.0, now);
        now.filter(|_| now != before)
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
}
