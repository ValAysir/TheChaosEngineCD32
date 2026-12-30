//! Everything that a level looks like, and the picture of it.

use crate::compose::{self, Drawn, Frame};
use crate::effects::{self, Pool};
use crate::hud::{self, Rest, Status};
use crate::{plate, screens};
use crate::three::Three;
use ce_data::contents::Contents;
use ce_data::gfx::{Image, Sprite, Tile};
use ce_data::level::Level;
use ce_data::panel::Panel;
use ce_data::{GameData, Palette, CHARACTERS};
use ce_data::shop::Art;
use ce_sim::{Few, Levels, Start, Control, Interlude, Kit, Party, World};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Node images: shut, then the first of four as it opens up.
const NODE_SHUT: usize = 0;
const NODE_OPEN: usize = 3;
/// The mortar's shots come from its own pictures.
const MORTAR: u16 = 13;
pub const WHITE: Palette = Palette([0xFF_FFFF; 16]);

/// One character's graphics on the current level.
pub struct Look {
    pub sprites: Vec<Sprite>,
    pub palette: Palette,
    /// The same while nothing can hurt them, and while they are stronger.
    pub shielded: Palette,
    pub powered: Palette,
    pub kit: Kit,
}

/// Levels as they are needed. The last few stay, since a run may go back over where one began.
pub struct Library {
    data: Rc<GameData>,
    kept: RefCell<Vec<Rc<Scene>>>,
}

const KEPT: usize = 3;

impl Library {
    pub fn new(data: Rc<GameData>) -> Library {
        Library { data, kept: RefCell::default() }
    }

    pub fn scene(&self, start: &Start) -> Result<Rc<Scene>, Box<dyn std::error::Error>> {
        let mut kept = self.kept.borrow_mut();
        let is = |s: &Rc<Scene>| (s.letter, s.characters) == (start.level as u8, start.characters);
        if let Some(scene) = kept.iter().find(|s| is(s)) {
            return Ok(scene.clone());
        }
        let scene = Rc::new(Scene::load(&self.data, start.level as u8, start.characters)?);
        if kept.len() >= KEPT {
            kept.remove(0);
        }
        kept.push(scene.clone());
        Ok(scene)
    }
}

impl Levels for Library {
    fn world(&self, start: &Start) -> Option<World> {
        let scene = self.scene(start).map_err(|e| eprintln!("level {}: {e}", start.level)).ok()?;
        Some(scene.world(start.entrance.into(), start.party))
    }
}

/// Everything shown for the current level and characters.
pub struct Scene {
    pub letter: u8,
    pub characters: Few<usize>,
    pub level: Level,
    pub tiles: Vec<Tile>,
    pub looks: Vec<Look>,
    pub contents: Contents,
    pub nodes: Vec<Image>,
    pub pool: Pool,
    pub tile_pal: Palette,
    pub panel: Panel,
    pub panel_pals: [Palette; 2],
    /// "GET READY" and "PAUSED".
    pub signs: [Image; 2],
    pub signs_pal: Palette,
}

impl Scene {
    pub fn load(data: &GameData, letter: u8, characters: Few<usize>) -> Result<Scene, Box<dyn std::error::Error>> {
        let look = |character: usize| -> Result<Look, Box<dyn std::error::Error>> {
            let name = CHARACTERS[character];
            let sprites = data.sprites(name)?;
            if sprites.is_empty() {
                return Err(format!("{name}.BIN holds no sprites").into());
            }
            let palette = data.sprite_palette(letter as char, character)?;
            Ok(Look {
                sprites,
                shielded: screens::tint(&palette, 0xA0_D0FF),
                powered: screens::tint(&palette, 0xFF_C040),
                palette,
                kit: Kit {
                    stamina: data.stamina(character)?,
                    growth: data.growth(character)?,
                    abilities: data.abilities(character)?,
                    weapon: data.weapon(character)?,
                },
            })
        };
        let looks = characters.iter().map(|&c| look(c)).collect::<Result<Vec<Look>, _>>()?;
        let level = data.level(letter as char)?;
        let contents = data.contents(letter as char)?;
        let nodes = data.nodes()?;
        if nodes.len() <= NODE_OPEN + 3 {
            return Err("the node file is too short".into());
        }
        let mut sheets = BTreeMap::new();
        let kinds: BTreeSet<u16> = {
            let sent = contents.things.iter().filter_map(|t| t.den).map(|d| d.sends.kind);
            contents.objects.iter().map(|o| o.kind).chain(sent).chain([MORTAR]).collect()
        };
        for kind in kinds {
            if let Some(sheet) = data.sheet(letter as char, kind)? {
                sheets.insert(kind, sheet);
            }
        }
        let (large, huge) = data.bursts()?;
        let palette = data.things_palette(letter as char)?;
        let ice = sheets.iter().map(|(&kind, sheet)| (kind, screens::tint(&sheet.palette, 0x60_A0FF))).collect();
        let beam = data.lightning()?.first().map(effects::turned).unwrap_or_default();
        let pool = Pool { small: data.small()?, large, huge, shells: data.shells()?, beam, shield: effects::bubble(), palette, ice, sheets };
        let tiles = data.tiles(letter as char)?;
        let tile_pal = data.tile_palette(letter as char)?;
        Ok(Scene {
            letter,
            characters,
            level,
            tiles,
            looks,
            contents,
            nodes,
            pool,
            tile_pal,
            panel: data.panel()?,
            panel_pals: data.panel_palettes(letter as char)?,
            signs: data.signs()?,
            signs_pal: data.signs_palette(letter as char)?,
        })
    }

    /// A new world, with all the characters coming in by this entrance.
    pub fn world(&self, entrance: usize, party: Party) -> World {
        let mut world = World::open(&self.level, self.letter as char, self.contents.clone(), entrance);
        // The others are always there; the computer has them until someone joins.
        for _ in 1..self.characters.len() {
            world.add_player(Control::Partner);
        }
        world.set_party(party);
        for (i, look) in self.looks.iter().enumerate() {
            world.set_kit(i, look.kit.clone());
        }
        world
    }

    /// Everything on the level that is not scenery. `ticks` is for what blinks.
    fn things(&self, world: &World, ticks: u32) -> Vec<Drawn<'_>> {
        let pool = &self.pool;
        let mut drawn: Vec<Drawn> = Vec::new();
        for monster in world.monsters() {
            drawn.extend(pool.boss(monster));
            if let Some(look) = monster.copy_of().and_then(|i| self.looks.get(i)) {
                let palette = match monster.hurt {
                    0 if world.frozen() => &look.shielded,
                    0 => &look.palette,
                    _ => &WHITE,
                };
                let pictures = monster.pictures().into_iter();
                drawn.extend(pictures.filter_map(|(n, at)| Some(Drawn::sprite(look.sprites.get(n)?, at, palette))));
            } else if let Some(sheet) = pool.sheets.get(&monster.kind) {
                let ice = pool.ice.get(&monster.kind).filter(|_| world.frozen() && monster.freezes());
                let palette = if monster.hurt > 0 { &WHITE } else { ice.unwrap_or(&sheet.palette) };
                let pictures = monster.pictures().into_iter();
                drawn.extend(pictures.filter_map(|(n, at)| Some(Drawn::image(sheet.images.get(n)?, at, palette))));
            }
            drawn.extend(monster.pylon().map(|(n, at)| Drawn::image(&self.nodes[n], at, &pool.palette)));
            drawn.extend(monster.smoulders().and_then(|(at, ticks)| pool.smoulder(at, ticks)));
        }
        for node in world.nodes() {
            let index = if node.active() { NODE_OPEN + node.raised() } else { NODE_SHUT };
            drawn.push(Drawn::image(&self.nodes[index], (node.x, node.y), &pool.palette));
        }
        drawn.extend(world.gadgets().iter().filter_map(|g| pool.gadget(g)));
        drawn.extend(world.coins().iter().filter_map(|c| pool.coin(c)));
        for (player, look) in world.players().iter().zip(&self.looks) {
            // Anyone who cannot be hurt just now flickers.
            if !player.standing() || player.hurt == 0 && player.immune / 3 % 2 == 1 {
                continue;
            }
            let body = &player.body;
            // The flash frames are standing poses, so only use them when standing.
            let index = body.frame(player.flash() && body.walking_ticks == 0);
            let sprite = look.sprites.get(index).unwrap_or(&look.sprites[0]);
            let palette = match ticks / 4 % 2 {
                _ if player.hurt > 0 => &WHITE,
                0 if world.shielded() => &look.shielded,
                1 if world.powered() => &look.powered,
                _ => &look.palette,
            };
            drawn.push(Drawn::sprite(sprite, (body.x, body.y), palette));
            drawn.extend(pool.flash(player).filter(|_| player.flash()));
        }
        drawn.extend(world.bullets().iter().flat_map(|b| pool.shot(b)));
        drawn.extend(world.sights().iter().filter_map(|s| pool.sight(s)));
        drawn
    }

    /// The whole picture except for signs over it; a level is shown in this size.
    pub fn draw(&self, world: &World, art: &Art, three: &Three, between: Option<&Interlude>, ticks: u32, size: (usize, usize), frame: &mut Frame) {
        if let Some(it) = between {
            screens::draw(art, three, it, &self.characters, frame);
            return;
        }
        frame.clear(size);
        let mut view = world.view_of((size.0 as i32, size.1 as i32));
        view.1 += if world.shake() == 0 { 0 } else { [2, -2][usize::from(world.shake() / 2 % 2)] };
        if world.map_open() {
            screens::map(world, &self.contents, &self.tiles, &self.tile_pal, ticks / 12 % 2 == 0, frame);
        } else {
            let mut drawn = self.things(world, ticks);
            let cells = |x, y| (world.map().cell(x, y), world.floor(x, y));
            compose::frame(cells, &self.tiles, &self.tile_pal, view, &mut drawn, frame);
            screens::flash(world.flash(), frame);
        }
        // What is borrowed shows with whoever has borrowed it, and with it the power that it takes.
        let ready: Vec<_> = (0..world.players().len()).map(|i| world.ready(i)).collect();
        let who: Vec<Status> = world
            .players()
            .iter()
            .zip(self.characters.iter())
            .enumerate()
            .map(|(i, (p, &character))| Status {
                character,
                lends: ready.iter().enumerate().any(|(by, r)| by != i && r.is_some_and(|(from, _)| from == i)),
                lives: p.lives,
                endless: world.difficulty().easy(),
                score: p.score,
                special: ready[i].map_or(p.special, |(from, _)| world.players()[from].special),
                ability: ready[i].map(|(_, a)| a.index()),
                stamina: if p.standing() { p.health } else { 0 },
                most: p.most,
            })
            .collect();
        let people = world.players().iter().filter(|p| p.standing()).map(|p| &p.body);
        let bodies = people.chain(world.monsters().iter().map(|m| &m.body)).filter(|_| !world.map_open());
        let about: Vec<(i32, i32)> = bodies.map(|b| (b.x - view.0, b.y - view.1)).collect();
        let rest = Rest { nodes: world.nodes_left(), treasure: world.treasure(), about: &about };
        let Some(picture) = &three.hud else {
            hud::draw(&self.panel, art, &self.panel_pals, &who, &rest, frame);
            return;
        };
        frame.whole();
        // The map needs the room.
        if !world.map_open() {
            plate::draw(picture, &self.panel, art, &self.panel_pals[0], &who, &about, frame);
        }
        hud::team(&self.panel, &self.panel_pals[0], &rest, frame);
    }
}
