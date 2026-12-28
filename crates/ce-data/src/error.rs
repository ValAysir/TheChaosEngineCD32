use crate::rnc::RncError;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("{what}: {len} bytes is not a whole number of {record}-byte records")]
    PartialRecord { what: &'static str, len: usize, record: usize },
    #[error("level file is truncated or malformed")]
    BadLevel,
    #[error("the game program has no palette {index}, bank {bank}")]
    BadPalette { index: u8, bank: u8 },
    #[error("the pickup table is not where it should be")]
    BadPickups,
    #[error("the weapon tables are not where they should be")]
    BadWeapons,
    #[error("the monster table is not where it should be")]
    BadMonsters,
    #[error("the panel file is too short")]
    BadPanel,
    #[error("the shop's pictures are not where they should be")]
    BadShop,
    #[error("an animation is damaged")]
    BadAnimation,
    #[error("the tables of sounds are not where they should be")]
    BadSounds,
    #[error("a song file is damaged")]
    BadSong,
    #[error("a text is not where it should be")]
    BadText,
    #[error("the settings file has no such entry")]
    BadSettings,
    #[error("there is no character number {0}")]
    NoSuchCharacter(usize),
    #[error("there is no level {0:?}")]
    NoSuchLevel(char),
    #[error("data folder {}: cannot find or read {name}", dir.display())]
    Missing { dir: PathBuf, name: String },
    #[error("{name}: {source}")]
    File { name: String, source: Box<DataError> },
    #[error(transparent)]
    Rnc(#[from] RncError),
}
