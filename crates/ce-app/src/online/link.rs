//! The ways to the other players: found with the server's help, straight if there is a straight
//! way, and through the server if not.

use super::session::{Lines, Seat};
use ce_net::{Body, Code, Cookie, Packet, Refusal, Secret, Token, LONGEST, PLACES};
use ggrs::Message;
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7777;

/// Between two questions to a server that has not answered, and two signs of life afterwards.
const ASK: Duration = Duration::from_millis(500);
const ALIVE: Duration = Duration::from_secs(2);
/// A server that is silent for so long is not there; one that has answered may be missed longer.
const NO_SERVER: Duration = Duration::from_secs(5);
const SERVER_LOST: Duration = Duration::from_secs(20);
/// Longer between two looks round means that this program stood still, not the others.
const STILL: Duration = Duration::from_secs(1);
/// Between two greetings to the other one: at first, and later.
const KNOCK: Duration = Duration::from_millis(100);
const GREET: Duration = Duration::from_millis(250);
const KNOCKING: Duration = Duration::from_secs(3);
/// How long a straight way is looked for before the server's will do.
const LOOK: Duration = Duration::from_millis(1500);
/// A way on which nothing came for so long is not used: two greetings may be lost, not more.
const FRESH: Duration = Duration::from_millis(600);
/// The other one is given up before the game after so long.
const LOST: Duration = Duration::from_secs(10);
/// Greetings to be answered before the round trip counts as known.
const SAMPLES: usize = 3;
const MOST_WAITING: usize = 512;

/// Ways to the other one, best first.
const NEAR: usize = 0;
const FAR: usize = 1;
const RELAY: usize = 2;

/// What packets go out and come in through.
pub trait Post {
    fn send(&mut self, to: SocketAddrV4, bytes: &[u8]);
    fn receive(&mut self) -> Option<(SocketAddrV4, Vec<u8>)>;
    /// Our own address in our own network.
    fn local(&self, server: SocketAddrV4) -> SocketAddrV4;
}

pub struct Udp {
    socket: UdpSocket,
    bytes: Vec<u8>,
}

impl Udp {
    pub fn new() -> std::io::Result<Udp> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_nonblocking(true)?;
        Ok(Udp { socket, bytes: vec![0; 65536] })
    }
}

impl Post for Udp {
    fn send(&mut self, to: SocketAddrV4, bytes: &[u8]) {
        // What cannot be sent is as good as lost on the way, and that is provided for.
        let _ = self.socket.send_to(bytes, to);
    }

    fn receive(&mut self) -> Option<(SocketAddrV4, Vec<u8>)> {
        // Windows reports here that something sent earlier did not arrive: not the end of it.
        for _ in 0..64 {
            match self.socket.recv_from(&mut self.bytes) {
                Ok((n, SocketAddr::V4(from))) => return Some((from, self.bytes[..n].to_vec())),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return None,
                _ => {}
            }
        }
        None
    }

    fn local(&self, server: SocketAddrV4) -> SocketAddrV4 {
        // Nothing is sent by this; it only shows which of our addresses would be used.
        let towards = || {
            let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
            probe.connect(server).ok()?;
            probe.local_addr().ok()
        };
        let ip = towards().and_then(|a| if let SocketAddr::V4(a) = a { Some(*a.ip()) } else { None });
        let port = self.socket.local_addr().map_or(0, |a| a.port());
        SocketAddrV4::new(ip.unwrap_or(Ipv4Addr::LOCALHOST), port)
    }
}

/// Looks the server's name up, which can take its time, on a thread of its own.
pub fn look_up(server: &str) -> Receiver<Option<SocketAddrV4>> {
    let name = if server.contains(':') { server.to_owned() } else { format!("{server}:{PORT}") };
    let (give, take) = channel();
    let find = move || {
        let found = name.to_socket_addrs().ok().and_then(|all| {
            all.into_iter().find_map(|a| if let SocketAddr::V4(a) = a { Some(a) } else { None })
        });
        let _ = give.send(found);
    };
    // Without a thread the channel closes, which counts as not found.
    let _ = std::thread::Builder::new().name("look up".into()).spawn(find);
    take
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The server's name is not known, or it does not answer.
    NoName,
    NoAnswer,
    BadCode,
    Full,
    Busy,
    /// The server is older or newer.
    Version,
    /// The other one has gone, or cannot be reached.
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Asking,
    /// The host waits for somebody who knows this.
    Waiting(Code),
    /// The best way to somebody is still being looked for.
    Reaching,
    /// There is a way to everybody who is there.
    Connected,
    Failed(Why),
}

/// What a guest says to what is to be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub answer: u8,
    /// His longest way to anybody.
    pub ping: u16,
}

struct Other {
    secret: Secret,
    /// Where he is in his network, and seen from outside.
    near: SocketAddrV4,
    far: SocketAddrV4,
    since: Instant,
    /// By way: when something came from him, and when he said that something came from us.
    heard: [Option<Instant>; 3],
    reached: [Option<Instant>; 3],
    greeted: Option<Instant>,
    /// His last stamp and when that came, to be sent back. Each greeting comes on several ways:
    /// the first to arrive counts.
    stamp: Option<(u32, Instant)>,
    newest: u32,
    echoed: u32,
    /// The last few round trips in milliseconds.
    trips: VecDeque<u32>,
    /// There has been a way to him.
    connected: bool,
    /// He said that he goes.
    gone: bool,
    /// When he was last told what is to be played, and what he says to that.
    told: Option<Instant>,
    answer: Option<Answer>,
}

impl Other {
    fn new(secret: Secret, near: SocketAddrV4, far: SocketAddrV4, now: Instant) -> Other {
        Other {
            secret,
            near,
            far,
            since: now,
            heard: [None; 3],
            reached: [None; 3],
            greeted: None,
            stamp: None,
            newest: 0,
            echoed: 0,
            trips: VecDeque::new(),
            connected: false,
            gone: false,
            told: None,
            answer: None,
        }
    }

    fn last(&self) -> Instant {
        self.heard.iter().flatten().max().copied().unwrap_or(self.since)
    }

    /// The best way that works in our direction.
    fn way(&self, now: Instant) -> usize {
        let fresh = |t: &Option<Instant>| t.is_some_and(|t| now.duration_since(t) < FRESH);
        self.reached[..RELAY].iter().position(fresh).unwrap_or(RELAY)
    }

    fn ping(&self) -> Option<u32> {
        // The odd late one says nothing about the line.
        (self.trips.len() >= SAMPLES).then(|| {
            let mut all: Vec<u32> = self.trips.iter().copied().collect();
            all.sort_unstable();
            all[all.len() / 2]
        })
    }
}

pub struct Line<P> {
    post: P,
    server: Result<SocketAddrV4, Receiver<Option<SocketAddrV4>>>,
    token: Token,
    /// The code to join with; the host has none.
    join: Option<Code>,
    /// Players in this game at most, if this is the host.
    places: u8,
    /// The host's, once the server has given it.
    code: Option<Code>,
    failed: Option<Why>,
    start: Instant,
    asked: Option<Instant>,
    answered: Option<Instant>,
    /// The last look round.
    looked: Option<Instant>,
    /// What the server wants to see again before it does anything for us.
    cookie: Cookie,
    /// Our own place; a guest learns it from the server.
    me: Option<usize>,
    /// By place.
    others: [Option<Other>; PLACES],
    /// Those who have gone: the server may still speak of them.
    past: VecDeque<Secret>,
    /// Once the game goes on nobody else can come in.
    playing: bool,
    /// What the host says is to be played; and the same as it has come to a guest.
    offer: Option<(u8, Vec<u8>)>,
    offered: Option<(u8, Vec<u8>)>,
    answer: Option<u8>,
    inbox: VecDeque<(usize, u8, Vec<u8>)>,
    words: VecDeque<(usize, Vec<u8>)>,
    late: Vec<Seat>,
}

impl<P: Post> Line<P> {
    /// With a code to join, or without one as the host of a game for so many.
    pub fn new(post: P, server: Receiver<Option<SocketAddrV4>>, join: Option<Code>, places: usize, now: Instant) -> Line<P> {
        let mut token = [0; 8];
        if getrandom::fill(&mut token).is_err() {
            // It only has to differ from everybody else's.
            token = (std::process::id() as u64 ^ now.elapsed().as_nanos() as u64).to_le_bytes();
        }
        Line {
            post,
            server: Err(server),
            token,
            join,
            places: places.clamp(2, PLACES) as u8,
            code: None,
            failed: None,
            start: now,
            asked: None,
            answered: None,
            looked: None,
            cookie: Cookie::default(),
            me: join.is_none().then_some(0),
            others: [None, None, None],
            past: VecDeque::new(),
            playing: false,
            offer: None,
            offered: None,
            answer: None,
            inbox: VecDeque::new(),
            words: VecDeque::new(),
            late: Vec::new(),
        }
    }

    pub fn state(&self) -> State {
        let there = || self.others.iter().flatten();
        match (self.failed, self.code) {
            (Some(why), _) => State::Failed(why),
            _ if there().next().is_some() => if there().all(|o| o.connected) { State::Connected } else { State::Reaching },
            (_, Some(code)) => State::Waiting(code),
            _ => State::Asking,
        }
    }

    pub fn code(&self) -> Option<Code> {
        self.code
    }

    pub fn me(&self) -> Option<usize> {
        self.me
    }

    /// The places of those to whom there is a way.
    pub fn connected(&self) -> Vec<usize> {
        (0..PLACES).filter(|&n| self.others[n].as_ref().is_some_and(|o| o.connected)).collect()
    }

    /// Whether he has said goodbye, or is not there at all.
    pub fn gone(&self, who: usize) -> bool {
        self.others.get(who).and_then(Option::as_ref).is_none_or(|o| o.gone)
    }

    pub fn silent(&self, who: usize) -> Duration {
        let last = self.others.get(who).and_then(Option::as_ref).map_or(self.start, Other::last);
        self.now().saturating_duration_since(last)
    }

    /// The longest round trip to anybody, in milliseconds.
    pub fn ping(&self) -> Option<u32> {
        self.others.iter().flatten().filter_map(Other::ping).max()
    }

    /// Whether packets go straight to him.
    pub fn direct(&self, who: usize, now: Instant) -> bool {
        self.others.get(who).and_then(Option::as_ref).is_some_and(|o| o.way(now) != RELAY)
    }

    /// From the host: what is to be played. It is said until there is an answer.
    pub fn offer(&mut self, what: Vec<u8>) {
        if self.offer.as_ref().is_none_or(|(_, now)| *now != what) {
            let serial = self.offer.as_ref().map_or(0, |(n, _)| n.wrapping_add(1));
            self.offer = Some((serial, what));
            for other in self.others.iter_mut().flatten() {
                (other.told, other.answer) = (None, None);
            }
        }
    }

    /// What the host has said.
    pub fn offered(&self) -> Option<&[u8]> {
        self.offered.as_ref().map(|(_, what)| what.as_slice())
    }

    pub fn answer(&mut self, answer: u8) {
        if self.answer != Some(answer) {
            self.answer = Some(answer);
            self.say_answer();
        }
    }

    fn say_answer(&mut self) {
        let ping = self.ping().unwrap_or(0).min(u16::MAX.into()) as u16;
        if let (Some((serial, _)), Some(answer)) = (&self.offered, self.answer) {
            let body = Body::Ready { serial: *serial, answer, ping };
            self.say(0, &body);
        }
    }

    /// What this guest says to the last offer.
    pub fn ready(&self, who: usize) -> Option<Answer> {
        self.others.get(who)?.as_ref()?.answer
    }

    /// Whether somebody has begun to play, or even gone since then.
    pub fn begun(&self) -> bool {
        !self.inbox.is_empty() || !self.words.is_empty()
    }

    pub fn play(&mut self) {
        // The server hears of it at once.
        (self.playing, self.asked) = (true, None);
    }

    fn fail(&mut self, why: Why) {
        self.failed.get_or_insert(why);
    }

    pub fn poll(&mut self, now: Instant) {
        if self.failed.is_some() {
            return;
        }
        if let Err(looked_up) = &self.server {
            match looked_up.try_recv() {
                Ok(Some(server)) => (self.server, self.start) = (Ok(server), now),
                Err(TryRecvError::Empty) if now.duration_since(self.start) < 2 * NO_SERVER => return,
                _ => return self.fail(Why::NoName),
            }
        }
        let stood = self.looked.map_or(Duration::ZERO, |t| now.duration_since(t));
        self.looked = Some(now);
        if stood > STILL {
            self.answered = self.answered.map(|t| t + stood);
        }
        // Whoever sends without end does not hold the game up.
        for _ in 0..500 {
            let Some((from, bytes)) = self.post.receive() else {
                break;
            };
            self.take(from, &bytes, now);
        }
        self.ask(now);
        (0..PLACES).for_each(|n| self.greet(n, now));
        self.look(now);
    }

    fn who(&self, secret: Secret) -> Option<usize> {
        self.others.iter().position(|o| o.as_ref().is_some_and(|o| o.secret == secret))
    }

    fn take(&mut self, from: SocketAddrV4, bytes: &[u8], now: Instant) {
        let server = self.server.as_ref().ok().copied();
        match Packet::decode(bytes) {
            Ok(Packet::Peer { secret, body }) => {
                let Some(who) = self.who(secret) else {
                    return;
                };
                let Some(other) = &mut self.others[who] else {
                    return;
                };
                let way = if from == other.near { NEAR } else { FAR };
                if way == FAR {
                    // His router may show another address to us than to the server.
                    other.far = from;
                }
                self.hear(who, way, body, now);
            }
            Ok(Packet::Relayed { inside }) if Some(from) == server => {
                if let Ok(Packet::Peer { secret, body }) = Packet::decode(inside) {
                    if let Some(who) = self.who(secret) {
                        self.hear(who, RELAY, body, now);
                    }
                }
            }
            Ok(packet) if Some(from) == server => {
                self.answered = Some(now);
                self.told(packet, now);
            }
            _ => {}
        }
    }

    /// From the server.
    fn told(&mut self, packet: Packet, now: Instant) {
        match packet {
            Packet::Cookie(cookie) => (self.cookie, self.asked) = (cookie, None),
            Packet::Room { code } if self.join.is_none() => self.code = Some(code),
            Packet::Paired { seat, other, secret, public, local } => {
                let (seat, other) = (usize::from(seat), usize::from(other));
                let known = self.past.contains(&secret) || self.who(secret).is_some();
                if known || self.playing || seat == other || seat >= PLACES || other >= PLACES || self.me.is_some_and(|me| me != seat) {
                    return;
                }
                self.me = Some(seat);
                if let Some(old) = self.others[other].replace(Other::new(secret, local, public, now)) {
                    self.past.push_back(old.secret);
                }
            }
            // Once there is a way, what the server thinks does not matter.
            Packet::Refused(why) if !self.playing && self.state() != State::Connected => self.fail(match (why, self.join) {
                (Refusal::NoRoom, Some(_)) => Why::BadCode,
                (Refusal::NoRoom, None) => Why::NoAnswer,
                (Refusal::Full, _) => Why::Full,
                (Refusal::Busy, _) => Why::Busy,
                (Refusal::Version, _) => Why::Version,
            }),
            _ => {}
        }
    }

    /// From another player.
    fn hear(&mut self, who: usize, way: usize, body: Body, now: Instant) {
        let start = self.start;
        let Some(other) = &mut self.others[who] else {
            return;
        };
        other.heard[way] = Some(now);
        match body {
            Body::Hello { seen, stamp, echo, held } => {
                for (n, reached) in other.reached.iter_mut().enumerate() {
                    // Nothing can have come from us by a way on which nothing ever came from him.
                    if seen >> n & 1 == 1 && other.heard[n].is_some() {
                        *reached = Some(now);
                    }
                }
                if stamp > other.newest {
                    (other.newest, other.stamp) = (stamp, Some((stamp, now)));
                }
                let trip = (now.duration_since(start).as_millis() as u32 + 1).checked_sub(echo).filter(|_| echo > other.echoed);
                if let Some(trip) = trip.filter(|&t| t < 10_000) {
                    other.echoed = echo;
                    other.trips.push_back(trip.saturating_sub(held.into()));
                    if other.trips.len() > 9 {
                        other.trips.pop_front();
                    }
                }
            }
            // Only the host has a say in this.
            Body::Setup(what) if self.join.is_some() && who == 0 => {
                let Some((&serial, what)) = what.split_first() else {
                    return;
                };
                // What was said earlier may come later.
                if self.offered.as_ref().is_some_and(|(n, _)| serial.wrapping_sub(*n) as i8 <= -1) {
                    return;
                }
                if !self.playing && self.offered.as_ref().is_none_or(|(n, _)| *n != serial) {
                    (self.offered, self.answer) = (Some((serial, what.to_vec())), None);
                }
                // He has not had the answer yet.
                self.say_answer();
            }
            Body::Ready { serial, answer, ping } if self.offer.as_ref().is_some_and(|(n, _)| *n == serial) => {
                other.answer = Some(Answer { answer, ping });
            }
            Body::Game { epoch, bytes } => {
                if self.inbox.len() < MOST_WAITING {
                    self.inbox.push_back((who, epoch, bytes.to_vec()));
                }
            }
            Body::Words(bytes) => {
                // Even before we play: it may have begun without our knowing.
                if self.words.len() < MOST_WAITING {
                    self.words.push_back((who, bytes.to_vec()));
                }
            }
            Body::Bye if self.playing => other.gone = true,
            Body::Bye => self.part(who),
            _ => {}
        }
    }

    /// He has gone before the game: the host may wait for another. Without the host there is none.
    fn part(&mut self, who: usize) {
        if let Some(old) = self.others[who].take() {
            self.past.push_back(old.secret);
            if self.past.len() > 50 {
                self.past.pop_front();
            }
        }
        if self.join.is_some() && who == 0 {
            self.fail(Why::Gone);
        } else {
            self.asked = None;
        }
    }

    fn ask(&mut self, now: Instant) {
        let Ok(server) = self.server else {
            return;
        };
        let alone = self.others.iter().all(Option::is_none);
        let missing = self.answered.is_none() || self.asked > self.answered;
        let known = if self.join.is_some() { !alone } else { self.code.is_some() };
        let every = if !known || missing && alone { ASK } else { ALIVE };
        if self.asked.is_some_and(|t| now.duration_since(t) < every) {
            return;
        }
        self.asked = Some(now);
        let (token, cookie, places) = (self.token, self.cookie, self.places);
        let packet = match self.join {
            Some(code) if !known => Packet::Join { token, cookie, code, local: self.post.local(server) },
            None if !known => Packet::Host { token, cookie, local: self.post.local(server), places },
            None if self.playing => Packet::Close { token },
            _ => Packet::Alive { token },
        };
        self.post.send(server, &packet.encode());
    }

    fn greet(&mut self, who: usize, now: Instant) {
        let stamp = now.duration_since(self.start).as_millis() as u32 + 1;
        let Some(other) = &mut self.others[who] else {
            return;
        };
        let every = if now.duration_since(other.since) < KNOCKING { KNOCK } else { GREET };
        if other.greeted.is_some_and(|t| now.duration_since(t) < every) {
            return;
        }
        other.greeted = Some(now);
        let fresh = |t: &Option<Instant>| t.is_some_and(|t| now.duration_since(t) < FRESH);
        let seen = other.heard.iter().enumerate().fold(0, |all, (n, t)| all | u8::from(fresh(t)) << n);
        // An old stamp would tell of the time in which nothing came.
        let (echo, held) = match other.stamp.take() {
            Some((echo, at)) => (echo, now.duration_since(at).as_millis().min(60_000) as u16),
            None => (0, 0),
        };
        let hello = Body::Hello { seen, stamp, echo, held };
        // An address in his network that never answers is left alone after a while.
        let near = other.heard[NEAR].is_some() || now.duration_since(other.since) < LOST;
        let due = other.answer.is_none() && other.told.is_none_or(|t| now.duration_since(t) >= GREET);
        if due {
            other.told = Some(now);
        }
        for way in [NEAR, FAR, RELAY].into_iter().filter(|&w| w != NEAR || near) {
            self.send(who, way, &hello);
        }
        if let Some((serial, what)) = self.offer.clone().filter(|_| due) {
            self.say(who, &Body::Setup(&[&[serial], &what[..]].concat()));
        }
    }

    /// Where things stand, and what has taken too long.
    fn look(&mut self, now: Instant) {
        if self.others.iter().all(Option::is_none) {
            let since = now.duration_since(self.answered.unwrap_or(self.start));
            if since > if self.state() == State::Asking { NO_SERVER } else { SERVER_LOST } {
                self.fail(Why::NoAnswer);
            }
            return;
        }
        if self.playing {
            return;
        }
        for who in 0..PLACES {
            let Some(other) = &mut self.others[who] else {
                continue;
            };
            if now.duration_since(other.last()) > LOST {
                self.part(who);
            } else if other.ping().is_some() && (other.way(now) != RELAY || now.duration_since(other.since) > LOOK) {
                other.connected = true;
            }
        }
    }

    fn send(&mut self, who: usize, way: usize, body: &Body) {
        let (Some(other), Ok(server)) = (&self.others[who], &self.server) else {
            return;
        };
        let packet = Packet::Peer { secret: other.secret, body: body.clone() }.encode();
        if packet.len() > LONGEST {
            return;
        }
        match way {
            NEAR => self.post.send(other.near, &packet),
            FAR if other.far != other.near => self.post.send(other.far, &packet),
            FAR => {}
            _ => self.post.send(*server, &Packet::Relay { token: self.token, to: who as u8, inside: &packet }.encode()),
        }
    }

    /// On the best way there is.
    fn say(&mut self, who: usize, body: &Body) {
        let way = self.others.get(who).and_then(Option::as_ref).map(|o| o.way(self.now()));
        if let Some(way) = way {
            self.send(who, way, body);
        }
    }

    /// The time of the last look round; what is said in between goes by it.
    fn now(&self) -> Instant {
        self.looked.unwrap_or(self.start)
    }

    /// Tells everybody, a few times since it may be lost.
    pub fn leave(&mut self) {
        for (who, way) in (0..3 * 9).map(|n| (n / 3 % 3, n % 3)) {
            self.send(who, way, &Body::Bye);
        }
        if let Ok(server) = self.server {
            self.post.send(server, &Packet::Leave { token: self.token }.encode());
        }
    }
}

impl<P: Post> Lines for Line<P> {
    fn send(&mut self, to: Seat, epoch: u8, message: &Message) {
        if let Ok(bytes) = postcard::to_stdvec(message) {
            Line::say(self, to.into(), &Body::Game { epoch, bytes: &bytes });
        }
    }

    fn receive(&mut self, epoch: u8, players: usize) -> Vec<(Seat, Message)> {
        // Those of an earlier line-up are of no use, and those of a later one come again.
        let (now, other): (Vec<_>, Vec<_>) = self.inbox.drain(..).partition(|(_, e, _)| *e == epoch);
        let late = other.iter().filter(|(_, e, _)| e.wrapping_add(1) == epoch).map(|(who, ..)| *who as Seat);
        self.late.extend(late);
        self.late.dedup();
        now.into_iter().filter_map(|(who, _, b)| Some((who as Seat, super::check::message(&b, players)?))).collect()
    }

    fn late(&mut self) -> Vec<Seat> {
        std::mem::take(&mut self.late)
    }

    fn silent(&self, who: Seat) -> Duration {
        Line::silent(self, who.into())
    }

    fn gone(&self, who: Seat) -> bool {
        Line::gone(self, who.into())
    }

    fn say(&mut self, to: Seat, words: &[u8]) {
        Line::say(self, to.into(), &Body::Words(words));
    }

    fn said(&mut self) -> Vec<(Seat, Vec<u8>)> {
        self.words.drain(..).map(|(who, b)| (who as Seat, b)).collect()
    }
}

#[cfg(test)]
#[path = "tests_link.rs"]
mod tests;
