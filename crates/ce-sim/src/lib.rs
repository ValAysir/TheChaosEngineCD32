//! Game state and rules. Integers only, no clocks, no SDL: the same inputs give the same world.

mod actor;
mod bullet;
mod dir;
mod map;
mod monster;
mod node;
pub mod partner;
mod path;
mod player;
mod scenery;
mod view;
pub mod tuning;

pub use actor::Actor;
pub use bullet::Bullet;
pub use dir::Dir8;
pub use map::Map;
pub use monster::Monster;
pub use node::Node;
pub use player::{Control, Player};

use ce_data::contents::{Contents, Exit, NODE};
use ce_data::level::Level;
use scenery::{Scenery, Target};
use std::collections::BTreeSet;

/// One player's controls for one tick.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    pub walk: Option<Dir8>,
    pub aim: Option<Dir8>,
    pub fire: bool,
    pub lock: bool,
}

#[derive(Debug, Clone)]
pub struct World {
    map: Map,
    players: Vec<Player>,
    bullets: Vec<Bullet>,
    monsters: Vec<Monster>,
    /// Everything as first placed, for starting the level again.
    start: (i32, i32),
    spawned: Vec<Monster>,
    nodes: Vec<Node>,
    scenery: Scenery,
    /// Set when somebody has left by an exit; nothing moves after that.
    finished: Option<Exit>,
    deaths: u32,
}

impl World {
    /// One human player on a bare map; `start` is their sprite's top-left.
    pub fn new(map: Map, start: (i32, i32)) -> World {
        let (scenery, _) = Scenery::new(&Level::new(0, 0, 0, Vec::new()), 'A', Contents::default(), 0);
        World::with(map, scenery, start)
    }

    /// One human player arriving on a level by one of its entrances.
    pub fn open(level: &Level, letter: char, contents: Contents, entrance: usize) -> World {
        let (scenery, map) = Scenery::new(level, letter, contents, entrance);
        let start = scenery.start(entrance);
        let mut world = World::with(map, scenery, start);
        world.map.settle(&mut world.players[0].body);
        world.place_objects();
        world.changed();
        world
    }

    fn with(map: Map, scenery: Scenery, start: (i32, i32)) -> World {
        let players = vec![Player::new(Actor::new(&map, start), Control::Human)];
        World {
            map,
            players,
            bullets: Vec::new(),
            monsters: Vec::new(),
            start,
            spawned: Vec::new(),
            nodes: Vec::new(),
            scenery,
            finished: None,
            deaths: 0,
        }
    }

    /// Nodes, and for now the same monster for everything else.
    fn place_objects(&mut self) {
        let contents = self.scenery.contents.clone();
        self.nodes = contents.objects.iter().filter(|o| o.kind == NODE).map(Node::new).collect();
        // Without health it is part of the machinery, not a monster.
        for object in contents.objects.iter().filter(|o| o.kind != NODE && o.health > 0) {
            let mut monster = Monster::new(&self.map, object.x.into(), object.y.into());
            monster.event = object.event.into();
            self.map.settle(&mut monster.body);
            self.spawned.push(monster.clone());
            self.monsters.push(monster);
        }
    }

    /// What lies under a pickup.
    pub fn floor(&self, x: i32, y: i32) -> Option<u16> {
        self.scenery.floor(x, y)
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Nodes still to activate before the next way out opens.
    pub fn nodes_left(&self) -> u8 {
        self.scenery.nodes_left(self.active_nodes())
    }

    /// Where to go next, once somebody has left by an exit.
    pub fn finished(&self) -> Option<Exit> {
        self.finished
    }

    fn active_nodes(&self) -> u8 {
        self.nodes.iter().filter(|n| n.active()).count() as u8
    }

    /// Opens what the active nodes allow, and frees anyone caught in changed scenery.
    fn changed(&mut self) {
        let active = self.active_nodes();
        self.scenery.open_exits(&mut self.map, active);
        let players = self.players.iter_mut().map(|p| &mut p.body);
        for body in players.chain(self.monsters.iter_mut().map(|m| &mut m.body)) {
            self.map.settle(body);
        }
    }

    fn raise(&mut self, event: u16) {
        self.raise_by(event, None);
    }

    /// `by` is the player who set it off, if someone in particular did.
    fn raise_by(&mut self, event: u16, by: Option<usize>) {
        if self.scenery.raise(&mut self.map, event) {
            self.changed();
            self.reunite(by);
        }
    }

    /// Ways can close for good, so nobody is left on the far side of one from a person.
    fn reunite(&mut self, by: Option<usize>) {
        let person = |p: &Player| p.standing() && p.control == Control::Human;
        let chosen = by.filter(|&i| person(&self.players[i]));
        let Some(lead) = chosen.or_else(|| self.players.iter().position(person)) else {
            return;
        };
        let lead = self.players[lead].body.clone();
        let area = self.map.walkable(BTreeSet::from([lead.cell()]));
        for p in self.players.iter_mut().filter(|p| p.standing()) {
            if !area.contains(&p.body.cell()) {
                p.body = player::beside(&self.map, &lead);
                p.away = 0;
            }
        }
    }

    pub(crate) fn hit_node(&mut self, i: usize) {
        let node = &mut self.nodes[i];
        node.health = node.health.saturating_sub(1);
        if node.active() {
            let event = node.event;
            self.raise(event);
            self.changed();
        }
    }

    fn hit_target(&mut self, target: Target) {
        if let Some(event) = self.scenery.hit(&mut self.map, target) {
            self.raise(event);
            self.changed();
        }
    }

    /// Takes the dead off the level and raises their events.
    fn bury(&mut self) {
        let dead: Vec<u16> = self.monsters.iter().filter(|m| m.health == 0).map(|m| m.event).collect();
        self.monsters.retain(|m| m.health > 0);
        for event in dead {
            self.raise(event);
        }
    }

    /// Keys and triggers under everyone's feet.
    fn tread(&mut self) {
        for i in 0..self.players.len() {
            if !self.players[i].standing() {
                continue;
            }
            let person = self.players[i].control == Control::Human;
            for (x, y) in cells_under(&self.players[i].body, (0, 0)) {
                // The computer fetches keys, but as in the original it never sets off
                // a hidden trigger: that could shut a way that people still need.
                if !person && !Scenery::is_key(&self.map, x, y) {
                    continue;
                }
                if let Some(event) = self.scenery.tread(&mut self.map, x, y) {
                    self.raise_by(event, Some(i));
                }
            }
        }
    }

    /// Whether this walk leads through an open doorway. Only people leave; the computer follows.
    fn leave(&mut self, i: usize, dir: Dir8) {
        if self.players[i].control != Control::Human {
            return;
        }
        let ahead = cells_under(&self.players[i].body, dir.step());
        let Some(exit) = ahead.into_iter().find_map(|(x, y)| self.scenery.exit_at(&self.map, x, y)) else {
            return;
        };
        if exit.level != self.scenery.letter {
            self.finished = Some(exit);
            return;
        }
        // A teleporter: the level stays as it is.
        let entrance = usize::from(exit.entrance);
        self.scenery.arrive(entrance);
        let mut first = Actor::new(&self.map, self.scenery.start(entrance));
        self.map.settle(&mut first);
        for (n, p) in self.players.iter_mut().filter(|p| p.standing()).enumerate() {
            let facing = p.body.facing;
            p.body = Actor { facing, ..if n == 0 { first.clone() } else { player::beside(&self.map, &first) } };
            p.away = 0;
            first = p.body.clone();
        }
        self.bullets.clear();
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn players(&self) -> &[Player] {
        &self.players
    }

    /// Adds a player beside the first one still standing; `None` when the game is full.
    pub fn add_player(&mut self, control: Control) -> Option<usize> {
        if self.players.len() >= tuning::MAX_PLAYERS {
            return None;
        }
        let other = self.anchor(None).unwrap_or(&self.players[0]);
        let body = player::beside(&self.map, &other.body);
        self.players.push(Player::new(body, control));
        Some(self.players.len() - 1)
    }

    /// The last player cannot be removed.
    pub fn remove_player(&mut self, index: usize) {
        if self.players.len() > 1 && index < self.players.len() {
            self.players.remove(index);
            if self.players.iter().all(|p| !p.standing()) {
                self.restart();
            }
        }
    }

    pub fn set_control(&mut self, index: usize, control: Control) {
        let Some(player) = self.players.get_mut(index) else {
            return;
        };
        player.control = control;
        if control == Control::Human {
            self.gather(index);
        }
    }

    /// One tick. `inputs[i]` drives player `i`; missing ones do nothing.
    pub fn step(&mut self, inputs: &[Input]) {
        if self.finished.is_some() {
            return;
        }
        for i in 0..self.players.len() {
            let input = inputs.get(i).copied().unwrap_or_default();
            if self.players[i].standing() {
                self.drive(i, input);
                if let Some(dir) = input.walk {
                    self.leave(i, dir);
                }
            }
        }
        if self.finished.is_some() {
            return;
        }
        self.tread();
        for node in self.nodes.iter_mut().filter(|n| n.active()) {
            node.age = node.age.saturating_add(1);
        }
        for monster in &mut self.monsters {
            let (mx, my) = monster.body.centre();
            let nearest = self.players.iter().filter(|p| p.standing()).min_by_key(|p| {
                let (x, y) = p.body.centre();
                (x - mx).pow(2) + (y - my).pow(2)
            });
            if let Some(player) = nearest {
                monster.advance(&self.map, &player.body);
            }
        }
        let (map, monsters, nodes) = (&self.map, &mut self.monsters, &self.nodes);
        let (mut node_hits, mut thing_hits) = (Vec::new(), Vec::new());
        let scenery = &self.scenery;
        self.bullets.retain_mut(|b| {
            if !b.advance(map) {
                thing_hits.extend(scenery.target(map, b.x, b.y, b.height));
                return false;
            }
            if let Some(m) = monsters.iter_mut().find(|m| m.health > 0 && m.is_hit(b.x, b.y)) {
                m.health -= 1;
                return false;
            }
            let node = nodes.iter().position(|n| n.is_hit(b.x, b.y));
            node_hits.extend(node);
            node.is_none()
        });
        for i in node_hits {
            // The second of two hits may find it already active.
            if !self.nodes[i].active() {
                self.hit_node(i);
            }
        }
        for target in thing_hits {
            self.hit_target(target);
        }
        self.bury();
        for i in 0..self.players.len() {
            if self.players[i].standing() {
                self.players[i].reload = self.players[i].reload.saturating_sub(1);
                if self.players[i].firing && self.players[i].reload == 0 {
                    self.shoot(i);
                }
            }
        }
        self.hurt_and_revive();
        self.fetch_lost_partners();
    }

    /// Brings a newcomer within a screen of the others.
    fn gather(&mut self, i: usize) {
        let here = (self.players[i].body.x, self.players[i].body.y);
        let Some(other) = self.anchor(Some(i)).filter(|p| p.control == Control::Human) else {
            return;
        };
        let there = (other.body.x, other.body.y);
        if !view::keeps_together(there, here, there) {
            self.players[i].body = player::beside(&self.map, &other.body);
        }
    }

    /// The first person still playing, else anyone still playing; to appear beside.
    fn anchor(&self, not: Option<usize>) -> Option<&Player> {
        let others = || self.players.iter().enumerate().filter(move |&(j, p)| Some(j) != not && p.standing());
        let human = others().find(|(_, p)| p.control == Control::Human);
        human.or_else(|| others().next()).map(|(_, p)| p)
    }

    fn drive(&mut self, i: usize, input: Input) {
        // People share a screen; the computer is never waited for.
        let together: Vec<(i32, i32)> = self
            .players
            .iter()
            .enumerate()
            .filter(|&(j, p)| j != i && p.standing() && p.control == Control::Human)
            .filter(|_| self.players[i].control == Control::Human)
            .map(|(_, p)| (p.body.x, p.body.y))
            .collect();
        let nodes = &self.nodes;
        let player = &mut self.players[i];
        player.firing = input.fire;
        if !input.lock {
            if let Some(dir) = input.aim.or(input.walk) {
                player.body.facing = dir;
            }
        }
        match input.walk {
            Some(dir) => {
                player.body.walk_while(&self.map, dir, tuning::WALK_SPEED, |from, to| {
                    together.iter().all(|&other| view::keeps_together(from, to, other))
                        && node::clear_of(nodes, from, to)
                });
                player.body.walking_ticks = player.body.walking_ticks.wrapping_add(1);
            }
            None => player.body.walking_ticks = 0,
        }
    }

    fn hurt_and_revive(&mut self) {
        let mut fell = [false; tuning::MAX_PLAYERS];
        for (player, fell) in self.players.iter_mut().zip(&mut fell) {
            if !player.standing() {
                continue;
            }
            player.immune = player.immune.saturating_sub(1);
            if player.immune == 0 && self.monsters.iter().any(|m| m.touches(&player.body)) {
                player.immune = tuning::IMMUNITY;
                player.health -= 1;
                if player.health == 0 {
                    player.out = tuning::OUT_TICKS;
                    player.firing = false;
                    player.body.walking_ticks = 0;
                    *fell = true;
                }
            }
        }
        if self.players.iter().all(|p| !p.standing()) {
            self.restart();
            return;
        }
        for (i, fell) in fell.into_iter().enumerate().take(self.players.len()) {
            if self.players[i].standing() || fell {
                continue;
            }
            self.players[i].out -= 1;
            if self.players[i].out == 0 {
                self.revive(i);
            }
        }
    }

    /// The manual: a partner left off screen reappears near player 1 after about three seconds.
    fn fetch_lost_partners(&mut self) {
        let (vx, vy) = self.view();
        for i in 0..self.players.len() {
            let p = &self.players[i];
            let on_screen = (p.body.x + 32 > vx && p.body.x < vx + tuning::VIEW.0)
                && (p.body.y + 32 > vy && p.body.y < vy + tuning::VIEW.1);
            if p.control != Control::Partner || !p.standing() || on_screen {
                self.players[i].away = 0;
                continue;
            }
            self.players[i].away += 1;
            if self.players[i].away >= tuning::LOST_TICKS {
                if let Some(other) = self.anchor(Some(i)) {
                    let body = player::beside(&self.map, &other.body);
                    self.players[i].body = body;
                    self.players[i].away = 0;
                }
            }
        }
    }

    /// Back beside someone who is still playing.
    fn revive(&mut self, i: usize) {
        let Some(other) = self.anchor(Some(i)) else {
            return;
        };
        let body = player::beside(&self.map, &other.body);
        let control = self.players[i].control;
        self.players[i] = Player { immune: tuning::RETURN_GRACE, ..Player::new(body, control) };
    }

    pub fn bullets(&self) -> &[Bullet] {
        &self.bullets
    }

    fn shoot(&mut self, i: usize) {
        self.players[i].reload = tuning::RELOAD;
        let body = &self.players[i].body;
        let (cx, cy) = body.centre();
        let (dx, dy) = body.facing.step();
        let (dir, height) = (body.facing, body.height);
        let (x, y) = (cx + dx * tuning::MUZZLE, cy + dy * tuning::MUZZLE);
        // A monster closer than the muzzle would otherwise be shot straight past.
        let reach: Vec<_> = (0..=tuning::MUZZLE)
            .map(|d| (cx + dx * d, cy + dy * d))
            .take_while(|&(px, py)| !self.map.stops_shot(px, py, height))
            .collect();
        let monster = reach.iter().find_map(|&(px, py)| self.monsters.iter().position(|m| m.is_hit(px, py)));
        let node = reach.iter().find_map(|&(px, py)| self.nodes.iter().position(|n| n.is_hit(px, py)));
        if let Some(i) = monster {
            self.monsters[i].health -= 1;
            self.bury();
        } else if let Some(i) = node {
            self.hit_node(i);
        } else if let Some(target) = self.scenery.target(&self.map, x, y, height) {
            self.hit_target(target);
        } else if !self.map.stops_shot(x, y, height) {
            self.bullets.push(Bullet { x, y, dir, height, life: tuning::BULLET_LIFE });
        }
    }

    /// Places a monster with its sprite top-left at `x`, `y`.
    pub fn add_monster(&mut self, x: i32, y: i32) {
        let monster = Monster::new(&self.map, x, y);
        self.spawned.push(monster.clone());
        self.monsters.push(monster);
    }

    pub fn monsters(&self) -> &[Monster] {
        &self.monsters
    }

    /// Starts the level again, for when the way on has been lost.
    pub fn start_again(&mut self) {
        self.restart();
        self.deaths -= 1;
    }

    pub fn deaths(&self) -> u32 {
        self.deaths
    }

    fn restart(&mut self) {
        if !self.scenery.contents.starts.is_empty() {
            self.map = self.scenery.reset();
        }
        for (node, object) in self.nodes.iter_mut().zip(self.scenery.contents.objects.iter().filter(|o| o.kind == NODE)) {
            *node = Node::new(object);
        }
        let mut first = Actor::new(&self.map, self.start);
        self.map.settle(&mut first);
        for (i, player) in self.players.iter_mut().enumerate() {
            let body = if i == 0 { first.clone() } else { player::beside(&self.map, &first) };
            *player = Player { immune: tuning::RETURN_GRACE, ..Player::new(body, player.control) };
            first = player.body.clone();
        }
        self.monsters.clone_from(&self.spawned);
        self.bullets.clear();
        self.deaths += 1;
        self.changed();
    }

    /// Equal worlds give equal numbers; used to spot diverging games.
    pub fn checksum(&self) -> u64 {
        let own = [i64::from(self.deaths), self.players.len() as i64, self.bullets.len() as i64];
        let players = self.players.iter().flat_map(Player::words);
        let bullets = self.bullets.iter().flat_map(|b| [b.x.into(), b.y.into(), b.dir.index() as i64, b.height.into(), b.life.into()]);
        let monsters = self.monsters.iter().flat_map(Monster::words);
        let nodes = self.nodes.iter().flat_map(Node::words);
        let finished = self.finished.map_or([0; 2], |e| [i64::from(u32::from(e.level)), e.entrance.into()]);
        let level = nodes.chain(self.scenery.words()).chain(finished).chain(self.map.words());
        // FNV-1a.
        own.into_iter().chain(players).chain(bullets).chain(monsters).chain(level).fold(0xcbf2_9ce4_8422_2325, |h, v| {
            (h ^ v as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

/// The cells that someone's box covers, grown by a step in some direction.
fn cells_under(body: &Actor, (dx, dy): (i32, i32)) -> BTreeSet<(i32, i32)> {
    let (left, top) = (body.x + tuning::BOX.0, body.y + tuning::BOX.1);
    let (right, bottom) = (left + tuning::BOX.2 - 1, top + tuning::BOX.3 - 1);
    let columns = [left + dx.min(0), right + dx.max(0)];
    let rows = [top + dy.min(0), bottom + dy.max(0)];
    columns.iter().flat_map(|x| rows.map(|y| (x.div_euclid(16), y.div_euclid(16)))).collect()
}

#[cfg(test)]
pub(crate) mod test_maps;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_level;
#[cfg(test)]
mod tests_real;
