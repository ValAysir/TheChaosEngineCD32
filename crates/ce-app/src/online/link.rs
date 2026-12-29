//! The way to the other player: found with the server's help, straight if there is a straight
//! way, and through the server if not.

use ce_net::{Body, Code, Cookie, Packet, Refusal, Secret, Token, LONGEST};
use ggrs::{Message, NonBlockingSocket};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};
use std::rc::Rc;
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
    /// The two are looking for the best way.
    Reaching,
    Connected,
    Failed(Why),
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
}

impl Other {
    fn new(secret: Secret, near: SocketAddrV4, far: SocketAddrV4, now: Instant) -> Other {
        let (heard, reached) = ([None; 3], [None; 3]);
        Other { secret, near, far, since: now, heard, reached, greeted: None, stamp: None, newest: 0, echoed: 0, trips: VecDeque::new() }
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
    state: State,
    start: Instant,
    asked: Option<Instant>,
    answered: Option<Instant>,
    /// The last look round.
    looked: Option<Instant>,
    /// What the server wants to see again before it does anything for us.
    cookie: Cookie,
    other: Option<Other>,
    /// Somebody who has gone: the server may still speak of him.
    past: Option<Secret>,
    /// Once the game goes on nobody else can come in.
    playing: bool,
    /// He said that he goes.
    gone: bool,
    offer: Option<Vec<u8>>,
    offer_sent: Option<Instant>,
    offered: Option<Vec<u8>>,
    answer: Option<u8>,
    ready: Option<u8>,
    inbox: VecDeque<Vec<u8>>,
}

impl<P: Post> Line<P> {
    pub fn new(post: P, server: Receiver<Option<SocketAddrV4>>, join: Option<Code>, now: Instant) -> Line<P> {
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
            state: State::Asking,
            start: now,
            asked: None,
            answered: None,
            looked: None,
            cookie: Cookie::default(),
            other: None,
            past: None,
            playing: false,
            gone: false,
            offer: None,
            offer_sent: None,
            offered: None,
            answer: None,
            ready: None,
            inbox: VecDeque::new(),
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Whether the other one has said goodbye.
    pub fn gone(&self) -> bool {
        self.gone
    }

    /// Round trip in milliseconds.
    pub fn ping(&self) -> Option<u32> {
        self.other.as_ref()?.ping()
    }

    /// Whether packets go straight to him.
    pub fn direct(&self, now: Instant) -> bool {
        self.other.as_ref().is_some_and(|o| o.way(now) != RELAY)
    }

    /// From the host: what is to be played. It is said until there is an answer.
    pub fn offer(&mut self, what: Vec<u8>) {
        if self.offer.as_ref() != Some(&what) {
            (self.offer, self.offer_sent, self.ready) = (Some(what), None, None);
        }
    }

    /// What the host has said.
    pub fn offered(&self) -> Option<&[u8]> {
        self.offered.as_deref()
    }

    pub fn answer(&mut self, answer: u8) {
        self.answer = Some(answer);
        self.say(&Body::Ready(answer));
    }

    /// The guest's answer.
    pub fn ready(&self) -> Option<u8> {
        self.ready
    }

    pub fn play(&mut self) {
        self.playing = true;
    }

    fn fail(&mut self, why: Why) {
        if !matches!(self.state, State::Failed(_)) {
            self.state = State::Failed(why);
        }
    }

    pub fn poll(&mut self, now: Instant) {
        if matches!(self.state, State::Failed(_)) {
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
        self.greet(now);
        self.look(now);
    }

    fn take(&mut self, from: SocketAddrV4, bytes: &[u8], now: Instant) {
        let server = self.server.as_ref().ok().copied();
        match Packet::decode(bytes) {
            Ok(Packet::Peer { secret, body }) => {
                let Some(other) = self.other.as_mut().filter(|o| o.secret == secret) else {
                    return;
                };
                let way = if from == other.near { NEAR } else { FAR };
                if way == FAR {
                    // His router may show another address to us than to the server.
                    other.far = from;
                }
                self.hear(way, body, now);
            }
            Ok(Packet::Relayed { inside }) if Some(from) == server => {
                if let Ok(Packet::Peer { secret, body }) = Packet::decode(inside) {
                    if self.other.as_ref().is_some_and(|o| o.secret == secret) {
                        self.hear(RELAY, body, now);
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
            Packet::Cookie(cookie) => (self.cookie, self.asked, self.answered) = (cookie, None, self.answered),
            Packet::Room { code } if self.other.is_none() && !self.playing => self.state = State::Waiting(code),
            Packet::Paired { secret, public, local } => {
                let known = self.past == Some(secret) || self.other.as_ref().is_some_and(|o| o.secret == secret);
                if !known && !self.playing {
                    self.other = Some(Other::new(secret, local, public, now));
                    (self.state, self.offer, self.ready, self.offered, self.answer) = (State::Reaching, None, None, None, None);
                }
            }
            // Once there is a way, what the server thinks does not matter.
            Packet::Refused(why) if !self.playing && self.state != State::Connected => self.fail(match (why, self.join) {
                (Refusal::NoRoom, Some(_)) => Why::BadCode,
                (Refusal::NoRoom, None) => Why::NoAnswer,
                (Refusal::Full, _) => Why::Full,
                (Refusal::Busy, _) => Why::Busy,
                (Refusal::Version, _) => Why::Version,
            }),
            _ => {}
        }
    }

    /// From the other one.
    fn hear(&mut self, way: usize, body: Body, now: Instant) {
        let start = self.start;
        let Some(other) = &mut self.other else {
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
            Body::Setup(what) if self.join.is_some() => {
                if !self.playing && self.offered.as_deref() != Some(what) {
                    (self.offered, self.answer) = (Some(what.to_vec()), None);
                }
                // He has not had the answer yet.
                if let Some(answer) = self.answer {
                    self.say(&Body::Ready(answer));
                }
            }
            Body::Ready(answer) if self.offer.is_some() => self.ready = Some(answer),
            Body::Game(bytes) => {
                if self.inbox.len() < MOST_WAITING {
                    self.inbox.push_back(bytes.to_vec());
                }
            }
            Body::Bye if self.playing => self.gone = true,
            Body::Bye => self.part(),
            _ => {}
        }
    }

    /// He has gone before the game: the host may wait for another.
    fn part(&mut self) {
        self.past = self.other.take().map(|o| o.secret);
        if self.join.is_some() {
            self.fail(Why::Gone);
        } else {
            (self.state, self.asked) = (State::Asking, None);
        }
    }

    fn ask(&mut self, now: Instant) {
        let Ok(server) = self.server else {
            return;
        };
        let missing = self.answered.is_none() || self.asked > self.answered;
        let every = if self.state == State::Asking || missing && self.other.is_none() { ASK } else { ALIVE };
        if self.asked.is_some_and(|t| now.duration_since(t) < every) {
            return;
        }
        self.asked = Some(now);
        let (token, cookie) = (self.token, self.cookie);
        let packet = match self.join {
            Some(code) if self.other.is_none() => Packet::Join { token, cookie, code, local: self.post.local(server) },
            None if self.state == State::Asking && self.other.is_none() => Packet::Host { token, cookie, local: self.post.local(server) },
            _ => Packet::Alive { token },
        };
        self.post.send(server, &packet.encode());
    }

    fn greet(&mut self, now: Instant) {
        let stamp = now.duration_since(self.start).as_millis() as u32 + 1;
        let Some(other) = &mut self.other else {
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
        for way in [NEAR, FAR, RELAY].into_iter().filter(|&w| w != NEAR || near) {
            self.send(way, &hello);
        }
        let due = self.offer_sent.is_none_or(|t| now.duration_since(t) >= GREET);
        if let Some(offer) = self.offer.clone().filter(|_| due && self.ready.is_none()) {
            self.offer_sent = Some(now);
            self.say(&Body::Setup(&offer));
        }
    }

    /// Where things stand, and what has taken too long.
    fn look(&mut self, now: Instant) {
        let since = |t: Option<Instant>| now.duration_since(t.unwrap_or(self.start));
        let Some(other) = &self.other else {
            let most = if self.state == State::Asking { NO_SERVER } else { SERVER_LOST };
            if since(self.answered) > most {
                self.fail(Why::NoAnswer);
            }
            return;
        };
        if self.playing {
            return;
        }
        if now.duration_since(other.last()) > LOST {
            return self.part();
        }
        let ready = other.ping().is_some() && (other.way(now) != RELAY || now.duration_since(other.since) > LOOK);
        if self.state == State::Reaching && ready {
            self.state = State::Connected;
        }
    }

    fn send(&mut self, way: usize, body: &Body) {
        let (Some(other), Ok(server)) = (&self.other, &self.server) else {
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
            _ => self.post.send(*server, &Packet::Relay { token: self.token, inside: &packet }.encode()),
        }
    }

    /// On the best way there is.
    fn say(&mut self, body: &Body) {
        let way = self.other.as_ref().map(|o| o.way(self.now()));
        if let Some(way) = way {
            self.send(way, body);
        }
    }

    /// The time of the last look round; what is said in between goes by it.
    fn now(&self) -> Instant {
        self.asked.into_iter().chain(self.other.as_ref().and_then(|o| o.greeted)).max().unwrap_or(self.start)
    }

    /// Tells everybody, a few times since it may be lost.
    pub fn leave(&mut self) {
        for _ in 0..3 {
            for way in [NEAR, FAR, RELAY] {
                self.send(way, &Body::Bye);
            }
        }
        if let Ok(server) = self.server {
            self.post.send(server, &Packet::Leave { token: self.token }.encode());
        }
    }
}

/// What GGRS sends and receives through.
pub struct Mouth<P>(pub Rc<RefCell<Line<P>>>);

impl<P: Post> NonBlockingSocket<super::session::Seat> for Mouth<P> {
    fn send_to(&mut self, msg: &Message, _: &super::session::Seat) {
        if let Ok(bytes) = postcard::to_stdvec(msg) {
            self.0.borrow_mut().say(&Body::Game(&bytes));
        }
    }

    fn receive_all_messages(&mut self) -> Vec<(super::session::Seat, Message)> {
        let mut line = self.0.borrow_mut();
        let seat = u8::from(line.join.is_none());
        line.inbox.drain(..).filter_map(|b| Some((seat, super::check::message(&b)?))).collect()
    }
}

#[cfg(test)]
#[path = "tests_link.rs"]
mod tests;
