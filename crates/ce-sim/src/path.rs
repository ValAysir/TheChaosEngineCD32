//! Finding a way between cells under the movement rule.

use crate::node::{clear_of, Node};
use crate::{Actor, Dir8, Map};
use crate::tuning::{BOX, WALK_SPEED};
use std::collections::{BTreeSet, VecDeque};

const TILE: i32 = 16;

fn cell(actor: &Actor) -> (i32, i32) {
    let (x, y) = actor.centre();
    (x.div_euclid(TILE), y.div_euclid(TILE))
}

/// The way to walk this tick to get from one actor to another, by the shortest route.
/// Nodes that still stand are gone round.
pub(crate) fn next_step(map: &Map, nodes: &[Node], from: &Actor, to: &Actor) -> Option<Dir8> {
    let (start, goal) = (cell(from), cell(to));
    let shut: BTreeSet<_> = nodes.iter().flat_map(Node::cells).collect();
    let next = if start == goal {
        goal
    } else {
        first_cell(map, &shut, start, from.height, goal, to.height)?
    };
    // Line the collision box up with that cell, so that it fits through gaps one cell wide.
    let (x, y) = (next.0 * TILE - BOX.0, next.1 * TILE - BOX.1);
    steer(map, nodes, from, x - from.x, y - from.y)
}

/// The direction for an offset. Steps are two pixels, so one pixel of error on an axis
/// is left alone, unless walking straight would then catch on something.
fn steer(map: &Map, nodes: &[Node], from: &Actor, dx: i32, dy: i32) -> Option<Dir8> {
    let ignore_one = |v: i32| if v.abs() <= 1 { 0 } else { v };
    if let Some(dir) = Dir8::toward(ignore_one(dx), ignore_one(dy)) {
        let mut trial = from.clone();
        trial.walk_while(map, dir, WALK_SPEED, |from, to| clear_of(nodes, from, to));
        let (sx, sy) = dir.step();
        if (trial.x, trial.y) == (from.x + sx * WALK_SPEED, from.y + sy * WALK_SPEED) {
            return Some(dir);
        }
    }
    Dir8::toward(dx, dy)
}

/// Breadth-first search; returns the first cell on the way to the goal.
fn first_cell(
    map: &Map,
    shut: &BTreeSet<(i32, i32)>,
    start: (i32, i32),
    height: u8,
    goal: (i32, i32),
    goal_height: u8,
) -> Option<(i32, i32)> {
    let mut visited = BTreeSet::from([(start, height)]);
    let mut queue = VecDeque::from([(start, height, None)]);
    while let Some((at, height, first)) = queue.pop_front() {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (at.0 + dx, at.1 + dy);
            if shut.contains(&next) && next != goal {
                continue;
            }
            let Some(h) = map.step(at, next, height) else {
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
