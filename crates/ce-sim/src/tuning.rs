//! Numbers to adjust by playing.

/// Collision box inside the 32x32 sprite: left, top, width, height.
pub const BOX: (i32, i32, i32, i32) = (8, 16, 16, 14);
/// Player pixels per tick.
pub const WALK_SPEED: i32 = 2;
/// Ticks each frame of the walk cycle is shown.
pub const STEP_TICKS: u32 = 6;
/// Bullet pixels per tick, and how many ticks one lasts.
pub const BULLET_SPEED: i32 = 6;
pub const BULLET_LIFE: u8 = 40;
/// Ticks between shots, and how long the muzzle flash shows.
pub const RELOAD: u8 = 10;
pub const FLASH: u8 = 3;
/// How far in front of the box centre a bullet starts.
pub const MUZZLE: i32 = 12;
/// Monsters: pixels per tick, hits to kill, and how close wakes one.
pub const MONSTER_SPEED: i32 = 1;
pub const MONSTER_HEALTH: u8 = 3;
pub const WAKE_DISTANCE: i32 = 160;
/// Stamina and lives when nothing else is said, and ticks of safety after a touch.
pub const STAMINA: u8 = 20;
pub const LIVES: u8 = 3;
/// The most lives and special power that one character can hold.
pub const MOST_LIVES: u8 = 31;
pub const MOST_SPECIAL: u8 = 6;
pub const IMMUNITY: u8 = 25;
/// Players: most at once, how far apart a newcomer appears, and grace after returning.
pub const MAX_PLAYERS: usize = 3;
pub const BESIDE: i32 = 20;
pub const RETURN_GRACE: u8 = 100;
/// The shared screen above the status panel, and the furthest two people may be apart on it.
pub const VIEW: (i32, i32) = (320, 232);
pub const MAX_APART: (i32, i32) = (288, 200);
/// The partner starts after the player beyond the far distance and stops inside the near one.
pub const FOLLOW_FAR: i32 = 64;
pub const FOLLOW_NEAR: i32 = 40;
/// Ticks a partner may be off screen before it is brought back.
pub const LOST_TICKS: u8 = 150;
/// The partner sees this far, counts this much sideways error as on target,
/// and will go this far from the player to get a shot.
pub const SIGHT: i32 = 160;
pub const LINE_SLACK: i32 = 8;
pub const TETHER: i32 = 96;
/// Top of a node's foot, from the top of its sprite. The foot is as deep as a person's box.
pub const NODE_FOOT: i32 = 34;
/// From the middle of an arrival point to the first character's sprite.
pub const ARRIVE: (i32, i32) = (-32, -24);
