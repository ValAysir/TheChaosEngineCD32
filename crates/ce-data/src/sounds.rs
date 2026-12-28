//! Which effects and music belong to what. See `docs/formats.md`.

use crate::DataError;

/// In the settings: pointers to the effects and to the lists that some of them use.
const EFFECTS: usize = 0x20;
const LISTS: usize = 0x24;
const COUNT: usize = 121;
const LIST_END: u16 = 0xFFFF;
/// In the program: music by world, effects of the abilities, waits between bars by world.
const MUSIC: usize = 0x1DC10;
const ABILITIES: usize = 0x20D02;
const BARS: usize = 0x5BDE;
/// Row of a world in the pickup table; the fifth pointer is to the effects.
const PICKUPS: usize = 132_530 + 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// All of them, one after the other.
    InOrder,
    /// Any one.
    Any,
}

/// What to play for one effect number: patterns of the world's songs, and how loud (0 to 64).
/// Without parts it is silent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub choice: Choice,
    pub parts: Vec<(u8, u8)>,
    /// It silences the others and is not interrupted.
    pub alone: bool,
}

/// Music for one part of a level; `None`: nothing of that sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Music {
    pub song: Option<u8>,
    /// Of the disc.
    pub track: Option<u8>,
}

fn word(data: &[u8], at: usize) -> Result<u16, DataError> {
    let b = data.get(at..at + 2).ok_or(DataError::BadSounds)?;
    Ok(u16::from_be_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Result<usize, DataError> {
    Ok(usize::from(word(data, at)?) << 16 | usize::from(word(data, at + 2)?))
}

/// The effects as `world` (0 to 3) plays them. Number 0 is silent.
pub(crate) fn effects(settings: &[u8], world: usize) -> Result<Vec<Cue>, DataError> {
    let (table, lists) = (long(settings, EFFECTS)?, long(settings, LISTS)?);
    let silent = Cue { choice: Choice::InOrder, parts: Vec::new(), alone: false };
    let mut all = vec![silent.clone()];
    for n in 0..COUNT {
        let at = table + n * 4;
        let &[flags, pattern, volume, priority] = settings.get(at..at + 4).ok_or(DataError::BadSounds)? else {
            return Err(DataError::BadSounds);
        };
        if pattern == 0xFF || flags & 15 != 0 && flags >> world & 1 == 0 {
            all.push(silent.clone());
            continue;
        }
        let listed = |choice: Choice| -> Result<Vec<(u8, u8)>, DataError> {
            let mut at = lists + usize::from(word(settings, lists + usize::from(pattern) * 2)?);
            let count = match choice {
                Choice::Any => {
                    at += 2;
                    word(settings, at - 2)?.into()
                }
                Choice::InOrder => settings.len(),
            };
            let mut parts = Vec::new();
            while parts.len() < count && word(settings, at)? != LIST_END {
                parts.push((word(settings, at)? as u8, word(settings, at + 2)? as u8));
                at += 4;
            }
            Ok(parts)
        };
        let (choice, mut parts) = match flags & 0x60 {
            0 => (Choice::InOrder, vec![(pattern, volume)]),
            0x20 => (Choice::Any, listed(Choice::Any)?),
            _ => (Choice::InOrder, listed(Choice::InOrder)?),
        };
        parts.retain(|p| p.1 > 0);
        all.push(Cue { choice, parts, alone: priority & 0x80 != 0 });
    }
    Ok(all)
}

/// Music of the fifteen zones of `world`.
pub(crate) fn music(program: &[u8], world: usize) -> Result<Vec<Music>, DataError> {
    let row = program.get(MUSIC + world * 32..MUSIC + world * 32 + 32).ok_or(DataError::BadSounds)?;
    let some = |n: u8| Some(n).filter(|&n| n != 0);
    Ok((0..15).map(|zone| Music { song: some(row[zone]), track: some(row[16 + zone]) }).collect())
}

/// The zone whose music `level` (0 for A) begins with, wherever people come in.
pub(crate) fn first_zone(program: &[u8], level: usize) -> Result<u8, DataError> {
    program.get(MUSIC + 4 * 32 + level).copied().ok_or(DataError::BadSounds)
}

/// Ticks of a bar in `world`: a new song waits for the next.
pub(crate) fn bar(program: &[u8], world: usize) -> Result<u32, DataError> {
    word(program, BARS + world * 2).map(u32::from)
}

/// Effect numbers of the abilities, in their order.
pub(crate) fn abilities(program: &[u8]) -> Result<Vec<u8>, DataError> {
    (1..=14).map(|id| Ok(word(program, ABILITIES + id * 2)? as u8)).collect()
}

/// Effect numbers of the pickups of `world`, in tile order.
pub(crate) fn pickups(program: &[u8], world: usize) -> Result<Vec<u8>, DataError> {
    let table = long(program, PICKUPS + world * 28)?;
    (0..crate::pickups::COUNT).map(|i| Ok(word(program, table + i * 2)? as u8)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_with_and_without_lists() {
        let mut s = vec![0; 40];
        s[0x23] = 40;
        let lists = 40 + COUNT * 4;
        s[0x26..0x28].copy_from_slice(&(lists as u16).to_be_bytes());
        s.extend([0, 7, 50, 3, 0, 255, 50, 3, 2, 8, 50, 3, 32, 0, 9, 9, 64, 1, 9, 0x81, 0, 9, 0, 3]);
        s.resize(lists, 0xFF);
        for w in [4u16, 14, 2, 31, 20, 32, 15, 24, 50, 10, 40, 0xFFFF] {
            s.extend(w.to_be_bytes());
        }
        let cue = |choice, parts: &[(u8, u8)], alone| Cue { choice, parts: parts.to_vec(), alone };
        let none = cue(Choice::InOrder, &[], false);
        let all = effects(&s, 0).unwrap();
        assert_eq!(all.len(), COUNT + 1);
        assert_eq!(all[..4], [none.clone(), cue(Choice::InOrder, &[(7, 50)], false), none.clone(), none]);
        assert_eq!(all[4], cue(Choice::Any, &[(31, 20), (32, 15)], false));
        assert_eq!(all[5], cue(Choice::InOrder, &[(24, 50), (10, 40)], true));
        assert_eq!(all[6].parts, []);
        assert_eq!(effects(&s, 1).unwrap()[3].parts, [(8, 50)]);
        // A list that runs off the end.
        assert!(effects(&s[..s.len() - 2], 0).is_err());
        assert!(effects(&[0; 38], 0).is_err());
    }
}
