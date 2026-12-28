//! Game state and rules. Integers only, no clocks, no SDL: the same inputs give the same world.

mod actor;
mod bullet;
mod dir;
mod map;
mod monster;
pub mod partner;
mod path;
mod player;
mod view;
pub mod tuning;

pub use actor::Actor;
pub use bullet::Bullet;
pub use dir::Dir8;
pub use map::Map;
pub use monster::Monster;
pub use player::{Control, Player};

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
    deaths: u32,
}

impl World {
    /// One human player; `start` is their sprite's top-left.
    pub fn new(map: Map, start: (i32, i32)) -> World {
        let players = vec![Player::new(Actor::new(&map, start), Control::Human)];
        World { map, players, bullets: Vec::new(), monsters: Vec::new(), start, spawned: Vec::new(), deaths: 0 }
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
        for i in 0..self.players.len() {
            let input = inputs.get(i).copied().unwrap_or_default();
            if self.players[i].standing() {
                self.drive(i, input);
            }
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
        let (map, monsters) = (&self.map, &mut self.monsters);
        self.bullets.retain_mut(|b| {
            if !b.advance(map) {
                return false;
            }
            match monsters.iter_mut().find(|m| m.health > 0 && m.is_hit(b.x, b.y)) {
                Some(m) => {
                    m.health -= 1;
                    false
                }
                None => true,
            }
        });
        self.monsters.retain(|m| m.health > 0);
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
        let dir = body.facing;
        let (x, y) = (cx + dx * tuning::MUZZLE, cy + dy * tuning::MUZZLE);
        // A monster closer than the muzzle would otherwise be shot straight past.
        let close = (0..=tuning::MUZZLE)
            .map(|d| (cx + dx * d, cy + dy * d))
            .take_while(|&(px, py)| !self.map.is_solid(px, py))
            .find_map(|(px, py)| self.monsters.iter().position(|m| m.is_hit(px, py)));
        if let Some(i) = close {
            self.monsters[i].health -= 1;
            self.monsters.retain(|m| m.health > 0);
        } else if !self.map.is_solid(x, y) {
            self.bullets.push(Bullet { x, y, dir, life: tuning::BULLET_LIFE });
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

    pub fn deaths(&self) -> u32 {
        self.deaths
    }

    fn restart(&mut self) {
        let mut first = Actor::new(&self.map, self.start);
        for (i, player) in self.players.iter_mut().enumerate() {
            let body = if i == 0 { first.clone() } else { player::beside(&self.map, &first) };
            *player = Player { immune: tuning::RETURN_GRACE, ..Player::new(body, player.control) };
            first = player.body.clone();
        }
        self.monsters.clone_from(&self.spawned);
        self.bullets.clear();
        self.deaths += 1;
    }

    /// Equal worlds give equal numbers; used to spot diverging games.
    pub fn checksum(&self) -> u64 {
        let own = [i64::from(self.deaths), self.players.len() as i64, self.bullets.len() as i64];
        let players = self.players.iter().flat_map(Player::words);
        let bullets = self.bullets.iter().flat_map(|b| [b.x.into(), b.y.into(), b.dir.index() as i64, b.life.into()]);
        let monsters = self.monsters.iter().flat_map(Monster::words);
        // FNV-1a.
        own.into_iter().chain(players).chain(bullets).chain(monsters).fold(0xcbf2_9ce4_8422_2325, |h, v| {
            (h ^ v as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

#[cfg(test)]
pub(crate) mod test_maps;
#[cfg(test)]
mod tests;
