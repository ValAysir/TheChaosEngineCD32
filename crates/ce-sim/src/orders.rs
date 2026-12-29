//! What a person tells the computer to do.

use crate::Dir8;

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
