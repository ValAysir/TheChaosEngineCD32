//! Brings the players of a game together by a code, and passes their packets on where they
//! cannot reach each other. No sockets in here: packets and the time go in, packets come out.

use ce_net::{Code, Cookie, Packet, Refusal, Secret, Token, Wrong, CODE, LETTERS, LONGEST, PLACES, ROUND};
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::BuildHasher;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

/// Somebody who has said nothing for so long is gone.
const SILENCE: Duration = Duration::from_secs(30);
/// Games at once: in all, and from one address.
const ROOMS: usize = 2000;
const ROOMS_EACH: usize = 8;
/// New games and wrong codes from one address, in so long a time.
const TRIES: u32 = 30;
const TRIES_IN: Duration = Duration::from_secs(60);
/// Addresses to remember that for. Forged ones do not get so far.
const REMEMBERED: usize = 100_000;
/// A cookie is good for one to two of these.
const COOKIE: Duration = Duration::from_secs(60);
/// Passed on for each player: packets and bytes a second. A game needs about a fifth of it.
const PACKETS: u32 = 800;
const BYTES: usize = 200_000;

struct Place {
    token: Token,
    public: SocketAddrV4,
    local: SocketAddrV4,
    heard: Instant,
    /// Passed on in this second.
    second: Instant,
    packets: u32,
    bytes: usize,
}

struct Room {
    /// Who opened it, and for how many.
    owner: Ipv4Addr,
    most: usize,
    /// The host's is the first. Later ones may be free while somebody sits further on.
    places: [Option<Place>; PLACES],
    /// What the two in these places know each other by: 0 and 1, 0 and 2, 1 and 2.
    secrets: [Secret; PLACES],
    /// The game goes on: nobody else comes in, and it lasts as long as anybody is there.
    closed: bool,
}

pub struct Rooms {
    /// For cookies: a keyed hash (SipHash) with a key from the system, new with every start.
    key: RandomState,
    start: Instant,
    rooms: HashMap<Code, Room>,
    /// Where everybody is.
    tokens: HashMap<Token, Code>,
    tries: HashMap<Ipv4Addr, (Instant, u32)>,
}

/// From the system: codes and secrets must not be guessed.
fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

fn new_code() -> Code {
    // 240 is the most that 24 letters share out evenly.
    let mut code = [0; CODE];
    for letter in &mut code {
        let n = std::iter::repeat_with(random::<1>).map(|b| b[0]).find(|&n| n < 240).unwrap_or(0);
        *letter = LETTERS[usize::from(n) % LETTERS.len()];
    }
    code
}

impl Place {
    fn new(token: Token, public: SocketAddrV4, local: SocketAddrV4, now: Instant) -> Place {
        Place { token, public, local, heard: now, second: now, packets: 0, bytes: 0 }
    }

    /// Whether so many bytes more may pass.
    fn may(&mut self, bytes: usize, now: Instant) -> bool {
        if now.duration_since(self.second) >= Duration::from_secs(1) {
            (self.second, self.packets, self.bytes) = (now, 0, 0);
        }
        self.packets += 1;
        self.bytes += bytes;
        self.packets <= PACKETS && self.bytes <= BYTES
    }
}

impl Room {
    fn seat(&self, token: &Token) -> Option<usize> {
        self.places.iter().position(|p| p.as_ref().is_some_and(|p| p.token == *token))
    }

    /// For somebody new.
    fn free(&self) -> Option<usize> {
        (1..self.most).find(|&n| self.places[n].is_none() && !self.closed)
    }

    /// Whoever was here before does not know the new ones.
    fn renew(&mut self, seat: usize) {
        (0..PLACES).filter(|&n| n != seat).for_each(|n| self.secrets[pair(n, seat)] = random());
    }

    /// Tells the one in this place how things stand: the host his code, and everybody of the others.
    fn tell(&self, code: Code, seat: usize, send: &mut dyn FnMut(SocketAddrV4, &[u8])) {
        let Some(me) = &self.places[seat] else {
            return;
        };
        if seat == 0 {
            send(me.public, &Packet::Room { code }.encode());
        }
        for (n, other) in self.places.iter().enumerate().filter(|&(n, _)| n != seat) {
            if let Some(o) = other {
                let secret = self.secrets[pair(n, seat)];
                send(me.public, &Packet::Paired { seat: seat as u8, other: n as u8, secret, public: o.public, local: o.local }.encode());
            }
        }
    }
}

/// Two different places, in either order.
fn pair(a: usize, b: usize) -> usize {
    a + b - 1
}

impl Rooms {
    pub fn new(now: Instant) -> Rooms {
        Rooms { key: RandomState::new(), start: now, rooms: HashMap::new(), tokens: HashMap::new(), tries: HashMap::new() }
    }

    /// What somebody at this address was given so many whole periods ago.
    fn cookie(&self, from: SocketAddrV4, now: Instant, ago: u64) -> Cookie {
        let period = now.duration_since(self.start).as_secs() / COOKIE.as_secs();
        self.key.hash_one((from.ip().octets(), from.port(), period.wrapping_sub(ago))).to_le_bytes()
    }

    /// Nothing is kept for an address before it has shown that it gets our answers.
    fn is_there(&self, from: SocketAddrV4, cookie: &Cookie, now: Instant) -> bool {
        (0..2).any(|ago| self.cookie(from, now, ago) == *cookie)
    }

    pub fn count(&self) -> usize {
        self.rooms.len()
    }

    /// Whether this address may try something once more.
    fn may_try(&mut self, from: Ipv4Addr, now: Instant) -> bool {
        if self.tries.len() >= REMEMBERED && !self.tries.contains_key(&from) {
            return false;
        }
        let (since, count) = self.tries.entry(from).or_insert((now, 0));
        if now.duration_since(*since) >= TRIES_IN {
            (*since, *count) = (now, 0);
        }
        *count += 1;
        *count <= TRIES
    }

    pub fn receive(&mut self, from: SocketAddrV4, bytes: &[u8], now: Instant, send: &mut dyn FnMut(SocketAddrV4, &[u8])) {
        let packet = match Packet::decode(bytes) {
            Ok(packet) => packet,
            Err(Wrong::Version) if bytes.len() >= ce_net::QUESTION => {
                return send(from, &Packet::Refused(Refusal::Version).encode());
            }
            Err(_) => return,
        };
        match packet {
            Packet::Host { token, cookie, local, places } => {
                if !self.tokens.contains_key(&token) {
                    if !self.is_there(from, &cookie, now) {
                        return send(from, &Packet::Cookie(self.cookie(from, now, 0)).encode());
                    }
                    let same = self.rooms.values().filter(|r| r.owner == *from.ip()).count();
                    if self.rooms.len() >= ROOMS || same >= ROOMS_EACH || !self.may_try(*from.ip(), now) {
                        return send(from, &Packet::Refused(Refusal::Busy).encode());
                    }
                    let Some(code) = (0..20).map(|_| new_code()).find(|c| !self.rooms.contains_key(c)) else {
                        return send(from, &Packet::Refused(Refusal::Busy).encode());
                    };
                    self.tokens.insert(token, code);
                    let host = Some(Place::new(token, from, local, now));
                    let room = Room { owner: *from.ip(), most: usize::from(places), places: [host, None, None], secrets: [random(), random(), random()], closed: false };
                    self.rooms.insert(code, room);
                }
                self.state(&token, from, now, send);
            }
            Packet::Join { token, cookie, code, local } => {
                if !self.tokens.contains_key(&token) {
                    if !self.is_there(from, &cookie, now) {
                        return send(from, &Packet::Cookie(self.cookie(from, now, 0)).encode());
                    }
                    // Codes cannot be found by trying them all: a right one does not count either.
                    if !self.may_try(*from.ip(), now) {
                        return send(from, &Packet::Refused(Refusal::Busy).encode());
                    }
                    let Some(room) = self.rooms.get_mut(&code) else {
                        return send(from, &Packet::Refused(Refusal::NoRoom).encode());
                    };
                    let Some(seat) = room.free() else {
                        return send(from, &Packet::Refused(Refusal::Full).encode());
                    };
                    room.renew(seat);
                    room.places[seat] = Some(Place::new(token, from, local, now));
                    self.tokens.insert(token, code);
                    (0..PLACES).filter(|&n| n != seat).for_each(|n| room.tell(code, n, send));
                }
                self.state(&token, from, now, send);
            }
            Packet::Alive { token } | Packet::Close { token } => {
                let closes = matches!(packet, Packet::Close { .. });
                let room = self.tokens.get(&token).and_then(|code| self.rooms.get_mut(code));
                if let Some(room) = room.filter(|r| closes && r.seat(&token) == Some(0)) {
                    room.closed = true;
                }
                if self.tokens.contains_key(&token) {
                    self.state(&token, from, now, send);
                } else {
                    send(from, &Packet::Refused(Refusal::NoRoom).encode());
                }
            }
            Packet::Leave { token } => self.remove(&token),
            Packet::Relay { token, to, inside } => {
                let Some(room) = self.tokens.get(&token).and_then(|code| self.rooms.get_mut(code)) else {
                    return;
                };
                let Some(seat) = room.seat(&token).filter(|&s| s != usize::from(to)) else {
                    return;
                };
                let Some(other) = room.places[usize::from(to)].as_ref().map(|p| p.public) else {
                    return;
                };
                let Some(me) = room.places[seat].as_mut() else {
                    return;
                };
                if inside.len() <= LONGEST && me.may(inside.len() + ROUND, now) {
                    (me.public, me.heard) = (from, now);
                    send(other, &Packet::Relayed { inside }.encode());
                }
            }
            // The rest is not for a server.
            _ => {}
        }
    }

    /// Tells someone how things stand. His address may have changed on the way.
    fn state(&mut self, token: &Token, from: SocketAddrV4, now: Instant, send: &mut dyn FnMut(SocketAddrV4, &[u8])) {
        let Some(&code) = self.tokens.get(token) else {
            return;
        };
        let Some(room) = self.rooms.get_mut(&code) else {
            return;
        };
        let Some(seat) = room.seat(token) else {
            return;
        };
        if let Some(me) = &mut room.places[seat] {
            (me.public, me.heard) = (from, now);
        }
        if seat > 0 && room.places.iter().flatten().count() == 1 {
            // Nobody else is left; it is still his place.
            return;
        }
        room.tell(code, seat, send);
    }

    /// Before the game a room is closed without its host, and a guest's place is free again.
    fn remove(&mut self, token: &Token) {
        let Some(code) = self.tokens.remove(token) else {
            return;
        };
        let Some(room) = self.rooms.get_mut(&code) else {
            return;
        };
        let seat = room.seat(token);
        if let Some(seat) = seat {
            room.places[seat] = None;
        }
        if seat == Some(0) && !room.closed || room.places.iter().all(Option::is_none) {
            for left in self.rooms.remove(&code).into_iter().flat_map(|r| r.places).flatten() {
                self.tokens.remove(&left.token);
            }
        }
    }

    /// To be called now and then.
    pub fn tidy(&mut self, now: Instant) {
        let silent = |p: &Place| now.duration_since(p.heard) > SILENCE;
        let gone: Vec<Token> =
            self.rooms.values().flat_map(|r| r.places.iter().flatten()).filter(|p| silent(p)).map(|p| p.token).collect();
        gone.iter().for_each(|t| self.remove(t));
        self.tries.retain(|_, (since, _)| now.duration_since(*since) < TRIES_IN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ip: u8, port: u16) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::new(80, 1, 1, ip), port)
    }

    const HOME: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(192, 168, 0, 2), 5000);

    const NONE: Cookie = [0; 8];

    struct Server {
        rooms: Rooms,
        now: Instant,
    }

    impl Server {
        fn new() -> Server {
            let now = Instant::now();
            Server { rooms: Rooms::new(now), now }
        }

        /// Asks again with the cookie if that is wanted, as the game does.
        fn say(&mut self, from: SocketAddrV4, packet: Packet) -> Vec<(SocketAddrV4, Vec<u8>)> {
            let out = self.once(from, &packet);
            let [(to, bytes)] = &out[..] else {
                return out;
            };
            let Ok(Packet::Cookie(new)) = Packet::decode(bytes) else {
                return out;
            };
            assert_eq!(*to, from);
            let mut packet = packet;
            if let Packet::Host { cookie, .. } | Packet::Join { cookie, .. } = &mut packet {
                *cookie = new;
            }
            self.once(from, &packet)
        }

        fn once(&mut self, from: SocketAddrV4, packet: &Packet) -> Vec<(SocketAddrV4, Vec<u8>)> {
            let mut out = Vec::new();
            self.rooms.receive(from, &packet.encode(), self.now, &mut |to, bytes| out.push((to, bytes.to_vec())));
            out
        }

        fn host(&mut self, from: SocketAddrV4, token: Token) -> Code {
            let out = self.say(from, Packet::Host { token, cookie: NONE, local: HOME, places: 2 });
            assert_eq!((out.len(), out[0].0), (1, from));
            let Ok(Packet::Room { code }) = Packet::decode(&out[0].1) else { panic!("{out:?}") };
            code
        }

        fn refused(&mut self, from: SocketAddrV4, packet: Packet) -> Refusal {
            let out = self.say(from, packet);
            let Ok(Packet::Refused(why)) = Packet::decode(&out[0].1) else { panic!("{out:?}") };
            why
        }
    }

    const A: Token = [1; 8];
    const B: Token = [2; 8];
    const C: Token = [3; 8];

    #[test]
    fn two_find_each_other() {
        let mut s = Server::new();
        let code = s.host(at(1, 1000), A);
        assert_eq!(s.host(at(1, 1000), A), code, "asked twice, it is the same game");
        assert_eq!(s.say(at(1, 1000), Packet::Alive { token: A }).len(), 1);
        let join = Packet::Join { token: B, cookie: NONE, code, local: HOME };
        let out = s.say(at(2, 2000), join.clone());
        assert_eq!(out.iter().map(|o| o.0).collect::<Vec<_>>(), [at(1, 1000), at(1, 1000), at(2, 2000)]);
        let told: Vec<_> = out.iter().map(|o| Packet::decode(&o.1).unwrap()).collect();
        let [Packet::Room { .. }, Packet::Paired { seat: 0, other: 1, secret: one, public: guest, .. }, Packet::Paired { seat: 1, other: 0, secret: two, public: host, local }] = told[..] else { panic!("{told:?}") };
        assert_eq!((one, guest, host, local), (two, at(2, 2000), at(1, 1000), HOME));
        // Lost on the way, it is told again to whoever asks.
        assert_eq!(s.say(at(2, 2000), join.clone())[0], out[2]);
        assert_eq!(s.say(at(1, 1000), Packet::Alive { token: A }), out[..2]);
        assert_eq!(s.refused(at(3, 1), Packet::Join { token: C, cookie: NONE, code, local: HOME }), Refusal::Full);
        // The guest goes, and another may come, with another secret.
        s.say(at(2, 2000), Packet::Leave { token: B });
        let out = s.say(at(3, 1), Packet::Join { token: C, cookie: NONE, code, local: HOME });
        let Ok(Packet::Paired { secret, .. }) = Packet::decode(&out[1].1) else { panic!() };
        assert_ne!(secret, one);
        // The host goes, and that is the end of it.
        s.say(at(1, 1000), Packet::Leave { token: A });
        assert_eq!((s.rooms.count(), s.rooms.tokens.len()), (0, 0));
        assert_eq!(s.refused(at(3, 1), Packet::Alive { token: C }), Refusal::NoRoom);
        assert_eq!(s.refused(at(2, 2000), join), Refusal::NoRoom);
    }

    #[test]
    fn passes_on_between_the_two_only() {
        let mut s = Server::new();
        let code = s.host(at(1, 1000), A);
        assert_eq!(s.say(at(1, 1000), Packet::Relay { token: A, to: 1, inside: b"hello" }), []);
        s.say(at(2, 2000), Packet::Join { token: B, cookie: NONE, code, local: HOME });
        let relayed = Packet::Relayed { inside: b"hello" }.encode();
        assert_eq!(s.say(at(1, 1000), Packet::Relay { token: A, to: 1, inside: b"hello" }), [(at(2, 2000), relayed.clone())]);
        assert_eq!(s.say(at(3, 1), Packet::Relay { token: C, to: 0, inside: b"hello" }), []);
        // From another address, but it is him: answers go there now.
        s.say(at(1, 1001), Packet::Relay { token: A, to: 1, inside: b"hello" });
        assert_eq!(s.say(at(2, 2000), Packet::Relay { token: B, to: 0, inside: b"hello" }), [(at(1, 1001), relayed)]);
        // Not without end.
        let passed = (0..2000).filter(|_| !s.say(at(1, 1000), Packet::Relay { token: A, to: 1, inside: b"x" }).is_empty()).count();
        assert!(passed < 800);
        s.now += Duration::from_secs(1);
        let big = [0; 1200];
        let passed = (0..300).filter(|_| !s.say(at(1, 1000), Packet::Relay { token: A, to: 1, inside: &big }).is_empty()).count();
        assert!((100..200).contains(&passed), "{passed}");
        s.now += Duration::from_secs(1);
        assert_eq!(s.say(at(1, 1000), Packet::Relay { token: A, to: 1, inside: b"x" }).len(), 1);
    }

    fn join(s: &mut Server, from: SocketAddrV4, token: Token, code: Code) -> Vec<(SocketAddrV4, Packet<'static>)> {
        let out = s.say(from, Packet::Join { token, cookie: NONE, code, local: HOME });
        out.into_iter().map(|(to, b)| (to, Packet::decode(b.leak()).unwrap())).collect()
    }

    #[test]
    fn three_find_each_other() {
        let mut s = Server::new();
        let out = s.say(at(1, 1), Packet::Host { token: A, cookie: NONE, local: HOME, places: 3 });
        let Ok(Packet::Room { code }) = Packet::decode(&out[0].1) else { panic!() };
        join(&mut s, at(2, 2), B, code);
        let out = join(&mut s, at(3, 3), C, code);
        // Everybody hears of each other one; each two have a secret of their own.
        let mut pairs: Vec<_> = out
            .iter()
            .filter_map(|(to, p)| match p {
                Packet::Paired { seat, other, secret, public, .. } => {
                    assert_eq!((*to, *public), (at(seat + 1, u16::from(*seat) + 1), at(other + 1, u16::from(*other) + 1)));
                    Some(((*seat).min(*other), (*seat).max(*other), *secret))
                }
                _ => None,
            })
            .collect();
        assert_eq!(pairs.len(), 6);
        pairs.sort_unstable();
        pairs.dedup();
        assert_eq!(pairs.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), [(0, 1), (0, 2), (1, 2)]);
        assert_eq!(s.refused(at(4, 4), Packet::Join { token: [4; 8], cookie: NONE, code, local: HOME }), Refusal::Full);
        // What is passed on goes to one of them.
        let relayed = Packet::Relayed { inside: b"x" }.encode();
        for (from, token, to) in [(1, A, 1), (1, A, 2), (2, B, 2), (3, C, 0)] {
            let out = s.say(at(from, from.into()), Packet::Relay { token, to, inside: b"x" });
            assert_eq!(out, [(at(to + 1, u16::from(to) + 1), relayed.clone())]);
        }
        assert_eq!(s.say(at(2, 2), Packet::Relay { token: B, to: 1, inside: b"x" }), [], "to himself");
        // The second goes, and somebody else gets that place; the third one keeps his.
        s.say(at(2, 2), Packet::Leave { token: B });
        let out = join(&mut s, at(5, 5), [5; 8], code);
        assert!(out.iter().any(|(to, p)| *to == at(5, 5) && matches!(p, Packet::Paired { seat: 1, other: 2, .. })));
        // Without the host there is no game before it has begun.
        s.say(at(1, 1), Packet::Leave { token: A });
        assert_eq!((s.rooms.count(), s.rooms.tokens.len()), (0, 0));
    }

    #[test]
    fn a_game_goes_on_without_its_host() {
        let mut s = Server::new();
        let out = s.say(at(1, 1), Packet::Host { token: A, cookie: NONE, local: HOME, places: 3 });
        let Ok(Packet::Room { code }) = Packet::decode(&out[0].1) else { panic!() };
        join(&mut s, at(2, 2), B, code);
        // Only the host can close it.
        s.say(at(2, 2), Packet::Close { token: B });
        join(&mut s, at(3, 3), C, code);
        s.say(at(1, 1), Packet::Close { token: A });
        s.say(at(1, 1), Packet::Leave { token: A });
        assert_eq!(s.say(at(2, 2), Packet::Relay { token: B, to: 2, inside: b"x" }).len(), 1);
        assert_eq!(s.refused(at(4, 4), Packet::Join { token: [4; 8], cookie: NONE, code, local: HOME }), Refusal::Full);
        s.say(at(2, 2), Packet::Leave { token: B });
        assert_eq!(s.say(at(3, 3), Packet::Alive { token: C }), []);
        assert_eq!(s.rooms.count(), 1);
        s.say(at(3, 3), Packet::Leave { token: C });
        assert_eq!((s.rooms.count(), s.rooms.tokens.len()), (0, 0));
    }

    #[test]
    fn whoever_falls_silent_is_gone() {
        let mut s = Server::new();
        let code = s.host(at(1, 1000), A);
        s.say(at(2, 2000), Packet::Join { token: B, cookie: NONE, code, local: HOME });
        for _ in 0..10 {
            s.now += Duration::from_secs(5);
            s.say(at(1, 1000), Packet::Alive { token: A });
            s.rooms.tidy(s.now);
        }
        assert!(s.rooms.rooms[&code].places[1].is_none());
        s.now += SILENCE * 2;
        s.rooms.tidy(s.now);
        assert_eq!((s.rooms.count(), s.rooms.tokens.len(), s.rooms.tries.len()), (0, 0, 0));
    }

    #[test]
    fn nobody_gets_more_than_his_share() {
        let mut s = Server::new();
        for n in 0..ROOMS_EACH as u8 {
            s.host(at(1, 1000 + u16::from(n)), [n; 8]);
        }
        assert_eq!(s.refused(at(1, 1), Packet::Host { token: [99; 8], cookie: NONE, local: HOME, places: 2 }), Refusal::Busy);
        s.host(at(2, 1), [99; 8]);
        // Trying one code after the other.
        let answers: Vec<_> = (0..60).map(|n| s.refused(at(3, 1), Packet::Join { token: [100 + n; 8], cookie: NONE, code: *b"AAAAA", local: HOME })).collect();
        assert_eq!(answers.iter().filter(|a| **a == Refusal::NoRoom).count(), TRIES as usize);
        assert_eq!(answers[59], Refusal::Busy);
        // Not even with the right one in the end.
        let code = *s.rooms.rooms.keys().next().unwrap();
        assert_eq!(s.refused(at(3, 1), Packet::Join { token: [250; 8], cookie: NONE, code, local: HOME }), Refusal::Busy);
        s.now += TRIES_IN;
        assert_eq!(s.refused(at(3, 1), Packet::Join { token: [200; 8], cookie: NONE, code: *b"AAAAA", local: HOME }), Refusal::NoRoom);
        // Full altogether.
        let mut s = Server::new();
        for n in 0..ROOMS as u32 {
            let from = SocketAddrV4::new(Ipv4Addr::from(n), 1);
            s.say(from, Packet::Host { token: u64::from(n).to_be_bytes(), cookie: NONE, local: HOME, places: 2 });
        }
        assert_eq!(s.rooms.count(), ROOMS);
        assert_eq!(s.refused(at(9, 9), Packet::Host { token: [99; 8], cookie: NONE, local: HOME, places: 2 }), Refusal::Busy);
    }

    #[test]
    fn rubbish_gets_no_answer_worth_having() {
        let mut s = Server::new();
        let code = s.host(at(1, 1000), A);
        let samples = [
            Packet::Host { token: B, cookie: NONE, local: HOME, places: 3 }.encode(),
            Packet::Join { token: B, cookie: NONE, code, local: HOME }.encode(),
            Packet::Alive { token: A }.encode(),
            Packet::Relay { token: A, to: 1, inside: &[7; 60] }.encode(),
        ];
        let mut seed = 1u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % n
        };
        for _ in 0..100_000 {
            let mut bytes = samples[roll(4)].clone();
            for _ in 0..roll(4) {
                let at = roll(bytes.len());
                bytes[at] = roll(256) as u8;
            }
            bytes.truncate(roll(bytes.len() + 1).max(1));
            let mut most = 0;
            let from = at(roll(200) as u8, 1);
            s.rooms.receive(from, &bytes, s.now, &mut |to, out| {
                if to == from {
                    most += out.len();
                }
            });
            assert!(most <= bytes.len(), "{most} for {}", bytes.len());
        }
        assert!(s.rooms.count() <= ROOMS);
        // Someone with an older or newer game is told so.
        let mut old = samples[2].clone();
        old[2] += 1;
        let mut out = Vec::new();
        s.rooms.receive(at(5, 5), &old, s.now, &mut |_, b| out.extend(b));
        assert_eq!(Packet::decode(&out), Ok(Packet::Refused(Refusal::Version)));
    }

    #[test]
    fn a_forged_address_leaves_nothing_behind() {
        let mut s = Server::new();
        for n in 0..60_000u32 {
            let from = SocketAddrV4::new(Ipv4Addr::from(n), 1);
            let out = s.once(from, &Packet::Host { token: u64::from(n).to_be_bytes(), cookie: [n as u8; 8], local: HOME, places: 3 });
            assert!(matches!(Packet::decode(&out[0].1), Ok(Packet::Cookie(_))));
        }
        assert_eq!((s.rooms.count(), s.rooms.tries.len()), (0, 0));
        // One is good for its own address only, and not for ever.
        let theirs = s.rooms.cookie(at(1, 1), s.now, 0);
        let host = Packet::Host { token: A, cookie: theirs, local: HOME, places: 2 };
        assert!(matches!(Packet::decode(&s.once(at(2, 1), &host)[0].1), Ok(Packet::Cookie(_))));
        s.now += COOKIE * 3;
        assert!(matches!(Packet::decode(&s.once(at(1, 1), &host)[0].1), Ok(Packet::Cookie(_))));
        s.host(at(1, 1), A);
    }

    #[test]
    fn codes_are_spread_out() {
        let codes: std::collections::HashSet<Code> = (0..1000).map(|_| new_code()).collect();
        assert!(codes.len() > 995);
        assert!(codes.iter().all(|c| ce_net::code(std::str::from_utf8(c).unwrap()) == Some(*c)));
    }
}
