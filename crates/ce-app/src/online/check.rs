//! GGRS trusts what it gets: a few bytes could make it ask for more memory than there is, which
//! ends the program. So its messages are looked at before it sees them.

use ggrs::Message;
use serde::Deserialize;

/// Presses that are on their way take up four bytes each, and there are at most 128 of them.
const MOST: u64 = 2048;

/// The same as GGRS's own message, which keeps its inside to itself.
#[derive(Deserialize)]
#[allow(dead_code)]
struct Shape {
    magic: u16,
    body: Body,
}

#[derive(Deserialize)]
#[allow(dead_code)]
enum Body {
    SyncRequest(u32),
    SyncReply(u32),
    Input { status: Vec<(bool, i32)>, disconnect: bool, start: i32, ack: i32, bytes: Vec<u8> },
    InputAck(i32),
    QualityReport(i16, u128),
    QualityReply(u128),
    ChecksumReport(u128, i32),
    KeepAlive,
}

/// Runs of bits: whether they are whole, and no longer than they may be.
fn runs(bytes: &[u8]) -> bool {
    let (mut at, mut all) = (0usize, 0u64);
    while at < bytes.len() {
        let (mut value, mut shift) = (0u64, 0);
        loop {
            let Some(&b) = bytes.get(at) else {
                return false;
            };
            at += 1;
            // Nothing allowed here needs more than three of these.
            if shift > 21 {
                return false;
            }
            value |= u64::from(b & 127) << shift;
            shift += 7;
            if b & 128 == 0 {
                break;
            }
        }
        let repeated = value & 1 == 1;
        let length = if repeated { value >> 2 } else { value >> 1 };
        all += length;
        if all > MOST {
            return false;
        }
        if !repeated {
            at += length as usize;
        }
    }
    at == bytes.len()
}

/// A message that GGRS can be given, in a game of so many.
pub fn message(bytes: &[u8], players: usize) -> Option<Message> {
    let shape: Shape = postcard::from_bytes(bytes).ok()?;
    if let Body::Input { status, start, disconnect, bytes, .. } = &shape.body {
        // Ours never says that of itself: it says goodbye instead.
        let sound = status.len() == players && !disconnect && status.iter().all(|s| !s.0) && *start < i32::MAX / 2;
        if !sound || !runs(bytes) {
            return None;
        }
    }
    postcard::from_bytes(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(runs: &[u8]) -> Vec<u8> {
        // Magic; which body; two states; no disconnect; start and ack 0; the bytes.
        [&[1, 2, 2, 0, 0, 0, 0, 0, 0, 0, runs.len() as u8][..], runs].concat()
    }

    fn number(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while n > 127 {
            out.push(n as u8 | 128);
            n >>= 7;
        }
        out.push(n as u8);
        out
    }

    #[test]
    fn claims_of_great_length_are_turned_away() {
        assert!(message(&input(&[]), 2).is_some());
        assert!(message(&input(&number(4 << 2 | 1)), 2).is_some());
        assert!(message(&input(&[8, 1, 2, 3, 4]), 2).is_some());
        assert!(message(&input(&[]), 3).is_none(), "of another game");
        for length in [MOST + 1, 50_000_000, 1 << 40, u64::MAX >> 2] {
            assert!(message(&input(&number(length << 2 | 1)), 2).is_none(), "{length}");
            assert!(message(&input(&number(length << 1)), 2).is_none(), "{length}");
        }
        // Many that are each allowed.
        assert!(message(&input(&number(1000 << 2 | 1).repeat(3)), 2).is_none());
        // Ending in the middle.
        for bad in [&[128][..], &[8, 1, 2], &[255; 20]] {
            assert!(message(&input(bad), 2).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn rubbish_does_no_harm() {
        let mut seed = 1u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % n
        };
        for _ in 0..200_000 {
            let mut bytes = input(&[8, 1, 2, 3, 4]);
            for _ in 0..1 + roll(4) {
                let at = roll(bytes.len());
                bytes[at] = roll(256) as u8;
            }
            message(&bytes, 2);
        }
    }
}
