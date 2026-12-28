//! Finding a way between cells under the movement rule.

use crate::{Actor, Dir8, Map};
use crate::tuning::BOX;
use std::collections::{BTreeSet, VecDeque};

const TILE: i32 = 16;

fn cell(actor: &Actor) -> (i32, i32) {
    let (x, y) = actor.centre();
    (x.div_euclid(TILE), y.div_euclid(TILE))
}

/// The way to walk this tick to get from one actor to another, by the shortest route.
pub(crate) fn next_step(map: &Map, from: &Actor, to: &Actor) -> Option<Dir8> {
    let (start, goal) = (cell(from), cell(to));
    let next = if start == goal {
        goal
    } else {
        first_cell(map, start, from.height, goal, to.height)?
    };
    // Line the collision box up with that cell, so that it fits through gaps one cell wide.
    let (x, y) = (next.0 * TILE - BOX.0, next.1 * TILE - BOX.1);
    Dir8::toward(x - from.x, y - from.y)
}

/// Breadth-first search; returns the first cell on the way to the goal.
fn first_cell(map: &Map, start: (i32, i32), height: u8, goal: (i32, i32), goal_height: u8) -> Option<(i32, i32)> {
    let mut visited = BTreeSet::from([(start, height)]);
    let mut queue = VecDeque::from([(start, height, None)]);
    while let Some((at, height, first)) = queue.pop_front() {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (at.0 + dx, at.1 + dy);
            let Some(h) = map.enter(next.0 * TILE, next.1 * TILE, height) else {
                continue;
            };
            let first = first.or(Some(next));
            if next == goal && h == goal_height {
                return first;
            }
            if visited.insert((next, h)) {
                queue.push_back((next, h, first));
            }
        }
    }
    None
}
