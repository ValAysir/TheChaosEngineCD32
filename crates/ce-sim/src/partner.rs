//! The computer's character: the same `Input` a person would give.

use crate::node::clear_of;
use crate::path;
use crate::tuning::{
    self, APART, BULLET_SPEED, FOLLOW_BEHIND, FOLLOW_FAR, FOLLOW_NEAR, FORESIGHT, KEEP_UP, LINE_SLACK, SIGHT, TETHER, WALK_SPEED, WIDE_SLACK,
    WISER_SIGHT,
};
use crate::monster::heading;
use crate::{Actor, Control, Dir8, Input, Player, World};
use ce_data::pickups::Effect;
use std::ops::RangeInclusive;

/// Directions to try, in eighths of a turn: the wanted one first, the opposite last.
const TURNS: [usize; 8] = [0, 1, 7, 2, 6, 3, 5, 4];
/// Things in a wall look out of it: their middle is this far behind its edge at most.
const IN_WALL: i32 = 24;

/// Sideways offsets at which a shot fired across, or up and down, still lands.
const ACROSS: RangeInclusive<i32> = -6..=8;
const DOWN: RangeInclusive<i32> = -7..=8;

/// Something to shoot at.
struct Target {
    dx: i32,
    dy: i32,
    /// How much wall there may be in front of its middle.
    wall: i32,
    /// Where it is going, in half pixels per tick.
    goes: (i32, i32),
    slow: bool,
}

impl Target {
    fn far(&self) -> i32 {
        self.dx.abs().max(self.dy.abs())
    }

    /// Where it will be when a shot gets there.
    fn ahead(&self) -> (i32, i32) {
        let ticks = self.far() / BULLET_SPEED;
        let ticks = if self.slow { ticks * i32::from(tuning::EASY_PACE.0) / i32::from(tuning::EASY_PACE.1) } else { ticks };
        (self.dx + self.goes.0 * ticks / 2, self.dy + self.goes.1 * ticks / 2)
    }

    /// The nearest direction to something that walks, if it is not far beside that.
    fn roughly(&self) -> Option<Dir8> {
        let (x, y) = (self.dx.abs(), self.dy.abs());
        let beside = x.min(y).min((x - y).abs());
        heading(self.dx, self.dy).filter(|_| self.goes != (0, 0) && beside <= WIDE_SLACK)
    }
}

impl World {
    /// Whether this one can do what it is told.
    pub(crate) fn obeys(&self, i: usize) -> bool {
        self.players().get(i).is_some_and(|p| p.standing() && p.control == Control::Partner)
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
    let wisdom = world.wisdom(player);
    let sight = SIGHT + WISER_SIGHT * i32::from(wisdom);
    let near = |t: &Target| {
        let Target { dx, dy, wall, .. } = *t;
        dx * dx + dy * dy <= sight * sight && in_sight(world, me.body.height, (mx, my), dx, dy, wall)
    };
    let monsters = world.monsters().iter().filter(|m| m.can_be_hit() && !m.sealed() && !m.is_beyond(me.body.height)).map(|m| Target {
        dx: m.body.centre().0 - mx,
        dy: m.body.centre().1 - my,
        wall: if m.moves() { 0 } else { IN_WALL },
        goes: if m.moves() && !(world.frozen() && m.freezes()) { m.goes() } else { (0, 0) },
        slow: m.slow,
    });
    let mut targets: Vec<Target> = monsters.filter(near).collect();
    if targets.is_empty() {
        let nodes = world.nodes().iter().filter(|n| !n.active() && !n.is_beyond(me.body.height)).map(|n| n.centre());
        targets = nodes.map(|(x, y)| Target { dx: x - mx, dy: y - my, wall: 0, goes: (0, 0), slow: false }).filter(near).collect();
    }
    // The computer's other characters, as offsets, too.
    let others: Vec<(usize, (i32, i32))> = (0..players.len())
        .filter(|&i| i != player && world.obeys(i))
        .map(|i| (i, players[i].body.centre()))
        .map(|(i, (x, y))| (i, (x - mx, y - my)))
        .collect();
    // What is nearer to one of them is his, unless there is nothing else.
    let his = |dx: i32, dy: i32| others.iter().any(|&(i, (x, y))| ((dx - x).pow(2) + (dy - y).pow(2), i) < (dx * dx + dy * dy, player));
    targets.sort_by_key(|t| (his(t.dx, t.dy), t.dx * t.dx + t.dy * t.dy, t.dx, t.dy));
    // The wise shoot at where something will be. After that comes what may yet walk into a shot.
    let clear = |dir: Dir8, t: &Target| clear(world, me.body.height, (mx, my), dir, t.far() - t.wall);
    let there = |t: &Target| if wisdom >= FORESIGHT { t.ahead() } else { (t.dx, t.dy) };
    let aimed = |t: &Target| {
        let (dx, dy) = there(t);
        on_a_line(dx, dy).filter(|&dir| clear(dir, t))
    };
    let shot = targets.iter().find_map(aimed);
    let sure = shot.is_some();
    let shot = shot.or_else(|| targets.iter().find_map(|t| t.roughly().filter(|&dir| clear(dir, t))));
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
    // With something to fight it may range further, though less if the person goes on; otherwise
    // it keeps close.
    let slack = match (targets.is_empty(), me.body.walking_ticks > 0) {
        (false, _) if leader.body.walking_ticks > 0 => KEEP_UP,
        (false, _) => TETHER,
        (true, true) => FOLLOW_NEAR + behind,
        (true, false) => FOLLOW_FAR + behind,
    };
    let fetch = to_food(world, player, &leader.body, &others).or_else(|| to_a_coin(world, player, &leader.body, &others));
    if fetch.is_some() {
        input.walk = fetch;
    } else if dx * dx + dy * dy > slack * slack {
        input.walk = path::next_step(world.map(), world.nodes(), &me.body, &leader.body);
    } else if !sure {
        input.walk = targets.iter().find_map(|t| {
            let (dx, dy) = there(t);
            let step = line_up(dx, dy)?;
            let mut trial = me.body.clone();
            trial.walk_while(world.map(), step, WALK_SPEED, |from, to| clear_of(world.nodes(), from, to));
            let (nx, ny) = (leader.body.x - trial.x, leader.body.y - trial.y);
            // Not onto the place of somebody who was there first.
            let taken = others.iter().filter(|o| o.0 < player).any(|&(_, (x, y))| {
                let after = (x - (trial.x - me.body.x), y - (trial.y - me.body.y));
                after.0.abs().max(after.1.abs()) < APART
            });
            // Only if it can move that way, and never so far that it would have to come back.
            let moved = (trial.x, trial.y) != (me.body.x, me.body.y);
            (moved && !taken && nx * nx + ny * ny <= slack * slack).then_some(step)
        });
        if let Some(dir) = room_of_its_own(world, player, (dx, dy), &others) {
            input.walk = Some(dir);
        }
    }
    if let Some(way) = out_of_the_beams(world, &me.body, input.walk) {
        input.walk = way;
    }
    input
}

/// Where to go, if anywhere, when the last boss's lines would soon come where this way leads.
fn out_of_the_beams(world: &World, me: &Actor, walk: Option<Dir8>) -> Option<Option<Dir8>> {
    let him = world.monsters().iter().find(|m| !m.beams().is_empty())?;
    // Ticks until it is touched, going that way.
    let lasts = |way: Option<Dir8>| {
        let mut trial = me.clone();
        let ticks = (0..tuning::LOOKS_AHEAD).step_by(2).find(|&t| {
            if let Some(way) = way.filter(|_| t > 0) {
                trial.walk_while(world.map(), way, 2 * WALK_SPEED, |from, to| clear_of(world.nodes(), from, to));
            }
            him.beam_will_touch(trial.centre(), t)
        });
        ticks.unwrap_or(tuning::LOOKS_AHEAD)
    };
    if lasts(walk) == tuning::LOOKS_AHEAD {
        return None;
    }
    let ways = Dir8::ALL.map(Some).into_iter().chain([None]);
    // Of ways that are as good the first.
    ways.rev().max_by_key(|&way| lasts(way))
}

/// The way to the nearest coin that is worth going for.
fn to_a_coin(world: &World, player: usize, lead: &Actor, others: &[(usize, (i32, i32))]) -> Option<Dir8> {
    let coins = world.coins().iter().map(|c| (c.x, c.y, c.ticks.into())).collect();
    to_fetch(world, player, lead, others, coins, tuning::COIN_CELLS)
}

/// The way to food, if this one is hurt and no person needs it more.
fn to_food(world: &World, player: usize, lead: &Actor, others: &[(usize, (i32, i32))]) -> Option<Dir8> {
    let all = world.players();
    let hurt = |p: &Player| p.health < p.most;
    let me = &all[player];
    // People come first, unless they are better off and it is getting serious here.
    let spare = |p: &Player| {
        let worse = u32::from(me.health) * u32::from(p.most) < u32::from(p.health) * u32::from(me.most);
        !hurt(p) || worse && me.health <= me.most / 2
    };
    if !hurt(me) || !all.iter().filter(|p| p.standing() && p.control == Control::Human).all(spare) {
        return None;
    }
    let (cx, cy, _) = me.body.cell();
    let far = (tuning::FOOD_CELLS + usize::from(world.wisdom(player))) as i32;
    let cells = (cy - far..=cy + far).flat_map(|y| (cx - far..=cx + far).map(move |x| (x, y)));
    let food = cells.filter(|&(x, y)| {
        world.scenery.pickup(world.map(), x, y).is_some_and(|kind| matches!(kind.effect, Effect::Food(_)))
    });
    let food = food.map(|(x, y)| (x * 16 + 8, y * 16 + 8, u32::MAX)).collect();
    // Whoever is not hurt does not want it.
    let others: Vec<_> = others.iter().copied().filter(|&(i, _)| hurt(&all[i])).collect();
    to_fetch(world, player, lead, &others, food, tuning::FOOD_CELLS)
}

/// The way to the nearest of these places, given with the ticks that are left to get there.
/// A wiser partner goes some cells further than these, and keeps clear of danger.
fn to_fetch(
    world: &World,
    player: usize,
    lead: &Actor,
    others: &[(usize, (i32, i32))],
    places: Vec<(i32, i32, u32)>,
    cells: usize,
) -> Option<Dir8> {
    let me = &world.players()[player].body;
    let (mx, my) = me.centre();
    let wisdom = world.wisdom(player);
    let most = cells + usize::from(wisdom);
    let danger = tuning::COIN_DANGER * i32::from(wisdom);
    let apart = if lead.walking_ticks > 0 { tuning::COIN_ON_THE_WAY } else { tuning::COIN_FROM_PERSON };
    let (lx, ly) = lead.centre();
    let far = |x: i32, y: i32| (x - mx).pow(2) + (y - my).pow(2);
    let mut places: Vec<_> = places
        .into_iter()
        .filter(|&(x, y, _)| ((x - mx).abs() + (y - my).abs()) as usize <= (most + 1) * 16)
        .filter(|&(x, y, _)| (x - lx).abs() <= apart.0 && (y - ly).abs() <= apart.1)
        // The other one is nearer.
        .filter(|&(x, y, _)| others.iter().all(|&(i, (ox, oy))| (far(x - ox, y - oy), i) > (far(x, y), player)))
        .filter(|&(x, y, _)| !world.monsters().iter().any(|m| m.endangers((x, y), danger)))
        .collect();
    places.sort_by_key(|&(x, y, _)| (far(x, y), x, y));
    places.into_iter().take(3).find_map(|(x, y, ticks)| {
        // Two cells wide, it can stand over it with either half: rather with the nearer one.
        let (left, row) = ((x - 8).div_euclid(16), y.div_euclid(16));
        let cell = x.div_euclid(16);
        let stand = |column: i32| me.on_cell(world.map(), column, row);
        let mut there = stand(left);
        if world.map().fits(&there).is_none() {
            there = stand(2 * cell - 1 - left);
        }
        world.map().settle(&mut there);
        // Out of reach from there, it would go back and forth for it.
        let (cx, cy) = there.centre();
        if (x - cx).abs() >= tuning::COIN_REACH.0 || (y - cy).abs() >= tuning::COIN_REACH.1 {
            return None;
        }
        let (way, cells) = path::route(world.map(), world.nodes(), me, &there, most)?;
        // It must still be there by then.
        way.filter(|_| ((cells as i32 * 16 / WALK_SPEED) as u32) < ticks)
    })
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
    input.switch |= std::mem::take(&mut order.switch);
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
