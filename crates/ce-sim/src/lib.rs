//! Game state and rules. Integers only, no clocks, no SDL: the same inputs give the same world.

mod actor;
mod bullet;
mod dir;
mod map;
mod monster;
mod node;
mod party;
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
pub use party::{Member, Party};
pub use player::{Control, Player};

use ce_data::contents::{Contents, Exit, NODE};
use ce_data::level::Level;
use ce_data::pickups::{Effect, PickupKind};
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
    /// Nobody is left who could go on; nothing moves after that either.
    over: bool,
    /// Where the fallen come back when nobody stands: the last token, or the start.
    back: Actor,
    /// For the view once nobody is left.
    last_fallen: usize,
    treasure: u32,
    /// What everyone came in with, for starting the level again.
    brought: Party,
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
        world.back = world.players[0].body.clone();
        world.place_objects();
        world.changed();
        world
    }

    fn with(map: Map, scenery: Scenery, start: (i32, i32)) -> World {
        let (body, brought) = (Actor::new(&map, start), Party::default());
        let players = vec![Player::new(body.clone(), Control::Human, brought.members[0])];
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
            over: false,
            back: body,
            last_fallen: 0,
            treasure: 0,
            brought,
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

    pub fn game_over(&self) -> bool {
        self.over
    }

    pub fn treasure(&self) -> u32 {
        self.treasure
    }

    /// Gives everyone what they bring to this level.
    pub fn set_party(&mut self, party: Party) {
        self.brought = party;
        self.treasure = party.treasure;
        for (player, member) in self.players.iter_mut().zip(party.members) {
            *player = Player::new(player.body.clone(), player.control, member);
        }
    }

    /// What everyone takes on to the next level. The fallen come along.
    pub fn leave_with(&self) -> Party {
        let mut party = Party { treasure: self.treasure, ..self.brought };
        for (member, player) in party.members.iter_mut().zip(&self.players) {
            *member = player.member();
            // Buying a life back comes with the screens between levels.
            member.lives = member.lives.max(1);
        }
        party
    }

    /// For a change of character.
    pub fn set_most(&mut self, i: usize, most: u8) {
        if let Some(player) = self.players.get_mut(i) {
            player.most = most;
            player.health = player.health.min(most);
        }
        if let Some(member) = self.brought.members.get_mut(i) {
            member.stamina = most;
        }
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
        if self.scenery.has_happened(event) {
            return;
        }
        self.scenery.raise(&mut self.map, event);
        self.changed();
        self.reunite(by);
    }

    /// The person to keep the others with: `by` if that is one, else the first still standing.
    fn lead(&self, by: Option<usize>) -> Option<usize> {
        let person = |p: &Player| p.standing() && p.control == Control::Human;
        by.filter(|&i| person(&self.players[i])).or_else(|| self.players.iter().position(person))
    }

    /// Ways can close for good, so nobody is left on the far side of one from a person.
    fn reunite(&mut self, by: Option<usize>) {
        let Some(lead) = self.lead(by) else {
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

    /// Pickups and triggers under everyone's feet.
    fn tread(&mut self) {
        for i in 0..self.players.len() {
            if !self.players[i].standing() {
                continue;
            }
            let person = self.players[i].control == Control::Human;
            for (x, y) in cells_under(&self.players[i].body, (0, 0)) {
                let found = self.scenery.pickup(&self.map, x, y).filter(|&kind| self.takes(i, kind));
                if let Some(kind) = found {
                    self.scenery.take(&mut self.map, x, y);
                    self.players[i].score = self.players[i].score.saturating_add(kind.score.into());
                    self.use_pickup(i, kind.effect);
                }
                // As in the original, the computer never sets off a hidden trigger: that could
                // shut a way that people still need. The keys it fetches do work.
                if !person && found.map(|kind| kind.effect) != Some(Effect::Key) {
                    continue;
                }
                if let Some(event) = self.scenery.tread(x, y) {
                    self.raise_by(event, Some(i));
                }
            }
        }
    }

    /// Whether player `i` has a use for this. The computer leaves people what they need.
    fn takes(&self, i: usize, kind: PickupKind) -> bool {
        let player = &self.players[i];
        let person = player.control == Control::Human;
        let mut others = self.players.iter().enumerate().filter(|&(j, p)| j != i && p.standing());
        match kind.effect {
            Effect::Treasure(_) | Effect::Key | Effect::Token => true,
            Effect::Food(_) => player.health < player.most,
            Effect::FullStamina => person && self.players.iter().any(|p| p.standing() && p.health < p.most),
            Effect::Life => person && player.lives < tuning::MOST_LIVES,
            Effect::SpecialPower => person && self.special_store(i).is_some(),
            Effect::Bring => person && others.next().is_some(),
            Effect::WeaponPower | Effect::Special(_) | Effect::None => false,
        }
    }

    /// Who keeps special power that person `i` finds: they do, or a computer partner if they are full.
    fn special_store(&self, i: usize) -> Option<usize> {
        let room = |p: &Player| p.special < tuning::MOST_SPECIAL;
        let spare = || self.players.iter().position(|p| p.control == Control::Partner && room(p));
        if room(&self.players[i]) { Some(i) } else { spare() }
    }

    fn use_pickup(&mut self, i: usize, effect: Effect) {
        let player = &mut self.players[i];
        match effect {
            Effect::Treasure(n) => self.treasure = self.treasure.saturating_add(n.into()),
            Effect::Food(n) => player.health = player.health.saturating_add(n).min(player.most),
            Effect::FullStamina => {
                for p in self.players.iter_mut().filter(|p| p.standing()) {
                    p.health = p.most;
                }
            }
            Effect::Life => player.lives += 1,
            Effect::SpecialPower => {
                if let Some(store) = self.special_store(i) {
                    self.players[store].special += 1;
                }
            }
            Effect::Token => {
                self.back = player.body.clone();
                self.bring_back_fallen();
            }
            Effect::Bring => {
                let here = player.body.clone();
                for (j, p) in self.players.iter_mut().enumerate() {
                    if j != i && p.standing() {
                        p.body = player::beside(&self.map, &here);
                        p.away = 0;
                    }
                }
            }
            Effect::Key | Effect::WeaponPower | Effect::Special(_) | Effect::None => {}
        }
    }

    /// Everyone fallen who has a life left returns where `back` is.
    fn bring_back_fallen(&mut self) {
        let mut near = self.back.clone();
        self.map.settle(&mut near);
        let mut taken = self.players.iter().any(Player::standing);
        for p in &mut self.players {
            if p.out && p.lives > 0 {
                *p = p.back_at(if taken { player::beside(&self.map, &near) } else { near.clone() });
                near = p.body.clone();
                taken = true;
            }
        }
    }

    /// With no person standing, nobody could touch a token: everyone goes back at once.
    fn go_back(&mut self) {
        let person = |p: &&mut Player| p.control == Control::Human;
        if self.players.iter_mut().filter(person).all(|p| p.lives == 0) {
            // The computer gives up a life, even its last.
            let spare = |p: &&mut Player| p.control == Control::Partner && p.lives > 0;
            let given = self.players.iter_mut().find(spare).map(|p| p.lives -= 1).is_some();
            match self.players.iter_mut().find(person).filter(|_| given) {
                Some(p) => p.lives = 1,
                None => {
                    self.over = true;
                    return;
                }
            }
        }
        // Ways close for good. If the last token is cut off from where the last one fell,
        // they go on from there instead.
        let fell = &self.players[self.last_fallen].body;
        let mut from = self.back.clone();
        self.map.settle(&mut from);
        if !self.map.walkable(BTreeSet::from([from.cell()])).contains(&fell.cell()) {
            self.back = fell.clone();
        }
        // Those still standing are the computer's; they come along unharmed.
        let standing: Vec<bool> = self.players.iter().map(Player::standing).collect();
        for p in &mut self.players {
            p.out = true;
        }
        let health: Vec<u8> = self.players.iter().map(|p| p.health).collect();
        self.bring_back_fallen();
        for (i, p) in self.players.iter_mut().enumerate() {
            if standing[i] {
                p.health = health[i];
            }
        }
        self.bullets.clear();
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
        self.back = first.clone();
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
        let member = self.brought.members.get(self.players.len()).copied().unwrap_or_else(|| Party::default().members[0]);
        self.players.push(Player::new(body, control, member));
        Some(self.players.len() - 1)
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
        if self.finished.is_some() || self.over {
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
        self.hurt();
        if !self.players.iter().any(|p| p.standing() && p.control == Control::Human) {
            self.go_back();
        }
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

    fn hurt(&mut self) {
        for (i, player) in self.players.iter_mut().enumerate().filter(|(_, p)| p.standing()) {
            player.immune = player.immune.saturating_sub(1);
            if player.immune == 0 && self.monsters.iter().any(|m| m.touches(&player.body)) {
                player.immune = tuning::IMMUNITY;
                player.health = player.health.saturating_sub(1);
                if player.health == 0 {
                    player.out = true;
                    self.last_fallen = i;
                    player.lives = player.lives.saturating_sub(1);
                    player.firing = false;
                    player.body.walking_ticks = 0;
                }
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

    /// Starts the level again, for when the way on has been lost. It costs nothing:
    /// everyone has what they came in with.
    pub fn start_again(&mut self) {
        (self.over, self.finished) = (false, None);
        self.treasure = self.brought.treasure;
        if !self.scenery.contents.starts.is_empty() {
            self.map = self.scenery.reset();
        }
        for (node, object) in self.nodes.iter_mut().zip(self.scenery.contents.objects.iter().filter(|o| o.kind == NODE)) {
            *node = Node::new(object);
        }
        let mut first = Actor::new(&self.map, self.start);
        self.map.settle(&mut first);
        self.back = first.clone();
        for (i, player) in self.players.iter_mut().enumerate() {
            let body = if i == 0 { first.clone() } else { player::beside(&self.map, &first) };
            let member = self.brought.members.get(i).copied().unwrap_or(player.member());
            *player = Player { immune: tuning::RETURN_GRACE, ..Player::new(body, player.control, member) };
            first = player.body.clone();
        }
        self.monsters.clone_from(&self.spawned);
        self.bullets.clear();
        self.changed();
    }

    /// Equal worlds give equal numbers; used to spot diverging games.
    pub fn checksum(&self) -> u64 {
        let own = [self.last_fallen as i64, self.players.len() as i64, self.bullets.len() as i64, self.treasure.into(), self.over.into()]
            .into_iter()
            .chain(self.back.words())
            .chain(self.brought.words());
        let players = self.players.iter().flat_map(Player::words);
        let bullets = self.bullets.iter().flat_map(|b| [b.x.into(), b.y.into(), b.dir.index() as i64, b.height.into(), b.life.into()]);
        let monsters = self.monsters.iter().flat_map(Monster::words);
        let nodes = self.nodes.iter().flat_map(Node::words);
        let finished = self.finished.map_or([0; 2], |e| [i64::from(u32::from(e.level)), e.entrance.into()]);
        let level = nodes.chain(self.scenery.words()).chain(finished).chain(self.map.words());
        // FNV-1a.
        own.chain(players).chain(bullets).chain(monsters).chain(level).fold(0xcbf2_9ce4_8422_2325, |h, v| {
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
mod tests_party;
#[cfg(test)]
mod tests_real;
