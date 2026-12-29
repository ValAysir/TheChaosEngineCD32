//! Playing with someone at another machine.

pub mod check;
pub mod entry;
pub mod handover;
pub mod link;
pub mod lobby;
pub mod session;
pub mod together;

/// The rules of this build, as a number.
pub fn rules() -> u64 {
    env!("CE_RULES").parse().unwrap_or(0)
}
