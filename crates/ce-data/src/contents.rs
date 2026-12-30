//! What a level holds besides its map. See `docs/formats.md`.

use crate::level::{records, Level};
use crate::pickups::PickupKind;
use crate::DataError;

/// 3x3 cells, row by row; `None` leaves the map as it is.
pub type Stamp = [Option<u16>; 9];

/// Stepping on the cell raises the event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trigger {
    pub x: u16,
    pub y: u16,
    pub event: u16,
    pub condition: u16,
}

/// When a block of scenery changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Event(u16),
    /// An exit, which opens once this many nodes are active.
    Nodes { needed: u8, exit: u8 },
    /// A barrier that takes this much shooting.
    Shots(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub x: u16,
    pub y: u16,
    pub when: When,
    /// From zero up: drawn at the start and taken away by the change. Below: `-n` is drawn by it.
    pub stamp: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pickup {
    pub x: u16,
    pub y: u16,
    pub cell: u16,
}

/// Something placed on the level; `x`, `y` is its sprite's top-left in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Object {
    pub x: u16,
    pub y: u16,
    /// 7 is a node.
    pub kind: u16,
    pub health: u8,
    /// Raised when it is destroyed; 0 for none.
    pub event: u8,
    /// An event that takes it away; 0 for none.
    pub gone_on: u8,
    /// Pixels it moves in one of the original's steps, which last two ticks.
    pub speed: u8,
    /// Its first image.
    pub image: u8,
    /// The round it walks until it is disturbed; 0 for none. For what stands still,
    /// one more than the direction it faces, or 0 to turn to people.
    pub patrol: u8,
    /// How it shoots; 0 for not at all.
    pub shot: u8,
    /// Ticks between its shots.
    pub reload: u16,
    /// As `speed`.
    pub shot_speed: u8,
    /// In cells.
    pub shot_range: u8,
    pub damage: u8,
    pub points: u16,
}

pub const NODE: u16 = 7;

/// Scenery with a life of its own: switches, dens and rocks. It can be shot to pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thing {
    pub x: u16,
    pub y: u16,
    /// How much shooting it takes.
    pub strength: u16,
    /// Stamp drawn at the start.
    pub idle: Option<u8>,
    /// Stamp drawn once it is awake.
    pub awake: Option<u8>,
    pub broken: Broken,
    /// Raised when it breaks; 0 for none.
    pub event: u16,
    /// An event that wakes it. With 0 it is awake from the start.
    pub wakes_on: u16,
    /// An event that breaks it; 0 for none.
    pub breaks_on: u16,
    pub den: Option<Den>,
    /// How it goes up when it breaks: 0 in silence, with 16 a large burst, else a small one.
    pub puff: u8,
    /// Heard when it breaks, by its number in the table of effects; 0 for nothing.
    pub sound: u8,
    /// Starts a node as well when it breaks.
    pub starts_node: bool,
    /// As it wakes, the map shows from underneath.
    pub clears: bool,
    /// Nothing more happens to it once it has woken.
    pub gone: bool,
    /// Raised as it wakes; 0 for none.
    pub calls: u16,
    /// Awake it comes up and goes down again: ticks for which it is up, and down.
    pub pops: Option<(u16, u16)>,
}

/// A thing that sends monsters out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Den {
    /// What comes out; `x`, `y` is where its sprite's top-left would be.
    pub sends: Object,
    /// How many in all; `None` for no end.
    pub count: Option<u8>,
    /// Ticks before the first, and between one and the next.
    pub first: u16,
    pub pause: u16,
    /// Heard as it opens and as it shuts, by its number in the table of effects; 0 for nothing.
    pub sound: u8,
    /// Drawn when something comes out, when it closes again, and when it has sent out the last.
    pub open: Option<Broken>,
    pub shut: Option<Broken>,
    pub spent: Option<Broken>,
    /// Raised once it has sent out the last; 0 for none.
    pub spent_event: u16,
}

/// What a broken thing leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broken {
    AsItWas,
    /// The map from underneath.
    Bare,
    Stamp(u8),
}

/// Where an exit leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Exit {
    pub level: char,
    pub entrance: u16,
}

#[derive(Debug, Clone, Default)]
pub struct Contents {
    pub stamps: Vec<Stamp>,
    pub triggers: Vec<Trigger>,
    pub changes: Vec<Change>,
    pub pickups: Vec<Pickup>,
    /// What each pickup tile does, from `FIRST_PICKUP` on.
    pub kinds: Vec<PickupKind>,
    pub objects: Vec<Object>,
    pub things: Vec<Thing>,
    /// Where people arrive, by entrance: between the two characters, in pixels.
    pub starts: Vec<(u16, u16)>,
    pub exits: Vec<Exit>,
    /// Rounds that monsters walk, as moves for every second tick. Number 0 is empty.
    pub patrols: Vec<Vec<(i8, i8)>>,
    /// By kind of object: whether it leaves a coin.
    pub leaves_coin: Vec<bool>,
    /// How long a coin lies there.
    pub coin_ticks: u16,
    /// The last boss's shots, on his level.
    pub baron: Vec<Object>,
}

fn word(data: &[u8], at: usize) -> Result<u16, DataError> {
    let bytes = data.get(at..at + 2).ok_or(DataError::BadLevel)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn long(data: &[u8], at: usize) -> Result<usize, DataError> {
    Ok(usize::from(word(data, at)?) << 16 | usize::from(word(data, at + 2)?))
}

fn byte(data: &[u8], at: usize) -> Result<u8, DataError> {
    data.get(at).copied().ok_or(DataError::BadLevel)
}

/// Entry `n` of `SNGARC.BIN`, still packed. Runs to the end of the file.
pub fn archive_entry(archive: &[u8], n: usize) -> Result<&[u8], DataError> {
    archive.get(long(archive, n * 4)?..).ok_or(DataError::BadLevel)
}

/// `levels` is `LEVSDAT.BIN`, `placed` the level's object list, `index` 0 for level A.
pub fn parse(level: &Level, levels: &[u8], placed: &[u8], index: usize) -> Result<Contents, DataError> {
    let table = long(levels, 0)?;
    let about = long(levels, table + index * 4)?;
    let (kinds, starts, exits) = (long(levels, about)?, long(levels, about + 4)?, long(levels, about + 8)?);
    let points = long(levels, about + 14)?;
    let mut contents = Contents {
        stamps: stamps(level.section(1))?,
        triggers: triggers(level.section(3))?,
        changes: changes(level.section(4))?,
        pickups: pickups(level.section(5))?,
        objects: objects(placed, levels, kinds, points)?,
        things: things(level.section(2), levels, kinds, points)?,
        patrols: patrols(levels)?,
        leaves_coin: leaves_coin(levels)?,
        coin_ticks: word(levels, long(levels, 0xC)? + 18)?.saturating_mul(2),
        ..Contents::default()
    };
    // Neither table has a length: read as many exits as the level uses,
    // and as many starts as lie between the two tables.
    let used = contents.changes.iter().filter_map(|c| match c.when {
        When::Nodes { exit, .. } => Some(usize::from(exit) + 1),
        _ => None,
    });
    for n in 0..used.max().unwrap_or(0) {
        let at = exits + n * 6;
        // Upper or lower case, by the game's own rule.
        let level = char::from((word(levels, at)? & 0xDF) as u8);
        if !('A'..='P').contains(&level) {
            return Err(DataError::BadLevel);
        }
        contents.exits.push(Exit { level, entrance: word(levels, at + 2)? });
    }
    for n in 0..exits.saturating_sub(starts) / 4 {
        contents.starts.push((word(levels, starts + n * 4)?, word(levels, starts + n * 4 + 2)?));
    }
    Ok(contents)
}

fn stamps(section: &[u8]) -> Result<Vec<Stamp>, DataError> {
    if section.is_empty() {
        return Ok(Vec::new());
    }
    (0..usize::from(word(section, 0)?))
        .map(|n| {
            let mut stamp = [None; 9];
            for (i, cell) in stamp.iter_mut().enumerate() {
                *cell = Some(word(section, 2 + n * 18 + i * 2)?).filter(|c| c & 0x8000 == 0);
            }
            Ok(stamp)
        })
        .collect()
}

fn triggers(section: &[u8]) -> Result<Vec<Trigger>, DataError> {
    records_of(section)?
        .into_iter()
        .map(|r| Ok(Trigger { x: word(r, 0)?, y: word(r, 2)?, event: word(r, 4)?, condition: word(r, 6)? }))
        .collect()
}

fn changes(section: &[u8]) -> Result<Vec<Change>, DataError> {
    records_of(section)?
        .into_iter()
        .map(|r| {
            let code = word(r, 26)?;
            let when = if code & 0x8000 != 0 {
                When::Nodes { needed: code as u8, exit: (code >> 8) as u8 & 31 }
            } else if code & 0x2000 != 0 {
                When::Event((code | 0xC000).wrapping_neg())
            } else {
                When::Shots(code)
            };
            Ok(Change { x: word(r, 0)?, y: word(r, 2)?, when, stamp: byte(r, 29)? as i8 })
        })
        .collect()
}

fn pickups(section: &[u8]) -> Result<Vec<Pickup>, DataError> {
    records_of(section)?
        .into_iter()
        .map(|r| Ok(Pickup { x: word(r, 0)?, y: word(r, 2)?, cell: word(r, 6)? }))
        .collect()
}

fn records_of(section: &[u8]) -> Result<Vec<&[u8]>, DataError> {
    if section.is_empty() {
        Ok(Vec::new())
    } else {
        records(section)
    }
}

/// What a thing's script does up to its end.
#[derive(Default)]
struct Script {
    /// Stamps it draws.
    drawn: Vec<u8>,
    /// Whether it raises the thing's event.
    raises: bool,
    /// Whether that is all, and the thing is done with.
    ends: bool,
    /// Whether it goes round and round.
    loops: bool,
    /// Whether it goes on to the next one.
    leads_on: bool,
    /// The original's steps for which it waits in all.
    waits: u16,
    /// How many stamps it has drawn when it sends something out, if it does.
    sends: Option<usize>,
    starts_node: bool,
    /// The first of its puffs of smoke and of its sounds; 0 for none.
    puff: u8,
    sound: u8,
}

fn script(levels: &[u8], mut at: usize) -> Result<Script, DataError> {
    let mut script = Script::default();
    // No real script is anywhere near this long.
    for _ in 0..200 {
        match byte(levels, at)? {
            code @ (4 | 6 | 10) => {
                script.ends = code == 6;
                script.loops = code == 4;
                return Ok(script);
            }
            8 | 16 => script.drawn.push(byte(levels, at + 1)?),
            14 => script.raises = true,
            2 => script.sends = Some(script.drawn.len()),
            24 => script.starts_node = true,
            20 if script.puff == 0 => script.puff = byte(levels, at + 1)?,
            22 if script.sound == 0 => script.sound = byte(levels, at + 1)?,
            12 => {
                script.leads_on = true;
            }
            0 => script.waits += u16::from(byte(levels, at + 1)?),
            18 | 20 | 22 => {}
            _ => return Err(DataError::BadLevel),
        }
        at += match byte(levels, at)? {
            0 | 8 | 16 | 20 | 22 => 2,
            _ => 1,
        };
    }
    Err(DataError::BadLevel)
}

fn look(stamp: u8) -> Broken {
    if stamp & 0x80 != 0 { Broken::Bare } else { Broken::Stamp(stamp) }
}

fn things(section: &[u8], levels: &[u8], kinds: usize, points: usize) -> Result<Vec<Thing>, DataError> {
    records_of(section)?
        .into_iter()
        .filter(|r| r.get(..4) != Some(&[0; 4]))
        .map(|r| {
            let scripts = long(levels, 0x40)?;
            // Four scripts each: idle, awake, broken, worn out.
            let entry = scripts + usize::from(word(r, 12)?) * 16;
            let at = |n: usize| Ok::<_, DataError>(scripts + long(levels, entry + n * 4)?);
            let stamp = |n: Option<&u8>| n.copied().filter(|n| n & 0x80 == 0);
            let Script { drawn: idle, leads_on, .. } = script(levels, at(0)?)?;
            let Script { drawn: awake, sends, sound: gate, raises: calls, ends, loops, waits, .. } = script(levels, at(1)?)?;
            let Script { drawn: broken, raises, starts_node, puff, sound, .. } = script(levels, at(2)?)?;
            // Stamp 0 in a script means to draw nothing.
            let broken = match broken.iter().rfind(|&&n| n != 0) {
                None => Broken::AsItWas,
                Some(n) if n & 0x80 != 0 => Broken::Bare,
                Some(&n) => Broken::Stamp(n),
            };
            let wakes = word(r, 56)?;
            let sleeps = wakes & 0x8000 != 0;
            // Stamp 0 means to draw nothing.
            let last = |drawn: &[u8]| drawn.iter().copied().rfind(|&n| n != 0).map(look);
            // One that wakes by itself after a while can just as well be left as it is.
            let wakes_ever = leads_on && (sleeps || wakes == 0) && sends.is_none();
            let den = match sends {
                None => None,
                Some(n) => {
                    let spent = script(levels, at(3)?)?;
                    Some(Den {
                        sends: sent(r, levels, kinds, points)?,
                        count: Some(byte(r, 58)?).filter(|&n| n < 0x80).map(|n| n.max(1)),
                        first: if sleeps { 0 } else { wakes.saturating_mul(2) },
                        pause: u16::from(byte(r, 59)?) * 2,
                        sound: gate,
                        open: last(&awake[..n]),
                        shut: last(&awake[n..]),
                        spent: last(&spent.drawn),
                        spent_event: if spent.raises { word(r, 54)? } else { 0 },
                    })
                }
            };
            Ok(Thing {
                x: word(r, 0)?,
                y: word(r, 2)?,
                strength: word(r, 8)?,
                idle: stamp(idle.first()),
                // A den's changes come as it opens.
                awake: stamp(awake.first()).filter(|&n| n != 0 && den.is_none()),
                broken,
                event: if raises { word(r, 54)? } else { 0 },
                wakes_on: if sleeps { wakes.wrapping_neg() } else { 0 },
                breaks_on: word(r, 18)?,
                den,
                puff,
                sound,
                starts_node,
                clears: wakes_ever && !loops && awake.last() == Some(&0xFF),
                pops: (wakes_ever && idle == [0xFF] && awake.len() == 1 && awake[0] < 0x80 && waits > 0 && !ends && !loops)
                    .then_some(((waits + 1) * 2, u16::from(byte(r, 59)?).max(1) * 2)),
                gone: wakes_ever && ends,
                calls: if wakes_ever && calls { word(r, 54)? } else { 0 },
            })
        })
        .collect()
}

/// What a den sends out, from the level's list of object kinds.
fn sent(thing: &[u8], levels: &[u8], kinds: usize, points: usize) -> Result<Object, DataError> {
    let index = usize::from(word(thing, 14)?);
    let field = |n: usize| word(levels, kinds + index * 20 + n * 2);
    let small = |n: usize| Ok::<_, DataError>(field(n)?.min(255) as u8);
    let kind = field(0)?;
    // A few kinds do not appear right at the den's corner.
    let (dx, dy) = match kind {
        28 => (8, 3),
        35 => (8, 16),
        _ => (0, 0),
    };
    Ok(Object {
        x: word(thing, 0)? * 16 + dx,
        y: word(thing, 2)? * 16 + dy,
        kind,
        health: field(1)? as u8,
        event: word(thing, 16)? as u8,
        gone_on: 0,
        speed: small(2)?,
        image: small(9)?,
        patrol: small(8)?,
        shot: small(3)? & 0x7F,
        reload: field(4)?.saturating_mul(2),
        shot_speed: (field(6)? >> 8) as u8,
        shot_range: field(6)? as u8,
        damage: small(5)?,
        points: word(levels, points + index * 2)?,
    })
}

/// As many rounds as offsets fit before the first of them.
fn patrols(levels: &[u8]) -> Result<Vec<Vec<(i8, i8)>>, DataError> {
    let table = long(levels, 0x10)?;
    let count = usize::from(word(levels, table)?) / 2;
    let mut all = vec![Vec::new()];
    for n in 1..count {
        let at = table + usize::from(word(levels, table + n * 2)?);
        let moves = levels.get(at..).ok_or(DataError::BadLevel)?.iter().take_while(|&&b| b != 0xFF);
        let along = |b: u8, back: u8, on: u8| i8::from(b & on != 0) - i8::from(b & back != 0);
        all.push(moves.map(|&b| (along(b, 4, 8), along(b, 1, 2))).collect());
    }
    Ok(all)
}

/// Kinds of object from this number on never leave one.
const COIN_KINDS: usize = 43;

fn leaves_coin(levels: &[u8]) -> Result<Vec<bool>, DataError> {
    let at = long(levels, 0x48)?;
    let table = levels.get(at..at + COIN_KINDS).ok_or(DataError::BadLevel)?;
    Ok(table.iter().map(|&b| b == 1).collect())
}

fn objects(placed: &[u8], levels: &[u8], kinds: usize, points: usize) -> Result<Vec<Object>, DataError> {
    let length = usize::from(word(placed, 0)?);
    let list = placed.get(2..2 + length).ok_or(DataError::BadLevel)?;
    list.chunks_exact(20)
        .filter(|r| r[..4] != [0; 4])
        .map(|r| {
            let kind = word(levels, kinds + usize::from(r[11]) * 20)?;
            Ok(Object {
                x: word(r, 0)?,
                y: word(r, 2)?,
                kind,
                health: r[4],
                event: r[17],
                gone_on: r[8],
                speed: r[5],
                image: r[7],
                patrol: r[9],
                shot: r[12] & 0x7F,
                reload: u16::from(r[13]) * 2,
                shot_speed: r[14],
                shot_range: r[15],
                damage: r[16],
                points: word(levels, points + usize::from(r[11]) * 2)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(words: &[u16]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_be_bytes()).collect()
    }

    #[test]
    fn stamp_cells_with_the_top_bit_are_gaps() {
        let mut words = vec![1, 0xFFFE];
        words.extend([5; 8]);
        let s = stamps(&bytes(&words)).unwrap();
        assert_eq!((s.len(), s[0][0], s[0][1]), (1, None, Some(5)));
        assert!(stamps(&bytes(&words[..6])).is_err());
    }

    #[test]
    fn trigger_fields() {
        let t = triggers(&bytes(&[1, 8, 3, 4, 10, 2])).unwrap();
        assert_eq!(t, [Trigger { x: 3, y: 4, event: 10, condition: 2 }]);
        assert!(triggers(&bytes(&[1, 4, 3, 4])).is_err());
    }

    #[test]
    fn changes_by_event_and_by_nodes() {
        let record = |code: u16, stamp: u16| {
            let mut r = vec![7, 9];
            r.resize(13, 0);
            r.extend([code, stamp]);
            r
        };
        let mut words = vec![3, 30];
        words.extend(record(0x3FF1, 0xFB05));
        words.extend(record(0x8203, 0x00F3));
        words.extend(record(10, 0));
        let c = changes(&bytes(&words)).unwrap();
        assert_eq!(c[0], Change { x: 7, y: 9, when: When::Event(15), stamp: 5 });
        assert_eq!(c[1], Change { x: 7, y: 9, when: When::Nodes { needed: 3, exit: 2 }, stamp: -13 });
        assert_eq!(c[2].when, When::Shots(10));
    }

    #[test]
    fn pickup_and_missing_sections() {
        assert_eq!(pickups(&bytes(&[1, 8, 3, 4, 512, 900])).unwrap(), [Pickup { x: 3, y: 4, cell: 900 }]);
        assert!(pickups(&[]).unwrap().is_empty());
        assert!(stamps(&[]).unwrap().is_empty());
    }

    #[test]
    fn objects_take_their_kind_from_the_level_table() {
        let mut record = bytes(&[100, 200]);
        record.extend([4, 3, 0, 2, 12, 5, 0, 1, 0x95, 25, 6, 8, 9, 6, 0, 0]);
        let mut placed = bytes(&[40]);
        placed.extend(&record);
        placed.extend([0; 20]);
        let mut levels = vec![0; 20];
        levels.extend(bytes(&[7, 0, 30]));
        let o = objects(&placed, &levels, 0, 22).unwrap();
        let shooting = Object { shot: 21, reload: 50, shot_speed: 6, shot_range: 8, damage: 9, ..Object::default() };
        let expected = Object { x: 100, y: 200, kind: NODE, health: 4, event: 6, gone_on: 12, speed: 3, image: 2, patrol: 5, points: 30, ..shooting };
        assert_eq!(o, [expected]);
        assert!(objects(&placed[..30], &levels, 0, 22).is_err());
        assert!(objects(&placed, &levels[..10], 0, 0).is_err());
    }

    #[test]
    fn a_switch_and_its_scripts() {
        // One table entry of four offsets, then the scripts.
        let mut levels = vec![0u8; 0x44];
        levels[0x43] = 0x44;
        levels.extend([0, 0, 0, 16, 0, 0, 0, 20, 0, 0, 0, 23, 0, 0, 0, 23]);
        levels.extend([8, 5, 12, 4, 16, 2, 4, 20, 21, 22, 99, 8, 255, 14, 6]);
        let mut r = vec![0u16; 31];
        (r[0], r[1], r[4], r[9], r[27], r[28]) = (47, 20, 5, 9, 2, 0xFFFF);
        let mut words = vec![1, 62];
        words.extend(&r);
        let thing = things(&bytes(&words), &levels, 0, 0).unwrap()[0];
        assert_eq!((thing.x, thing.y, thing.strength), (47, 20, 5));
        assert_eq!((thing.idle, thing.awake, thing.broken), (Some(5), Some(2), Broken::Bare));
        assert_eq!((thing.puff, thing.sound), (21, 99));
        assert_eq!((thing.event, thing.wakes_on, thing.breaks_on), (2, 1, 9));
        assert_eq!((thing.clears, thing.gone, thing.calls), (false, false, 0));
        assert!(things(&bytes(&words), &levels[..0x50], 0, 0).is_err());
        // Awake it uncovers the map, raises its event and is done with.
        levels[0x54 + 4..0x54 + 7].copy_from_slice(&[14, 6, 0]);
        let read = |levels: &[u8]| things(&bytes(&words), levels, 0, 0).unwrap()[0];
        assert_eq!((read(&levels).clears, read(&levels).gone, read(&levels).calls), (false, true, 2));
        levels[0x54 + 4..0x54 + 7].copy_from_slice(&[16, 255, 6]);
        assert_eq!((read(&levels).clears, read(&levels).gone, read(&levels).calls, read(&levels).awake), (true, true, 0, None));
        // Up for some steps, then down for as many as its record says.
        levels[0x54] = 8;
        levels[0x55] = 255;
        levels[0x54 + 4..0x54 + 9].copy_from_slice(&[16, 2, 0, 12, 10]);
        words[2 + 29] = 0xFF28;
        let popping = things(&bytes(&words), &levels, 0, 0).unwrap()[0];
        assert_eq!((popping.pops, popping.awake), (Some((26, 80)), Some(2)));
        levels[0x54 + 4..0x54 + 9].copy_from_slice(&[16, 255, 6, 0, 0]);
        words[2 + 29] = 0;
        let read = |levels: &[u8]| things(&bytes(&words), levels, 0, 0).unwrap()[0];
        assert!(read(&levels).pops.is_none());
        // It never gets there from an idle that goes round.
        levels[0x56] = 4;
        assert!(!read(&levels).clears);
    }

    #[test]
    fn a_den_and_what_it_sends() {
        let mut levels = vec![0u8; 0x44];
        levels[0x43] = 0x44;
        levels.extend([0, 0, 0, 16, 0, 0, 0, 20, 0, 0, 0, 30, 0, 0, 0, 33]);
        // Idle; awake: open, send, shut; broken; spent.
        levels.extend([8, 0, 12, 4, 8, 23, 22, 100, 8, 25, 2, 8, 23, 10, 8, 255, 6, 8, 255, 14, 6]);
        let kinds = levels.len();
        levels.extend(bytes(&[11, 0x8005, 2, 21, 20, 7, 0x0308, 3, 1, 2, 30]));
        let mut r = vec![0u16; 31];
        (r[0], r[1], r[4], r[8], r[27], r[28], r[29]) = (4, 5, 10, 33, 2, 0xFFFB, 0x031E);
        let mut words = vec![1, 62];
        words.extend(&r);
        let thing = things(&bytes(&words), &levels, kinds, kinds + 20).unwrap()[0];
        assert_eq!((thing.awake, thing.wakes_on), (None, 5));
        let den = thing.den.unwrap();
        assert_eq!((den.count, den.first, den.pause, den.spent_event), (Some(3), 0, 60, 2));
        assert_eq!((den.open, den.shut, den.spent), (Some(Broken::Stamp(25)), Some(Broken::Stamp(23)), Some(Broken::Bare)));
        assert_eq!(den.sound, 100);
        let o = den.sends;
        assert_eq!((o.x, o.y, o.kind, o.health, o.event, o.speed, o.shot), (64, 80, 11, 5, 33, 2, 21));
        assert_eq!((o.reload, o.damage, o.shot_speed, o.shot_range, o.patrol, o.points), (40, 7, 3, 8, 1, 30));
        // Without end, and awake after a while.
        (words[2 + 28], words[2 + 29]) = (10, 0xFF41);
        let den = things(&bytes(&words), &levels, kinds, kinds + 20).unwrap()[0].den.unwrap();
        assert_eq!((den.count, den.first), (None, 20));
    }

    #[test]
    fn rounds_are_moves_up_to_the_end_mark() {
        let mut levels = vec![0u8; 0x14];
        levels[0x13] = 0x14;
        // Offsets of two rounds, the first of them unused.
        levels.extend([0, 4, 0, 4, 1, 10, 0, 0xFF, 9]);
        assert_eq!(patrols(&levels).unwrap(), [vec![], vec![(0, -1), (1, 1), (0, 0)]]);
        assert!(patrols(&levels[..0x15]).is_err());
    }

    #[test]
    fn archive_entry_out_of_range_is_error() {
        assert!(archive_entry(&[0, 0, 1, 0], 0).is_err());
        assert!(archive_entry(&[0, 0], 0).is_err());
        assert_eq!(archive_entry(&[0, 0, 0, 4, 9], 0).unwrap(), [9]);
    }
}
