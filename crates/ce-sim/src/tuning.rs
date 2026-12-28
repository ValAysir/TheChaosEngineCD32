//! Numbers to adjust by playing.

/// Collision box inside the 32x32 sprite: left, top, width, height.
pub const BOX: (i32, i32, i32, i32) = (8, 16, 16, 14);
/// Player pixels per tick.
pub const WALK_SPEED: i32 = 2;
/// Ticks each frame of the walk cycle is shown.
pub const STEP_TICKS: u32 = 6;
