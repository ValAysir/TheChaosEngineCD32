//! The computer's character: the same `Input` a person would give.

use crate::path;
use crate::tuning::{FOLLOW_FAR, FOLLOW_NEAR};
use crate::{Control, Input, World};

/// What the partner in seat `player` does this tick.
pub fn think(world: &World, player: usize) -> Input {
    let mut input = Input::default();
    let players = world.players();
    let Some(me) = players.get(player).filter(|p| p.standing()) else {
        return input;
    };
    let Some(leader) = players.iter().find(|p| p.standing() && p.control == Control::Human) else {
        return input;
    };
    let (dx, dy) = (leader.body.x - me.body.x, leader.body.y - me.body.y);
    // Once moving it comes right up; standing, it lets the leader drift a little.
    let slack = if me.body.walking_ticks > 0 { FOLLOW_NEAR } else { FOLLOW_FAR };
    if dx * dx + dy * dy > slack * slack {
        input.walk = path::next_step(world.map(), &me.body, &leader.body);
    }
    input
}
