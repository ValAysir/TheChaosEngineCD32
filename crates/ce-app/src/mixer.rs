//! Puts music and effects together, on the thread that the sound device asks from. Nothing here
//! waits for anything: what is not there in time is silent.

use ce_data::song::{Player, TICKS};
use std::io;
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError, SyncSender};
use std::sync::Arc;

pub const RATE: u32 = 44_100;
const TICK: f32 = (RATE / TICKS) as f32;
/// Effects at once; the oldest gives way.
const VOICES: usize = 12;
/// Everything together: the original is quiet beside other games.
const MASTER: f32 = 1.4;
/// Beyond this it is pressed together, so that it never reaches 1.
const KNEE: f32 = 0.7;
/// Ticks in which old music goes, a song cut off at a bar stops, and music comes back or steps back.
const GOING: f32 = 25.0;
const CUT: f32 = 0.5;
const EASE: f32 = 10.0;
/// Samples in which an effect that is cut off stops.
const SNIP: u32 = 220;
/// Music while the game is paused.
const HUSHED: f32 = 0.35;
/// Samples that are read ahead from the disc: ten pieces a second, for a second and a half.
const PIECE: usize = RATE as usize / 10 * 2;
const AHEAD: usize = 15;

/// Music from the disc, read on a thread of its own that ends when nobody listens.
pub struct Feed(Receiver<Vec<i16>>);

impl Feed {
    /// `open` gives what fills one piece after the other.
    pub fn new<R>(open: impl FnOnce() -> Option<R> + Send + 'static) -> Feed
    where
        R: FnMut(&mut [i16]) -> io::Result<()>,
    {
        let (give, take) = sync_channel(AHEAD);
        let read = move |give: SyncSender<Vec<i16>>| {
            let Some(mut read) = open() else {
                return;
            };
            loop {
                let mut piece = vec![0; PIECE];
                if read(&mut piece).is_err() || give.send(piece).is_err() {
                    return;
                }
            }
        };
        // Without a thread there is no music, and that is all.
        let _ = std::thread::Builder::new().name("disc".into()).spawn(move || read(give));
        Feed(take)
    }
}

/// How new music comes in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    Now,
    /// Louder and louder for so many ticks.
    Rising(u32),
    /// With the next bar of the song before it, which lasts so many ticks.
    Bar(u32),
}

pub enum Order {
    Song(Option<Player>, Start),
    Track(Option<Feed>),
    Effect(Effect),
    /// Every effect stops.
    Quiet,
    Hush(bool),
    Volumes { music: f32, effects: f32 },
}

pub struct Effect {
    pub clip: Arc<Vec<f32>>,
    /// One of these sounds at a time.
    pub id: u8,
    pub volume: f32,
    /// It silences the others and is not interrupted.
    pub alone: bool,
}

enum Source {
    Song(Player),
    Disc { feed: Feed, piece: Vec<i16>, used: usize },
}

struct Layer {
    source: Source,
    /// Where its volume is, where it goes, and how far in one sample.
    now: f32,
    goal: f32,
    step: f32,
}

impl Layer {
    fn go(&mut self, goal: f32, ticks: f32) {
        self.goal = goal;
        self.step = 1.0 / (ticks * TICK);
    }

    /// Adds this to `out`; `spare` is as long.
    fn mix(&mut self, out: &mut [f32], spare: &mut [f32]) {
        spare.fill(0.0);
        match &mut self.source {
            Source::Song(player) => player.mix(spare, RATE, 1.0),
            Source::Disc { feed, piece, used } => {
                let mut left = &mut spare[..];
                while !left.is_empty() {
                    if *used == piece.len() {
                        match feed.0.try_recv() {
                            Ok(next) => (*piece, *used) = (next, 0),
                            Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
                        }
                    }
                    let count = left.len().min(piece.len() - *used);
                    let (now, later) = left.split_at_mut(count);
                    for (o, &s) in now.iter_mut().zip(&piece[*used..]) {
                        *o = f32::from(s) / 32768.0;
                    }
                    *used += count;
                    left = later;
                }
            }
        }
        for (o, s) in out.chunks_exact_mut(2).zip(spare.chunks_exact(2)) {
            o[0] += s[0] * self.now;
            o[1] += s[1] * self.now;
            self.now += (self.goal - self.now).clamp(-self.step, self.step);
        }
    }

    fn done(&self) -> bool {
        self.now <= 0.0 && self.goal <= 0.0
    }
}

struct Voice {
    effect: Effect,
    at: usize,
    /// Samples left, once it has been cut off.
    last: Option<u32>,
}

impl Voice {
    fn next(&mut self) -> f32 {
        let value = self.effect.clip.get(self.at).map_or(0.0, |v| v * self.effect.volume);
        self.at += 1;
        match &mut self.last {
            Some(left) => {
                *left = left.saturating_sub(1);
                value * *left as f32 / SNIP as f32
            }
            None => value,
        }
    }

    fn cut(&mut self) {
        self.last.get_or_insert(SNIP);
    }

    fn done(&self) -> bool {
        self.at >= self.effect.clip.len() || self.last == Some(0)
    }
}

pub struct Mixer {
    orders: Receiver<Order>,
    layers: Vec<Layer>,
    voices: Vec<Voice>,
    /// A song that waits for its bar, and how long that is in samples.
    next: Option<(Option<Player>, usize)>,
    /// Samples since the song began that plays now.
    beat: usize,
    /// Music and effects: volume now, and where it goes.
    music: [f32; 2],
    effects: [f32; 2],
    /// For the pause, on top of that.
    hush: [f32; 2],
    /// Whether anybody has set the volumes.
    begun: bool,
    sum: Vec<f32>,
    spare: Vec<f32>,
}

/// Towards a goal without a click, a sample at a time.
fn ease(value: &mut [f32; 2]) -> f32 {
    let step = 1.0 / (EASE * TICK);
    value[0] += (value[1] - value[0]).clamp(-step, step);
    value[0]
}

/// Leaves quiet sound as it is and presses loud sound together below 1.
fn press(value: f32) -> f32 {
    let size = value.abs();
    if size <= KNEE {
        return value;
    }
    let rest = 1.0 - KNEE;
    (KNEE + rest * ((size - KNEE) / rest).tanh()).min(0.999).copysign(value)
}

impl Mixer {
    pub fn new(orders: Receiver<Order>) -> Mixer {
        Mixer {
            orders,
            layers: Vec::new(),
            voices: Vec::new(),
            next: None,
            beat: 0,
            music: [1.0; 2],
            effects: [1.0; 2],
            hush: [1.0; 2],
            begun: false,
            sum: Vec::new(),
            spare: Vec::new(),
        }
    }

    fn take(&mut self, order: Order) {
        match order {
            Order::Song(song, Start::Bar(ticks)) => self.next = Some((song, (ticks.max(1) * RATE / TICKS) as usize)),
            Order::Song(song, start) => {
                self.next = None;
                let rise = if let Start::Rising(ticks) = start { ticks } else { 0 };
                self.song(song, rise as f32, GOING);
            }
            Order::Track(feed) => {
                self.end(false, GOING);
                self.layers.extend(feed.map(|feed| {
                    let source = Source::Disc { feed, piece: Vec::new(), used: 0 };
                    Layer { source, now: 1.0, goal: 1.0, step: 0.0 }
                }));
            }
            Order::Effect(effect) => {
                let mut playing: Vec<_> = self.voices.iter_mut().filter(|v| v.last.is_none()).collect();
                if effect.alone {
                    playing.iter_mut().for_each(|v| v.cut());
                } else if playing.iter().any(|v| v.effect.alone || v.effect.id == effect.id) {
                    return;
                } else if playing.len() >= VOICES {
                    playing[0].cut();
                }
                self.voices.push(Voice { effect, at: 0, last: None });
            }
            Order::Quiet => self.voices.iter_mut().for_each(Voice::cut),
            Order::Hush(on) => self.hush[1] = if on { HUSHED } else { 1.0 },
            Order::Volumes { music, effects } => {
                (self.music[1], self.effects[1]) = (music, effects);
                if !std::mem::replace(&mut self.begun, true) {
                    (self.music[0], self.effects[0]) = (music, effects);
                }
            }
        }
    }

    /// What plays from the disc, or else from songs, goes.
    fn end(&mut self, songs: bool, ticks: f32) {
        for layer in &mut self.layers {
            if matches!(layer.source, Source::Song(_)) == songs {
                layer.go(0.0, ticks);
            }
        }
    }

    fn song(&mut self, song: Option<Player>, rise: f32, going: f32) {
        self.end(true, going);
        self.beat = 0;
        self.layers.extend(song.map(|song| {
            let now = if rise > 0.0 { 0.0 } else { 1.0 };
            let mut layer = Layer { source: Source::Song(song), now, goal: 1.0, step: 0.0 };
            if rise > 0.0 {
                layer.go(1.0, rise);
            }
            layer
        }));
    }

    /// The next samples, left and right in turn.
    pub fn fill(&mut self, out: &mut [f32]) {
        while let Ok(order) = self.orders.try_recv() {
            self.take(order);
        }
        let even = out.len() / 2 * 2;
        out[even..].fill(0.0);
        let mut rest = &mut out[..even];
        while !rest.is_empty() {
            let mut count = rest.len() / 2;
            if let Some((song, bar)) = self.next.take() {
                let left = (bar - self.beat % bar) % bar;
                // Nothing is playing that it could wait for.
                let free = !self.layers.iter().any(|l| matches!(l.source, Source::Song(_)) && l.goal > 0.0);
                if left == 0 || free {
                    self.song(song, 0.0, CUT);
                } else {
                    count = count.min(left);
                    self.next = Some((song, bar));
                }
            }
            let (now, later) = rest.split_at_mut(count * 2);
            self.stretch(now);
            self.beat += count;
            rest = later;
        }
    }

    fn stretch(&mut self, out: &mut [f32]) {
        self.sum.clear();
        self.sum.resize(out.len(), 0.0);
        self.spare.resize(out.len(), 0.0);
        for layer in &mut self.layers {
            layer.mix(&mut self.sum, &mut self.spare);
        }
        self.layers.retain(|l| !l.done());
        for (o, s) in out.chunks_exact_mut(2).zip(self.sum.chunks_exact(2)) {
            let music = ease(&mut self.music) * ease(&mut self.hush);
            let mut one = 0.0;
            for v in &mut self.voices {
                one += v.next();
            }
            let one = one * ease(&mut self.effects);
            o[0] = press((s[0] * music + one) * MASTER);
            o[1] = press((s[1] * music + one) * MASTER);
        }
        self.voices.retain(|v| !v.done());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Sender};

    fn mixer() -> (Sender<Order>, Mixer) {
        let (give, take) = channel();
        (give, Mixer::new(take))
    }

    fn fill(m: &mut Mixer, count: usize) -> Vec<f32> {
        let mut out = vec![9.0; count * 2];
        m.fill(&mut out);
        out
    }

    fn effect(id: u8, value: f32, length: usize) -> Effect {
        Effect { clip: Arc::new(vec![value; length]), id, volume: 1.0, alone: false }
    }

    /// The first song has one note that never ends, on the left; the second on the right.
    fn song(n: usize) -> Player {
        let mut instruments = vec![0u8; 32];
        for w in [0u16, 0, 0, 0, 0, 0, 0, 64, 0, 100, 0, 100, 0, 1, 0, 1] {
            instruments.extend(w.to_be_bytes());
        }
        let long = |n: &[u32]| n.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
        let chunks = [instruments, vec![64, 64, 0, 64, 0, 0], vec![0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0], long(&[0, 0]), long(&[0, 0]), vec![1, 0, 0], vec![0x84, 1, 46, 0x80]];
        let mut file = b"RJP1SMOD".to_vec();
        for c in chunks {
            file.extend(long(&[c.len() as u32]));
            file.extend(c);
        }
        Arc::new(ce_data::song::Songs::new(&file, vec![127; 204]).unwrap()).play(n)
    }

    fn left(out: &[f32]) -> bool {
        out[0] > out[1] * 2.0
    }

    #[test]
    fn silence_without_orders_or_a_game() {
        let (give, mut m) = mixer();
        assert!(fill(&mut m, 500).iter().all(|&v| v == 0.0));
        give.send(Order::Effect(effect(1, 0.5, 100))).unwrap();
        drop(give);
        let out = fill(&mut m, 200);
        assert!(out[..200].iter().all(|&v| v == 0.7) && out[200..].iter().all(|&v| v == 0.0));
        assert!(fill(&mut m, 0).is_empty());
        let mut odd = [9.0; 3];
        m.fill(&mut odd);
        assert_eq!(odd, [0.0; 3]);
    }

    #[test]
    fn an_effect_is_not_started_over_itself() {
        let (give, mut m) = mixer();
        give.send(Order::Effect(effect(1, 0.1, 100))).unwrap();
        give.send(Order::Effect(effect(1, 0.1, 100))).unwrap();
        give.send(Order::Effect(effect(2, 0.2, 100))).unwrap();
        assert!((fill(&mut m, 50)[0] - 0.42).abs() < 0.001);
        give.send(Order::Quiet).unwrap();
        assert_eq!(fill(&mut m, 500)[999], 0.0);
    }

    #[test]
    fn one_that_wants_to_be_alone_is() {
        let (give, mut m) = mixer();
        give.send(Order::Effect(effect(1, 0.1, 9000))).unwrap();
        fill(&mut m, 10);
        give.send(Order::Effect(Effect { alone: true, ..effect(2, 0.2, 600) })).unwrap();
        give.send(Order::Effect(effect(3, 0.1, 100))).unwrap();
        let out = fill(&mut m, 700);
        assert!((out[900] - 0.28).abs() < 0.001 && out[1300] == 0.0);
        give.send(Order::Effect(effect(3, 0.1, 100))).unwrap();
        assert!(fill(&mut m, 10)[0] > 0.1);
    }

    #[test]
    fn effects_that_are_cut_do_not_click() {
        let (give, mut m) = mixer();
        give.send(Order::Effect(effect(1, 0.4, 10_000))).unwrap();
        let mut all = fill(&mut m, 500);
        give.send(Order::Quiet).unwrap();
        all.extend(fill(&mut m, 500));
        give.send(Order::Effect(effect(1, 0.4, 10_000))).unwrap();
        fill(&mut m, 500);
        give.send(Order::Effect(Effect { alone: true, ..effect(2, 0.4, 10_000) })).unwrap();
        fill(&mut m, 500);
        assert_eq!(m.voices.len(), 1);
        let steps = all.chunks_exact(2).map(|s| s[0]).collect::<Vec<_>>();
        assert!(steps.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01), "it stops little by little");
        assert_eq!(*steps.last().unwrap(), 0.0);
    }

    #[test]
    fn the_first_volumes_hold_from_the_start() {
        let (give, mut m) = mixer();
        give.send(Order::Volumes { music: 0.0, effects: 0.0 }).unwrap();
        give.send(Order::Song(Some(song(1)), Start::Now)).unwrap();
        give.send(Order::Effect(effect(1, 0.4, 100))).unwrap();
        assert!(fill(&mut m, 500).iter().all(|&v| v == 0.0));
    }

    #[test]
    fn many_loud_ones_stay_within_bounds() {
        let (give, mut m) = mixer();
        for id in 0..40 {
            give.send(Order::Effect(effect(id, 1.0, 100_000))).unwrap();
        }
        give.send(Order::Song(Some(song(1)), Start::Now)).unwrap();
        let out = fill(&mut m, 3000);
        assert_eq!(m.voices.len(), VOICES);
        assert_eq!(m.voices[0].effect.id, 40 - VOICES as u8);
        assert!(out.iter().all(|v| v.abs() < 1.0) && out[100] > 0.95);
        assert!([0.0, 0.3, KNEE, 0.9, 5.0, 1e9].windows(2).all(|w| press(w[0]) <= press(w[1])));
        assert!(press(-3.0) < -0.9 && press(f32::INFINITY) < 1.0);
    }

    #[test]
    fn a_song_waits_for_the_bar() {
        let (give, mut m) = mixer();
        give.send(Order::Song(Some(song(1)), Start::Now)).unwrap();
        fill(&mut m, 5000);
        // Ten ticks are 8820 samples.
        give.send(Order::Song(Some(song(2)), Start::Bar(10))).unwrap();
        let out = fill(&mut m, 6000);
        assert!(left(&out[..2]) && left(&out[3818 * 2..]) && !left(&out[4500 * 2..]));
        // Into silence it comes at once; and so does silence.
        let (give, mut m) = mixer();
        give.send(Order::Song(Some(song(2)), Start::Bar(10))).unwrap();
        assert!(fill(&mut m, 5000)[9000 + 1] > 0.1);
        give.send(Order::Song(None, Start::Now)).unwrap();
        fill(&mut m, 30_000);
        assert!(m.layers.is_empty() && fill(&mut m, 10)[1] == 0.0);
    }

    #[test]
    fn music_rises_and_is_hushed_and_turned_down() {
        let (give, mut m) = mixer();
        give.send(Order::Song(Some(song(1)), Start::Rising(64))).unwrap();
        let loud = |m: &mut Mixer| fill(m, 1000).iter().fold(0f32, |a, v| a.max(v.abs()));
        let first = loud(&mut m);
        fill(&mut m, 64 * 882);
        let full = loud(&mut m);
        assert!(first < full * 0.1 && full > 0.4);
        give.send(Order::Hush(true)).unwrap();
        fill(&mut m, 9000);
        assert!((loud(&mut m) / full - HUSHED).abs() < 0.02);
        give.send(Order::Hush(false)).unwrap();
        give.send(Order::Volumes { music: 0.0, effects: 0.5 }).unwrap();
        give.send(Order::Effect(effect(1, 0.4, 20_000))).unwrap();
        let out = fill(&mut m, 12_000);
        assert!((out.last().unwrap() - 0.28).abs() < 0.001);
    }

    #[test]
    fn the_disc_plays_and_running_dry_is_only_silence() {
        let (give, mut m) = mixer();
        let mut left = 3;
        let feed = Feed::new(move || {
            Some(move |out: &mut [i16]| {
                left -= 1;
                out.fill(8192);
                if left >= 0 { Ok(()) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
            })
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        give.send(Order::Track(Some(feed))).unwrap();
        let out = fill(&mut m, 4 * PIECE / 2);
        assert!((out[10] - 0.35).abs() < 0.001 && (out[3 * PIECE - 1] - 0.35).abs() < 0.001);
        assert!(out[3 * PIECE..].iter().all(|&v| v == 0.0));
        // One that cannot be opened at all.
        give.send(Order::Track(Some(Feed::new(|| None::<fn(&mut [i16]) -> io::Result<()>>)))).unwrap();
        assert!(fill(&mut m, 100).iter().all(|&v| v == 0.0));
        give.send(Order::Track(None)).unwrap();
        fill(&mut m, 30_000);
        assert!(m.layers.is_empty());
    }
}
