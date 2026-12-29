//! What the game and its matchmaking server say to each other, and players among themselves:
//! see `docs/online.md`. Every packet can come from anybody and hold anything.

use std::net::{Ipv4Addr, SocketAddrV4};

const MAGIC: [u8; 2] = *b"CE";
/// To be raised with every change to the packets.
pub const VERSION: u8 = 2;
/// Players in one game.
pub const PLACES: usize = 3;
/// Longer ones are not sent, since some lines would not carry them.
pub const LONGEST: usize = 1200;
/// What a relayed packet has round it, at most.
pub const ROUND: usize = 32;
/// Questions to the server are this long, which is longer than any of its answers: so nobody can
/// use it to throw more at someone else than he throws himself.
pub const QUESTION: usize = 64;
/// Without those that are easily mistaken for others.
pub const LETTERS: &[u8; 24] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
pub const CODE: usize = 5;

/// Who somebody is to the server; only he and the server know it.
pub type Token = [u8; 8];
/// Shared by the two of a game: what comes without it is not from the other one.
pub type Secret = [u8; 8];
pub type Code = [u8; CODE];
/// Proof that somebody gets what is sent to the address that he claims to have.
pub type Cookie = [u8; 8];

/// Letters as typed; `None` if that cannot be a code.
pub fn code(text: &str) -> Option<Code> {
    let letters: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).map(|b| b.to_ascii_uppercase()).collect();
    letters.try_into().ok().filter(is_code)
}

fn is_code(code: &Code) -> bool {
    code.iter().all(|c| LETTERS.contains(c))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// There is no game with this code.
    NoRoom,
    /// Somebody else has joined it.
    Full,
    /// Too much from one place, or at once.
    Busy,
    /// The server speaks another version.
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet<'a> {
    /// To the server: a new game, under one's own address in one's own network.
    /// Without the right cookie the answer is one, to be asked with again.
    Host { token: Token, cookie: Cookie, local: SocketAddrV4, places: u8 },
    Join { token: Token, cookie: Cookie, code: Code, local: SocketAddrV4 },
    /// Still there. The answer is the state of things: `Room` or `Paired`.
    Alive { token: Token },
    /// The same from the host once the game goes on: nobody else may come in.
    Close { token: Token },
    Leave { token: Token },
    /// To be passed on to the other one.
    Relay { token: Token, to: u8, inside: &'a [u8] },
    /// From the server.
    Cookie(Cookie),
    Room { code: Code },
    Paired { seat: u8, other: u8, secret: Secret, public: SocketAddrV4, local: SocketAddrV4 },
    Refused(Refusal),
    Relayed { inside: &'a [u8] },
    /// From one player to the other.
    Peer { secret: Secret, body: Body<'a> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body<'a> {
    /// Is there a way? `seen`: on which ways something came from the other one just now, a bit
    /// each. `stamp` comes back as `echo`, after having been kept for `held` milliseconds.
    Hello { seen: u8, stamp: u32, echo: u32, held: u16 },
    /// From the host: what is to be played.
    Setup(&'a [u8]),
    /// Whether the guest can do what was last set up, which began with this number: 0, or why not.
    /// And his longest way to anybody, there and back in milliseconds.
    Ready { serial: u8, answer: u8, ping: u16 },
    /// `epoch` counts how many times somebody has gone.
    Game { epoch: u8, bytes: &'a [u8] },
    Bye,
    /// Somebody has gone, and the others settle how they go on.
    Words(&'a [u8]),
}

/// Why something is no packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    Rubbish,
    /// One of ours, but older or newer.
    Version,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Wrong> {
        let (now, later) = self.0.split_first_chunk().ok_or(Wrong::Rubbish)?;
        self.0 = later;
        Ok(*now)
    }

    fn byte(&mut self) -> Result<u8, Wrong> {
        self.take::<1>().map(|b| b[0])
    }

    fn places(&mut self, least: u8) -> Result<u8, Wrong> {
        self.byte().and_then(|n| if (least..=PLACES as u8).contains(&n) { Ok(n) } else { Err(Wrong::Rubbish) })
    }

    /// A player, counted from 0.
    fn seat(&mut self) -> Result<u8, Wrong> {
        self.byte().and_then(|n| if usize::from(n) < PLACES { Ok(n) } else { Err(Wrong::Rubbish) })
    }

    fn address(&mut self) -> Result<SocketAddrV4, Wrong> {
        Ok(SocketAddrV4::new(Ipv4Addr::from(self.take::<4>()?), u16::from_be_bytes(self.take()?)))
    }

    fn code(&mut self) -> Result<Code, Wrong> {
        self.take().and_then(|c| if is_code(&c) { Ok(c) } else { Err(Wrong::Rubbish) })
    }
}

fn address(a: &SocketAddrV4) -> Vec<u8> {
    [&a.ip().octets()[..], &a.port().to_be_bytes()].concat()
}

impl<'a> Packet<'a> {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![MAGIC[0], MAGIC[1], VERSION, self.kind()];
        match self {
            Packet::Host { token, cookie, local, places } => out.extend([&token[..], cookie, &address(local), &[*places]].concat()),
            Packet::Join { token, cookie, code, local } => out.extend([&token[..], cookie, code, &address(local)].concat()),
            Packet::Cookie(cookie) => out.extend(cookie),
            Packet::Alive { token } | Packet::Close { token } | Packet::Leave { token } => out.extend(token),
            Packet::Relay { token, to, inside } => out.extend([&token[..], &[*to], inside].concat()),
            Packet::Room { code } => out.extend(code),
            Packet::Paired { seat, other, secret, public, local } => out.extend([&[*seat, *other], &secret[..], &address(public), &address(local)].concat()),
            Packet::Refused(why) => out.push(*why as u8),
            Packet::Relayed { inside } => out.extend(*inside),
            Packet::Peer { secret, body } => {
                out.extend(secret);
                match body {
                    Body::Hello { seen, stamp, echo, held } => {
                        out.extend([1, *seen]);
                        out.extend(stamp.to_be_bytes());
                        out.extend(echo.to_be_bytes());
                        out.extend(held.to_be_bytes());
                    }
                    Body::Setup(bytes) => out.extend([&[2], *bytes].concat()),
                    Body::Ready { serial, answer, ping } => {
                        out.extend([3, *serial, *answer]);
                        out.extend(ping.to_be_bytes());
                    }
                    Body::Game { epoch, bytes } => out.extend([&[4, *epoch], *bytes].concat()),
                    Body::Bye => out.push(5),
                    Body::Words(bytes) => out.extend([&[6], *bytes].concat()),
                }
            }
        }
        if matches!(self, Packet::Host { .. } | Packet::Join { .. } | Packet::Alive { .. } | Packet::Close { .. }) {
            out.resize(QUESTION, 0);
        }
        out
    }

    fn kind(&self) -> u8 {
        match self {
            Packet::Host { .. } => 1,
            Packet::Join { .. } => 2,
            Packet::Alive { .. } => 3,
            Packet::Leave { .. } => 4,
            Packet::Relay { .. } => 5,
            Packet::Room { .. } => 6,
            Packet::Paired { .. } => 7,
            Packet::Refused(_) => 8,
            Packet::Relayed { .. } => 9,
            Packet::Peer { .. } => 10,
            Packet::Cookie(_) => 11,
            Packet::Close { .. } => 12,
        }
    }

    pub fn decode(bytes: &'a [u8]) -> Result<Packet<'a>, Wrong> {
        let mut r = Reader(bytes);
        if bytes.len() > LONGEST + ROUND || r.take::<2>()? != MAGIC {
            return Err(Wrong::Rubbish);
        }
        if r.byte()? != VERSION {
            return Err(Wrong::Version);
        }
        let kind = r.byte()?;
        if ((1..=3).contains(&kind) || kind == 12) && bytes.len() < QUESTION {
            return Err(Wrong::Rubbish);
        }
        Ok(match kind {
            1 => Packet::Host { token: r.take()?, cookie: r.take()?, local: r.address()?, places: r.places(2)? },
            2 => Packet::Join { token: r.take()?, cookie: r.take()?, code: r.code()?, local: r.address()? },
            3 => Packet::Alive { token: r.take()? },
            4 => Packet::Leave { token: r.take()? },
            5 => Packet::Relay { token: r.take()?, to: r.seat()?, inside: r.0 },
            6 => Packet::Room { code: r.code()? },
            7 => Packet::Paired { seat: r.seat()?, other: r.seat()?, secret: r.take()?, public: r.address()?, local: r.address()? },
            8 => Packet::Refused(match r.byte()? {
                0 => Refusal::NoRoom,
                1 => Refusal::Full,
                2 => Refusal::Busy,
                3 => Refusal::Version,
                _ => return Err(Wrong::Rubbish),
            }),
            9 => Packet::Relayed { inside: r.0 },
            10 => {
                let secret = r.take()?;
                let body = match r.byte()? {
                    1 => Body::Hello {
                        seen: r.byte()?,
                        stamp: u32::from_be_bytes(r.take()?),
                        echo: u32::from_be_bytes(r.take()?),
                        held: u16::from_be_bytes(r.take()?),
                    },
                    2 => Body::Setup(r.0),
                    3 => Body::Ready { serial: r.byte()?, answer: r.byte()?, ping: u16::from_be_bytes(r.take()?) },
                    4 => Body::Game { epoch: r.byte()?, bytes: r.0 },
                    5 => Body::Bye,
                    6 => Body::Words(r.0),
                    _ => return Err(Wrong::Rubbish),
                };
                Packet::Peer { secret, body }
            }
            11 => Packet::Cookie(r.take()?),
            12 => Packet::Close { token: r.take()? },
            _ => return Err(Wrong::Rubbish),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Packet<'static>> {
        let (token, code) = ([1, 2, 3, 4, 5, 6, 7, 8], *b"ABXYZ");
        let at = |n: u8| SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, n), 7000 + u16::from(n));
        let peer = |body| Packet::Peer { secret: token, body };
        vec![
            Packet::Host { token, cookie: [9; 8], local: at(1), places: 3 },
            Packet::Close { token },
            Packet::Join { token, cookie: [9; 8], code, local: at(2) },
            Packet::Cookie([9; 8]),
            Packet::Alive { token },
            Packet::Leave { token },
            Packet::Relay { token, to: 2, inside: b"something" },
            Packet::Room { code },
            Packet::Paired { seat: 1, other: 2, secret: token, public: at(3), local: at(4) },
            Packet::Refused(Refusal::NoRoom),
            Packet::Refused(Refusal::Full),
            Packet::Refused(Refusal::Busy),
            Packet::Refused(Refusal::Version),
            Packet::Relayed { inside: b"something" },
            peer(Body::Hello { seen: 3, stamp: 1 << 30, echo: 77, held: 900 }),
            peer(Body::Setup(b"what")),
            peer(Body::Ready { serial: 7, answer: 2, ping: 300 }),
            peer(Body::Game { epoch: 1, bytes: &[0; 900] }),
            peer(Body::Words(b"words")),
            peer(Body::Bye),
        ]
    }

    #[test]
    fn every_packet_comes_through() {
        for p in all() {
            assert_eq!(Packet::decode(&p.encode()).unwrap(), p);
        }
    }

    #[test]
    fn answers_are_no_longer_than_questions() {
        for p in all().iter().filter(|p| matches!(p, Packet::Room { .. } | Packet::Paired { .. } | Packet::Refused(_) | Packet::Cookie(_))) {
            assert!(p.encode().len() <= QUESTION);
        }
        // The host hears his code and of both others.
        let length = |n: usize| all()[n].encode().len();
        let of = |pass: fn(&Packet) -> bool| all().iter().position(pass).unwrap();
        assert!(length(of(|p| matches!(p, Packet::Room { .. }))) + 2 * length(of(|p| matches!(p, Packet::Paired { .. }))) <= QUESTION);
        let token = [0; 8];
        let short = &Packet::Alive { token }.encode()[..QUESTION - 1];
        assert_eq!(Packet::decode(short), Err(Wrong::Rubbish));
    }

    #[test]
    fn anything_else_is_turned_away() {
        let mut seed = 1u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % n
        };
        for p in all() {
            let bytes = p.encode();
            for n in 0..bytes.len() {
                let _ = Packet::decode(&bytes[..n]);
            }
            for _ in 0..5000 {
                let mut bad = bytes.clone();
                let at = roll(bad.len());
                bad[at] = roll(256) as u8;
                let _ = Packet::decode(&bad);
            }
        }
        let mut other = Packet::Alive { token: [0; 8] }.encode();
        other[2] = VERSION + 1;
        assert_eq!(Packet::decode(&other), Err(Wrong::Version));
        assert_eq!(Packet::decode(b""), Err(Wrong::Rubbish));
        assert_eq!(Packet::decode(&[0; 2000]), Err(Wrong::Rubbish));
    }

    #[test]
    fn codes_as_people_type_them() {
        assert_eq!(code("abxyz"), Some(*b"ABXYZ"));
        assert_eq!(code(" AB XYZ "), Some(*b"ABXYZ"));
        for bad in ["", "ABCD", "ABCDEF", "ABCD1", "ABCDO", "ABCDI", "ÄÖÜ"] {
            assert_eq!(code(bad), None, "{bad}");
        }
    }
}
