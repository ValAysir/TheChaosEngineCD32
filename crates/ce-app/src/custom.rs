//! Music of the player's own for the intro: an MP3 file near the game files.

use crate::mixer::RATE;
use std::collections::VecDeque;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const NAME: &str = "Custom.mp3";
/// Damaged packets one after the other before it is given up.
const PATIENCE: usize = 100;

fn failed(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// One time through a file.
struct Pass {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
}

impl Pass {
    fn open(path: &Path) -> io::Result<Pass> {
        let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("mp3");
        let found = symphonia::default::get_probe()
            .format(&hint, stream, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
            .map_err(failed)?;
        let format = found.format;
        let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or_else(|| failed("no music in it"))?;
        let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(failed)?;
        let track = track.id;
        Ok(Pass { format, decoder, track })
    }

    /// The next samples, left and right in turn, and how many there are in a second; `None` at the end.
    fn next(&mut self) -> io::Result<Option<(Vec<i16>, u32)>> {
        let mut bad = 0;
        while bad < PATIENCE {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(failed(e)),
            };
            if packet.track_id() != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(sound) => {
                    let spec = *sound.spec();
                    let mut samples = SampleBuffer::<i16>::new(sound.capacity() as u64, spec);
                    samples.copy_interleaved_ref(sound);
                    let channels = spec.channels.count().max(1);
                    let both = samples.samples().chunks_exact(channels).flat_map(|s| [s[0], s[channels.min(2) - 1]]);
                    return Ok(Some((both.collect(), spec.rate.max(1))));
                }
                Err(Error::DecodeError(_)) => bad += 1,
                Err(e) => return Err(failed(e)),
            }
        }
        Err(failed("too much of it is damaged"))
    }
}

/// A file as endless music at the mixer's rate.
pub struct Tune {
    path: PathBuf,
    pass: Pass,
    /// Samples not used yet, left and right in turn, and their rate.
    held: VecDeque<i16>,
    rate: u32,
    /// How far between the first two of them, in parts of `RATE`.
    between: u32,
    /// Whether this time through has given anything.
    some: bool,
}

impl Tune {
    pub fn open(path: &Path) -> io::Result<Tune> {
        let pass = Pass::open(path)?;
        let mut tune = Tune { path: path.into(), pass, held: VecDeque::new(), rate: RATE, between: 0, some: false };
        // Whatever is no music shows here.
        tune.more()?;
        Ok(tune)
    }

    fn more(&mut self) -> io::Result<()> {
        loop {
            if let Some((samples, rate)) = self.pass.next()? {
                (self.rate, self.some) = (rate, self.some || !samples.is_empty());
                self.held.extend(samples);
                return Ok(());
            }
            // From the beginning; but not for ever if there is nothing in it.
            if !std::mem::take(&mut self.some) {
                return Err(failed("no music in it"));
            }
            self.pass = Pass::open(&self.path)?;
        }
    }

    /// The next samples, left and right in turn.
    pub fn read(&mut self, out: &mut [i16]) -> io::Result<()> {
        for pair in out.chunks_exact_mut(2) {
            while self.held.len() < 4 {
                self.more()?;
            }
            for (side, o) in pair.iter_mut().enumerate() {
                let (a, b) = (i64::from(self.held[side]), i64::from(self.held[side + 2]));
                *o = (a + (b - a) * i64::from(self.between) / i64::from(RATE)) as i16;
            }
            self.between += self.rate;
            while self.between >= RATE {
                self.between -= RATE;
                while self.held.len() < 4 {
                    self.more()?;
                }
                self.held.drain(..2);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of a tone: 1000 Hz on the left, silence on the right, in 48000 parts; and one
    /// channel of 500 Hz in 22050. Both were made for this test.
    const TWO: &[u8] = include_bytes!("../tests/tone-stereo.mp3");
    const ONE: &[u8] = include_bytes!("../tests/tone-mono.mp3");

    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("ce-{}-{name}.mp3", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn second(tune: &mut Tune) -> [Vec<i16>; 2] {
        let mut out = vec![0; RATE as usize * 2];
        tune.read(&mut out).unwrap();
        [0, 1].map(|side| out.iter().skip(side).step_by(2).copied().collect())
    }

    /// How often it swings in a second.
    fn pitch(samples: &[i16]) -> usize {
        samples.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count()
    }

    #[test]
    fn tones_keep_their_pitch_and_side_and_go_on() {
        let path = file("two", TWO);
        let mut tune = Tune::open(&path).unwrap();
        for _ in 0..3 {
            let [left, right] = second(&mut tune);
            // Where it begins again there is a little silence.
            assert!((880..1010).contains(&pitch(&left)), "{}", pitch(&left));
            assert!(left.iter().any(|v| v.abs() > 5000) && right.iter().all(|v| v.abs() < 300));
        }
        std::fs::remove_file(path).unwrap();
        let path = file("one", ONE);
        let [left, right] = second(&mut Tune::open(&path).unwrap());
        assert!((440..510).contains(&pitch(&left)) && left == right, "{}", pitch(&left));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn what_is_no_music_is_refused() {
        assert!(Tune::open(Path::new("/nowhere/Custom.mp3")).is_err());
        for (name, bytes) in [("empty", &b""[..]), ("text", &[b'x'; 5000]), ("cut", &TWO[..60])] {
            let path = file(name, bytes);
            assert!(Tune::open(&path).is_err(), "{name}");
            std::fs::remove_file(path).unwrap();
        }
    }

    /// CHAOS_CUSTOM: a file to try, played through once and more.
    #[test]
    #[ignore]
    fn a_real_one_plays() {
        let Some(path) = std::env::var_os("CHAOS_CUSTOM") else { return };
        let mut tune = Tune::open(Path::new(&path)).unwrap();
        let loud: Vec<i16> = (0..400).map(|_| second(&mut tune)[0].iter().map(|v| v.saturating_abs()).max().unwrap()).collect();
        println!("{loud:?}");
        assert!(loud.iter().filter(|&&v| v > 1000).count() > 300);
    }
}
