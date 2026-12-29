//! The computer's character: the same `Input` a person would give.

use crate::node::clear_of;
use crate::path;
use crate::tuning::{APART, FOLLOW_BEHIND, FOLLOW_FAR, FOLLOW_NEAR, LINE_SLACK, SIGHT, TETHER, WALK_SPEED, WISER_SIGHT};
use std::ops::RangeInclusive;
use crate::{Control, Dir8, Input, World};

/// Directions to try, in eighths of a turn: the wanted one first, the opposite last.
const TURNS: [usize; 8] = [0, 1, 7, 2, 6, 3, 5, 4];
/// Things in a wall look out of it: their middle is this far behind its edge at most.
const IN_WALL: i32 = 24;

/// Sideways offsets at which a shot fired across, or up and down, still lands.
const ACROSS: RangeInclusive<i32> = -6..=8;
const DOWN: RangeInclusive<i32> = -7..=8;

impl World {
    /// Whether this one can do what it is told.
    pub(crate) fn obeys(&self, i: usize) -> bool {
        self.players().get(i).is_some_and(|p| p.standing() && p.control == Control::Partner)
    }

    /// Which of the computer's characters an order from player `by` goes to: the nearest who has
    /// special power, or the nearest at all.
    pub fn ordered(&self, by: usize) -> Option<usize> {
        let (x, y) = self.players().get(by)?.body.centre();
        (0..self.players().len()).filter(|&i| self.obeys(i)).min_by_key(|&i| {
            let p = &self.players()[i];
            let (dx, dy) = (p.body.centre().0 - x, p.body.centre().1 - y);
            (p.special == 0, dx * dx + dy * dy, i)
        })
    }
}

/// What the partner in seat `player` does this tick.
pub fn think(world: &World, player: usize) -> Input {
    let mut input = Input::default();
    let players = world.players();
    let Some(me) = players.get(player).filter(|p| p.standing()) else {
        return input;
    };
    let leader = players.iter().find(|p| p.standing() && p.control == Control::Human);

    // Monsters in range that it can see, nearest first, as offsets between centres.
    let (mx, my) = me.body.centre();
    let sight = SIGHT + WISER_SIGHT * i32::from(world.wisdom(player));
    // The third number is how much wall there may be in front of the target's middle.
    let near = |dx: i32, dy: i32, wall: i32| {
        dx * dx + dy * dy <= sight * sight && in_sight(world, me.body.height, (mx, my), dx, dy, wall)
    };
    let mut targets: Vec<(i32, i32, i32)> = world
        .monsters()
        .iter()
        .filter(|m| m.can_be_hit())
        .map(|m| (m.body.centre().0 - mx, m.body.centre().1 - my, if m.moves() { 0 } else { IN_WALL }))
        .filter(|&(dx, dy, wall)| near(dx, dy, wall))
        .collect();
    if targets.is_empty() {
        let nodes = world.nodes().iter().filter(|n| !n.active()).map(|n| n.centre());
        targets = nodes.map(|(x, y)| (x - mx, y - my, 0)).filter(|&(dx, dy, wall)| near(dx, dy, wall)).collect();
    }
    // The computer's other characters, as offsets, too.
    let others: Vec<(usize, (i32, i32))> = (0..players.len())
        .filter(|&i| i != player && world.obeys(i))
        .map(|i| (i, players[i].body.centre()))
        .map(|(i, (x, y))| (i, (x - mx, y - my)))
        .collect();
    // What is nearer to one of them is his, unless there is nothing else.
    let his = |dx: i32, dy: i32| others.iter().any(|&(i, (x, y))| ((dx - x).pow(2) + (dy - y).pow(2), i) < (dx * dx + dy * dy, player));
    targets.sort_by_key(|&(dx, dy, _)| (his(dx, dy), dx * dx + dy * dy, dx, dy));
    let shot = targets.iter().find_map(|&(dx, dy, wall)| {
        let dir = on_a_line(dx, dy)?;
        clear(world, me.body.height, (mx, my), dir, dx.abs().max(dy.abs()) - wall).then_some(dir)
    });
    input.special = world.in_trouble(player);
    if let Some(dir) = shot {
        input.aim = Some(dir);
        input.fire = true;
    }

    let Some(leader) = leader else {
        return input;
    };
    let (dx, dy) = (leader.body.x - me.body.x, leader.body.y - me.body.y);
    // The second in line keeps further back, so that they do not walk in each other.
    let behind = if others.iter().any(|&(i, _)| i < player) { FOLLOW_BEHIND } else { 0 };
    // With something to fight it may range further; otherwise it keeps close.
    let slack = match (targets.is_empty(), me.body.walking_ticks > 0) {
        (false, _) => TETHER,
        (true, true) => FOLLOW_NEAR + behind,
        (true, false) => FOLLOW_FAR + behind,
    };
    if dx * dx + dy * dy > slack * slack {
        input.walk = path::next_step(world.map(), world.nodes(), &me.body, &leader.body);
    } else if shot.is_none() {
        input.walk = targets.iter().find_map(|&(tx, ty, _)| {
            let step = line_up(tx, ty)?;
            let mut trial = me.body.clone();
            trial.walk_while(world.map(), step, WALK_SPEED, |from, to| clear_of(world.nodes(), from, to));
            let (nx, ny) = (leader.body.x - trial.x, leader.body.y - trial.y);
            // Not onto the place of somebody who was there first.
            let taken = others.iter().filter(|o| o.0 < player).any(|&(_, (x, y))| {
                let after = (x - (trial.x - me.body.x), y - (trial.y - me.body.y));
                after.0.abs().max(after.1.abs()) < APART
            });
            // Only if it can move that way, and never further out than the tether.
            let moved = (trial.x, trial.y) != (me.body.x, me.body.y);
            (moved && !taken && nx * nx + ny * ny <= TETHER * TETHER).then_some(step)
        });
        if let Some(dir) = room_of_its_own(world, player, (dx, dy), &others) {
            input.walk = Some(dir);
        }
    }
    input
}

/// Three get in each other's way. The way out of the shoes of the person or of the computer's
/// other character, to where nobody stands; nothing if there is room already, or none at all.
fn room_of_its_own(world: &World, player: usize, lead: (i32, i32), others: &[(usize, (i32, i32))]) -> Option<Dir8> {
    if world.players().len() < 3 {
        return None;
    }
    let near = |(x, y): (i32, i32)| x.abs().max(y.abs()) < APART;
    // Of the two the second one moves.
    let ahead = others.iter().filter(|o| o.0 < player).map(|o| o.1);
    let (x, y) = ahead.chain([lead]).find(|&o| near(o))?;
    let me = &world.players()[player].body;
    let away = Dir8::toward(-x, -y).unwrap_or(Dir8::W);
    (0..8).map(|n| Dir8::ALL[(away.index() + TURNS[n]) % 8]).find(|&dir| {
        let mut trial = me.clone();
        trial.walk_while(world.map(), dir, APART, |from, to| clear_of(world.nodes(), from, to));
        let (tx, ty) = (trial.x - me.x, trial.y - me.y);
        others.iter().map(|o| o.1).chain([lead]).all(|(x, y)| !near((x - tx, y - ty)))
    })
}

/// Adds what a person has told the computer to do. An order waits until it counts as a new press.
pub fn obey(world: &World, player: usize, input: &mut Input, order: &mut Input) {
    let held = world.players().get(player).is_some_and(|p| p.held[0]);
    if order.special && !held {
        (input.special, order.special) = (true, false);
    }
    input.switch |= order.switch;
}

/// Whether a shot could pass from here to that offset.
fn in_sight(world: &World, height: u8, from: (i32, i32), dx: i32, dy: i32, wall: i32) -> bool {
    let far = dx.abs().max(dy.abs()).max(1);
    (0..=far - wall).all(|i| !world.map().stops_shot(from.0 + dx * i / far, from.1 + dy * i / far, height))
}

/// The firing direction that would hit something at this offset. A monster's hit box
/// is not centred on its middle, so the sideways limits differ from side to side.
fn on_a_line(dx: i32, dy: i32) -> Option<Dir8> {
    let (x, y) = if ACROSS.contains(&dy) {
        (dx, 0)
    } else if DOWN.contains(&dx) {
        (0, dy)
    } else if (dx.abs() - dy.abs()).abs() <= LINE_SLACK {
        (dx, dy)
    } else {
        return None;
    };
    Dir8::toward(x, y)
}

/// The shortest walk that brings an offset onto a firing line.
fn line_up(dx: i32, dy: i32) -> Option<Dir8> {
    let diagonal = (dx.abs() - dy.abs()).abs();
    if dy.abs() <= dx.abs() && dy.abs() <= diagonal {
        Dir8::toward(0, dy)
    } else if dx.abs() <= diagonal {
        Dir8::toward(dx, 0)
    } else if dx.abs() > dy.abs() {
        Dir8::toward(dx, 0)
    } else {
        Dir8::toward(0, dy)
    }
}

/// Whether a bullet could travel this far without meeting a wall.
fn clear(world: &World, height: u8, from: (i32, i32), dir: Dir8, distance: i32) -> bool {
    let (sx, sy) = dir.step();
    (0..=distance).all(|d| !world.map().stops_shot(from.0 + sx * d, from.1 + sy * d, height))
}
