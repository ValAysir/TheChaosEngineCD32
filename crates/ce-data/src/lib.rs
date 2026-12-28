//! Reads the original CD32 files. No SDL, no game logic.

mod error;
pub mod gfx;
pub mod level;
pub mod palette;
pub mod rnc;
pub mod spawn;

pub use error::DataError;
use spawn::Spawn;
use gfx::{Sprite, Tile};
use level::Level;
pub use palette::Palette;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const LEVELS: std::ops::RangeInclusive<char> = 'A'..='P';
/// The program file, and where its packed image starts.
const PROGRAM: &str = "ACHAOS";
const PROGRAM_PACKED_AT: usize = 628;
/// The last level has its own palette instead of the one its file names.
const LAST_LEVEL_PALETTE: u8 = 41;
/// Palette bank of each character, in `CHARACTERS` order.
const CHARACTER_BANKS: [u8; 6] = [6, 8, 5, 4, 1, 7];
/// The one monster drawn so far, and its colour bank (from the program's file table).
const MONSTER: (&str, u8) = ("LIZMAN", 15);
/// File stems of the six characters.
pub const CHARACTERS: [&str; 6] = ["NAVVIE", "THUG", "MERCENRY", "GENTLMAN", "BRIGAND", "PREACHER"];

fn required_files() -> impl Iterator<Item = String> {
    LEVELS
        .map(|l| format!("{l}1CHAOS.CAS"))
        .chain((1..=6).map(|n| format!("LEV{n}BAK.BIN")))
        .chain(CHARACTERS.iter().map(|c| format!("{c}.BIN")))
        .chain([format!("{}.BIN", MONSTER.0), PROGRAM.to_owned()])
}

pub struct GameData {
    dir: PathBuf,
    /// Upper-cased name to real path, so lookups ignore case on every platform.
    files: HashMap<String, PathBuf>,
    /// The unpacked program, filled on first use.
    program: OnceCell<Vec<u8>>,
}

impl GameData {
    pub fn open(dir: &Path) -> Result<GameData, DataError> {
        let files = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| (e.file_name().to_string_lossy().to_ascii_uppercase(), e.path()))
            .collect();
        let data = GameData { dir: dir.to_owned(), files, program: OnceCell::new() };
        match required_files().find(|name| !data.files.contains_key(name)) {
            Some(name) => Err(data.missing(&name)),
            None => Ok(data),
        }
    }

    fn missing(&self, name: &str) -> DataError {
        DataError::Missing { dir: self.dir.clone(), name: name.to_owned() }
    }

    fn named(name: &str, source: DataError) -> DataError {
        DataError::File { name: name.to_owned(), source: Box::new(source) }
    }

    /// A file's contents, unpacked if it is packed.
    pub fn file(&self, name: &str) -> Result<Vec<u8>, DataError> {
        let path = self.files.get(&name.to_ascii_uppercase()).ok_or_else(|| self.missing(name))?;
        let raw = std::fs::read(path).map_err(|_| self.missing(name))?;
        if rnc::is_packed(&raw) {
            rnc::unpack(&raw).map_err(|e| Self::named(name, e.into()))
        } else {
            Ok(raw)
        }
    }

    pub fn level(&self, letter: char) -> Result<Level, DataError> {
        check_letter(letter)?;
        let name = format!("{letter}1CHAOS.CAS");
        Level::parse(&self.file(&name)?).map_err(|e| Self::named(&name, e))
    }

    pub fn tiles(&self, letter: char) -> Result<Vec<Tile>, DataError> {
        check_letter(letter)?;
        // World four's 380 tiles are split over two files; the second differs by half-world.
        let sets: &[u8] = match letter {
            'A'..='D' => &[1],
            'E'..='H' => &[2],
            'I'..='L' => &[3],
            'M' | 'N' => &[4, 5],
            _ => &[4, 6],
        };
        let mut tiles = Vec::new();
        for n in sets {
            let name = format!("LEV{n}BAK.BIN");
            tiles.extend(gfx::decode_tiles(&self.file(&name)?).map_err(|e| Self::named(&name, e))?);
        }
        Ok(tiles)
    }

    pub fn tile_palette(&self, letter: char) -> Result<Palette, DataError> {
        self.palette(letter, 0)
    }

    /// Colours for a character, numbered as in `CHARACTERS`.
    pub fn sprite_palette(&self, letter: char, character: usize) -> Result<Palette, DataError> {
        let bank = *CHARACTER_BANKS.get(character).ok_or(DataError::NoSuchCharacter(character))?;
        self.palette(letter, bank)
    }

    fn palette(&self, letter: char, bank: u8) -> Result<Palette, DataError> {
        // The low byte of the level's id picks the palette.
        let index = match self.level(letter)?.id.to_be_bytes()[1] {
            _ if letter == 'P' => LAST_LEVEL_PALETTE,
            n => n,
        };
        palette::from_program(self.program()?, index, bank).map_err(|e| Self::named(PROGRAM, e))
    }

    pub fn spawns(&self, letter: char) -> Result<Vec<Spawn>, DataError> {
        spawn::parse(&self.level(letter)?).map_err(|e| Self::named(&format!("{letter}1CHAOS.CAS"), e))
    }

    /// Where the player begins, in cells. Chosen by hand: where the game keeps it is not yet known.
    pub fn start(&self, letter: char) -> Option<(u16, u16)> {
        (letter == 'A').then_some((11, 73))
    }

    /// Walking frames (four for each of eight directions) and colours of a monster.
    pub fn monster(&self, letter: char) -> Result<(Vec<Sprite>, Palette), DataError> {
        Ok((self.sprites(MONSTER.0)?, self.palette(letter, MONSTER.1)?))
    }

    fn program(&self) -> Result<&[u8], DataError> {
        if let Some(program) = self.program.get() {
            return Ok(program);
        }
        let raw = self.file(PROGRAM)?;
        let packed = raw.get(PROGRAM_PACKED_AT..).unwrap_or_default();
        let program = rnc::unpack(packed).map_err(|e| Self::named(PROGRAM, e.into()))?;
        Ok(self.program.get_or_init(|| program))
    }

    /// Sprites for a character file stem such as `NAVVIE`.
    pub fn sprites(&self, name: &str) -> Result<Vec<Sprite>, DataError> {
        let name = format!("{name}.BIN");
        gfx::decode_sprites(&self.file(&name)?).map_err(|e| Self::named(&name, e))
    }
}

fn check_letter(letter: char) -> Result<(), DataError> {
    if LEVELS.contains(&letter) {
        Ok(())
    } else {
        Err(DataError::NoSuchLevel(letter))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("ce-data-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        /// Every file `open` requires, lower-cased to prove case does not matter.
        fn complete(tag: &str) -> Temp {
            let t = Temp::new(tag);
            for name in required_files() {
                fs::write(t.0.join(name.to_lowercase()), [0u8; 512]).unwrap();
            }
            t
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_files_in_any_case() {
        let t = Temp::complete("case");
        let data = GameData::open(t.path()).unwrap();
        assert!(data.file("NAVVIE.BIN").is_ok());
        assert_eq!(data.sprites("NAVVIE").unwrap().len(), 1);
    }

    #[test]
    fn names_folder_and_file() {
        let t = Temp::new("empty");
        let msg = GameData::open(t.path()).err().unwrap().to_string();
        assert!(msg.contains(t.path().to_str().unwrap()), "{msg}");
        assert!(msg.contains("A1CHAOS.CAS"), "{msg}");
        let gone = t.path().join("nope");
        let msg = GameData::open(&gone).err().unwrap().to_string();
        assert!(msg.contains("nope"), "{msg}");
    }

    #[test]
    fn damaged_file_is_named() {
        let t = Temp::complete("damaged");
        fs::write(t.path().join("X.BIN"), b"RNC\x01junk").unwrap();
        let msg = GameData::open(t.path()).unwrap().file("X.BIN").err().unwrap().to_string();
        assert!(msg.contains("X.BIN"), "{msg}");
    }

    #[test]
    fn bad_level_letter() {
        let t = Temp::complete("letter");
        let data = GameData::open(t.path()).unwrap();
        assert!(matches!(data.level('Q'), Err(DataError::NoSuchLevel('Q'))));
        assert!(matches!(data.tiles('@'), Err(DataError::NoSuchLevel('@'))));
    }

    #[test]
    fn world_four_second_half_uses_the_sixth_tileset() {
        let t = Temp::complete("world4b");
        fs::write(t.path().join("lev6bak.bin"), [0u8; 256]).unwrap();
        let data = GameData::open(t.path()).unwrap();
        assert_eq!(data.tiles('N').unwrap().len(), 8);
        assert_eq!(data.tiles('O').unwrap().len(), 6);
        assert_eq!(data.tiles('P').unwrap().len(), 6);
    }

    #[test]
    fn world_four_joins_two_tilesets() {
        let t = Temp::complete("world4");
        let data = GameData::open(t.path()).unwrap();
        assert_eq!(data.tiles('A').unwrap().len(), 4);
        assert_eq!(data.tiles('M').unwrap().len(), 8);
    }
}
