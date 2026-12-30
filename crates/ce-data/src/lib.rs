//! Reads the original CD32 files. No SDL, no game logic.

pub mod anim;
pub mod contents;
pub mod disc;
mod error;
pub mod gfx;
pub mod level;
pub mod monsters;
pub mod palette;
pub mod panel;
pub mod pickups;
pub mod rnc;
pub mod shop;
pub mod song;
pub mod sounds;
pub mod story;
pub mod weapons;

pub use error::DataError;
use contents::{Contents, Object};
use gfx::{Image, Sprite, Tile};
use level::Level;
use monsters::Sheet;
pub use palette::Palette;
use panel::Panel;
use pickups::PickupKind;
use anim::Film;
use story::{Ending, Menu, Painting, Picture, Scene};
use shop::{Ability, Art, Growth, Prices};
use song::Songs;
use sounds::{Cue, Music};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use weapons::Volley;

const LEVELS: std::ops::RangeInclusive<char> = 'A'..='P';
/// The program file, and where its packed image starts.
const PROGRAM: &str = "ACHAOS";
const PROGRAM_PACKED_AT: usize = 628;
/// The last level has its own palette instead of the one its file names.
const LAST_LEVEL_PALETTE: u8 = 41;
/// Palette bank of each character, in `CHARACTERS` order.
const CHARACTER_BANKS: [u8; 6] = [6, 8, 5, 4, 1, 7];
/// Colour bank of nodes and bullets (from the program's file table).
const THINGS_BANK: u8 = 10;
/// The panel, and the same dimmed.
const PANEL_BANKS: [u8; 2] = [2, 3];
const SIGNS_BANK: u8 = 9;
/// Number of the first pickup tile, straight after the scenery.
pub const FIRST_PICKUP: usize = 0x17C;
/// Entries of the archive: placed objects from level A, pickup tiles from world 1.
const ARCHIVE: &str = "SNGARC.BIN";
const ARCHIVE_BONUS: usize = 5;
const ARCHIVE_SHOP: usize = 6;
/// The hiring screen and the title.
const ARCHIVE_HIRE: usize = 27;
const ARCHIVE_TITLE: usize = 28;
const ARCHIVE_OBJECTS: usize = 7;
const ARCHIVE_PICKUPS: usize = 23;
/// Songs of the four worlds; then those of the shop and menus.
const ARCHIVE_SONGS: usize = 0;
const ARCHIVE_SHOP_SONGS: usize = 4;
/// Samples that all worlds share, before their own; and what the shop's songs count to its second file.
const SAMPLES: &str = "LEV9.INS";
const SHOP_SAMPLES: usize = 0x1721E;
const LEVEL_TABLE: &str = "LEVSDAT.BIN";
/// Pictures of the monsters, so that a missing one is known at once and not levels later.
const MONSTERS: [&str; 32] = [
    "BEAST", "BEETLE", "BLOB", "COCOON", "COMPOST", "DHTURRET", "DUSTDEVL", "EMPLACMT", "ENGYBALL", "FIRE_MAN",
    "FROGGER", "GUARD", "GYRO_BIG", "HALFTRAK", "HAND", "KANGAROO", "LIZMAN", "LOBBER", "MACE", "MECHANIC",
    "MISSLINK", "RAT", "REVDOME", "ROBOT", "ROCKMAN", "SEWER", "SLUG", "SPIDER", "STEAMJET", "STONEWAT",
    "THUMPER", "THEBARON",
];
/// File stems of the six characters.
pub const CHARACTERS: [&str; 6] = ["NAVVIE", "THUG", "MERCENRY", "GENTLMAN", "BRIGAND", "PREACHER"];

/// Their records in the settings file, by `CHARACTERS` order: there Brigand comes first.
const RECORDS: [usize; 6] = [3, 4, 1, 2, 0, 5];
/// The sprite after all the poses is the face for the panel.
const FACE: usize = 48;

fn required_files() -> impl Iterator<Item = String> {
    LEVELS
        .map(|l| format!("{l}1CHAOS.CAS"))
        .chain((1..=6).map(|n| format!("LEV{n}BAK.BIN")))
        .chain(CHARACTERS.iter().chain(&MONSTERS).map(|c| format!("{c}.BIN")))
        .chain([PROGRAM, ARCHIVE, LEVEL_TABLE, "NODES.BIN", "SP8X8.BIN", "PANEL.BIN", "GETREADY.BIN"].map(str::to_owned))
        .chain(["AM_BACK", "AM_FONT", "AM_ITEXT", "AM_OUTR0", "AM_OUTR1", "AM_OUTR2"].map(|n| format!("{n}.BIN")))
        .chain([story::ENGINE.0, story::GROUP.0].map(str::to_owned))
        .chain(story::FILMS.iter().flat_map(|(n, _)| [format!("{n}.PIC"), format!("{n}.ANI")]))
        .chain(["EXPL1616.BIN", "EXPL3232.BIN", "EMPLGUN.BIN", "BARONGUN.BIN", "AM_EQUIP.BIN", "AM_DEAD.BIN"].map(str::to_owned))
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

    /// A number for everything that decides how the levels play.
    pub fn sum(&self) -> Result<u64, DataError> {
        let levels = LEVELS.map(|l| format!("{l}1CHAOS.CAS"));
        let mut sum = 0xcbf2_9ce4_8422_2325u64;
        for name in levels.chain([PROGRAM, ARCHIVE, LEVEL_TABLE].map(str::to_owned)) {
            // FNV-1a.
            sum = self.file(&name)?.iter().fold(sum, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        }
        Ok(sum)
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
        // Pickups are numbered on from the scenery.
        tiles.resize(FIRST_PICKUP, Tile([0; 256]));
        let world = (letter as usize - 'A' as usize) / 4;
        let pickups = self.archived(ARCHIVE_PICKUPS + world)?;
        tiles.extend(gfx::decode_tiles(&pickups).map_err(|e| Self::named(ARCHIVE, e))?);
        Ok(tiles)
    }

    fn archived(&self, entry: usize) -> Result<Vec<u8>, DataError> {
        let archive = self.file(ARCHIVE)?;
        let packed = contents::archive_entry(&archive, entry).map_err(|e| Self::named(ARCHIVE, e))?;
        if rnc::is_packed(packed) {
            rnc::unpack(packed).map_err(|e| Self::named(ARCHIVE, e.into()))
        } else {
            Ok(packed.to_vec())
        }
    }

    /// Triggers, pickups, nodes, starts and exits.
    pub fn contents(&self, letter: char) -> Result<Contents, DataError> {
        let level = self.level(letter)?;
        let index = letter as usize - 'A' as usize;
        let placed = self.archived(ARCHIVE_OBJECTS + index)?;
        let mut contents = contents::parse(&level, &self.file(LEVEL_TABLE)?, &placed, index)
            .map_err(|e| Self::named(&format!("{letter}1CHAOS.CAS"), e))?;
        contents.kinds = self.pickup_kinds(letter)?;
        if letter == 'P' {
            contents.baron = self.baron()?.to_vec();
        }
        Ok(contents)
    }

    /// 16x48: covered (0-2), opening up (3-6), then sparks (7-9).
    pub fn nodes(&self) -> Result<Vec<Image>, DataError> {
        self.images("NODES.BIN", 16, 48)
    }

    /// 8x8: digits from 18, shots in eight directions from 40.
    pub fn small(&self) -> Result<Vec<Image>, DataError> {
        self.images("SP8X8.BIN", 8, 8)
    }

    fn images(&self, name: &str, width: usize, height: usize) -> Result<Vec<Image>, DataError> {
        gfx::decode_images(&self.file(name)?, width, height).map_err(|e| Self::named(name, e))
    }

    /// What the pickup tiles do, in tile order from `FIRST_PICKUP`.
    pub fn pickup_kinds(&self, letter: char) -> Result<Vec<PickupKind>, DataError> {
        check_letter(letter)?;
        pickups::parse(self.program()?, (letter as usize - 'A' as usize) / 4).map_err(|e| Self::named(PROGRAM, e))
    }

    /// Songs and effects of `world`, 0 to 3.
    pub fn songs(&self, world: usize) -> Result<Songs, DataError> {
        let own = format!("LEV{}.INS", world + 1);
        let samples = [self.file(SAMPLES)?, self.file(&own)?].concat();
        Songs::new(&self.archived(ARCHIVE_SONGS + world)?, samples)
    }

    /// Songs for the menus and the shop, where there is no disc to play from.
    pub fn shop_songs(&self) -> Result<Songs, DataError> {
        Songs::new(&self.archived(ARCHIVE_SHOP_SONGS)?, self.file("SHOP.INS")?)
    }

    pub fn ending_songs(&self) -> Result<Songs, DataError> {
        let mut samples = self.file("SHOP.INS")?;
        samples.resize(SHOP_SAMPLES, 0);
        samples.extend(self.file("SHOP1.INS")?);
        Songs::new(&self.file("SHOP1.SNG")?, samples)
    }

    /// By number, as `world` plays them.
    pub fn effects(&self, world: usize) -> Result<Vec<Cue>, DataError> {
        sounds::effects(&self.file(LEVEL_TABLE)?, world)
    }

    /// Music of a level's fifteen zones.
    pub fn music(&self, world: usize) -> Result<Vec<Music>, DataError> {
        sounds::music(self.program()?, world)
    }

    /// The zone whose music a level begins with.
    pub fn first_zone(&self, letter: char) -> Result<u8, DataError> {
        check_letter(letter)?;
        sounds::first_zone(self.program()?, letter as usize - 'A' as usize)
    }

    pub fn bar(&self, world: usize) -> Result<u32, DataError> {
        sounds::bar(self.program()?, world)
    }

    /// Effect numbers of the abilities, and of the pickups of `world`.
    pub fn ability_cues(&self) -> Result<Vec<u8>, DataError> {
        sounds::abilities(self.program()?)
    }

    pub fn pickup_cues(&self, world: usize) -> Result<Vec<u8>, DataError> {
        sounds::pickups(self.program()?, world)
    }

    /// A character's entry in the settings.
    fn record(&self, character: usize) -> Result<Vec<u8>, DataError> {
        let record = *RECORDS.get(character).ok_or(DataError::NoSuchCharacter(character))?;
        let settings = self.file(LEVEL_TABLE)?;
        let at = long(&settings, long(&settings, 8)? + record * 4)?;
        settings.get(at..at + 14).map(<[u8]>::to_vec).ok_or(DataError::BadSettings)
    }

    /// A character's stamina at the start of the game.
    pub fn stamina(&self, character: usize) -> Result<u8, DataError> {
        Ok(self.record(character)?[7])
    }

    /// Lives that each character starts the game with.
    pub fn first_lives(&self) -> Result<u8, DataError> {
        let settings = self.file(LEVEL_TABLE)?;
        settings.get(long(&settings, 12)? + 17).copied().ok_or(DataError::BadSettings)
    }

    /// What a character can grow to, by skill from the lowest.
    pub fn growth(&self, character: usize) -> Result<Vec<Growth>, DataError> {
        let record = *RECORDS.get(character).ok_or(DataError::NoSuchCharacter(character))?;
        // The Preacher's own weapon has three levels fewer than the settings promise.
        let most = self.weapon(character)?.len().saturating_sub(1) as u8;
        let growth = shop::growth(&self.file(LEVEL_TABLE)?, record)?;
        Ok(growth.into_iter().map(|g| Growth { power: g.power.min(most), ..g }).collect())
    }

    /// The abilities that a character can have; the first is there from the start.
    pub fn abilities(&self, character: usize) -> Result<Vec<Ability>, DataError> {
        let record = *RECORDS.get(character).ok_or(DataError::NoSuchCharacter(character))?;
        shop::abilities(&self.file(LEVEL_TABLE)?, record)
    }

    pub fn prices(&self) -> Result<Prices, DataError> {
        shop::prices(&self.file(LEVEL_TABLE)?)
    }

    /// Pictures of the screens between levels.
    pub fn shop_art(&self) -> Result<Art, DataError> {
        let (shop, bonus, dead) = (self.file("AM_EQUIP.BIN")?, self.archived(ARCHIVE_BONUS)?, self.file("AM_DEAD.BIN")?);
        let mut art = shop::art([&shop, &bonus, &dead], &self.archived(ARCHIVE_SHOP)?, self.program()?)?;
        art.portraits = RECORDS.map(|r| art.portraits[r].clone()).to_vec();
        art.faces = RECORDS.map(|r| art.faces[r].clone()).to_vec();
        art.weapons = RECORDS.map(|r| art.weapons[r].clone()).to_vec();
        Ok(art)
    }

    /// All colours of a palette, however many it has.
    fn colours(&self, palette: u8) -> Result<Vec<u32>, DataError> {
        let program = self.program()?;
        let banks = (0..16).map_while(|bank| palette::from_program(program, palette, bank).ok());
        let mut colours: Vec<u32> = banks.flat_map(|p| p.0).collect();
        if colours.is_empty() {
            return Err(Self::named(PROGRAM, DataError::BadPalette { index: palette, bank: 0 }));
        }
        colours.resize(256, 0);
        Ok(colours)
    }

    fn painting(&self, data: &[u8], width: usize, planes: usize, palette: u8) -> Result<Painting, DataError> {
        Ok(Painting { image: gfx::decode_whole_planes(data, width, planes)?, colours: self.colours(palette)? })
    }

    fn text(&self, at: usize) -> Result<Vec<String>, DataError> {
        let lines = self.program()?.get(at..).map(story::lines).unwrap_or_default();
        if lines.is_empty() { Err(Self::named(PROGRAM, DataError::BadText)) } else { Ok(lines) }
    }

    /// "HIRE CHARACTER".
    pub fn hire_screen(&self) -> Result<Painting, DataError> {
        self.painting(&self.archived(ARCHIVE_HIRE)?, 320, 5, story::HIRE_PALETTE)
    }

    pub fn title(&self) -> Result<Painting, DataError> {
        self.painting(&self.archived(ARCHIVE_TITLE)?, 320, 5, story::TITLE_PALETTE)
    }

    pub fn menu(&self) -> Result<Menu, DataError> {
        let back = self.painting(&self.file("AM_BACK.BIN")?, 320, 5, story::MENU_PALETTE)?;
        let letters = gfx::decode_deep(&self.file("AM_FONT.BIN")?, 16, 16, 5).map_err(|e| Self::named("AM_FONT.BIN", e))?;
        let set = |from: usize| letters.get(from..from + 39).map(<[Image]>::to_vec).ok_or(DataError::BadShop);
        Ok(Menu { back, plain: set(0)?, lit: set(43)? })
    }

    /// 8x8, colours 0 and 1: A to Z, then `& ( ) - .`.
    pub fn small_letters(&self) -> Result<Vec<Image>, DataError> {
        let name = "AM_ITEXT.BIN";
        let data = self.file(name)?;
        let letters = data.get(3072..3072 + 31 * 8).ok_or_else(|| Self::named(name, DataError::BadText))?;
        gfx::decode_deep(letters, 8, 8, 1)
    }

    /// What the hiring screen tells about a character.
    pub fn report(&self, character: usize) -> Result<Vec<String>, DataError> {
        self.text(*story::REPORTS.get(character).ok_or(DataError::NoSuchCharacter(character))?)
    }

    /// The scenes before the title.
    pub fn story(&self) -> Result<Vec<Scene>, DataError> {
        let still = |(name, width, palette): (&str, usize, u8)| {
            let p = self.painting(&self.file(name)?, width, 8, palette).map_err(|e| Self::named(name, e))?;
            Ok::<_, DataError>((Picture::Still(p.image), p.colours))
        };
        let mut pictures = vec![still(story::ENGINE)?];
        for (name, palette) in story::FILMS {
            let (picture, moves) = (format!("{name}.PIC"), format!("{name}.ANI"));
            let film = Film::new(self.file(&picture)?, &self.file(&moves)?).map_err(|e| Self::named(&moves, e))?;
            pictures.push((Picture::Moving(Box::new(film)), self.colours(palette)?));
        }
        pictures.push(still(story::GROUP)?);
        let scenes = pictures.into_iter().zip(story::STORY).map(|((picture, colours), (at, part))| {
            let text = self.text(at)?.get(part).ok_or(DataError::BadText)?.to_vec();
            Ok(Scene { picture, colours, text })
        });
        scenes.collect()
    }

    pub fn ending(&self) -> Result<Ending, DataError> {
        let looks = self.file("AM_OUTR2.BIN")?;
        let part = |at: usize, count: usize, height: usize| {
            let data = looks.get(at..at + count * 30 * height).ok_or(DataError::BadShop)?;
            gfx::decode_deep(data, 48, height, 5)
        };
        let text: Result<Vec<Vec<String>>, _> = story::ENDING.iter().map(|&at| self.text(at)).collect();
        let program = self.program()?;
        let credits = program.get(story::CREDITS).ok_or(DataError::BadText)?;
        Ok(Ending {
            back: self.painting(&self.file("AM_OUTR0.BIN")?, 320, 5, story::FACE_PALETTE)?,
            faces: gfx::decode_deep(&self.file("AM_OUTR1.BIN")?, 80, 96, 5)?,
            mouths: part(0, 10, 48)?,
            eyes: [part(0x3DE0, 3, 16)?, part(0x3840, 3, 16)?],
            speech: story::speech(program.get(story::SPEECH..).unwrap_or_default()),
            text: text?.concat(),
            credits: story::lines(credits),
        })
    }

    pub fn panel(&self) -> Result<Panel, DataError> {
        panel::parse(&self.file("PANEL.BIN")?).map_err(|e| Self::named("PANEL.BIN", e))
    }

    /// The panel's colours, and dimmed ones for the face of someone who has fallen.
    pub fn panel_palettes(&self, letter: char) -> Result<[Palette; 2], DataError> {
        Ok([self.palette(letter, PANEL_BANKS[0])?, self.palette(letter, PANEL_BANKS[1])?])
    }

    /// 32x24, for the panel.
    pub fn face(&self, character: usize) -> Result<Image, DataError> {
        let name = CHARACTERS.get(character).ok_or(DataError::NoSuchCharacter(character))?;
        let sprites = self.sprites(name)?;
        let face = sprites.get(FACE).ok_or(DataError::NoSuchCharacter(character))?;
        Ok(Image { width: 32, pixels: face.0[..32 * panel::HEIGHT].to_vec() })
    }

    /// "GET READY" and "PAUSED", 48 lines high.
    pub fn signs(&self) -> Result<[Image; 2], DataError> {
        let name = "GETREADY.BIN";
        let pieces = gfx::decode_pieces(&self.file(name)?, 32, 48).map_err(|e| Self::named(name, e))?;
        if pieces.len() < 7 {
            return Err(Self::named(name, DataError::PartialRecord { what: "signs", len: pieces.len(), record: 7 }));
        }
        Ok([gfx::side_by_side(&pieces[..4]), gfx::side_by_side(&pieces[4..7])])
    }

    pub fn signs_palette(&self, letter: char) -> Result<Palette, DataError> {
        self.palette(letter, SIGNS_BANK)
    }

    /// Colours of nodes and bullets.
    pub fn things_palette(&self, letter: char) -> Result<Palette, DataError> {
        self.palette(letter, THINGS_BANK)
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

    /// Pictures of a kind of monster in this level's colours; `None` for what has none.
    pub fn sheet(&self, letter: char, kind: u16) -> Result<Option<Sheet>, DataError> {
        let entry = monsters::entry(self.program()?, kind).map_err(|e| Self::named(PROGRAM, e))?;
        let Some(entry) = entry else {
            return Ok(None);
        };
        let images = entry.decode(&self.file(&entry.file)?).map_err(|e| Self::named(&entry.file, e))?;
        Ok(Some(Sheet { images, palette: self.palette(letter, entry.bank)? }))
    }

    /// Bursts, sparks and the larger shots: 16x16, then 32x32.
    pub fn bursts(&self) -> Result<(Vec<Image>, Vec<Image>), DataError> {
        let (small, large) = ("EXPL1616.BIN", "EXPL3232.BIN");
        let large = gfx::decode_pieces(&self.file(large)?, 32, 32).map_err(|e| Self::named(large, e))?;
        Ok((self.images(small, 16, 16)?, large))
    }

    /// Shells of the gun emplacements: three for each of eight directions.
    pub fn shells(&self) -> Result<Vec<Image>, DataError> {
        self.images("EMPLGUN.BIN", 16, 16)
    }

    /// The three shots of the last boss.
    pub fn baron(&self) -> Result<[Object; 3], DataError> {
        let settings = self.file(LEVEL_TABLE)?;
        let at = long(&settings, 0x38)?;
        let words: Vec<u16> = settings.get(at..at + 30).ok_or(DataError::BadSettings)?.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
        Ok(std::array::from_fn(|i| {
            let shot = &words[i * 5..];
            let small = |n: usize| shot[n].min(255) as u8;
            Object { shot: small(0), reload: shot[1] * 2, damage: small(2), shot_speed: small(3), shot_range: small(4), ..Object::default() }
        }))
    }

    /// Lightning of the last boss: four straight pieces, then sparks.
    pub fn lightning(&self) -> Result<Vec<Image>, DataError> {
        self.images("BARONGUN.BIN", 16, 16)
    }

    /// What a character fires, by power from the least.
    pub fn weapon(&self, character: usize) -> Result<Vec<Volley>, DataError> {
        let shot = self.record(character)?.get(..2).map(|b| u16::from_be_bytes([b[0], b[1]]));
        weapons::parse(self.program()?, shot.ok_or(DataError::BadSettings)?).map_err(|e| Self::named(PROGRAM, e))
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

fn long(data: &[u8], at: usize) -> Result<usize, DataError> {
    let b = data.get(at..at + 4).ok_or(DataError::BadSettings)?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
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

    /// A scenery file of `n` tiles whose first pixel is colour 1.
    fn marked(n: usize) -> Vec<u8> {
        (0..n * 128).map(|i| if i % 128 == 0 { 0x80 } else { 0 }).collect()
    }

    #[test]
    fn world_four_joins_two_tilesets() {
        let t = Temp::complete("world4");
        fs::write(t.path().join("lev6bak.bin"), marked(2)).unwrap();
        let data = GameData::open(t.path()).unwrap();
        let marks = |letter| -> Vec<usize> {
            let tiles = data.tiles(letter).unwrap();
            (0..FIRST_PICKUP).filter(|&i| tiles[i].0[0] == 1).collect()
        };
        assert_eq!(marks('N'), []);
        assert_eq!(marks('O'), [4, 5]);
        assert_eq!(marks('P'), [4, 5]);
    }

    #[test]
    fn pickup_tiles_follow_the_scenery() {
        let t = Temp::complete("pickups");
        // World 1's entry of the archive.
        let mut archive = vec![0u8; 116];
        archive[23 * 4 + 3] = 116;
        archive.extend(marked(3));
        fs::write(t.path().join("sngarc.bin"), archive).unwrap();
        let tiles = GameData::open(t.path()).unwrap().tiles('A').unwrap();
        assert_eq!(tiles.len(), FIRST_PICKUP + 3);
        assert_eq!(tiles[FIRST_PICKUP].0[0], 1);
    }
}
