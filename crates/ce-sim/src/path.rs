//! Finding a way between cells under the movement rule.

use crate::node::{clear_of, Node};
use crate::{Actor, Dir8, Map};
use crate::tuning::WALK_SPEED;
use std::collections::{BTreeSet, VecDeque};

/// The way to walk this tick to get from one actor to another, by the shortest route.
/// Nodes that still stand are gone round.
pub(crate) fn next_step(map: &Map, nodes: &[Node], from: &Actor, to: &Actor) -> Option<Dir8> {
    route(map, nodes, from, to, usize::MAX)?.0
}

/// The same, with how many cells it is, if it is no more than `most`.
pub(crate) fn route(map: &Map, nodes: &[Node], from: &Actor, to: &Actor, most: usize) -> Option<(Option<Dir8>, usize)> {
    let ((sx, sy, _), (gx, gy, _)) = (from.cell(), to.cell());
    let (start, goal) = ((sx, sy), (gx, gy));
    // Where it would stand in a node's foot.
    let around = |n: &Node| n.cells().flat_map(|(x, y)| [(x - 1, y), (x, y)]).collect::<Vec<_>>();
    let stands = |&(x, y): &(i32, i32)| from.on_cell(map, x, y);
    let inside = |n: &Node| around(n).into_iter().filter(|c| n.blocks((stands(c).x, stands(c).y))).collect::<Vec<_>>();
    let shut: BTreeSet<_> = nodes.iter().flat_map(inside).collect();
    let (next, cells) = if start == goal {
        (goal, 0)
    } else {
        first_cell(map, from.wide, &shut, start, from.height, goal, to.height, most)?
    };
    // Line the collision box up with that cell, so that it fits through gaps one cell wide.
    let on = from.on_cell(map, next.0, next.1);
    Some((steer(map, nodes, from, on.x - from.x, on.y - from.y), cells))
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

/// Breadth-first search; returns the first cell on the way to the goal, and how far that is.
fn first_cell(
    map: &Map,
    wide: bool,
    shut: &BTreeSet<(i32, i32)>,
    start: (i32, i32),
    height: u8,
    goal: (i32, i32),
    goal_height: u8,
    most: usize,
) -> Option<((i32, i32), usize)> {
    let mut visited = BTreeSet::from([(start, height)]);
    let mut queue = VecDeque::from([(start, height, None, 0)]);
    while let Some((at, height, first, cells)) = queue.pop_front() {
        if cells == most {
            break;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (at.0 + dx, at.1 + dy);
            if shut.contains(&next) && next != goal {
                continue;
            }
            let Some(h) = map.stride(wide, at, next, height) else {
                continue;
            };
            let first = first.or(Some(next));
            if next == goal && h == goal_height {
                return Some((first?, cells + 1));
            }
            if visited.insert((next, h)) {
                queue.push_back((next, h, first, cells + 1));
            }
        }
    }
    None
}
