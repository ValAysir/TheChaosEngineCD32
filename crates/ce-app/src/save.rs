//! What is kept between one evening and the next, as plain text.

use crate::scale::Shape;
use ce_data::CHARACTERS;
use ce_sim::{tuning, Difficulty, Few, Member, Party};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SLOTS: usize = 3;
/// Volumes at first, and at most.
const LOUD: u8 = 8;
pub const LOUDEST: u8 = 10;
const DIFFICULTIES: [&str; 3] = ["easy", "normal", "hard"];
/// By the number of characters.
const VERSIONS: [(usize, &str); 2] = [(2, "chaos-engine-save 1"), (3, "chaos-engine-save 3")];

pub use ce_sim::Start as Save;

/// The start of a level as text.
pub trait Text: Sized {
    fn write(&self) -> String;
    /// `None` for anything that this program did not write whole.
    fn read(text: &str) -> Option<Self>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub full_screen: bool,
    pub intro: Intro,
    /// Volumes, 0 to 10.
    pub music: u8,
    pub effects: u8,
    /// Of a level on the screen.
    pub shape: Shape,
    /// Whoever fires stands still, as in the original.
    pub stand: bool,
}

/// What happens when the game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intro {
    Play,
    Skip,
    /// With music of the player's own instead of its sound.
    Custom,
}

impl Intro {
    pub fn next(self) -> Intro {
        match self {
            Intro::Play => Intro::Skip,
            Intro::Skip => Intro::Custom,
            Intro::Custom => Intro::Play,
        }
    }
}

const INTROS: [(Intro, &str); 3] = [(Intro::Play, "play"), (Intro::Skip, "skip"), (Intro::Custom, "custom")];
const SHAPES: [(Shape, &str); 3] = [(Shape::Auto, "auto"), (Shape::Wide, "16:9"), (Shape::Tall, "16:10")];

impl Default for Options {
    fn default() -> Options {
        Options { full_screen: false, intro: Intro::Play, music: LOUD, effects: LOUD, shape: Shape::Auto, stand: false }
    }
}

impl Text for Save {
    fn write(&self) -> String {
        let member = |m: Member| {
            let small = [m.stamina, m.lives, m.special, m.power, m.skill, m.speed, m.wisdom, m.owned, m.chosen];
            let small: Vec<String> = small.iter().map(u8::to_string).collect();
            format!("member {} {} {}", small.join(" "), m.score, m.money)
        };
        let version = VERSIONS.iter().find(|(n, _)| *n == self.characters.len()).map_or("", |v| v.1);
        let characters: Vec<String> = self.characters.iter().map(usize::to_string).collect();
        let members: Vec<String> = self.party.members.iter().map(|&m| member(m)).collect();
        // Older games have no such line: they are normal ones.
        let difficulty = match self.party.difficulty {
            Difficulty::Normal => String::new(),
            other => format!("difficulty {}\n", DIFFICULTIES[other as usize]),
        };
        format!(
            "{version}\nlevel {} {}\ncharacters {}\ntreasure {}\n{difficulty}{}\nend\n",
            self.level, self.entrance, characters.join(" "), self.party.treasure, members.join("\n")
        )
    }

    fn read(text: &str) -> Option<Save> {
        let mut lines = text.lines().peekable();
        let version = lines.next()?;
        let count = VERSIONS.iter().find(|(_, v)| *v == version)?.0;
        let mut words = |name: &str| -> Option<Vec<&str>> {
            let mut words = lines.next()?.split(' ');
            (words.next()? == name).then(|| words.collect())
        };
        let place = words("level")?;
        let level = place.first()?.parse().ok().filter(|l| ('A'..='P').contains(l))?;
        let entrance = place.get(1)?.parse().ok().filter(|&e: &u8| e < 8)?;
        let characters: Few<usize> = Few::of(&numbers(&words("characters")?)?).filter(|c| c.len() == count)?;
        let twice = (1..count).any(|i| characters[..i].contains(&characters[i]));
        if twice || characters.iter().any(|&c| c >= CHARACTERS.len()) {
            return None;
        }
        let treasure = *numbers(&words("treasure")?)?.first()?;
        let difficulty = match lines.next_if(|l| l.starts_with("difficulty ")) {
            Some(line) => Difficulty::ALL[DIFFICULTIES.iter().position(|d| line.ends_with(&format!(" {d}")))?],
            None => Difficulty::Normal,
        };
        let mut words = |name: &str| -> Option<Vec<&str>> {
            let mut words = lines.next()?.split(' ');
            (words.next()? == name).then(|| words.collect())
        };
        let all: Option<Vec<Member>> = (0..count).map(|_| member(&words("member")?)).collect();
        let members = Few::of(&all?)?;
        words("end")?;
        let party = Party { members, treasure, difficulty };
        members.iter().any(|m| m.lives > 0).then_some(Save { level, entrance, characters, party })
    }
}

fn numbers<T: std::str::FromStr>(words: &[&str]) -> Option<Vec<T>> {
    words.iter().map(|w| w.parse().ok()).collect()
}

fn member(words: &[&str]) -> Option<Member> {
    let (small, large) = (numbers::<u8>(words.get(..9)?)?, numbers::<u32>(words.get(9..11)?)?);
    let m = Member {
        stamina: small[0],
        lives: small[1],
        special: small[2],
        power: small[3],
        skill: small[4],
        speed: small[5],
        wisdom: small[6],
        owned: small[7],
        chosen: small[8],
        score: large[0],
        money: large[1],
    };
    let sound = (1..=200).contains(&m.stamina)
        && m.lives <= tuning::MOST_LIVES
        && m.special <= tuning::MOST_SPECIAL
        && m.power <= 20
        && m.skill <= 10
        && (1..=tuning::MOST_SPEED).contains(&m.speed)
        && m.wisdom <= tuning::MOST_WISDOM
        && m.chosen < 8;
    sound.then_some(m)
}

/// One of the places for a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Empty,
    Saved(Save),
    /// Something is there that this program cannot read.
    Strange,
}

/// The folder that everything is kept in; without one nothing is kept.
#[derive(Debug, Default)]
pub struct Slots(pub Option<PathBuf>);

impl Slots {
    fn path(&self, name: &str) -> Option<PathBuf> {
        self.0.as_ref().map(|dir| dir.join(name))
    }

    pub fn read(&self) -> [Place; SLOTS] {
        std::array::from_fn(|n| {
            let Some(path) = self.path(&format!("save{}.txt", n + 1)) else {
                return Place::Empty;
            };
            match fs::read_to_string(path) {
                Ok(text) => Save::read(&text).map_or(Place::Strange, Place::Saved),
                // Without the folder there is nothing in it either.
                Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Place::Empty,
                Err(_) => Place::Strange,
            }
        })
    }

    pub fn write(&self, slot: usize, save: &Save) -> io::Result<()> {
        self.put(&format!("save{}.txt", slot + 1), &save.write())
    }

    pub fn options(&self) -> Options {
        let text = self.path("options.txt").and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
        let has = |line: &str| text.lines().any(|l| l == line);
        let volume = |name: &str| {
            let word = text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(' '));
            word.and_then(|w| w.parse().ok()).map_or(LOUD, |n: u8| n.min(LOUDEST))
        };
        // It was called the story at first.
        let before = if has("story off") { Intro::Skip } else { Intro::Play };
        let intro = INTROS.iter().find(|(_, name)| has(&format!("intro {name}"))).map_or(before, |i| i.0);
        let shape = SHAPES.iter().find(|(_, name)| has(&format!("shape {name}"))).map_or(Shape::Auto, |s| s.0);
        Options { full_screen: has("full_screen on"), intro, music: volume("music"), effects: volume("effects"), shape, stand: has("stand on") }
    }

    /// Where to find other players: a name or address, perhaps with a port.
    pub fn server(&self) -> String {
        let text = self.path("options.txt").and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
        text.lines().find_map(|l| l.strip_prefix("server ")).unwrap_or_default().trim().to_ascii_uppercase()
    }

    pub fn set_options(&self, o: Options, server: &str) -> io::Result<()> {
        let word = |on: bool| if on { "on" } else { "off" };
        let shape = SHAPES.iter().find(|s| s.0 == o.shape).map_or("auto", |s| s.1);
        let intro = INTROS.iter().find(|(i, _)| *i == o.intro).map_or("play", |i| i.1);
        let text = format!("full_screen {}\nintro {intro}\nmusic {}\neffects {}\nshape {shape}\nstand {}\nserver {server}\n", word(o.full_screen), o.music, o.effects, word(o.stand));
        self.put("options.txt", &text)
    }

    /// Whole or not at all: first beside the old one, then in its place.
    fn put(&self, name: &str, text: &str) -> io::Result<()> {
        let path = self.path(name).ok_or(io::ErrorKind::NotFound)?;
        let new = path.with_extension("new");
        let done = replace(&new, &path, text);
        if done.is_err() {
            let _ = fs::remove_file(new);
        }
        done
    }
}

fn replace(new: &Path, path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(new, text)?;
    fs::rename(new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> (Temp, Slots) {
            let dir = std::env::temp_dir().join(format!("ce-save-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            (Temp(dir.clone()), Slots(Some(dir)))
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn save() -> Save {
        let mut party = Party::new([30, 25], 3);
        party.treasure = 12;
        party.members[0] =
            Member { stamina: 45, lives: 2, special: 4, power: 7, skill: 3, speed: 8, wisdom: 5, owned: 0b101, chosen: 2, score: 4_000_000_000, money: 1234 };
        party.members[1].lives = 0;
        Save { level: 'G', entrance: 1, characters: [3, 5].into(), party }
    }

    #[test]
    fn three_come_back_as_well() {
        let mut party = Party::new([30, 25, 40], 2);
        party.members[2].money = 77;
        let three = Save { characters: [3, 5, 0].into(), party, ..save() };
        let text = three.write();
        assert_eq!(Save::read(&text), Some(three));
        assert_eq!(Save::read(&text.replace("save 3", "save 1")), None);
        assert_eq!(Save::read(&text.replace("characters 3 5 0", "characters 3 5 3")), None);
        assert_eq!(Save::read(&text.replace("characters 3 5 0", "characters 3 5")), None);
        assert_eq!(Save::read(&save().write().replace("save 1", "save 3")), None);
    }

    #[test]
    fn comes_back_exactly() {
        let (_t, slots) = Temp::new("exact");
        assert_eq!(slots.read(), [Place::Empty; 3]);
        slots.write(1, &save()).unwrap();
        assert_eq!(slots.read(), [Place::Empty, Place::Saved(save()), Place::Empty]);
        fs::write(slots.path("save3.txt").unwrap(), [0xFF, 0]).unwrap();
        assert_eq!(slots.read()[2], Place::Strange);
    }

    #[test]
    fn how_hard_it_is_comes_back_and_older_ones_are_normal() {
        assert!(!save().write().contains("difficulty"));
        for difficulty in Difficulty::ALL {
            let mut hard = save();
            hard.party.difficulty = difficulty;
            assert_eq!(Save::read(&hard.write()), Some(hard));
        }
        let mut hard = save();
        hard.party.difficulty = Difficulty::Hard;
        assert_eq!(Save::read(&hard.write().replace("hard", "harder")), None);
    }

    #[test]
    fn damaged_or_newer_is_ignored() {
        let whole = save().write();
        assert_eq!(Save::read(&whole), Some(save()));
        // Cut anywhere, except for the end of the last line.
        for n in 0..whole.len() - 1 {
            assert_eq!(Save::read(&whole[..n]), None, "{n}");
        }
        assert_eq!(Save::read(&whole.replace("save 1", "save 2")), None);
        assert_eq!(Save::read(&whole.replace("member", "member x")), None);
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let whole = save().write();
        for (from, to) in [("level G 1", "level Q 1"), ("level G 1", "level G 9"), ("characters 3 5", "characters 3 3"), ("characters 3 5", "characters 3 6"), ("member 45 2", "member 0 2"), ("member 45 2", "member 45 99"), ("member 45 2", "member 45 0"), ("3 8 5", "11 8 5"), ("3 8 5", "3 0 5")] {
            assert!(whole.contains(from), "{from}");
            assert_eq!(Save::read(&whole.replace(from, to)), None, "{to}");
        }
    }

    #[test]
    fn a_failed_write_keeps_the_old_one() {
        let (t, slots) = Temp::new("failed");
        slots.write(0, &save()).unwrap();
        // Something that cannot be written over stands where the new one would go.
        fs::create_dir_all(t.0.join("save1.new").join("x")).unwrap();
        assert!(slots.write(0, &Save { level: 'H', ..save() }).is_err());
        assert_eq!(slots.read()[0], Place::Saved(save()));
        assert!(Slots(None).write(0, &save()).is_err());
    }

    #[test]
    fn options_are_kept() {
        let (_t, slots) = Temp::new("options");
        assert_eq!(slots.options(), Options::default());
        let o = Options { full_screen: true, intro: Intro::Skip, music: 0, effects: 10, shape: Shape::Tall, stand: true };
        slots.set_options(o, "PLAY.EXAMPLE.COM:99").unwrap();
        assert_eq!((slots.options(), slots.server().as_str()), (o, "PLAY.EXAMPLE.COM:99"));
        // From before there was sound, and by somebody's own hand.
        let old = |text: &str| {
            slots.put("options.txt", text).unwrap();
            slots.options()
        };
        for intro in [Intro::Play, Intro::Skip, Intro::Custom] {
            slots.set_options(Options { intro, ..o }, "").unwrap();
            assert_eq!(slots.options().intro, intro);
        }
        assert_eq!(old("full_screen on\nstory off\n"), Options { music: 8, effects: 8, shape: Shape::Auto, stand: false, ..o });
        assert_eq!(old("music 99\neffects -3\nmusical 1\n"), Options { music: 10, ..Options::default() });
    }
}
