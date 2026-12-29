//! Lines through a made-up internet: the server, some homes, and routers that may be in the way.

use super::*;
use ce_server::Rooms;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const SERVER: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(9, 9, 9, 9), PORT);

/// Which straight ways are open.
#[derive(Clone, Copy, PartialEq)]
enum Between {
    OneHouse,
    /// Routers that let answers in: each must have sent first.
    Routers,
    /// Every destination sees another port, so that nothing straight gets in.
    Strict,
}

struct Net {
    now: Instant,
    between: Between,
    server_up: bool,
    /// Everything straight is lost from now on.
    blocked: bool,
    /// Everything between the two is lost.
    dead: bool,
    rooms: Rooms,
    delay: Duration,
    /// To each address, with the time of arrival and the sender's.
    way: Vec<(Instant, SocketAddrV4, SocketAddrV4, Vec<u8>)>,
    /// Who has sent something to whom.
    opened: BTreeMap<(SocketAddrV4, SocketAddrV4), ()>,
    straight: usize,
    relayed: usize,
}

struct Home {
    net: Rc<RefCell<Net>>,
    near: SocketAddrV4,
    far: SocketAddrV4,
}

impl Post for Home {
    fn send(&mut self, to: SocketAddrV4, bytes: &[u8]) {
        let mut net = self.net.borrow_mut();
        let when = net.now + net.delay;
        if to == SERVER {
            if net.server_up {
                let (mut out, now) = (Vec::new(), net.now);
                net.rooms.receive(self.far, bytes, now, &mut |to, b| out.push((to, b.to_vec())));
                let dead = net.dead;
                for (to, b) in out {
                    let passed_on = matches!(Packet::decode(&b), Ok(Packet::Relayed { .. }));
                    net.relayed += usize::from(passed_on);
                    if !(passed_on && dead) {
                        let twice = when + net.delay;
                        net.way.push((twice, SERVER, to, b));
                    }
                }
            }
            return;
        }
        net.opened.insert((self.far, to), ());
        if net.blocked || net.dead {
            return;
        }
        let home = to.ip().octets()[0] == 192;
        let (open, from) = match net.between {
            Between::OneHouse => (home, self.near),
            Between::Routers => (!home && net.opened.contains_key(&(to, self.far)), self.far),
            Between::Strict => (false, self.far),
        };
        if open {
            net.straight += 1;
            net.way.push((when, from, to, bytes.to_vec()));
        }
    }

    fn receive(&mut self) -> Option<(SocketAddrV4, Vec<u8>)> {
        let mut net = self.net.borrow_mut();
        let now = net.now;
        let n = net.way.iter().position(|(t, _, to, _)| *t <= now && (*to == self.near || *to == self.far))?;
        let (_, from, _, bytes) = net.way.remove(n);
        Some((from, bytes))
    }

    fn local(&self, _: SocketAddrV4) -> SocketAddrV4 {
        self.near
    }
}

struct World {
    net: Rc<RefCell<Net>>,
    lines: Vec<Line<Home>>,
    places: usize,
}

fn known() -> Receiver<Option<SocketAddrV4>> {
    let (give, take) = channel();
    give.send(Some(SERVER)).unwrap();
    take
}

impl World {
    fn new(between: Between) -> World {
        World::of(between, 2)
    }

    fn of(between: Between, places: usize) -> World {
        let net = Net {
            now: Instant::now(),
            between,
            server_up: true,
            blocked: false,
            dead: false,
            rooms: Rooms::new(Instant::now()),
            delay: Duration::from_millis(20),
            way: Vec::new(),
            opened: BTreeMap::new(),
            straight: 0,
            relayed: 0,
        };
        let mut w = World { net: Rc::new(RefCell::new(net)), lines: Vec::new(), places };
        w.add(None);
        w
    }

    fn add(&mut self, join: Option<Code>) {
        let n = self.lines.len() as u8 + 1;
        let near = SocketAddrV4::new(Ipv4Addr::new(192, 168, 0, n), 4000);
        let far = SocketAddrV4::new(Ipv4Addr::new(80, 0, 0, n), 5000 + u16::from(n));
        let home = Home { net: self.net.clone(), near, far };
        let now = self.net.borrow().now;
        self.lines.push(Line::new(home, known(), join, self.places, now));
    }

    fn wait(&mut self, ms: u64) {
        for _ in 0..ms / 10 {
            self.net.borrow_mut().now += Duration::from_millis(10);
            let now = self.net.borrow().now;
            self.net.borrow_mut().rooms.tidy(now);
            self.lines.iter_mut().for_each(|l| l.poll(now));
        }
    }

    fn code(&self) -> Code {
        self.lines[0].code().unwrap_or_else(|| panic!("{:?}", self.lines[0].state()))
    }

    /// Two who have found each other.
    fn pair(between: Between) -> World {
        let mut w = World::new(between);
        w.wait(300);
        let code = w.code();
        w.add(Some(code));
        w.wait(3000);
        assert_eq!(w.lines.iter().map(Line::state).collect::<Vec<_>>(), [State::Connected; 2]);
        w
    }

    /// How many game packets of ten get through, each way.
    fn talk(&mut self) -> [usize; 2] {
        for i in 0..2 {
            self.lines[i].inbox.clear();
        }
        for n in 0..10 {
            self.lines[0].say(1, &Body::Game { epoch: 0, bytes: &[n] });
            self.lines[1].say(0, &Body::Game { epoch: 0, bytes: &[n] });
            self.wait(20);
        }
        self.wait(200);
        [self.lines[1].inbox.len(), self.lines[0].inbox.len()]
    }
}

#[test]
fn a_straight_way_is_taken_where_there_is_one() {
    for (between, straight) in [(Between::OneHouse, true), (Between::Routers, true), (Between::Strict, false)] {
        let mut w = World::pair(between);
        let now = w.net.borrow().now;
        assert_eq!([w.lines[0].direct(1, now), w.lines[1].direct(0, now)], [straight; 2]);
        let ping = w.lines[0].ping().unwrap();
        let expected = if straight { 40..=70 } else { 80..=130 };
        assert!(expected.contains(&ping), "{ping}");
        assert_eq!(w.talk(), [10, 10]);
    }
}

#[test]
fn when_the_straight_way_fails_the_server_helps() {
    let mut w = World::pair(Between::Routers);
    w.lines.iter_mut().for_each(Line::play);
    w.net.borrow_mut().blocked = true;
    w.wait(1500);
    assert_eq!(w.talk(), [10, 10]);
    w.net.borrow_mut().blocked = false;
    w.wait(1000);
    let now = w.net.borrow().now;
    assert!(w.lines[0].direct(1, now) && w.lines[1].direct(0, now), "and back again");
    // The straight way does not need the server.
    w.net.borrow_mut().server_up = false;
    w.wait(60_000);
    assert_eq!((w.talk(), w.lines[0].state()), ([10, 10], State::Connected));
}

#[test]
fn the_host_says_what_is_played() {
    let mut w = World::pair(Between::Strict);
    w.lines[0].offer(b"level C".to_vec());
    w.wait(500);
    assert_eq!(w.lines[1].offered(), Some(&b"level C"[..]));
    assert_eq!(w.lines[0].ready(1).map(|a| a.answer), None);
    w.lines[1].answer(3);
    // The answer is lost, but he will ask again.
    w.net.borrow_mut().way.clear();
    w.wait(100);
    assert_eq!(w.lines[0].ready(1).map(|a| a.answer), None);
    w.lines[1].play();
    w.wait(1000);
    assert_eq!(w.lines[0].ready(1).map(|a| a.answer), Some(3));
}

#[test]
fn a_wrong_code_or_no_server_is_said() {
    let mut w = World::new(Between::Routers);
    w.wait(300);
    w.add(Some(*b"AAAAA"));
    w.wait(300);
    assert_eq!(w.lines[1].state(), State::Failed(Why::BadCode));
    // The server stops while the host waits.
    w.net.borrow_mut().server_up = false;
    w.wait(15_000);
    assert!(matches!(w.lines[0].state(), State::Waiting(_)));
    w.wait(8000);
    assert_eq!(w.lines[0].state(), State::Failed(Why::NoAnswer));
    w.add(Some(*b"AAAAA"));
    w.wait(4000);
    assert_eq!(w.lines[2].state(), State::Asking);
    w.wait(1500);
    assert_eq!(w.lines[2].state(), State::Failed(Why::NoAnswer));
    // And started again it knows nothing of him.
    let mut w = World::new(Between::Routers);
    w.wait(300);
    w.net.borrow_mut().rooms = Rooms::new(Instant::now());
    w.wait(3000);
    assert_eq!(w.lines[0].state(), State::Failed(Why::NoAnswer));
}

#[test]
fn a_host_can_wait_for_long() {
    // One answer in five is lost.
    let mut w = World::new(Between::Routers);
    w.wait(300);
    let code = w.code();
    for n in 0..3000 {
        w.net.borrow_mut().server_up = n % 5 != 0;
        w.wait(100);
    }
    // And the server is away for a while, but comes back as it was.
    w.net.borrow_mut().server_up = false;
    w.wait(15_000);
    w.net.borrow_mut().server_up = true;
    w.wait(3000);
    // This program stands still, too.
    w.net.borrow_mut().now += Duration::from_secs(25);
    w.wait(3000);
    assert_eq!(w.code(), code);
    w.add(Some(code));
    w.wait(3000);
    assert_eq!(w.lines[1].state(), State::Connected);
}

#[test]
fn an_address_that_never_answers_is_left_alone() {
    let mut w = World::pair(Between::Routers);
    w.lines.iter_mut().for_each(Line::play);
    // He claims to hear us at an address in his house.
    let secret = w.lines[0].others[1].as_ref().unwrap().secret;
    let now = w.net.borrow().now;
    w.lines[0].hear(1, FAR, Body::Hello { seen: 7, stamp: 1 << 29, echo: 0, held: 0 }, now);
    assert_ne!(w.lines[0].others[1].as_ref().unwrap().way(now), NEAR);
    w.wait(12_000);
    w.net.borrow_mut().opened.clear();
    w.wait(2000);
    let near = w.lines[0].others[1].as_ref().unwrap().near;
    assert!(!w.net.borrow().opened.keys().any(|(_, to)| *to == near));
    assert_eq!((w.talk(), secret), ([10, 10], w.lines[0].others[1].as_ref().unwrap().secret));
}

#[test]
fn a_guest_who_goes_makes_room_for_another() {
    for quietly in [false, true] {
        let mut w = World::pair(Between::Routers);
        let code = w.lines[1].join.unwrap();
        if quietly {
            w.lines.pop();
            w.wait(45_000);
        } else {
            w.lines[1].leave();
            w.lines.pop();
            w.wait(1000);
        }
        assert_eq!(w.code(), code);
        w.add(Some(code));
        w.wait(3000);
        assert_eq!(w.lines[0].state(), State::Connected, "{quietly}");
        assert_eq!(w.lines[1].state(), State::Connected);
        // A third is one too many.
        w.add(Some(code));
        w.wait(500);
        assert_eq!(w.lines[2].state(), State::Failed(Why::Full));
        w.lines[0].leave();
        w.wait(200);
        assert_eq!(w.lines[1].state(), State::Failed(Why::Gone));
    }
}

#[test]
fn goodbye_in_the_game() {
    let mut w = World::pair(Between::Strict);
    w.lines.iter_mut().for_each(Line::play);
    assert!(!w.lines[0].gone(1));
    w.lines[1].leave();
    w.wait(200);
    assert!(w.lines[0].gone(1));
    // Nobody else comes in while it goes on.
    let code = w.lines[1].join.unwrap();
    w.lines.pop();
    w.add(Some(code));
    w.wait(3000);
    assert_eq!((w.lines[0].state(), w.lines[1].state()), (State::Connected, State::Failed(Why::Full)));
}

#[test]
fn strangers_are_not_heard() {
    let mut w = World::pair(Between::Routers);
    let me = SocketAddrV4::new(Ipv4Addr::new(80, 0, 0, 1), 5001);
    let stranger = SocketAddrV4::new(Ipv4Addr::new(66, 6, 6, 6), 666);
    let far = w.lines[0].others[1].as_ref().unwrap().far;
    let now = w.net.borrow().now;
    let secret = [0; 8];
    let mut bad = vec![
        Packet::Peer { secret, body: Body::Bye }.encode(),
        Packet::Peer { secret, body: Body::Game { epoch: 0, bytes: b"x" } }.encode(),
        Packet::Paired { seat: 0, other: 1, secret, public: stranger, local: stranger }.encode(),
        Packet::Refused(Refusal::NoRoom).encode(),
        Packet::Relayed { inside: &Packet::Peer { secret, body: Body::Bye }.encode() }.encode(),
    ];
    bad.extend((0..3000u32).map(|n| n.to_be_bytes().repeat(n as usize % 40)));
    for (n, b) in bad.into_iter().enumerate() {
        w.net.borrow_mut().way.push((now, if n % 7 == 6 { SERVER } else { stranger }, me, b));
    }
    w.wait(2000);
    assert_eq!((w.lines[0].state(), w.lines[0].gone(1), w.lines[0].inbox.len()), (State::Connected, false, 0));
    assert_eq!(w.lines[0].others[1].as_ref().unwrap().far, far);
    assert_eq!(w.talk(), [10, 10]);
}

#[test]
fn a_name_is_looked_up_without_waiting_for_it() {
    let start = Instant::now();
    let found = look_up("127.0.0.1");
    assert_eq!(found.recv(), Ok(Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, PORT))));
    assert_eq!(look_up("127.0.0.1:99").recv(), Ok(Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 99))));
    let nobody = look_up("no such name.invalid");
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(nobody.recv(), Ok(None));
    let (_give, take) = channel::<Option<SocketAddrV4>>();
    let mut line = Line::new(Udp::new().unwrap(), take, None, 2, start);
    line.poll(start + Duration::from_secs(1));
    assert_eq!(line.state(), State::Asking);
    line.poll(start + Duration::from_secs(20));
    assert_eq!(line.state(), State::Failed(Why::NoName));
}

/// Three who have found each other.
fn trio(between: Between) -> World {
    let mut w = World::of(between, 3);
    w.wait(300);
    let code = w.code();
    w.add(Some(code));
    w.wait(1000);
    w.add(Some(code));
    w.wait(3000);
    assert!(w.lines.iter().all(|l| l.state() == State::Connected));
    w
}

#[test]
fn three_reach_each_other() {
    for between in [Between::OneHouse, Between::Routers, Between::Strict] {
        let mut w = trio(between);
        assert_eq!([0, 1, 2].map(|n| (w.lines[n].me(), w.lines[n].connected())), [(Some(0), vec![1, 2]), (Some(1), vec![0, 2]), (Some(2), vec![0, 1])]);
        for (from, to) in [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)] {
            w.lines[from].say(to, &Body::Game { epoch: 3, bytes: &[from as u8, to as u8] });
        }
        w.wait(300);
        for n in 0..3u8 {
            let mut got: Vec<_> = w.lines[usize::from(n)].inbox.iter().cloned().collect();
            got.sort();
            let expected: Vec<_> = (0..3u8).filter(|&m| m != n).map(|m| (usize::from(m), 3, vec![m, n])).collect();
            assert_eq!(got, expected);
        }
    }
}

#[test]
fn a_guest_goes_and_two_are_left() {
    let mut w = trio(Between::Strict);
    let code = w.code();
    // Before the game: the place is free again, for somebody else.
    w.lines[1].leave();
    w.lines.remove(1);
    w.wait(500);
    assert_eq!((w.lines[0].connected(), w.lines[1].connected(), w.lines[1].state()), (vec![2], vec![0], State::Connected));
    // His address must not be that of somebody who is still there.
    let net = w.net.clone();
    let (near, far) = (SocketAddrV4::new(Ipv4Addr::new(192, 168, 0, 9), 4000), SocketAddrV4::new(Ipv4Addr::new(80, 0, 0, 9), 5009));
    let now = net.borrow().now;
    w.lines.push(Line::new(Home { net, near, far }, known(), Some(code), 3, now));
    w.wait(3000);
    assert_eq!([0, 1, 2].map(|n| w.lines[n].connected()), [vec![1, 2], vec![0, 1], vec![0, 2]]);
    // In the game: the host goes, and the server still passes on between the others.
    w.lines.iter_mut().for_each(Line::play);
    w.wait(300);
    w.lines[0].leave();
    w.wait(300);
    assert!(w.lines[1].gone(0) && w.lines[2].gone(0) && !w.lines[1].gone(1) && !w.lines[2].gone(2));
    w.lines.remove(0);
    w.lines[0].say(1, &Body::Words(b"us two"));
    w.wait(60_000);
    assert_eq!(w.lines[1].words, [(2, b"us two".to_vec())]);
    assert!(w.lines[0].silent(1) < Duration::from_secs(1) && w.lines[0].silent(0) > Duration::from_secs(50));
}

#[test]
fn an_answer_to_something_older_does_not_count() {
    let mut w = trio(Between::Routers);
    w.lines[0].offer(b"one".to_vec());
    w.wait(500);
    w.lines[1].answer(0);
    w.lines[0].offer(b"two".to_vec());
    w.wait(500);
    assert_eq!((w.lines[0].ready(1), w.lines[1].offered()), (None, Some(&b"two"[..])));
    w.lines[1].answer(0);
    w.lines[2].answer(1);
    w.wait(500);
    assert_eq!([1, 2].map(|n| w.lines[0].ready(n).map(|a| a.answer)), [Some(0), Some(1)]);
    assert!(w.lines[0].ready(1).unwrap().ping >= 40);
}
