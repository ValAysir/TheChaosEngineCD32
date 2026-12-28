//! Music from an image of the disc: a `.chd`, or a `.cue` with its `.bin` files.

use chd::Chd;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Samples a second, on each side.
pub const RATE: u32 = 44_100;
/// Bytes of sound in a frame, of which there are 75 a second.
const FRAME: usize = 2352;
const FRAMES: u32 = 75;
/// A frame in a CHD has its subcodes with it, and each track fills up to a multiple of four.
const CHD_FRAME: usize = 2448;
const CHD_ALIGN: u64 = 4;
/// The game's own disc has this many tracks, all sound but the first.
const TRACKS: usize = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// The image, or the file that has this track.
    path: PathBuf,
    /// Bytes to its beginning, or frames in a CHD.
    from: u64,
    frames: u32,
    /// Whether the samples have their high byte first.
    big: bool,
}

#[derive(Debug, Clone)]
pub struct Disc {
    path: PathBuf,
    /// By number from 1; `None` for data.
    tracks: Vec<Option<Place>>,
}

impl Disc {
    /// The game's disc, if there is an image of it in the data folder or in the one around it.
    pub fn find(data: &Path) -> Option<Disc> {
        let whole = data.canonicalize().unwrap_or_else(|_| data.to_owned());
        let around = whole.parent().map(Path::to_owned);
        [Some(whole), around].into_iter().flatten().find_map(|dir| {
            let mut files: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
            files.sort();
            let of = |kind: &str| {
                let is = |p: &&PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(kind));
                files.iter().filter(is).cloned().collect::<Vec<_>>()
            };
            [of("chd"), of("cue")].concat().iter().find_map(|path| Disc::open(path))
        })
    }

    /// `None` if it cannot be read or is another disc.
    pub fn open(path: &Path) -> Option<Disc> {
        let chd = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("chd"));
        let tracks = if chd { chd_tracks(path) } else { cue_tracks(path) }?;
        let own = tracks.len() == TRACKS && tracks[0].is_none() && tracks[1..].iter().all(Option::is_some);
        own.then(|| Disc { path: path.to_owned(), tracks })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Track `n`, from 1, to be played over and over.
    pub fn track(&self, n: u8) -> Option<Track> {
        let place = self.tracks.get(usize::from(n).checked_sub(1)?)?.clone()?;
        let source = if place.path == self.path {
            let chd = Chd::open(BufReader::new(File::open(&place.path).ok()?), None).ok()?;
            Source::Chd { hunk: chd.get_hunksized_buffer(), now: None, packed: Vec::new(), chd: Box::new(chd) }
        } else {
            Source::Plain(BufReader::with_capacity(FRAME * 32, File::open(&place.path).ok()?))
        };
        Some(Track { source, place, frame: 0, held: Vec::new(), used: 0 })
    }
}

fn chd_tracks(path: &Path) -> Option<Vec<Option<Place>>> {
    let mut chd = Chd::open(BufReader::new(File::open(path).ok()?), None).ok()?;
    if chd.header().hunk_size() == 0 || chd.header().hunk_size() as usize % CHD_FRAME != 0 {
        return None;
    }
    let refs: Vec<_> = chd.metadata_refs().collect();
    let mut texts = Vec::new();
    for r in refs {
        let entry = r.ok()?.read(chd.inner()).ok()?;
        texts.push(String::from_utf8_lossy(&entry.value).into_owned());
    }
    let texts = texts.iter().filter(|t| t.starts_with("TRACK:")).map(String::as_str);
    chd_list(path, texts)
}

/// Lines like `TRACK:2 TYPE:AUDIO SUBTYPE:NONE FRAMES:5230 PREGAP:150 PGTYPE:VAUDIO`.
fn chd_list<'a>(path: &Path, lines: impl Iterator<Item = &'a str>) -> Option<Vec<Option<Place>>> {
    let mut at = 0u64;
    lines
        .map(|line| {
            let field = |name: &str| line.trim_end_matches('\0').split_whitespace().find_map(|f| f.strip_prefix(name)?.strip_prefix(':'));
            let frames: u32 = field("FRAMES")?.parse().ok()?;
            // The gap before it may be there or only be written down.
            let inside = field("PGTYPE").is_some_and(|t| t.starts_with('V'));
            let gap = if inside { field("PREGAP")?.parse().ok()? } else { 0u32 };
            let from = at + u64::from(gap);
            at += u64::from(frames).next_multiple_of(CHD_ALIGN);
            let place = Place { path: path.to_owned(), from, frames: frames.checked_sub(gap)?, big: true };
            Some((field("TYPE")? == "AUDIO").then_some(place))
        })
        .collect()
}

fn cue_tracks(path: &Path) -> Option<Vec<Option<Place>>> {
    // Some are not in UTF-8; only the file names could suffer.
    let sheet = String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned();
    let dir = path.parent()?;
    cue_list(&sheet, |name| {
        let file = dir.join(name);
        Some((file.clone(), std::fs::metadata(file).ok()?.len()))
    })
}

fn cue_list(sheet: &str, find: impl Fn(&str) -> Option<(PathBuf, u64)>) -> Option<Vec<Option<Place>>> {
    struct Entry {
        file: usize,
        sound: bool,
        size: u64,
        /// In frames of its file: the gap, if one is there, and the track.
        gap: Option<u64>,
        from: Option<u64>,
    }
    let (mut files, mut list) = (Vec::new(), Vec::<Entry>::new());
    for line in sheet.lines().map(|l| l.trim().trim_start_matches('\u{feff}')) {
        let mut words = line.split_whitespace();
        match words.next().unwrap_or("").to_ascii_uppercase().as_str() {
            "FILE" => {
                let rest = line[4..].trim();
                let (name, kind) = match rest.strip_prefix('"') {
                    Some(quoted) => quoted.split_once('"')?,
                    None => rest.rsplit_once(char::is_whitespace)?,
                };
                let big = match kind.trim().to_ascii_uppercase().as_str() {
                    "BINARY" => false,
                    "MOTOROLA" => true,
                    _ => return None,
                };
                let (path, length) = find(name)?;
                files.push((path, length, big));
            }
            "TRACK" => {
                let kind = words.nth(1)?.to_ascii_uppercase();
                let size = kind.split_once('/').map_or(Some(FRAME as u64), |(_, n)| n.parse().ok())?;
                list.push(Entry { file: files.len().checked_sub(1)?, sound: kind == "AUDIO", size, gap: None, from: None });
            }
            "INDEX" => {
                let n: u8 = words.next()?.parse().ok()?;
                let mut parts = words.next()?.split(':').map(|p| p.parse::<u64>().ok());
                let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
                let at = (m.checked_mul(60)?.checked_add(s)?).checked_mul(FRAMES.into())?.checked_add(f)?;
                let entry = list.last_mut()?;
                match n {
                    0 => entry.gap = Some(at),
                    1 => entry.from = Some(at),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // Where each begins in its file, in bytes: data may have smaller frames.
    let mut tracks = Vec::new();
    let mut bytes = 0;
    for (i, e) in list.iter().enumerate() {
        let (path, length, big) = &files[e.file];
        let first = |e: &Entry| e.gap.or(e.from);
        if i == 0 || list[i - 1].file != e.file {
            bytes = first(e)?.checked_mul(e.size)?;
        }
        let from = bytes + (e.from?.checked_sub(first(e)?)?) * e.size;
        let end = match list.get(i + 1).filter(|n| n.file == e.file) {
            Some(next) => bytes.checked_add(first(next)?.checked_sub(first(e)?)?.checked_mul(e.size)?)?,
            None => *length,
        };
        bytes = end;
        let frames = u32::try_from(end.min(*length).saturating_sub(from) / e.size.max(1)).ok()?;
        tracks.push(e.sound.then(|| Place { path: path.clone(), from, frames, big: *big }));
    }
    Some(tracks)
}

enum Source {
    Plain(BufReader<File>),
    Chd { chd: Box<Chd<BufReader<File>>>, hunk: Vec<u8>, now: Option<u32>, packed: Vec<u8> },
}

/// A track as it plays.
pub struct Track {
    source: Source,
    place: Place,
    /// The next one to read.
    frame: u32,
    /// Samples of the last one, and how many of them have been given out.
    held: Vec<i16>,
    used: usize,
}

impl Track {
    /// How long it is, in fiftieths of a second.
    pub fn ticks(&self) -> u32 {
        self.place.frames * 2 / 3
    }

    /// The next samples, left and right in turn. After its end it begins again.
    pub fn read(&mut self, out: &mut [i16]) -> io::Result<()> {
        for value in out {
            if self.used == self.held.len() {
                self.fill()?;
            }
            *value = self.held[self.used];
            self.used += 1;
        }
        Ok(())
    }

    fn fill(&mut self) -> io::Result<()> {
        if self.place.frames == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let frame = self.frame;
        self.frame = (frame + 1) % self.place.frames;
        let mut bytes = [0; FRAME];
        match &mut self.source {
            Source::Plain(file) => {
                let at = self.place.from + u64::from(frame) * FRAME as u64;
                // Going there anew would drop what has been read ahead.
                if file.stream_position()? != at {
                    file.seek(SeekFrom::Start(at))?;
                }
                file.read_exact(&mut bytes)?;
            }
            Source::Chd { chd, hunk, now, packed } => {
                let at = (self.place.from + u64::from(frame)) * CHD_FRAME as u64;
                let which = (at / hunk.len() as u64) as u32;
                if *now != Some(which) {
                    let read = chd.hunk(which).and_then(|mut h| h.read_hunk_in(packed, hunk));
                    *now = read.is_ok().then_some(which);
                    read.map_err(|e| io::Error::other(e.to_string()))?;
                }
                let from = (at % hunk.len() as u64) as usize;
                bytes.copy_from_slice(&hunk[from..from + FRAME]);
            }
        }
        let sample = if self.place.big { i16::from_be_bytes } else { i16::from_le_bytes };
        self.held.clear();
        self.held.extend(bytes.chunks_exact(2).map(|b| sample([b[0], b[1]])));
        self.used = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ce-disc-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// One file: two data frames, then sound in which every sample of a frame is its number.
    /// Each track has a frame of gap and two of its own.
    fn image(dir: &Path) {
        let mut sheet = "FILE \"The Game (EU).bin\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n".to_owned();
        let mut bin = vec![9u8; 2 * FRAME];
        for t in 0..13u32 {
            let at = 2 + t * 3;
            sheet += &format!("  TRACK {:02} AUDIO\r\n    INDEX 00 00:00:{:02}\r\n    INDEX 01 00:00:{:02}\r\n", t + 2, at, at + 1);
            for n in at..at + 3 {
                bin.extend((n as i16 * 100).to_le_bytes().repeat(FRAME / 2));
            }
        }
        std::fs::write(dir.join("The Game (EU).bin"), bin).unwrap();
        std::fs::write(dir.join("game.cue"), sheet).unwrap();
    }

    #[test]
    fn plays_from_a_cue_sheet_and_goes_round() {
        let dir = folder("cue");
        image(&dir);
        let disc = Disc::open(&dir.join("game.cue")).unwrap();
        assert!(disc.track(1).is_none() && disc.track(15).is_none() && disc.track(0).is_none());
        for (n, first) in [(2, 3), (3, 6), (14, 39)] {
            let mut track = disc.track(n).unwrap();
            let mut out = vec![0i16; FRAME / 2 * 5];
            let (a, b) = out.split_at_mut(777);
            track.read(a).unwrap();
            track.read(b).unwrap();
            let heard: Vec<i16> = out.chunks_exact(FRAME / 2).map(|f| f[3] / 100).collect();
            assert_eq!(heard, [first, first + 1, first, first + 1, first], "track {n}");
        }
        // It is found from a folder within, too.
        let inner = dir.join("data");
        std::fs::create_dir_all(&inner).unwrap();
        assert_eq!(Disc::find(&inner).unwrap().path().file_name().unwrap(), "game.cue");
        // Cut short, the last ones have less or nothing.
        let bin = dir.join("The Game (EU).bin");
        let bytes = std::fs::read(&bin).unwrap();
        std::fs::write(&bin, &bytes[..37 * FRAME]).unwrap();
        let disc = Disc::open(&dir.join("game.cue")).unwrap();
        assert!(disc.track(14).unwrap().read(&mut [0; 4]).is_err());
        assert!(disc.track(2).unwrap().read(&mut [0; 4]).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_for_each_track() {
        let sheet = "FILE one.bin BINARY\nTRACK 01 MODE1/2048\nINDEX 01 00:00:00\nFILE two.bin BINARY\nTRACK 02 AUDIO\nINDEX 00 00:00:00\nINDEX 01 00:02:00\nFILE three.bin MOTOROLA\nTRACK 03 AUDIO\nINDEX 01 00:00:00\n";
        let find = |name: &str| Some((PathBuf::from(name), 200 * FRAME as u64));
        let list = cue_list(sheet, find).unwrap();
        let place = |name: &str, from: u64, frames, big| Some(Place { path: name.into(), from: from * FRAME as u64, frames, big });
        assert_eq!(list, [None, place("two.bin", 150, 50, false), place("three.bin", 0, 200, true)]);
        assert!(cue_list(sheet, |_| None).is_none());
        // Data in smaller frames before sound in the same file.
        let mixed = "FILE a.bin BINARY\nTRACK 01 MODE1/2048\nINDEX 01 00:00:00\nTRACK 02 AUDIO\nINDEX 01 00:00:10\n";
        let from = cue_list(mixed, find).unwrap()[1].clone().unwrap().from;
        assert_eq!(from, 10 * 2048);
    }

    #[test]
    fn a_list_from_a_chd() {
        let lines = ["TRACK:1 TYPE:MODE1_RAW SUBTYPE:NONE FRAMES:2189 PREGAP:0 PGTYPE:MODE1 PGSUB:NONE POSTGAP:0\0",
            "TRACK:2 TYPE:AUDIO SUBTYPE:NONE FRAMES:5230 PREGAP:150 PGTYPE:VAUDIO PGSUB:NONE POSTGAP:0\0",
            "TRACK:3 TYPE:AUDIO SUBTYPE:NONE FRAMES:20280 PREGAP:150 PGTYPE:MODE1 PGSUB:NONE POSTGAP:0\0"];
        let list = chd_list(Path::new("x.chd"), lines.into_iter()).unwrap();
        let places: Vec<_> = list.iter().map(|p| p.as_ref().map(|p| (p.from, p.frames))).collect();
        assert_eq!(places, [None, Some((2342, 5080)), Some((7424, 20280))]);
    }

    #[test]
    fn anything_else_is_no_disc() {
        let dir = folder("other");
        assert!(Disc::find(&dir.join("nowhere")).is_none());
        std::fs::write(dir.join("a.chd"), b"MComprHD, but then nothing").unwrap();
        std::fs::write(dir.join("b.cue"), "FILE \"gone.bin\" BINARY\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n").unwrap();
        std::fs::write(dir.join("c.cue"), "FILE\nTRACK\nINDEX 01 x\n\"\nINDEX 99:99:99").unwrap();
        std::fs::write(dir.join("d.cue"), [0xFF, 0xFE, 0, 0x80]).unwrap();
        for name in ["a.chd", "b.cue", "c.cue", "d.cue"] {
            assert!(Disc::open(&dir.join(name)).is_none(), "{name}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
