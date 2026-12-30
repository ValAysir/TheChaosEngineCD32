//! Game state and rules. Integers only, no clocks, no SDL: the same inputs give the same world.

mod ability;
mod actor;
mod baron;
mod bullet;
mod chance;
mod den;
mod dir;
mod few;
pub mod interlude;
pub mod hire;
mod map;
pub mod menu;
mod monster;
mod node;
mod noise;
mod party;
mod orders;
pub mod partner;
mod path;
mod player;
pub mod run;
mod scenery;
mod sight;
mod trail;
mod view;
mod weapon;
pub mod tuning;

pub use ability::{Gadget, GadgetKind};
pub use actor::Actor;
pub use baron::{Beam, WHOLE_TURN};
pub use bullet::{Bullet, Look, Pictures};
pub use dir::Dir8;
pub use few::{Few, MOST};
pub use hire::Hire;
pub use interlude::Interlude;
pub use sight::{Sight, SightKind};
pub use map::Map;
pub use monster::Monster;
pub use node::Node;
pub use noise::Noise;
pub use party::{Difficulty, Kit, Member, Party};
pub use player::{Control, Deed, Player};
pub use run::{Levels, Press, Run, Start, Stock};

use ce_data::contents::{Contents, Exit, NODE};
use ce_data::level::Level;
use ce_data::pickups::{Effect, PickupKind};
use ce_data::shop::Ability;
use ce_data::weapons::Volley;
use ability::Spells;
use baron::BARON;
use den::DenState;
use monster::Around;
use scenery::{Scenery, Target};
use std::collections::BTreeSet;
use trail::Trail;

/// One player's controls for one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Input {
    pub walk: Option<Dir8>,
    pub aim: Option<Dir8>,
    pub fire: bool,
    pub lock: bool,
    /// Use the ability that is ready; and make the next one ready.
    pub special: bool,
    pub switch: bool,
    /// One step back, in menus.
    pub back: bool,
    /// The four-way pad: on a level it is for the computer's abilities, see `Run`; in menus it moves about.
    pub pad: Option<Dir8>,
}

impl Input {
    /// Where there are no abilities the pad is as good as a stick.
    pub(crate) fn steered(self) -> Input {
        Input { walk: self.walk.or(self.pad), pad: None, ..self }
    }
}

/// Money that a dead monster left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coin {
    /// Its middle, in map pixels.
    pub x: i32,
    pub y: i32,
    pub value: u8,
    /// Ticks until it is gone.
    pub ticks: u16,
}

#[derive(Debug, Clone)]
pub struct World {
    map: Map,
    players: Vec<Player>,
    bullets: Vec<Bullet>,
    monsters: Vec<Monster>,
    coins: Vec<Coin>,
    dens: Vec<DenState>,
    /// For the next monster that comes out of one.
    next_id: u32,
    gadgets: Vec<Gadget>,
    spells: Spells,
    map_open: bool,
    /// Whether anyone held any button on the last tick.
    pressing: bool,
    flash: u8,
    /// The same for the ground, which shakes.
    shake: u8,
    /// Only to look at.
    sights: Vec<Sight>,
    /// Only to listen to: of the last step, so not part of what a world is.
    noises: Vec<Noise>,
    /// What each player's character is like.
    kits: Vec<Kit>,
    /// For everything that is left to chance.
    seed: u32,
    /// Everything as first placed, for starting the level again.
    start: (i32, i32),
    spawned: Vec<Monster>,
    nodes: Vec<Node>,
    scenery: Scenery,
    /// Set when somebody has left by an exit; nothing moves after that.
    finished: Option<Exit>,
    /// Nobody is left who could go on; nothing moves after that either.
    over: bool,
    /// The last boss is dead; nothing moves after that.
    won: bool,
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
        let arrives = (start.0 - tuning::ARRIVE.0, start.1 - tuning::ARRIVE.1);
        world.map.settle_level(&mut world.players[0].body, arrives);
        world.back = world.players[0].body.clone();
        world.place_objects();
        world.changed();
        world.sights.clear();
        world.noises.clear();
        world
    }

    fn with(map: Map, scenery: Scenery, start: (i32, i32)) -> World {
        let (body, brought) = (Actor::player(&map, start), Party::default());
        let players = vec![Player::new(body.clone(), Control::Human, brought.members[0])];
        World {
            map,
            players,
            bullets: Vec::new(),
            monsters: Vec::new(),
            coins: Vec::new(),
            dens: Vec::new(),
            next_id: 0,
            gadgets: Vec::new(),
            spells: Spells::default(),
            map_open: false,
            pressing: false,
            flash: 0,
            shake: 0,
            sights: Vec::new(),
            noises: Vec::new(),
            kits: Vec::new(),
            seed: 1,
            start,
            spawned: Vec::new(),
            nodes: Vec::new(),
            scenery,
            finished: None,
            over: false,
            won: false,
            back: body,
            last_fallen: 0,
            treasure: 0,
            brought,
        }
    }

    /// Nodes and monsters.
    fn place_objects(&mut self) {
        let contents = self.scenery.contents.clone();
        self.nodes = contents.objects.iter().filter(|o| o.kind == NODE).map(|o| self.node(o)).collect();
        // With neither health nor shots it is only there in name.
        for object in contents.objects.iter().filter(|o| o.kind != NODE && (o.health > 0 || o.shot > 0)) {
            let monster = Monster::placed(&self.map, object, self.spawned.len() as u32);
            self.spawned.push(monster.clone());
            self.monsters.push(monster);
        }
        self.fill_dens();
    }

    fn node(&self, object: &ce_data::contents::Object) -> Node {
        let node = Node::new(&self.map, object);
        let (x, y) = node.centre();
        Node { in_pit: self.scenery.is_pit((x / 16, y / 16)), ..node }
    }

    /// More of those that walk about: each second one gets company.
    fn add_twins(&mut self) {
        let mut twins: Vec<Monster> = Vec::new();
        let common = |m: &&Monster| m.moves() && m.can_be_hit() && m.den.is_none() && m.event == 0 && m.kind != monster::COPY;
        for (n, first) in self.spawned.iter().filter(common).enumerate().filter(|(n, _)| n % tuning::TWIN == 0) {
            let id = (self.spawned.len() + twins.len()) as u32;
            let turned = (0..8).map(|k| Dir8::ALL[(n + k) % 8]);
            let place = turned.map(|dir| {
                let mut body = first.body.clone();
                body.walk_while(&self.map, dir, tuning::TWIN_NEAR, |from, to| node::clear_of(&self.nodes, from, to));
                body
            });
            let apart = |a: &Actor, b: &Actor| (a.x - b.x).abs().max((a.y - b.y).abs()) >= tuning::ELBOW_ROOM;
            let free = |a: &Actor| self.spawned.iter().chain(&twins).all(|m| apart(a, &m.body));
            let Some(body) = place.into_iter().find(free) else {
                continue;
            };
            let mut twin = first.twin(id);
            twin.body = Actor { facing: first.body.facing, walking_ticks: 0, ..body };
            twins.push(twin);
        }
        self.spawned.extend(twins.iter().cloned());
        self.monsters.extend(twins);
        self.fill_dens();
    }

    pub fn difficulty(&self) -> Difficulty {
        self.brought.difficulty
    }

    fn fill_dens(&mut self) {
        self.dens = DenState::all(&self.scenery.contents, self.scenery.laid());
        if self.brought.difficulty.hard() {
            self.dens.iter_mut().for_each(|den| den.send_more(&self.scenery.contents));
        }
        self.next_id = self.spawned.len() as u32;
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

    pub fn won(&self) -> bool {
        self.won
    }

    pub fn treasure(&self) -> u32 {
        self.treasure
    }

    /// Gives everyone what they bring to this level.
    pub fn set_party(&mut self, party: Party) {
        let harder = party.difficulty.hard() && !self.brought.difficulty.hard();
        self.brought = party;
        self.treasure = party.treasure;
        if harder {
            self.add_twins();
        }
        for (player, member) in self.players.iter_mut().zip(party.members.iter()) {
            *player = Player::new(player.body.clone(), player.control, *member);
        }
    }

    /// What everyone takes on to the next level. The fallen come along, even without a life left.
    pub fn leave_with(&self) -> Party {
        let mut party = Party { treasure: self.treasure, ..self.brought };
        for (member, player) in party.members.iter_mut().zip(&self.players) {
            *member = player.member();
        }
        party
    }

    /// What player `i` fires at each level of power, from the least.
    pub fn set_weapon(&mut self, i: usize, weapon: Vec<Volley>) {
        let kit = Kit { weapon, ..self.kits.get(i).cloned().unwrap_or_default() };
        self.set_kit(i, kit);
    }

    /// Which character player `i` is.
    pub fn set_kit(&mut self, i: usize, kit: Kit) {
        if self.kits.len() <= i {
            self.kits.resize(i + 1, Kit::default());
        }
        // Another character's weapon may have fewer levels; what was collected is not lost by that.
        self.kits[i] = kit;
    }

    /// Player `i` goes on as somebody else.
    pub fn change_character(&mut self, i: usize, kit: Kit) {
        let from = self.kits.get(i).cloned().unwrap_or_default();
        if let Some(player) = self.players.get_mut(i) {
            let member = player.member().turned(&from, &kit);
            (player.most, player.speed, player.wisdom) = (member.stamina, member.speed, member.wisdom);
            player.health = player.health.min(player.most);
        }
        if let Some(member) = self.brought.members.get_mut(i) {
            *member = member.turned(&from, &kit);
        }
        self.set_kit(i, kit);
    }

    /// The ability that player `i` has ready.
    pub fn ability(&self, i: usize) -> Option<Ability> {
        let player = self.players.get(i)?.member();
        let own = |n: usize| self.kits.get(i)?.abilities.get(n).copied().filter(|_| player.owns(n));
        // Somebody else's choice may be one that this character does not have.
        own(player.chosen.into()).or_else(|| (0..8).find_map(own))
    }

    /// Of the computer's characters, whose ability player `i` has borrowed, and which.
    fn lent(&self, i: usize) -> Option<(usize, Ability)> {
        let me = self.players.get(i).filter(|p| p.control == Control::Human)?;
        let (from, n) = me.borrowed?;
        let (from, n) = (usize::from(from), usize::from(n));
        let ability = self.kits.get(from)?.abilities.get(n).copied()?;
        (self.obeys(from) && self.players[from].member().owns(n)).then_some((from, ability))
    }

    /// What player `i` would use now: one of their own, or a borrowed one; and whose power it takes.
    pub fn ready(&self, i: usize) -> Option<(usize, Ability)> {
        self.lent(i).or_else(|| Some((i, self.ability(i)?)))
    }

    fn wisdom(&self, i: usize) -> u8 {
        if self.powered() { tuning::MOST_WISDOM } else { self.players[i].wisdom }
    }

    fn speed(&self, i: usize) -> u8 {
        if self.powered() { tuning::MOST_SPEED } else { self.players[i].speed }
    }

    fn active_nodes(&self) -> u8 {
        self.nodes.iter().filter(|n| n.active()).count() as u8
    }

    /// Opens what the active nodes allow, and frees anyone caught in changed scenery.
    fn changed(&mut self) {
        let active = self.active_nodes();
        let before = self.map.clone();
        let (opened, out) = self.scenery.open_exits(&mut self.map, active);
        if opened {
            self.puffs(&before);
            // A teleporter is not announced.
            self.noise(if out { Noise::Exits } else { Noise::Table(tuning::UNCOVERED) });
        }
        let players = self.players.iter_mut().map(|p| &mut p.body);
        let monsters = self.monsters.iter_mut().filter(|m| m.moves());
        for body in players.chain(monsters.map(|m| &mut m.body)) {
            self.map.settle(body);
        }
    }

    /// Frees anyone who is in the way of a block of scenery that has just changed.
    fn changed_at(&mut self, (x, y): (i32, i32)) {
        let players = self.players.iter_mut().map(|p| &mut p.body);
        let monsters = self.monsters.iter_mut().filter(|m| m.moves()).map(|m| &mut m.body);
        for body in players.chain(monsters) {
            let ((left, width), top) = (body.breadth(), body.y + tuning::BOX.1);
            let left = body.x + left;
            if (x - width..x + 48).contains(&left) && (y - tuning::BOX.3..y + 48).contains(&top) {
                self.map.settle(body);
            }
        }
    }

    /// Targets that come up and go down, but not under anybody.
    fn pop_up(&mut self) {
        let bodies = self.players.iter().filter(|p| p.standing()).map(|p| &p.body);
        let bodies = bodies.chain(self.monsters.iter().filter(|m| m.moves()).map(|m| &m.body));
        let taken: BTreeSet<(i32, i32)> = bodies.flat_map(|b| cells_under(b, (0, 0))).collect();
        self.scenery.pop(&mut self.map, |x, y| taken.contains(&(x, y)));
    }

    fn raise(&mut self, event: u16) {
        self.raise_by(event, None);
    }

    /// `by` is the player who set it off, if someone in particular did.
    fn raise_by(&mut self, event: u16, by: Option<usize>) {
        if self.scenery.has_happened(event) {
            return;
        }
        let before = self.map.clone();
        let (letter, cause, change, node) = tuning::STAYS_FOR_NODE;
        let off = || self.nodes.iter().any(|n| !n.active() && n.cells().any(|c| c == node));
        let kept = ((letter, cause) == (self.scenery.letter, event) && off()).then_some(change);
        let all = self.scenery.raise(&mut self.map, event, kept);
        self.puffs(&before);
        self.hear_broken();
        self.changed();
        // Their own events still happen; see `bury`.
        for monster in self.monsters.iter_mut().filter(|m| all.contains(&m.gone_on)) {
            if !monster.switch_off() {
                (monster.health, monster.hit_by) = (0, None);
            }
        }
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
        let area = self.map.walkable(&lead);
        for i in 0..self.players.len() {
            if self.players[i].standing() && !area.contains(&self.players[i].body.cell()) {
                self.players[i].body = self.beside(&lead, i);
                self.players[i].away = 0;
            }
        }
    }

    /// Dust where the map is not what it was.
    fn puffs(&mut self, before: &Map) {
        let (width, height) = self.map.pixel_size();
        let cells = (0..height / 16).flat_map(|y| (0..width / 16).map(move |x| (x, y)));
        let new: Vec<_> = cells.filter(|&(x, y)| before.cell(x, y) != self.map.cell(x, y)).take(40).collect();
        for (x, y) in new {
            self.show(SightKind::Puff, (x * 16 + 8, y * 16 + 8));
        }
    }

    /// What things say as they break, if they are on the screen.
    fn hear_broken(&mut self) {
        let (vx, vy) = self.view();
        for i in std::mem::take(&mut self.scenery.broke) {
            let thing = self.scenery.contents.things[i];
            let (x, y) = (i32::from(thing.x) * 16 - vx, i32::from(thing.y) * 16 - vy);
            if (-48..tuning::SEEN.0).contains(&x) && (-48..tuning::SEEN.1).contains(&y) {
                self.scenery_noise(thing.puff, thing.sound);
            }
        }
    }

    fn scenery_noise(&mut self, puff: u8, sound: u8) {
        if puff != 0 {
            self.noise(if puff & 16 != 0 { Noise::Large } else { Noise::Small });
        }
        if sound != 0 {
            self.noise(Noise::Table(sound));
        }
    }

    fn show(&mut self, kind: SightKind, (x, y): (i32, i32)) {
        if self.sights.len() < tuning::MOST_SIGHTS {
            self.sights.push(Sight { x, y, kind, age: 0 });
        }
    }

    pub(crate) fn hit_node(&mut self, i: usize, by: Option<usize>) {
        let node = &mut self.nodes[i];
        if node.active() {
            return;
        }
        node.health -= 1;
        if node.active() {
            let (event, points, at) = (node.event, node.points, (node.x + 8, node.y + 28));
            self.show(SightKind::Node, at);
            self.noise(Noise::Node);
            self.score(by, points);
            self.count(by, Deed::Node);
            self.raise(event);
            self.changed();
        }
    }

    /// Some machines start a node from afar when they break.
    fn start_due_nodes(&mut self) {
        while self.scenery.nodes_due > 0 {
            self.scenery.nodes_due -= 1;
            if let Some(i) = self.nodes.iter().position(|n| !n.active()) {
                self.nodes[i].health = 1;
                self.hit_node(i, None);
            }
        }
    }

    fn score(&mut self, player: Option<usize>, points: u16) {
        if let Some(p) = player.and_then(|i| self.players.get_mut(i)) {
            p.score = p.score.saturating_add(points.into());
        }
    }

    fn count(&mut self, player: Option<usize>, deed: Deed) {
        if let Some(p) = player.and_then(|i| self.players.get_mut(i)) {
            p.tally[deed as usize] = p.tally[deed as usize].saturating_add(1);
        }
    }

    /// How much there was to do, by `Deed`: at least what was done.
    fn to_do(&self) -> [u16; 6] {
        let mut all = [0u16; 6];
        let contents = &self.scenery.contents;
        for pickup in &contents.pickups {
            let kind = usize::from(pickup.cell & 0x1FF).checked_sub(ce_data::FIRST_PICKUP).and_then(|n| contents.kinds.get(n));
            if let Some(kind) = kind.filter(|k| k.effect != Effect::None) {
                all[deed(kind.effect) as usize] += 1;
            }
        }
        all[Deed::Node as usize] = self.nodes.len() as u16;
        // Machines that nothing can hurt do not count.
        let placed = self.spawned.iter().filter(|m| !m.can_be_hit()).count();
        let sent = self.monsters.iter().filter(|m| m.den.is_some() && !m.can_be_hit()).count();
        all[Deed::Kill as usize] = self.next_id.saturating_sub((placed + sent) as u32).min(u16::MAX.into()) as u16;
        for (n, most) in all.iter_mut().enumerate() {
            *most = self.players.iter().map(|p| p.tally[n]).fold(0, u16::saturating_add).max(*most);
        }
        all
    }

    fn hit_target(&mut self, target: Target, damage: u8) {
        let before = self.map.clone();
        if let Some(event) = self.scenery.hit(&mut self.map, target, damage) {
            if let Target::Barrier(_) = target {
                self.noise(Noise::Small);
            }
            self.puffs(&before);
            self.hear_broken();
            self.raise(event);
            self.changed();
            self.start_due_nodes();
        }
    }

    /// Takes the dead off the level, raises their events and leaves their coins.
    fn bury(&mut self) {
        while let Some(i) = self.monsters.iter().position(|m| m.health == 0) {
            let dead = self.monsters.remove(i);
            let small = dead.is_small();
            let (x, y) = dead.body.centre();
            if dead.can_be_hit() {
                self.show(if small { SightKind::Burst } else { SightKind::Blast }, (x, y));
                self.noise(if small { Noise::Small } else { Noise::Large });
            }
            self.score(dead.hit_by, dead.points);
            self.count(dead.hit_by, Deed::Kill);
            let leaves = self.scenery.contents.leaves_coin.get(usize::from(dead.kind));
            if dead.hit_by.is_some() && leaves == Some(&true) {
                let value = if small { tuning::COIN.0 } else { tuning::COIN.1 };
                // Some die inside a wall.
                let mut place = dead.body.clone();
                self.map.settle(&mut place);
                let (x, y) = place.centre();
                self.coins.push(Coin { x, y, value, ticks: self.scenery.contents.coin_ticks });
            }
            self.raise(dead.event);
            if dead.kind == BARON {
                self.win();
            }
        }
    }

    /// Ends it all at once, for trying what comes after.
    #[doc(hidden)]
    pub fn end(&mut self, won: bool) {
        if won { self.win() } else { self.over = true }
    }

    /// Everything dies with him.
    fn win(&mut self) {
        (self.won, self.map_open) = (true, false);
        self.bullets.clear();
        self.gadgets.clear();
        self.noise(Noise::Large);
        for monster in std::mem::take(&mut self.monsters) {
            self.show(SightKind::Blast, monster.body.centre());
        }
    }

    fn collect_coins(&mut self) {
        let mut taken = Vec::new();
        let people: Vec<(i32, i32)> = self.players.iter().filter(|p| p.standing()).map(|p| p.body.centre()).collect();
        self.coins.retain_mut(|c| {
            c.ticks = c.ticks.saturating_sub(1);
            let near = people.iter().any(|&(x, y)| (x - c.x).abs() < tuning::COIN_REACH.0 && (y - c.y).abs() < tuning::COIN_REACH.1);
            taken.extend(near.then_some(*c));
            !near && c.ticks > 0
        });
        for coin in taken {
            self.treasure = self.treasure.saturating_add(coin.value.into());
            self.show(SightKind::Glint, (coin.x, coin.y));
            self.noise(Noise::Coin);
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
                // Nor is it used up while what it would set off has to wait.
                let waits = self.scenery.tread(&self.map, x, y).is_some() && self.steps_on(x, y).is_none();
                let found = self.scenery.pickup(&self.map, x, y).filter(|&kind| !waits && self.takes(i, kind));
                if let Some(kind) = found {
                    let tile = usize::from(self.map.cell(x, y).unwrap_or(0) & 0x1FF);
                    self.noise(Noise::Pickup(tile.saturating_sub(ce_data::FIRST_PICKUP) as u8));
                    self.scenery.take(&mut self.map, x, y);
                    self.score(Some(i), kind.score);
                    self.count(Some(i), deed(kind.effect));
                    let money = matches!(kind.effect, Effect::Treasure(_));
                    self.show(if money { SightKind::Glint } else { SightKind::Twinkle }, (x * 16 + 8, y * 16 + 8));
                    let lies = self.gadgets.len();
                    self.use_pickup(i, kind.effect);
                    // A mine or a decoy is ready just where it lay.
                    if let (Effect::Special(Ability::GroundMine | Ability::DistractMonsters), Some(g)) = (kind.effect, self.gadgets.get_mut(lies)) {
                        (g.x, g.y) = (x * 16 + 8, y * 16 + 8);
                    }
                }
                // As in the original, the computer never sets off a hidden trigger: that could
                // shut a way that people still need. The keys it fetches do work.
                if !person && found.map(|kind| kind.effect) != Some(Effect::Key) {
                    continue;
                }
                if let Some(event) = self.steps_on(x, y) {
                    self.scenery.trodden(&mut self.map, x, y);
                    self.raise_by(event, Some(i));
                }
            }
        }
    }

    /// What stepping on this cell sets off. Not one that a node still stands on: what the node
    /// is there to open would open without it, and it could be lost behind them for good.
    fn steps_on(&self, x: i32, y: i32) -> Option<u16> {
        let event = self.scenery.tread(&self.map, x, y)?;
        let free = self.nodes.iter().all(|n| n.cells().all(|c| c != (x, y)));
        (free && !self.too_soon(event)).then_some(event)
    }

    /// Whether this would shut people in where they could not finish the level.
    fn too_soon(&self, event: u16) -> bool {
        let shuts = |p: &&(char, u16, usize, (i32, i32))| (p.0, p.1) == (self.scenery.letter, event);
        let Some(&(_, _, needed, beyond)) = tuning::POINTS_OF_NO_RETURN.iter().find(shuts) else {
            return false;
        };
        let place = |n: &Node| (n.centre().0 / 16, n.centre().1 / 16);
        self.nodes.iter().filter(|n| n.active() && place(n) != beyond).count() < needed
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
            // The computer only makes up for being weaker than somebody.
            Effect::WeaponPower => {
                let room = usize::from(player.power) + 1 < self.kits.get(i).map_or(0, |k| k.weapon.len());
                room && (person || self.players.iter().any(|p| p.control == Control::Human && p.power > player.power))
            }
            Effect::Special(ability) => person && self.has_use(ability),
            Effect::None => false,
        }
    }

    /// Who keeps special power that person `i` finds: they do, or a computer partner if they are full.
    fn special_store(&self, i: usize) -> Option<usize> {
        let room = |p: &Player| p.special < tuning::MOST_SPECIAL;
        let spare = || {
            let has = |p: &Player| p.control == Control::Partner && room(p);
            // Rather one who is still in the game.
            self.players.iter().position(|p| has(p) && p.lives > 0).or_else(|| self.players.iter().position(has))
        };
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
                for j in (0..self.players.len()).filter(|&j| j != i) {
                    if self.players[j].standing() {
                        self.players[j].body = self.beside(&here, j);
                        self.players[j].away = 0;
                    }
                }
            }
            Effect::WeaponPower => player.power += 1,
            Effect::Special(_) => self.pick_up(i, effect),
            Effect::Key | Effect::None => {}
        }
    }

    /// Everyone fallen who has a life left returns where `back` is.
    fn bring_back_fallen(&mut self) {
        let mut near = self.back.clone();
        self.map.settle(&mut near);
        let mut taken = self.players.iter().any(Player::standing);
        let mut returned = Vec::new();
        for i in 0..self.players.len() {
            let p = &self.players[i];
            if p.out && p.lives > 0 {
                let back = p.back_at(if taken { self.beside(&near, i) } else { near.clone() });
                near = back.body.clone();
                self.players[i] = back;
                taken = true;
                returned.push(near.centre());
            }
        }
        for at in returned {
            self.show(SightKind::Return, at);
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
                    (self.over, self.map_open) = (true, false);
                    self.noise(Noise::Over);
                    return;
                }
            }
        }
        // Ways close for good. If the last token is cut off from where the last one fell,
        // they go on from there instead.
        let fell = &self.players[self.last_fallen].body;
        let mut from = self.back.clone();
        self.map.settle(&mut from);
        if !self.map.walkable(&from).contains(&fell.cell()) {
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

    /// The first of those who arrive with this place for their sprite.
    fn arrival(&self, start: (i32, i32)) -> Actor {
        let mut first = Actor::player(&self.map, start);
        self.map.settle_level(&mut first, (start.0 - tuning::ARRIVE.0, start.1 - tuning::ARRIVE.1));
        first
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
        let mut first = self.arrival(self.scenery.start(entrance));
        self.back = first.clone();
        let coming: Vec<usize> = (0..self.players.len()).filter(|&i| self.players[i].standing()).collect();
        for (n, i) in coming.into_iter().enumerate() {
            let facing = self.players[i].body.facing;
            let body = Actor { facing, ..if n == 0 { first.clone() } else { self.beside(&first, i) } };
            first = body.clone();
            (self.players[i].body, self.players[i].away) = (body, 0);
        }
        self.bullets.clear();
        self.gadgets.retain(|g| matches!(g.kind, GadgetKind::Mine | GadgetKind::Seeker));
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn players(&self) -> &[Player] {
        &self.players
    }

    /// Adds a player beside the first one still standing; `None` when the game is full.
    pub fn add_player(&mut self, control: Control) -> Option<usize> {
        if self.players.len() >= MOST {
            return None;
        }
        // A third one goes beside the second, who is beside the first.
        let last = self.players.last().filter(|p| self.players.len() > 1 && p.standing());
        let other = last.or(self.anchor(None)).unwrap_or(&self.players[0]);
        let body = self.beside(&other.body, self.players.len());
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
        self.noises.clear();
        if self.finished.is_some() || self.over || self.won {
            // Explosions still come to an end.
            self.age_sights();
            return;
        }
        let pressing = self.players.iter().zip(inputs).any(|(p, i)| p.control == Control::Human && (i.fire || i.lock || i.special || i.switch || i.back || i.pad.is_some()));
        let pressed = !std::mem::replace(&mut self.pressing, pressing) && pressing;
        if self.map_open {
            // Whatever closes it does nothing else.
            for (player, input) in self.players.iter_mut().zip(inputs) {
                player.held = [input.special, input.switch];
            }
            self.map_open = !pressed;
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
        self.tend_spells();
        for i in 0..self.players.len() {
            let input = inputs.get(i).copied().unwrap_or_default();
            self.players[i].rested = self.players[i].rested.saturating_sub(1);
            let [special, switch] = std::mem::replace(&mut self.players[i].held, [input.special, input.switch]);
            if self.lent(i).is_none() {
                self.players[i].borrowed = None;
            }
            if !self.players[i].standing() {
                continue;
            }
            if input.switch && !switch {
                self.switch_ability(i);
            }
            if input.special && !special {
                self.use_ability(i);
            }
        }
        self.tread();
        for node in self.nodes.iter_mut().filter(|n| n.active()) {
            node.age = node.age.saturating_add(1);
        }
        if !self.frozen() {
            self.tend_dens();
        }
        self.tend_baron();
        self.stir_monsters();
        self.fly();
        self.tend_gadgets();
        self.pop_up();
        self.bury();
        if self.won {
            return;
        }
        for i in 0..self.players.len() {
            if self.players[i].standing() {
                self.players[i].reload = self.players[i].reload.saturating_sub(1);
                if self.players[i].firing && self.players[i].reload == 0 {
                    self.shoot(i);
                }
            }
        }
        if self.won {
            return;
        }
        self.hurt();
        self.collect_coins();
        self.age_sights();
        if !self.players.iter().any(|p| p.standing() && p.control == Control::Human) {
            self.go_back();
        }
        self.fetch_lost_partners();
    }

    fn age_sights(&mut self) {
        self.sights.retain_mut(|s| {
            s.age += 1;
            s.age < s.kind.life()
        });
    }

    fn stir_monsters(&mut self) {
        let people: Vec<Actor> = self.players.iter().filter(|p| p.standing()).map(|p| p.body.clone()).collect();
        let lures = self.lures();
        let seen = if lures.is_empty() || people.is_empty() { people.clone() } else { lures };
        let frozen = self.frozen();
        let mut around = Around {
            map: &self.map,
            nodes: &self.nodes,
            trail: Trail::new(&self.map, &self.nodes, seen.iter()),
            baron: &self.scenery.contents.baron,
            patrols: &self.scenery.contents.patrols,
            others: self.monsters.iter().filter(|m| m.moves()).map(|m| (m.id, (m.body.x, m.body.y), m.gunner())).collect(),
            repel: self.spells.repel > 0,
            slow: self.brought.difficulty.easy(),
            standing: people,
            people: seen,
        };
        let mut fired = BTreeSet::new();
        for monster in &mut self.monsters {
            if frozen && monster.freezes() {
                monster.hurt = monster.hurt.saturating_sub(1);
                continue;
            }
            let shots = monster.act(&around, &mut self.seed);
            fired.extend((!shots.is_empty()).then_some(monster.shot()));
            self.bullets.extend(shots);
            if let Some(other) = around.others.iter_mut().find(|(id, ..)| *id == monster.id) {
                other.1 = (monster.body.x, monster.body.y);
            }
        }
        for shot in fired {
            self.noise(Noise::Shot(shot));
        }
    }

    /// Moves every shot, and sees what it hits.
    fn fly(&mut self) {
        let mut bullets = std::mem::take(&mut self.bullets);
        bullets.retain_mut(|b| {
            let flies = b.advance(&self.map);
            if b.lob.is_some() {
                if !flies {
                    self.show(SightKind::Burst, (b.x, b.y));
                    self.noise(Noise::Small);
                    self.strike(b, false);
                }
                return flies;
            }
            let wall = !flies && !b.over && self.map.stops_shot(b.x, b.y, b.height);
            if self.strike(b, wall) {
                return false;
            }
            if wall {
                self.meet_wall(b);
            }
            flies
        });
        self.bullets = bullets;
    }

    fn meet_wall(&mut self, b: &Bullet) {
        let target = self.scenery.target(&self.map, b.x, b.y, b.height).filter(|_| b.by.is_some());
        self.show(if target.is_some() { SightKind::Clang } else { SightKind::Spark }, (b.x, b.y - b.rise()));
        if let Some(target) = target {
            self.hit_target(target, b.damage);
        }
    }

    /// Whether a shot ends here because of whom it hits. Those who stand in a wall
    /// can be hit through its edge.
    fn strike(&mut self, b: &mut Bullet, wall: bool) -> bool {
        let Some(by) = b.by else {
            let hit = self.players.iter().position(|p| p.standing() && !wall && b.meets(&p.body));
            if let Some(i) = hit {
                self.harm(i, b.damage);
            }
            return hit.is_some();
        };
        let hit = self.monsters.iter_mut().find(|m| {
            let beyond = !b.dropped && b.lob.is_none() && m.is_beyond(b.height);
            m.health > 0 && !beyond && !(wall && m.moves()) && !b.through.contains(&m.id) && m.is_hit(b.x, b.y)
        });
        if let Some(monster) = hit {
            monster.struck(by, b.damage);
            b.through.push(monster.id);
            let sealed = monster.sealed();
            self.noise(if sealed { Noise::Small } else { Noise::Struck });
            self.show(if sealed { SightKind::Clang } else { SightKind::Hit }, (b.x, b.y - b.rise()));
            return !b.pierces;
        }
        let Some(i) = self.nodes.iter().position(|n| !wall && (b.dropped || b.lob.is_some() || !n.is_beyond(b.height)) && n.is_hit(b.x, b.y)) else {
            return false;
        };
        self.show(SightKind::Clang, (b.x, b.y - b.rise()));
        self.hit_node(i, Some(by));
        true
    }

    /// A place for player `i` next to somebody. With three, one where nobody else stands, if
    /// there is any.
    fn beside(&self, other: &Actor, i: usize) -> Actor {
        let plain = player::beside(&self.map, other);
        if self.players.len().max(i + 1) < 3 {
            return plain;
        }
        let taken: Vec<&Actor> = self.players.iter().enumerate().filter(|&(j, p)| j != i && p.standing()).map(|(_, p)| &p.body).collect();
        let free = |a: &Actor| taken.iter().all(|t| (t.x - a.x).abs().max((t.y - a.y).abs()) >= tuning::BESIDE / 2);
        let near = [1, 2].into_iter().flat_map(|far| Dir8::ALL.map(|dir| (dir, far * tuning::BESIDE)));
        let walked = near.map(|(dir, far)| {
            let mut body = Actor { walking_ticks: 0, ..other.clone() };
            body.walk(&self.map, dir, far);
            body
        });
        std::iter::once(plain.clone()).chain(walked).find(free).unwrap_or(plain)
    }

    /// Brings a newcomer within a screen of the others.
    fn gather(&mut self, i: usize) {
        let here = (self.players[i].body.x, self.players[i].body.y);
        let Some(other) = self.anchor(Some(i)).filter(|p| p.control == Control::Human) else {
            return;
        };
        // Within a screen of every person, not only of that one.
        let people = || self.players.iter().enumerate().filter(|&(j, p)| j != i && p.standing() && p.control == Control::Human);
        let fits = |at: (i32, i32)| people().map(|(_, p)| (p.body.x, p.body.y)).all(|there| view::keeps_together(there, at, there));
        if fits(here) {
            return;
        }
        let beside = self.beside(&other.body, i);
        let near = if fits((beside.x, beside.y)) || people().count() < 2 { beside } else { other.body.clone() };
        self.players[i].body = near;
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
        let pace = tuning::WALK_SPEED * 256 + (i32::from(self.speed(i)) - i32::from(tuning::SPEED)) * tuning::SPEED_STEP;
        let slow = tuning::MOST_WISDOM.saturating_sub(self.wisdom(i)) * tuning::SLOW_WITS;
        let nodes = &self.nodes;
        let player = &mut self.players[i];
        // The computer takes a moment to see that it could shoot.
        player.alert = if input.fire { player.alert.saturating_add(1) } else { player.alert.saturating_sub(1).min(slow) };
        player.firing = input.fire && (player.control == Control::Human || player.alert > slow);
        if !input.lock {
            if let Some(dir) = input.aim.or(input.walk) {
                player.body.facing = dir;
            }
        }
        match input.walk {
            Some(dir) => {
                let far = i32::from(player.stride) + pace;
                player.stride = (far % 256) as u8;
                let may = |from, to| {
                    together.iter().all(|&other| view::keeps_together(from, to, other)) && node::clear_of(nodes, from, to)
                };
                // As in the original, someone caught on a corner is led round it.
                let dir = if player.control == Control::Human { player.body.round_corner(&self.map, dir).unwrap_or(dir) } else { dir };
                player.body.walk_while(&self.map, dir, far / 256, may);
                player.body.walking_ticks = player.body.walking_ticks.wrapping_add(1);
            }
            None => (player.body.walking_ticks, player.stride) = (0, 0),
        }
    }

    fn hurt(&mut self) {
        let (frozen, shielded) = (self.frozen(), self.shielded());
        for i in 0..self.players.len() {
            let player = &mut self.players[i];
            if !player.standing() {
                continue;
            }
            player.immune = player.immune.saturating_sub(1);
            player.hurt = player.hurt.saturating_sub(1);
            if player.immune > 0 || shielded {
                continue;
            }
            if let Some(monster) = self.monsters.iter_mut().find(|m| m.young == 0 && !(frozen && m.freezes()) && m.touches(&player.body)) {
                monster.pause();
                let damage = monster.hurts(&player.body);
                self.harm(i, damage);
            }
        }
    }

    /// Hurts a player, unless they were hurt or came back only just now.
    fn harm(&mut self, i: usize, damage: u8) {
        let shielded = self.shielded();
        let player = &mut self.players[i];
        if player.immune > 0 || shielded {
            return;
        }
        let damage = match player.control {
            Control::Human => damage,
            Control::Partner => (damage * tuning::PARTNER_SHARE.0 / tuning::PARTNER_SHARE.1).max(1),
        };
        let at = player.body.centre();
        player.immune = tuning::IMMUNITY;
        player.hurt = tuning::HURT_SHOWS;
        player.health = player.health.saturating_sub(damage);
        if player.health == 0 {
            player.out = true;
            self.last_fallen = i;
            if !self.brought.difficulty.easy() {
                player.lives = player.lives.saturating_sub(1);
            }
            player.firing = false;
            player.body.walking_ticks = 0;
            self.show(SightKind::Blast, at);
            self.noise(Noise::Down(i));
        } else {
            self.show(SightKind::Hit, at);
            self.noise(Noise::Hurt(i));
        }
    }

    /// The manual: a partner left off screen reappears near player 1 after about three seconds.
    fn fetch_lost_partners(&mut self) {
        // Seen in every window, not only in the largest.
        let (vx, vy) = self.view_of(tuning::ROOM);
        for i in 0..self.players.len() {
            let p = &self.players[i];
            let on_screen = (p.body.x + 32 > vx && p.body.x < vx + tuning::ROOM.0)
                && (p.body.y + 32 > vy && p.body.y < vy + tuning::ROOM.1);
            if p.control != Control::Partner || !p.standing() || on_screen {
                self.players[i].away = 0;
                continue;
            }
            self.players[i].away += 1;
            if self.players[i].away >= tuning::LOST_TICKS {
                if let Some(other) = self.anchor(Some(i)) {
                    let body = self.beside(&other.body, i);
                    self.players[i].body = body;
                    self.players[i].away = 0;
                }
            }
        }
    }

    pub fn bullets(&self) -> &[Bullet] {
        &self.bullets
    }

    pub fn coins(&self) -> &[Coin] {
        &self.coins
    }

    pub fn sights(&self) -> &[Sight] {
        &self.sights
    }

    fn shoot(&mut self, i: usize) {
        self.players[i].reload = tuning::RELOAD;
        let (body, volley) = (self.players[i].body.clone(), self.volley(i));
        for mut bullet in weapon::fire(&volley, &body, i, &self.map, &mut self.seed) {
            // Whatever is closer than the muzzle would otherwise be shot straight past.
            let (dx, dy) = body.facing.step();
            let mut flies = true;
            for _ in 0..tuning::MUZZLE {
                (bullet.x, bullet.y) = (bullet.x + dx, bullet.y + dy);
                let wall = self.map.stops_shot(bullet.x, bullet.y, bullet.height);
                if self.strike(&mut bullet, wall) {
                    flies = false;
                } else if wall {
                    self.meet_wall(&bullet);
                    flies = false;
                }
                if !flies {
                    break;
                }
            }
            if flies {
                self.bullets.push(bullet);
            }
        }
        self.bury();
    }

    /// What player `i` fires now.
    fn volley(&self, i: usize) -> Volley {
        let levels = self.kits.get(i).map_or(&[][..], |k| k.weapon.as_slice());
        let power = if self.powered() { usize::MAX } else { self.players[i].power.into() };
        levels.get(power).or(levels.last()).copied().unwrap_or(weapon::PLAIN)
    }

    /// Places a monster with its sprite top-left at `x`, `y`.
    pub fn add_monster(&mut self, x: i32, y: i32) {
        let mut monster = Monster::new(&self.map, x, y);
        monster.id = self.spawned.len() as u32;
        self.spawned.push(monster.clone());
        self.monsters.push(monster);
    }

    pub fn monsters(&self) -> &[Monster] {
        &self.monsters
    }

    /// Starts the level again, for when the way on has been lost. It costs nothing:
    /// everyone has what they came in with.
    pub fn start_again(&mut self) {
        (self.over, self.won, self.finished, self.map_open, self.flash, self.shake) = (false, false, None, false, 0, 0);
        self.gadgets.clear();
        self.spells = Spells::default();
        self.treasure = self.brought.treasure;
        if !self.scenery.contents.starts.is_empty() {
            self.map = self.scenery.reset();
        }
        // Some may have come out of dens.
        self.nodes.truncate(self.scenery.contents.objects.iter().filter(|o| o.kind == NODE).count());
        for (node, object) in self.nodes.iter_mut().zip(self.scenery.contents.objects.iter().filter(|o| o.kind == NODE)) {
            *node = Node { in_pit: node.in_pit, ..Node::new(&self.map, object) };
        }
        let mut first = self.arrival(self.start);
        self.back = first.clone();
        for i in 0..self.players.len() {
            let body = if i == 0 { first.clone() } else { self.beside(&first, i) };
            first = body.clone();
            let player = &self.players[i];
            let member = self.brought.members.get(i).copied().unwrap_or(player.member());
            self.players[i] = Player { immune: tuning::RETURN_GRACE, ..Player::new(body, player.control, member) };
        }
        self.monsters.clone_from(&self.spawned);
        self.fill_dens();
        self.bullets.clear();
        self.coins.clear();
        self.sights.clear();
        self.changed();
        self.sights.clear();
        self.noises.clear();
    }

    /// Equal worlds give equal numbers; used to spot diverging games.
    pub fn checksum(&self) -> u64 {
        let spells = &self.spells;
        let spells = [spells.freeze, spells.repel, spells.shield, spells.power, self.flash.into(), self.shake.into(), self.map_open.into(), self.pressing.into()];
        let own = [self.last_fallen as i64, self.players.len() as i64, self.bullets.len() as i64, self.treasure.into(), self.over.into(), self.seed.into(), self.next_id.into(), self.won.into()]
            .into_iter()
            .chain(self.back.words())
            .chain(self.brought.words())
            .chain(spells.map(i64::from))
            .chain(self.gadgets.iter().flat_map(Gadget::words));
        let players = self.players.iter().flat_map(Player::words);
        let bullets = self.bullets.iter().flat_map(Bullet::words);
        let coins = self.coins.iter().flat_map(|c| [c.x, c.y, c.value.into(), c.ticks.into()]).map(i64::from);
        let weapons = self.kits.iter().flat_map(Kit::words);
        let bullets = bullets.chain(coins).chain(weapons).chain(self.sights.iter().flat_map(Sight::words));
        let monsters = self.monsters.iter().flat_map(Monster::words);
        let nodes = self.nodes.iter().flat_map(Node::words);
        let finished = self.finished.map_or([0; 2], |e| [i64::from(u32::from(e.level)), e.entrance.into()]);
        let level = nodes.chain(self.scenery.words()).chain(finished).chain(self.map.words()).chain(self.dens.iter().flat_map(DenState::words));
        // FNV-1a.
        own.chain(players).chain(bullets).chain(monsters).chain(level).fold(0xcbf2_9ce4_8422_2325, |h, v| {
            (h ^ v as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

fn deed(effect: Effect) -> Deed {
    match effect {
        Effect::Treasure(_) => Deed::Treasure,
        Effect::Key => Deed::Key,
        Effect::Token => Deed::Token,
        _ => Deed::Pickup,
    }
}

/// The cells that someone's box covers, grown by a step in some direction.
fn cells_under(body: &Actor, (dx, dy): (i32, i32)) -> BTreeSet<(i32, i32)> {
    let ([left, middle, right], top) = (body.columns(), body.y + tuning::BOX.1);
    let bottom = top + tuning::BOX.3 - 1;
    let columns = [left + dx.min(0), middle, right + dx.max(0)];
    let rows = [top + dy.min(0), bottom + dy.max(0)];
    columns.iter().flat_map(|x| rows.map(|y| (x.div_euclid(16), y.div_euclid(16)))).collect()
}

#[cfg(test)]
pub(crate) mod test_maps;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ability;
#[cfg(test)]
mod tests_baron;
#[cfg(test)]
mod tests_dens;
#[cfg(test)]
mod tests_growth;
#[cfg(test)]
mod tests_hard;
#[cfg(test)]
mod tests_level;
#[cfg(test)]
mod tests_monsters;
#[cfg(test)]
mod tests_noise;
#[cfg(test)]
mod tests_party;
#[cfg(test)]
mod tests_real;
#[cfg(test)]
mod tests_three;
#[cfg(test)]
mod tests_wits;
#[cfg(test)]
mod tests_run;
