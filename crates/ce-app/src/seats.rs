//! Which device drives which player. The computer has every character but the first until a
//! device has joined for it; everything else drives player 1.

use ce_sim::{Control, Few};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Pad(u32),
    Keyboard,
}

/// Players besides the first.
const OTHERS: usize = 2;

#[derive(Debug, Default)]
pub struct Seats {
    others: [Option<Device>; OTHERS],
}

impl Seats {
    /// Who plays each of so many characters.
    pub fn controls(&self, count: usize) -> Few<Control> {
        Few::from_fn(count, |i| match i.checked_sub(1).map(|n| self.others[n]) {
            Some(None) => Control::Partner,
            _ => Control::Human,
        })
    }

    /// The player a device drives, counted from 0.
    pub fn owner(&self, device: Device) -> usize {
        self.others.iter().position(|&o| o == Some(device)).map_or(0, |n| n + 1)
    }

    /// Whether Start on this controller pauses the game, rather than joining or leaving: it does
    /// for player 1's, `first_pad`, and for one that finds no place among so many characters.
    pub fn pauses(&self, id: u32, first_pad: Option<u32>, count: usize) -> bool {
        self.owner(Device::Pad(id)) == 0 && (first_pad == Some(id) || self.free(count).is_none())
    }

    fn free(&self, count: usize) -> Option<usize> {
        self.others[..(count - 1).min(OTHERS)].iter().position(Option::is_none)
    }

    /// Start or Enter on a device: join in the first free place, or leave. `first_pad` is the
    /// controller player 1 would use. Returns which player that is, and whether they are there now.
    pub fn toggle(&mut self, device: Device, first_pad: Option<u32>, count: usize) -> Option<(usize, bool)> {
        let own = self.owner(device);
        if own > 0 {
            self.others[own - 1] = None;
            return Some((own, false));
        }
        // Player 1 must be left with something to play with.
        let spare = match device {
            Device::Pad(id) => first_pad != Some(id),
            Device::Keyboard => first_pad.is_some(),
        };
        let place = self.free(count).filter(|_| spare)?;
        self.others[place] = Some(device);
        Some((place + 1, true))
    }

    /// A controller went away. Returns the player who had it, if that was not the first.
    pub fn unplugged(&mut self, id: u32) -> Option<usize> {
        let own = self.owner(Device::Pad(id));
        own.checked_sub(1).map(|n| {
            self.others[n] = None;
            own
        })
    }

    /// Whether a second player is here.
    pub fn two(&self) -> bool {
        self.others[0].is_some()
    }

    #[cfg(test)]
    pub fn any(&self) -> bool {
        self.others.iter().any(Option::is_some)
    }

    /// Nobody has a place beyond so many characters.
    pub fn at_most(&mut self, count: usize) {
        self.others.iter_mut().skip(count - 1).for_each(|o| *o = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Control::{Human, Partner};
    use Device::{Keyboard, Pad};

    #[test]
    fn start_pauses_for_player_one_only() {
        let mut seats = Seats::default();
        assert!(seats.pauses(1, Some(1), 2) && !seats.pauses(2, Some(1), 2));
        seats.toggle(Pad(2), Some(1), 2);
        assert!(seats.pauses(1, Some(1), 2) && !seats.pauses(2, Some(1), 2));
        // Another one would find no place; with three characters it would.
        assert!(seats.pauses(3, Some(1), 2) && !seats.pauses(3, Some(1), 3));
        // Player 1's controller drops out and comes back with a new number.
        assert_eq!(seats.unplugged(1), None);
        assert!(seats.pauses(3, Some(3), 3) && !seats.pauses(2, Some(3), 3));
        assert_eq!(seats.toggle(Pad(2), None, 2), Some((1, false)), "player 2 can still leave");
    }

    #[test]
    fn others_join_in_the_first_free_place() {
        let mut seats = Seats::default();
        assert_eq!(seats.toggle(Pad(1), Some(1), 3), None, "player 1's own controller cannot join");
        assert_eq!(seats.toggle(Pad(2), Some(1), 3), Some((1, true)));
        assert_eq!(seats.controls(3), [Human, Human, Partner]);
        assert_eq!(seats.toggle(Keyboard, Some(1), 3), Some((2, true)));
        assert_eq!([Pad(1), Pad(2), Keyboard, Pad(9)].map(|d| seats.owner(d)), [0, 1, 2, 0]);
        assert_eq!(seats.toggle(Pad(3), Some(1), 3), None, "every place is taken");
        // The second one leaves: the third stays the third.
        assert_eq!(seats.toggle(Pad(2), Some(1), 3), Some((1, false)));
        assert_eq!((seats.controls(3), seats.owner(Keyboard)), ([Human, Partner, Human].into(), 2));
        assert_eq!(seats.toggle(Pad(3), Some(1), 3), Some((1, true)));
        assert_eq!(seats.controls(2), [Human, Human]);
    }

    #[test]
    fn with_two_characters_there_is_one_place() {
        let mut seats = Seats::default();
        seats.toggle(Pad(2), Some(1), 2);
        assert_eq!(seats.toggle(Pad(3), Some(1), 2), None);
        seats.toggle(Pad(3), Some(1), 3);
        seats.at_most(2);
        assert_eq!((seats.owner(Pad(2)), seats.owner(Pad(3))), (1, 0));
    }

    #[test]
    fn unplugged_pad_hands_character_to_partner() {
        let mut seats = Seats::default();
        seats.toggle(Pad(2), Some(1), 3);
        seats.toggle(Pad(3), Some(1), 3);
        assert_eq!((seats.unplugged(1), seats.unplugged(2)), (None, Some(1)));
        assert_eq!(seats.controls(3), [Human, Partner, Human]);
    }

    #[test]
    fn the_keyboard_can_join() {
        let mut seats = Seats::default();
        assert_eq!(seats.toggle(Keyboard, None, 2), None, "player 1 would have nothing to play with");
        assert_eq!(seats.toggle(Keyboard, Some(1), 2), Some((1, true)));
        assert_eq!((seats.owner(Keyboard), seats.owner(Pad(1))), (1, 0));
    }
}
