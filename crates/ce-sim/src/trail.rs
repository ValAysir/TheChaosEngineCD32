use crate::{Actor, Map, Node};
use std::collections::VecDeque;

/// Cells that monsters look round corners for.
const FAR: u8 = 18;

/// How many cells each place is from the nearest person, on foot.
pub(crate) struct Trail {
    width: i32,
    steps: Vec<u8>,
}

impl Trail {
    pub fn new<'a>(map: &Map, nodes: &[Node], people: impl Iterator<Item = &'a Actor>) -> Trail {
        let (width, height) = (map.pixel_size().0 / 16, map.pixel_size().1 / 16);
        let mut trail = Trail { width, steps: vec![u8::MAX; (width * height * 4) as usize] };
        // Nodes in the way count as visited.
        let mut shut = vec![false; (width * height) as usize];
        for (x, y) in nodes.iter().flat_map(Node::cells) {
            if x >= 0 && y >= 0 && x < width && y < height {
                shut[(y * width + x) as usize] = true;
            }
        }
        let mut todo = VecDeque::new();
        for person in people {
            let (x, y, h) = level(map, person.cell());
            if let Some(i) = trail.index(x, y, h) {
                trail.steps[i] = 0;
                todo.push_back((x, y, h, 0));
            }
        }
        while let Some((x, y, h, n)) = todo.pop_front() {
            if n == FAR {
                continue;
            }
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                let Some(nh) = map.step((x, y), (nx, ny), h) else {
                    continue;
                };
                let Some(i) = trail.index(nx, ny, nh) else {
                    continue;
                };
                if trail.steps[i] == u8::MAX && !shut[(ny * width + nx) as usize] {
                    trail.steps[i] = n + 1;
                    todo.push_back((nx, ny, nh, n + 1));
                }
            }
        }
        trail
    }

    fn index(&self, x: i32, y: i32, h: u8) -> Option<usize> {
        let i = ((y * self.width + x) * 4 + i32::from(h)) as usize;
        (x >= 0 && y >= 0 && x < self.width && i < self.steps.len()).then_some(i)
    }

    /// Steps from here to the nearest person; `None` if there is no way, or too far.
    pub fn from(&self, map: &Map, at: (i32, i32, u8)) -> Option<u8> {
        self.steps_at(level(map, at))
    }

    fn steps_at(&self, (x, y, h): (i32, i32, u8)) -> Option<u8> {
        self.index(x, y, h).map(|i| self.steps[i]).filter(|&n| n != u8::MAX)
    }

    /// The neighbouring cell that is one step nearer.
    pub fn next(&self, map: &Map, at: (i32, i32, u8)) -> Option<(i32, i32)> {
        let (x, y, h) = level(map, at);
        let here = self.steps_at((x, y, h))?;
        [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
            .into_iter()
            .filter_map(|to| Some((self.steps_at((to.0, to.1, map.step((x, y), to, h)?))?, to)))
            .filter(|&(n, _)| n < here)
            .min_by_key(|&(n, _)| n)
            .map(|(_, to)| to)
    }
}

/// Someone on stairs may still have the height they came from; the trail goes by the stairs'.
fn level(map: &Map, (x, y, h): (i32, i32, u8)) -> (i32, i32, u8) {
    let stairs = map.at(x * 16, y * 16).filter(|c| c.kind == 2);
    (x, y, stairs.map_or(h, |c| c.height))
}
