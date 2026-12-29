//! When one of three goes, the other two go on together. They tell each other up to which tick
//! they have everybody's presses, and pass on what the other one lacks: so both come to the same
//! tick, from which they begin anew without the lost one.

use super::session::{Seat, Wire};
use serde::{Deserialize, Serialize};

/// Ticks of presses that are told: more than two machines can be apart.
pub const TOLD: usize = 40;

/// What one says who has lost somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Words {
    /// How many times this has happened before.
    pub epoch: u8,
    /// Said to one who seems not to have heard it, after it was settled: it wants no answer.
    pub again: bool,
    /// Those who are to go on, a bit for each seat.
    pub stay: u8,
    /// Those who chose to go.
    pub chose: u8,
    /// The last tick for which the presses of all are known, and the presses up to there: those of
    /// every player of this epoch in turn, tick by tick.
    pub last: i32,
    pub wires: Vec<Wire>,
}

impl Words {
    pub fn write(&self) -> Vec<u8> {
        postcard::to_stdvec(self).unwrap_or_default()
    }

    /// Only if they can be meant for a game of so many players.
    pub fn read(bytes: &[u8], players: usize) -> Option<Words> {
        let words: Words = postcard::from_bytes(bytes).ok()?;
        let whole = words.wires.len() % players.max(1) == 0 && words.wires.len() <= TOLD * players;
        (whole && words.last >= -1 && words.last < i32::MAX / 2 && words.stay < 8 && words.chose < 8).then_some(words)
    }

    /// The presses of one tick.
    pub fn tick(&self, tick: i32, players: usize) -> Option<&[Wire]> {
        let ago = usize::try_from(self.last.checked_sub(tick)?).ok()?;
        let end = self.wires.len().checked_sub(ago.checked_mul(players)?)?;
        self.wires.get(end.checked_sub(players)?..end)
    }
}

pub fn has(mask: u8, seat: Seat) -> bool {
    mask >> seat & 1 == 1
}

pub fn mask(seats: impl IntoIterator<Item = Seat>) -> u8 {
    seats.into_iter().fold(0, |all, s| all | 1 << s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ce_sim::{Input, Press};

    fn wire(fire: bool) -> Wire {
        Wire::new(&Press { input: Input { fire, ..Input::default() }, ..Press::default() })
    }

    #[test]
    fn a_tick_is_found_from_the_end() {
        let (o, x) = (wire(false), wire(true));
        let words = Words { epoch: 0, again: false, stay: 3, chose: 0, last: 9, wires: vec![o, o, o, x, x, o] };
        assert_eq!(Words::read(&words.write(), 2), Some(words.clone()));
        assert_eq!((words.tick(9, 2), words.tick(8, 2), words.tick(7, 2)), (Some(&[x, o][..]), Some(&[o, x][..]), Some(&[o, o][..])));
        assert_eq!((words.tick(6, 2), words.tick(10, 2), words.tick(i32::MIN, 2)), (None, None, None));
    }

    #[test]
    fn what_cannot_be_is_turned_away() {
        let words = Words { epoch: 0, again: false, stay: 3, chose: 0, last: 9, wires: vec![wire(true); 6] };
        assert!(Words::read(&words.write(), 4).is_none(), "not whole ticks");
        for bad in [Words { last: -2, ..words.clone() }, Words { stay: 9, ..words.clone() }, Words { wires: vec![wire(true); 200], ..words.clone() }] {
            assert!(Words::read(&bad.write(), 2).is_none(), "{bad:?}");
        }
        let bytes = words.write();
        let mut seed = 1u32;
        for _ in 0..100_000 {
            let mut bytes = bytes.clone();
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let at = (seed >> 16) as usize % bytes.len();
            bytes[at] = (seed >> 8) as u8;
            if let Some(w) = Words::read(&bytes, 3) {
                (-50..50).for_each(|n| assert!(w.tick(w.last.wrapping_add(n), 3).is_none_or(|t| t.len() == 3)));
            }
        }
    }
}
