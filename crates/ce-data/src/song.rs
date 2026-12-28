//! The songs and effects in `SNGARC.BIN` (Richard Joseph's player), see `docs/formats.md`.

use crate::DataError;
use std::sync::Arc;

/// Colour clock of a PAL machine, in half: a note's period divides it.
const CLOCK: f32 = 3_546_895.0;
/// Steps of the player a second.
pub const TICKS: u32 = 50;
/// Three octaves, each from its highest note down.
const PERIODS: [u16; 36] = [
    453, 480, 508, 538, 570, 604, 640, 678, 720, 762, 808, 856, 226, 240, 254, 269, 285, 302, 320, 339, 360, 381, 404,
    428, 113, 120, 127, 135, 143, 151, 160, 170, 180, 190, 202, 214,
];
const LOUDEST: i32 = 64;
/// The first and the last channel are on the left. How much of each goes to its own side.
const LEFT: [bool; 4] = [true, false, false, true];
const NEAR: f32 = 0.85;
/// So that two loud channels fill a side.
const LEVEL: f32 = 0.5;
/// Commands in one step, so that a damaged song that runs in circles comes to an end.
const MOST_COMMANDS: u32 = 1000;
/// An effect that goes on after its last note rings for this long, and fades over the last part.
const RING: usize = 75;
const RING_FADE: usize = 25;
const LONGEST: usize = 500;

/// The chunks of a song file.
const INSTRUMENTS: usize = 0;
const ENVELOPES: usize = 1;
const SUBSONGS: usize = 2;
const SEQUENCES: usize = 3;
const PATTERNS: usize = 4;
const ORDER: usize = 5;
const NOTES: usize = 6;

pub struct Songs {
    chunks: [Vec<u8>; 7],
    samples: Vec<u8>,
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at.checked_add(2)?).map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
}

impl Songs {
    /// `samples` is the instrument file, or several one after the other.
    pub fn new(song: &[u8], samples: Vec<u8>) -> Result<Songs, DataError> {
        if !song.starts_with(b"RJP") {
            return Err(DataError::BadSong);
        }
        let mut at = 8;
        let mut chunks: [Vec<u8>; 7] = Default::default();
        for chunk in &mut chunks {
            let size = long(song, at).ok_or(DataError::BadSong)?;
            let end = at.checked_add(4 + size).ok_or(DataError::BadSong)?;
            *chunk = song.get(at + 4..end).ok_or(DataError::BadSong)?.to_vec();
            at = end;
        }
        // Offsets count from after the four letters of the file.
        let samples = samples.get(4..).unwrap_or_default().to_vec();
        Ok(Songs { chunks, samples })
    }

    /// How many songs there are.
    pub fn count(&self) -> usize {
        self.chunks[SUBSONGS].len() / 4
    }

    pub fn play(self: &Arc<Self>, song: usize) -> Player {
        let at = |n: usize| self.chunks[SUBSONGS].get(song.checked_mul(4)? + n).copied().filter(|&s| s != 0);
        let channels = std::array::from_fn(|n| match at(n) {
            Some(sequence) => Channel::song(self, sequence),
            None => Channel::default(),
        });
        Player { songs: self.clone(), channels, due: 0 }
    }

    /// One pattern by itself, one channel at `rate`. Empty if there is nothing to hear.
    pub fn effect(&self, pattern: usize, rate: u32) -> Vec<f32> {
        let mut channel = Channel { reading: self.pattern(pattern), ..Channel::default() };
        let tick = (rate / TICKS).max(1) as usize;
        let (mut out, mut ringing) = (Vec::new(), 0);
        while out.len() < LONGEST * tick && ringing < RING && (channel.reading.is_some() || channel.sounds()) {
            channel.tick(self);
            if channel.reading.is_none() {
                ringing += 1;
            }
            let from = out.len();
            out.resize(from + tick, 0.0);
            channel.render(self, rate, |n, value| out[from + n] = value, tick);
        }
        let heard = out.iter().rposition(|v| v.abs() > 0.01).map_or(0, |n| n + 1);
        if ringing == RING {
            let fade = RING_FADE * tick;
            let start = out.len().saturating_sub(fade);
            for (n, value) in out[start..].iter_mut().enumerate() {
                *value *= 1.0 - n as f32 / fade as f32;
            }
        }
        out.truncate(heard);
        out
    }

    fn pattern(&self, n: usize) -> Option<usize> {
        long(&self.chunks[PATTERNS], n * 4)
    }

    fn sequence(&self, n: u8) -> Option<usize> {
        long(&self.chunks[SEQUENCES], usize::from(n) * 4)
    }

    /// Part of the samples, in words.
    fn sample(&self, base: usize, start: usize, length: usize) -> Part {
        let from = (base + start * 2).min(self.samples.len());
        Part { from, length: (length * 2).min(self.samples.len() - from) }
    }

    fn instrument(&self, n: u8) -> Option<Instrument> {
        let at = usize::from(n) * 32;
        let d = self.chunks[INSTRUMENTS].get(at..at + 32)?;
        let w = |n: usize| word(d, n).unwrap_or(0);
        let base = long(d, 0)?;
        let wave = |at: usize, start: usize, end: usize| {
            let base = long(d, at).filter(|&b| b != 0)?;
            Some(Wave { base, start: w(start) * 2, end: w(end) * 2 })
        };
        let e = self.chunks[ENVELOPES].get(w(12)..w(12) + 6)?;
        Some(Instrument {
            envelope: [e[0], e[1], e[2], e[3], e[4], e[5]],
            volume: w(14) as u8,
            first: self.sample(base, w(16), w(18)),
            again: self.sample(base, w(20), w(22)),
            vibrato: wave(4, 24, 26),
            tremolo: wave(8, 28, 30),
        })
    }

    fn at(&self, wave: Wave, n: usize) -> i32 {
        self.samples.get(wave.base + n).map_or(0, |&b| i32::from(b as i8))
    }
}

/// Where a stretch of sound is in the samples, in bytes.
#[derive(Clone, Copy, Default)]
struct Part {
    from: usize,
    length: usize,
}

/// A curve in the samples that moves a note's pitch or volume.
#[derive(Clone, Copy)]
struct Wave {
    base: usize,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy)]
struct Instrument {
    /// First and highest volume, time between, volume to stay at, time to that, time to fade.
    envelope: [u8; 6],
    volume: u8,
    first: Part,
    again: Part,
    vibrato: Option<Wave>,
    tremolo: Option<Wave>,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Steady,
    Attack,
    Decay,
    Release,
}

#[derive(Clone)]
struct Channel {
    /// Where it reads its order (one past its first entry) and its notes; nowhere once it is through.
    order: Option<usize>,
    reading: Option<usize>,
    speed: u8,
    length: u8,
    ticks: u8,
    rows: u8,
    instrument: Option<(u8, Instrument)>,
    /// Volume that the notes set, and that of the envelope.
    volume: i32,
    level: i32,
    phase: Phase,
    /// The envelope goes to `goal`; `rise` is how far off it began, and it takes `time`.
    goal: i32,
    rise: i32,
    time: u8,
    left: u8,
    period: i32,
    slide: i32,
    slid: i32,
    sliding: u8,
    waves: [usize; 2],
    /// What sounds now: the pitch and volume of this tick, and the place in the sample.
    pitch: i32,
    loudness: i32,
    part: Part,
    place: f32,
}

impl Default for Channel {
    fn default() -> Channel {
        Channel {
            order: None,
            reading: None,
            speed: 6,
            length: 1,
            ticks: 1,
            rows: 1,
            instrument: None,
            volume: LOUDEST,
            level: 0,
            phase: Phase::Steady,
            goal: 0,
            rise: 0,
            time: 0,
            left: 0,
            period: 0,
            slide: 0,
            slid: 0,
            sliding: 0,
            waves: [0; 2],
            pitch: 0,
            loudness: 0,
            part: Part::default(),
            place: 0.0,
        }
    }
}

impl Channel {
    fn song(songs: &Songs, sequence: u8) -> Channel {
        let order = songs.sequence(sequence);
        let first = order.and_then(|at| songs.chunks[ORDER].get(at)).map(|&p| usize::from(p));
        let reading = first.and_then(|p| songs.pattern(p));
        Channel { order: order.map(|at| at + 1), reading, ..Channel::default() }
    }

    fn sounds(&self) -> bool {
        self.part.length > 0 && (self.loudness > 0 || self.phase != Phase::Steady)
    }

    fn tick(&mut self, songs: &Songs) {
        if self.reading.is_some() {
            self.ticks = self.ticks.wrapping_sub(1);
            if self.ticks == 0 {
                self.rows = self.rows.wrapping_sub(1);
                if self.rows == 0 {
                    if self.read(songs).is_none() {
                        self.reading = None;
                    }
                    self.rows = self.length;
                }
                self.ticks = self.speed;
            }
        }
        self.sound(songs);
    }

    /// Up to the next note, end of a note, or rest. `None`: it is through.
    fn read(&mut self, songs: &Songs) -> Option<()> {
        for _ in 0..MOST_COMMANDS {
            match self.next(songs)? {
                note @ 0..=0x7F => {
                    self.note(i32::from(*PERIODS.get(usize::from(note / 2))?));
                    return Some(());
                }
                0x80 => {
                    self.length = 1;
                    self.turn(songs)?;
                }
                0x81 => {
                    self.release();
                    return Some(());
                }
                0x82 => self.speed = self.next(songs)?,
                0x83 => self.length = self.next(songs)?,
                0x84 => {
                    let n = self.next(songs)?;
                    if n != 0 && self.instrument.is_none_or(|(now, _)| now != n) {
                        let instrument = songs.instrument(n)?;
                        self.volume = i32::from(instrument.volume);
                        self.waves = [0; 2];
                        self.instrument = Some((n, instrument));
                    }
                }
                0x85 => self.volume = i32::from(self.next(songs)?),
                0x86 => {
                    self.sliding = self.next(songs)?;
                    let step = [self.next(songs)?, self.next(songs)?, self.next(songs)?, self.next(songs)?];
                    (self.slide, self.slid) = (i32::from_be_bytes(step), 0);
                }
                0x87 => return Some(()),
                _ => return None,
            }
        }
        None
    }

    fn next(&mut self, songs: &Songs) -> Option<u8> {
        let at = self.reading?;
        self.reading = Some(at + 1);
        songs.chunks[NOTES].get(at).copied()
    }

    /// To the next pattern in the order. An effect has none.
    fn turn(&mut self, songs: &Songs) -> Option<()> {
        let mut at = self.order?;
        let order = &songs.chunks[ORDER];
        for _ in 0..MOST_COMMANDS {
            match *order.get(at)? {
                0 => match *order.get(at + 1)? {
                    0 => return None,
                    back @ 1..=0x7F => at = (at + 1).checked_sub(usize::from(back))?,
                    _ => at = songs.sequence(*order.get(at + 2)?)?,
                },
                pattern => {
                    self.reading = Some(songs.pattern(usize::from(pattern))?);
                    self.order = Some(at + 1);
                    return Some(());
                }
            }
        }
        None
    }

    fn note(&mut self, period: i32) {
        let Some((_, instrument)) = self.instrument else {
            return;
        };
        let [first, highest, time, ..] = instrument.envelope;
        (self.period, self.slid) = (period, 0);
        self.head(Phase::Attack, highest, i32::from(highest) - i32::from(first), time);
        (self.part, self.place) = (instrument.first, 0.0);
    }

    fn release(&mut self) {
        if let Some((_, instrument)) = self.instrument {
            self.head(Phase::Release, 0, -self.level, instrument.envelope[5]);
        }
    }

    fn head(&mut self, phase: Phase, goal: u8, rise: i32, time: u8) {
        (self.phase, self.goal, self.rise) = (phase, i32::from(goal), i32::from(rise as i8));
        (self.time, self.left) = (time, time);
    }

    /// Volume and pitch for this tick.
    fn sound(&mut self, songs: &Songs) {
        if self.phase != Phase::Steady {
            let off = if self.time == 0 { 0 } else { self.rise * i32::from(self.left) / i32::from(self.time) };
            self.level = (self.goal - off) & 0xFF;
            if self.left > 0 {
                self.left -= 1;
            } else {
                match (self.phase, self.instrument) {
                    (Phase::Attack, Some((_, Instrument { envelope: [_, highest, _, stay, time, _], .. }))) => {
                        self.head(Phase::Decay, stay, i32::from(stay) - i32::from(highest), time)
                    }
                    _ => self.phase = Phase::Steady,
                }
            }
        }
        let [vibrato, tremolo] = self.instrument.map_or([None; 2], |(_, i)| [i.vibrato, i.tremolo]);
        let mut step = |which: usize, wave: Option<Wave>| {
            let Some(wave) = wave else {
                return 0;
            };
            let now = &mut self.waves[which];
            let value = songs.at(wave, *now);
            *now = if *now + 1 == wave.end { wave.start } else { (*now + 1) % songs.samples.len().max(1) };
            value
        };
        let level = self.level + (step(1, tremolo) * self.level >> 7);
        let bend = -(step(0, vibrato) * self.period >> 7);
        self.loudness = (level * self.volume >> 6).clamp(0, LOUDEST);
        if self.sliding > 0 {
            self.slid = self.slid.wrapping_add(self.slide);
            self.sliding -= 1;
        }
        self.pitch = self.period + if bend < 0 { bend >> 1 } else { bend } + (self.slid >> 16);
    }

    /// The next `count` samples at `rate`, each handed to `put` unless it is silent.
    fn render(&mut self, songs: &Songs, rate: u32, mut put: impl FnMut(usize, f32), count: usize) {
        // No machine could play faster.
        if self.pitch < 1 {
            return;
        }
        let step = CLOCK / self.pitch.max(60) as f32 / rate as f32;
        let loud = self.loudness as f32 / LOUDEST as f32 / 128.0;
        for n in 0..count {
            if self.place >= self.part.length as f32 {
                let Some((_, Instrument { again, .. })) = self.instrument else {
                    return;
                };
                // A single word is the player's way to say that the sound ends.
                if again.length <= 2 {
                    self.part.length = 0;
                    return;
                }
                self.place = (self.place - self.part.length as f32) % again.length as f32;
                self.part = again;
            }
            let at = self.part.from + self.place as usize;
            let value = |at: usize| f32::from(songs.samples.get(at).map_or(0, |&b| b as i8));
            let last = self.place as usize + 1 >= self.part.length;
            let (now, then) = (value(at), if last { value(at) } else { value(at + 1) });
            put(n, (now + (then - now) * self.place.fract()) * loud);
            self.place += step;
        }
    }
}

/// A song as it plays.
pub struct Player {
    songs: Arc<Songs>,
    channels: [Channel; 4],
    /// Samples to the next tick.
    due: usize,
}

impl Player {
    /// Adds what comes next to left and right samples in turn.
    pub fn mix(&mut self, out: &mut [f32], rate: u32, volume: f32) {
        let tick = (rate / TICKS).max(1) as usize;
        let mut rest = out;
        while rest.len() >= 2 {
            if self.due == 0 {
                self.channels.iter_mut().for_each(|c| c.tick(&self.songs));
                self.due = tick;
            }
            let count = self.due.min(rest.len() / 2);
            let (now, later) = rest.split_at_mut(count * 2);
            for (channel, left) in self.channels.iter_mut().zip(LEFT) {
                let (l, r) = if left { (NEAR, 1.0 - NEAR) } else { (1.0 - NEAR, NEAR) };
                let put = |n: usize, value: f32| {
                    now[n * 2] += value * l * volume * LEVEL;
                    now[n * 2 + 1] += value * r * volume * LEVEL;
                };
                channel.render(&self.songs, rate, put, count);
            }
            self.due -= count;
            rest = later;
        }
    }

    /// Whether any note is still to come.
    pub fn goes_on(&self) -> bool {
        self.channels.iter().any(|c| c.reading.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 5000;
    const TICK: usize = 100;

    /// Instrument 1: 200 loud samples, then `again` of them for ever. Straight up to 64, or with `envelope`.
    fn songs(envelope: [u8; 6], again: u16, order: &[u8], patterns: &[&[u8]]) -> Arc<Songs> {
        let mut instruments = vec![0u8; 32];
        for w in [0u16, 0, 0, 0, 0, 0, 0, 64, 0, 100, 0, again, 0, 1, 0, 1] {
            instruments.extend(w.to_be_bytes());
        }
        let (mut starts, mut notes) = (0u32.to_be_bytes().to_vec(), Vec::new());
        for p in patterns {
            starts.extend((notes.len() as u32).to_be_bytes());
            notes.extend(*p);
        }
        let sequences = [0u32.to_be_bytes(), 0u32.to_be_bytes()].concat();
        let chunks: [&[u8]; 7] =
            [&instruments, &envelope, &[0, 0, 0, 0, 1, 0, 0, 0], &sequences, &starts, order, &notes];
        let mut file = b"RJP1SMOD".to_vec();
        for c in chunks {
            file.extend((c.len() as u32).to_be_bytes());
            file.extend(c);
        }
        let mut samples = vec![0; 4];
        samples.extend([127u8; 200]);
        Arc::new(Songs::new(&file, samples).unwrap())
    }

    const FLAT: [u8; 6] = [64, 64, 0, 64, 0, 0];
    /// Period 428: 8287 a second, so 200 last 120 of ours.
    const NOTE: u8 = 46;

    #[test]
    fn a_note_lasts_as_long_as_its_sample() {
        let s = songs(FLAT, 1, &[1, 0, 0], &[&[0x84, 1, NOTE, 0x80]]);
        let clip = s.effect(1, RATE);
        assert!((119..=122).contains(&clip.len()), "{}", clip.len());
        assert!(clip.iter().all(|v| (0.98..1.0).contains(v)));
        // An octave up is half as long.
        let s = songs(FLAT, 1, &[1, 0, 0], &[&[0x84, 1, NOTE + 24, 0x80]]);
        assert!((59..=62).contains(&s.effect(1, RATE).len()));
    }

    #[test]
    fn a_looped_one_rings_and_fades() {
        let clip = songs(FLAT, 100, &[1, 0, 0], &[&[0x84, 1, NOTE, 0x80]]).effect(1, RATE);
        assert!(clip.len() > 60 * TICK && clip.len() <= 82 * TICK, "{}", clip.len());
        assert!(clip[45 * TICK] > 0.9 && *clip.last().unwrap() < 0.2);
    }

    #[test]
    fn volume_follows_the_envelope_and_the_notes() {
        // Up from 0 in 4 ticks, down to 32 in 2.
        let s = songs([0, 64, 4, 32, 2, 2], 100, &[1, 0, 0], &[&[0x84, 1, 0x82, 10, NOTE, 0x81, 0x80]]);
        let clip = s.effect(1, RATE);
        let at = |t: usize| (clip.get(t * TICK + 50).copied().unwrap_or(0.0) * 64.0 * 128.0 / 127.0).round();
        let heard: Vec<f32> = (0..14).map(at).collect();
        assert_eq!(heard, [0., 16., 32., 48., 64., 64., 48., 32., 32., 32., 32., 16., 0., 0.]);
        let quiet = songs(FLAT, 1, &[1, 0, 0], &[&[0x84, 1, 0x85, 16, NOTE, 0x80]]).effect(1, RATE);
        assert!((0.24..0.25).contains(&quiet[50]));
    }

    #[test]
    fn a_slide_changes_the_pitch() {
        // The period falls by 100 each tick for two ticks: it is over sooner.
        let mut p = vec![0x84, 1, 0x86, 2];
        p.extend((-100i32 << 16).to_be_bytes());
        p.extend([NOTE, 0x80]);
        let clip = songs(FLAT, 1, &[1, 0, 0], &[&p]).effect(1, RATE);
        assert!((85..100).contains(&clip.len()), "{}", clip.len());
    }

    #[test]
    fn an_order_goes_round_or_ends() {
        let loud = |order: &[u8]| {
            let s = songs(FLAT, 1, order, &[&[0x84, 1, NOTE, 0x80], &[0x87, 0x80]]);
            let mut player = s.play(1);
            let mut out = vec![0.0; 2 * TICK * 6 * 8];
            player.mix(&mut out, RATE, 1.0);
            (out.chunks_exact(2 * TICK * 6).map(|c| c[20] > 0.1).collect::<Vec<_>>(), player.goes_on())
        };
        assert_eq!(loud(&[1, 2, 0, 0]), (vec![true, false, false, false, false, false, false, false], false));
        // Three back from the byte that says so.
        assert_eq!(loud(&[1, 2, 0, 3]), (vec![true, false, true, false, true, false, true, false], true));
        // Over to a whole order again.
        assert_eq!(loud(&[1, 2, 0, 0x80, 1]).0, loud(&[1, 2, 0, 3]).0);
    }

    #[test]
    fn mixing_in_parts_is_the_same() {
        let s = songs(FLAT, 100, &[1, 0, 1], &[&[0x84, 1, NOTE, 0x87, 0x80]]);
        let (mut whole, mut parts) = (vec![0.0; 3000], vec![0.0; 3000]);
        s.play(1).mix(&mut whole, RATE, 0.5);
        let mut player = s.play(1);
        let (a, b) = parts.split_at_mut(774);
        player.mix(a, RATE, 0.5);
        player.mix(b, RATE, 0.5);
        assert_eq!(whole, parts);
        // This channel is on the left.
        assert!(whole[0] > 0.2 && whole[1] < 0.1 && whole[1] > 0.0);
    }

    #[test]
    fn damaged_ones_fall_silent() {
        let bad: [&[u8]; 9] = [
            &[0x81, 0x80],
            &[NOTE, 0x80],
            &[0x84, 9, NOTE, 0x80],
            &[0x84, 1, 0x7F, 0x80],
            &[0x99],
            &[0x84],
            &[0x86, 2, 0],
            &[0x82, 0, 0x83, 0, 0x84, 1, NOTE, 0x87],
            &[],
        ];
        for pattern in bad {
            for order in [&[1, 0, 0][..], &[1, 0, 1], &[1, 0, 2], &[1, 0, 90], &[1, 0, 0x90, 77], &[1, 77, 1], &[1], &[]] {
                let s = songs(FLAT, 1, order, &[pattern]);
                s.play(1).mix(&mut [0.0; 9001], RATE, 1.0);
                s.play(70).mix(&mut [0.0; 100], RATE, 1.0);
                s.effect(1, RATE);
                s.effect(70, RATE);
            }
        }
        assert!(Songs::new(b"RJP1SMOD\0\0\0", Vec::new()).is_err());
        assert!(Songs::new(b"RJP1SMOD\xFF\xFF\xFF\xFF", Vec::new()).is_err());
        assert!(Songs::new(&[0; 200], Vec::new()).is_err());
    }
}
