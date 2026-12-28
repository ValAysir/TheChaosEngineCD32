//! Which device drives which player. Player 2 is the computer unless a device has joined;
//! everything else drives player 1.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Pad(u32),
    Keyboard,
}

#[derive(Debug, Default)]
pub struct Seats {
    second: Option<Device>,
}

impl Seats {
    /// Whether a person, not the computer, has the second character.
    pub fn two_people(&self) -> bool {
        self.second.is_some()
    }

    /// The player (0 or 1) a device drives.
    pub fn owner(&self, device: Device) -> usize {
        usize::from(self.second == Some(device))
    }

    /// Whether Start on this controller pauses the game, rather than joining or leaving:
    /// it does for player 1's, which is any but player 2's once two people play.
    pub fn pauses(&self, id: u32, first_pad: Option<u32>) -> bool {
        self.owner(Device::Pad(id)) == 0 && (self.two_people() || first_pad == Some(id))
    }

    /// Start or Enter on a device: join as player 2, or leave. `first_pad` is the
    /// controller player 1 would use. Returns whether anything changed.
    pub fn toggle(&mut self, device: Device, first_pad: Option<u32>) -> bool {
        // Player 1 must be left with something to play with.
        let spare = match device {
            Device::Pad(id) => first_pad != Some(id),
            Device::Keyboard => first_pad.is_some(),
        };
        match self.second {
            Some(second) if second == device => self.second = None,
            None if spare => self.second = Some(device),
            _ => return false,
        }
        true
    }

    /// A controller went away. Returns whether it was player 2's.
    pub fn unplugged(&mut self, id: u32) -> bool {
        let theirs = self.second == Some(Device::Pad(id));
        if theirs {
            self.second = None;
        }
        theirs
    }
}

/// The next of `count` characters that the other player is not using.
pub fn next_character(current: usize, other: usize, count: usize) -> usize {
    let next = (current + 1) % count;
    if next == other {
        (next + 1) % count
    } else {
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_pauses_for_player_one_only() {
        let mut seats = Seats::default();
        assert!(seats.pauses(1, Some(1)) && !seats.pauses(2, Some(1)));
        seats.toggle(Device::Pad(2), Some(1));
        assert!(seats.pauses(1, Some(1)) && !seats.pauses(2, Some(1)));
        // Player 1's controller drops out and comes back with a new number.
        assert!(!seats.unplugged(1));
        assert!(seats.pauses(3, Some(2)) && !seats.pauses(2, Some(2)));
        assert!(seats.toggle(Device::Pad(2), Some(2)), "player 2 can still leave");
    }

    #[test]
    fn second_pad_joins_as_player_two() {
        let mut seats = Seats::default();
        assert!(!seats.toggle(Device::Pad(1), Some(1)), "player 1's own controller cannot join");
        assert!(seats.toggle(Device::Pad(2), Some(1)));
        assert_eq!((seats.owner(Device::Pad(1)), seats.owner(Device::Pad(2)), seats.owner(Device::Keyboard)), (0, 1, 0));
        assert!(!seats.toggle(Device::Pad(3), Some(1)), "the seat is taken");
        assert!(seats.toggle(Device::Pad(2), Some(1)));
        assert!(!seats.two_people());
    }

    #[test]
    fn unplugged_pad_hands_character_to_partner() {
        let mut seats = Seats::default();
        seats.toggle(Device::Pad(2), Some(1));
        assert!(!seats.unplugged(1));
        assert!(seats.unplugged(2));
        assert!(!seats.two_people());
    }

    #[test]
    fn keyboard_can_be_player_two() {
        let mut seats = Seats::default();
        assert!(!seats.toggle(Device::Keyboard, None), "player 1 would have nothing to play with");
        assert!(seats.toggle(Device::Keyboard, Some(1)));
        assert_eq!((seats.owner(Device::Keyboard), seats.owner(Device::Pad(1))), (1, 0));
    }

    #[test]
    fn characters_never_match() {
        assert_eq!(next_character(0, 1, 6), 2);
        assert_eq!(next_character(5, 0, 6), 1);
        assert_eq!(next_character(2, 4, 6), 3);
    }
}
