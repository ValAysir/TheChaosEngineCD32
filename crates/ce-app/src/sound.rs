//! Which music and which effects go with what happens.

use crate::mixer::{Effect, Feed, Order, Start, RATE};
use crate::custom::Tune;
use crate::save::Options;
use ce_data::disc::Disc;
use ce_data::song::Songs;
use ce_data::sounds::{Choice, Cue, Music};
use ce_data::GameData;
use ce_sim::{tuning, Noise};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Tracks of the disc.
const NARRATION: u8 = 2;
const SHOP: u8 = 3;
const TITLE: u8 = 4;
/// Songs in their place when there is no disc.
const TITLE_SONG: usize = 4;
const SHOP_SONG: usize = 5;
/// Songs of the ending: the voice, and what plays from when he goes.
const SPEECH_SONG: usize = 19;
const CREDITS_SONG: usize = 20;
/// Ticks in which the music of a new level comes in.
const RISING: u32 = 64;
/// Numbers in the table of effects.
const SMALL: u8 = 2;
const MIDDLE: u8 = 3;
const LARGE: u8 = 4;
const NODE: u8 = 28;
const STRUCK: u8 = 31;
const COIN: u8 = 32;
const SPAWN: u8 = 36;
/// "Players activated", and "player activated" for one.
const PLAYERS: u8 = 62;
const PLAYER: u8 = 94;
/// "Level complete", "world complete".
const LEVEL_DONE: u8 = 63;
const WORLD_DONE: u8 = 64;
const FUSE: u8 = 82;
const EXITS: u8 = 115;
/// By character: Navvie, Thug, Mercenary, Gentleman, Brigand, Preacher.
const HURT: [u8; 6] = [112, 113, 110, 111, 109, 114];

/// Where the game is, as far as the music cares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Now {
    Story,
    Title,
    Shop,
    /// On a level; `visit` counts every time that one begins. The place is the middle of the view.
    Level { letter: u8, visit: u32, x: i32, y: i32 },
    Silence,
    Speech,
    Going,
    Credits,
}

impl Now {
    /// Whether this is still the same music, apart from walking about.
    fn same(self, other: Now) -> bool {
        match (self, other) {
            (Now::Level { letter: a, visit: b, .. }, Now::Level { letter: c, visit: d, .. }) => (a, b) == (c, d),
            (Now::Going, Now::Credits) => true,
            _ => self == other,
        }
    }
}

/// The sounds of one world.
struct World {
    number: usize,
    songs: Arc<Songs>,
    clips: HashMap<u8, Arc<Vec<f32>>>,
    cues: Vec<Cue>,
    pickups: Vec<u8>,
    music: Vec<Music>,
    bar: u32,
}

impl World {
    fn load(data: &GameData, number: usize) -> Result<World, ce_data::DataError> {
        let (songs, cues) = (Arc::new(data.songs(number)?), data.effects(number)?);
        let mut clips = HashMap::new();
        for (pattern, _) in cues.iter().flat_map(|c| c.parts.iter().copied()) {
            clips.entry(pattern).or_insert_with(|| Arc::new(songs.effect(pattern.into(), RATE)));
        }
        // It burns on for ever in the file: here it lasts as long as the fuse.
        for (pattern, _) in cues.get(usize::from(FUSE)).into_iter().flat_map(|c| c.parts.iter()) {
            let clip: &mut Arc<Vec<f32>> = clips.entry(*pattern).or_default();
            Arc::make_mut(clip).truncate(usize::from(tuning::FUSE) * (RATE / 50) as usize);
        }
        Ok(World { number, songs, clips, cues, pickups: data.pickup_cues(number)?, music: data.music(number)?, bar: data.bar(number)? })
    }
}

pub struct Sound {
    orders: Sender<Order>,
    disc: Option<Disc>,
    /// Music of the player's own, and whether the intro has it.
    custom: Option<PathBuf>,
    use_custom: bool,
    world: Option<World>,
    level: Option<ce_data::level::Level>,
    /// The zone that the level begins with.
    first: u8,
    abilities: Vec<u8>,
    now: Option<Now>,
    playing: Music,
    hushed: bool,
    /// For effects that differ from time to time.
    turn: u32,
    /// The last orders in words.
    #[cfg(test)]
    pub said: Vec<String>,
}

fn world_of(letter: u8) -> usize {
    usize::from(letter.saturating_sub(b'A') / 4).min(3)
}

impl Sound {
    /// Orders go to whoever has the other end, or nowhere.
    pub fn new(disc: Option<Disc>) -> (Sound, Receiver<Order>) {
        let (orders, taken) = channel();
        let sound = Sound {
            orders,
            disc,
            custom: None,
            use_custom: false,
            world: None,
            level: None,
            first: 0,
            abilities: Vec::new(),
            now: None,
            playing: Music::default(),
            hushed: false,
            turn: 0,
            #[cfg(test)]
            said: Vec::new(),
        };
        (sound, taken)
    }

    /// Music that could go with the intro.
    pub fn with_custom(mut self, custom: Option<PathBuf>) -> Sound {
        self.custom = custom;
        self
    }

    pub fn has_custom(&self) -> bool {
        self.custom.is_some()
    }

    /// Whether the intro has it instead of its own sound; it needs to be there for that.
    pub fn use_custom(&mut self, on: bool) {
        self.use_custom = on;
    }

    /// How long the story is told, in ticks, if there is a disc to tell it.
    pub fn narration(&self) -> Option<u32> {
        Some(self.disc.as_ref()?.track(NARRATION)?.ticks())
    }

    fn give(&mut self, _words: impl FnOnce() -> String, order: Order) {
        #[cfg(test)]
        self.said.push(_words());
        // With no device there is nobody to hear it.
        let _ = self.orders.send(order);
    }

    /// Starts a song, or ends what plays.
    fn song(&mut self, songs: Option<(&Arc<Songs>, usize)>, start: Start) {
        let number = songs.map(|(_, n)| n);
        let player = songs.map(|(songs, n)| songs.play(n));
        self.give(|| format!("song {number:?} {start:?}"), Order::Song(player, start));
    }

    fn track(&mut self, n: Option<u8>) {
        let feed = self.disc.clone().zip(n).map(|(disc, n)| {
            Feed::new(move || {
                let mut track = disc.track(n)?;
                Some(move |out: &mut [i16]| track.read(out))
            })
        });
        self.give(|| format!("track {n:?}"), Order::Track(feed));
    }

    /// A track of the disc, or without one a song of the shop's.
    fn track_or(&mut self, data: &GameData, track: u8, song: usize) {
        if self.disc.is_some() {
            self.song(None, Start::Now);
            self.track(Some(track));
        } else {
            let songs = data.shop_songs().ok().map(Arc::new);
            self.song(songs.as_ref().map(|s| (s, song)), Start::Now);
        }
    }

    /// Follows the game, tick by tick.
    pub fn follow(&mut self, data: &GameData, now: Now) {
        let same = self.now.is_some_and(|before| before.same(now));
        let before = self.now.replace(now);
        if !same {
            // The end of a level is still heard in the shop, and that of the last boss after him.
            if !matches!(now, Now::Shop | Now::Silence) {
                self.give(|| "quiet".into(), Order::Quiet);
            }
            self.playing = Music::default();
        }
        match now {
            Now::Level { letter, x, y, .. } => {
                if !same {
                    self.arrive(data, letter);
                }
                self.walk(x, y, !same);
            }
            _ if same => {}
            Now::Story => {
                self.song(None, Start::Now);
                match self.custom.clone().filter(|_| self.use_custom) {
                    Some(path) => {
                        let feed = Feed::new(move || {
                            let mut tune = Tune::open(&path).ok()?;
                            Some(move |out: &mut [i16]| tune.read(out))
                        });
                        self.give(|| "custom".into(), Order::Track(Some(feed)));
                    }
                    None => self.track(Some(NARRATION)),
                }
            }
            Now::Title => self.track_or(data, TITLE, TITLE_SONG),
            Now::Shop => self.track_or(data, SHOP, SHOP_SONG),
            Now::Silence => {
                self.song(None, Start::Now);
                self.track(None);
            }
            Now::Speech | Now::Going | Now::Credits => {
                if !matches!(before, Some(Now::Speech | Now::Going)) {
                    self.track(None);
                }
                let song = match now {
                    Now::Speech => SPEECH_SONG,
                    _ => CREDITS_SONG,
                };
                let songs = data.ending_songs().ok().map(Arc::new);
                self.song(songs.as_ref().map(|s| (s, song)), Start::Now);
            }
        }
    }

    fn arrive(&mut self, data: &GameData, letter: u8) {
        let number = world_of(letter);
        if self.world.as_ref().is_none_or(|w| w.number != number) {
            self.world = World::load(data, number).map_err(|e| eprintln!("no sound for this world: {e}")).ok();
        }
        if self.abilities.is_empty() {
            self.abilities = data.ability_cues().unwrap_or_default();
        }
        self.level = data.level(letter as char).ok();
        self.first = data.first_zone(letter as char).unwrap_or(0);
    }

    /// The music of the part of the level in view. Some have none of their own: it stays as it is.
    fn walk(&mut self, x: i32, y: i32, fresh: bool) {
        let zone = if fresh { self.first } else { self.level.as_ref().map_or(0, |l| l.zone(x, y)) };
        let music = usize::from(zone).checked_sub(1).and_then(|n| self.world.as_ref()?.music.get(n).copied());
        let before = self.playing;
        let next = music.unwrap_or(before);
        if fresh || next.song != before.song {
            if let Some(world) = &self.world {
                let (songs, start) = (world.songs.clone(), if fresh { Start::Rising(RISING) } else { Start::Bar(world.bar) });
                self.song(next.song.map(|n| (&songs, n.into())), start);
            }
        }
        if fresh || next.track != before.track {
            self.track(next.track);
        }
        self.playing = next;
    }

    pub fn hush(&mut self, on: bool) {
        if std::mem::replace(&mut self.hushed, on) != on {
            self.give(|| format!("hush {on}"), Order::Hush(on));
        }
    }

    /// Volumes as people hear them: half way sounds about half as loud.
    pub fn volumes(&mut self, options: Options, muted: bool) {
        let loud = |n: u8| if muted { 0.0 } else { (f32::from(n.min(10)) / 10.0).powi(2) };
        let (music, effects) = (loud(options.music), loud(options.effects));
        self.give(|| format!("volumes {music:.2} {effects:.2}"), Order::Volumes { music, effects });
    }

    /// What made a noise in this tick, and which characters are playing.
    pub fn hear(&mut self, noises: &[Noise], characters: &[usize]) {
        for &noise in noises {
            let listed = |list: &[u8], n: usize| list.get(n).copied().unwrap_or(0);
            let n = match noise {
                // Monsters' shots follow one after the other in the table, from the lobbed ones on.
                Noise::Shot(kind @ 12..=15) => kind + 4,
                Noise::Shot(19) => 22,
                Noise::Shot(25) => 120,
                Noise::Shot(30) => 18,
                Noise::Shot(_) => 0,
                Noise::Struck => STRUCK,
                Noise::Small => SMALL,
                Noise::Middle => MIDDLE,
                Noise::Large => LARGE,
                Noise::Node => NODE,
                Noise::Exits => EXITS,
                Noise::Coin => COIN,
                Noise::Spawn => SPAWN,
                Noise::Table(n) => n,
                Noise::Pickup(n) => self.world.as_ref().map_or(0, |w| listed(&w.pickups, n.into())),
                Noise::Ability(ability) => listed(&self.abilities, ability.index()),
                Noise::Fuse => FUSE,
                // Whoever falls cries out once more. The original says nothing else.
                Noise::Hurt(i) | Noise::Down(i) => characters.get(i).map_or(0, |&c| listed(&HURT, c)),
                Noise::Over => 0,
                Noise::Begin { all } => if all { PLAYERS } else { PLAYER },
                Noise::LevelDone => LEVEL_DONE,
                Noise::WorldDone => WORLD_DONE,
            };
            self.effect(n);
        }
    }

    /// Something to hear how loud effects are.
    pub fn sample(&mut self, data: &GameData) {
        if self.world.is_none() {
            self.world = World::load(data, 0).ok();
        }
        self.effect(COIN);
    }

    fn effect(&mut self, n: u8) {
        let Some(world) = &self.world else {
            return;
        };
        let Some(cue) = world.cues.get(usize::from(n)).filter(|c| !c.parts.is_empty()) else {
            return;
        };
        self.turn = self.turn.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let part = |(pattern, volume): (u8, u8)| Some((pattern, world.clips.get(&pattern)?, f32::from(volume) / 64.0));
        let effect = match cue.choice {
            Choice::Any => {
                let Some((id, clip, volume)) = part(cue.parts[(self.turn >> 16) as usize % cue.parts.len()]) else {
                    return;
                };
                Effect { clip: clip.clone(), id, volume, alone: cue.alone }
            }
            Choice::InOrder => {
                let parts: Vec<_> = cue.parts.iter().filter_map(|&p| part(p)).collect();
                let Some(&(id, clip, volume)) = parts.first() else {
                    return;
                };
                let (clip, volume) = if parts.len() == 1 {
                    (clip.clone(), volume)
                } else {
                    let all = parts.iter().flat_map(|(_, clip, volume)| clip.iter().map(move |v| v * volume));
                    (Arc::new(all.collect()), 1.0)
                };
                Effect { clip, id, volume, alone: cue.alone }
            }
        };
        self.give(|| format!("effect {n}"), Order::Effect(effect));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn the_ending_begins_with_the_voice() {
        let folder = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
        let data = GameData::open(std::path::Path::new(&folder)).unwrap();
        let (mut sound, _orders) = Sound::new(None);
        let mut songs = |now| {
            sound.said.clear();
            sound.follow(&data, now);
            sound.said.iter().filter(|s| s.starts_with("song")).cloned().collect::<Vec<_>>()
        };
        assert_eq!(songs(Now::Speech), ["song Some(19) Now"]);
        assert_eq!(songs(Now::Going), ["song Some(20) Now"]);
        // The music goes on through the credits.
        assert!(songs(Now::Credits).is_empty());
    }

    #[test]
    #[ignore]
    fn no_effect_goes_on_for_ever_and_shots_are_heard() {
        let folder = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
        let data = GameData::open(std::path::Path::new(&folder)).unwrap();
        let (mut sound, orders) = Sound::new(None);
        for letter in [b'A', b'E', b'I', b'M'] {
            sound.follow(&data, Now::Level { letter, visit: letter.into(), x: 0, y: 0 });
            let world = world_of(letter);
            let shots: Vec<u8> = (0..45).filter(|&kind| {
                while orders.try_recv().is_ok() {}
                sound.hear(&[Noise::Shot(kind)], &[0, 1]);
                orders.try_recv().is_ok()
            }).collect();
            let all = if world < 2 { vec![12, 13, 14, 15, 19, 25, 30] } else { vec![12, 14, 15, 25, 30] };
            assert_eq!(shots, all, "{world}");
            sound.hear(&[Noise::Fuse], &[0, 1]);
            let Ok(Order::Effect(fuse)) = orders.try_recv() else { panic!("no fuse") };
            let ticks = fuse.clip.len() as u32 * 50 / RATE;
            assert!((30..=u32::from(tuning::FUSE) + 1).contains(&ticks), "{ticks}");
            for noise in [Noise::Struck, Noise::Spawn, Noise::Small, Noise::Middle, Noise::Large, Noise::Node, Noise::Exits, Noise::Coin, Noise::Down(0), Noise::Hurt(1), Noise::Begin { all: true }, Noise::Begin { all: false }, Noise::LevelDone, Noise::WorldDone] {
                sound.hear(&[noise], &[0, 1]);
                let Ok(Order::Effect(effect)) = orders.try_recv() else { panic!("{noise:?} is silent in world {world}") };
                assert!(effect.clip.len() < 5 * RATE as usize, "{noise:?}");
            }
        }
    }
}
