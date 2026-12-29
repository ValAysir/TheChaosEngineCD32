//! Two or three whole games and a real server on this machine. Needs CHAOS_DATA.

use crate::compose::Frame;
use crate::game::{Game, Key};
use crate::save::Slots;
use crate::seats::Device;
use crate::sound::Sound;
use ce_data::GameData;
use ce_server::Rooms;
use ce_sim::{Dir8, Input};
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const NOTHING: Input = Input { walk: None, aim: None, fire: false, lock: false, special: false, switch: false, back: false, pad: None };
const FIRE: Input = Input { fire: true, ..NOTHING };
const BACK: Input = Input { back: true, ..NOTHING };
const DOWN: Input = Input { walk: Some(Dir8::S), ..NOTHING };
const UP: Input = Input { walk: Some(Dir8::N), ..NOTHING };

struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start() -> Server {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let (port, stop) = (socket.local_addr().unwrap().port(), Arc::new(AtomicBool::new(false)));
        let ended = stop.clone();
        std::thread::spawn(move || {
            let (mut rooms, mut bytes) = (Rooms::new(Instant::now()), [0; 2048]);
            while !ended.load(Ordering::Relaxed) {
                if let Ok((n, SocketAddr::V4(from))) = socket.recv_from(&mut bytes) {
                    rooms.receive(from, &bytes[..n], Instant::now(), &mut |to, out| drop(socket.send_to(out, to)));
                }
            }
        });
        Server { port, stop }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Two {
    games: Vec<Game>,
    dirs: Vec<PathBuf>,
    frame: Frame,
    server: Server,
}

impl Two {
    fn new(tag: &str) -> Two {
        Two::of(tag, 2)
    }

    /// As many machines.
    fn of(tag: &str, count: usize) -> Two {
        let server = Server::start();
        let data = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
        let dirs: Vec<PathBuf> = (0..count).map(|n| std::env::temp_dir().join(format!("ce-online-{tag}-{n}-{}", std::process::id()))).collect();
        let games = dirs.iter().map(|dir| {
            let _ = std::fs::remove_dir_all(dir);
            let mut g = Game::new(GameData::open(std::path::Path::new(&data)).unwrap(), Slots(Some(dir.clone())), Sound::new(None).0).unwrap();
            g.server = format!("127.0.0.1:{}", server.port);
            g.press(Key::Escape);
            g
        });
        Two { games: games.collect(), dirs, frame: Frame::new(1, 1), server }
    }

    /// One tick for all; quicker than in play. Whoever is not named does nothing.
    fn tick<const N: usize>(&mut self, inputs: [Input; N]) {
        for (g, input) in self.games.iter_mut().zip(inputs.into_iter().chain(std::iter::repeat(NOTHING))) {
            g.tick(&[input, NOTHING]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    /// A long wait goes past "GET READY", with a press in the middle.
    fn wait(&mut self, ticks: u32) {
        for t in 0..ticks {
            let begins = (30..33).contains(&t) && ticks >= 60 && self.games[0].waits();
            self.tick([if begins { FIRE } else { NOTHING }, NOTHING]);
        }
    }

    /// Pressed and let go by one of the two.
    fn press(&mut self, who: usize, input: Input) {
        let mut inputs = [NOTHING; 3];
        inputs[who] = input;
        for _ in 0..3 {
            self.tick(inputs);
        }
        self.wait(22);
    }

    fn at(&self) -> Vec<String> {
        self.games.iter().map(Game::place).collect()
    }

    fn until<const N: usize>(&mut self, places: [&str; N]) {
        let start = Instant::now();
        while self.at() != places {
            self.wait(1);
            assert!(start.elapsed() < Duration::from_secs(15), "{:?}, not {places:?}", self.at());
        }
    }

    fn shot(&mut self, who: usize, name: &str) {
        self.games[who].draw((1920, 1080), &mut self.frame);
        let Some(dir) = std::env::var_os("CHAOS_SHOTS") else {
            return;
        };
        let bytes: Vec<u8> = self.frame.pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        let mut out = format!("P6 {} {} 255\n", self.frame.width, self.frame.height).into_bytes();
        out.extend(bytes);
        std::fs::write(PathBuf::from(dir).join(format!("{name}.ppm")), out).unwrap();
    }

    /// From the title to the page for online games.
    fn page(&mut self, who: usize) {
        self.wait(15);
        if self.games[who].place() == "title" {
            self.press(who, FIRE);
        }
        for _ in 0..20 {
            if self.games[who].place() == "menu Online" {
                return;
            }
            self.press(who, DOWN);
            if self.games[who].pointed() == Some("PLAY ONLINE".into()) {
                self.press(who, FIRE);
            }
        }
        panic!("{:?}", self.at());
    }

    fn point(&mut self, who: usize, line: &str) {
        for _ in 0..8 {
            if self.games[who].pointed().as_deref() == Some(line) {
                return;
            }
            self.press(who, DOWN);
        }
        panic!("{line} is not there");
    }

    /// Host and guest, by code.
    fn meet(&mut self, line: &str) {
        self.page(0);
        self.point(0, line);
        self.press(0, FIRE);
        if self.games[0].place() == "menu Load" {
            self.press(0, FIRE);
        }
        if self.games[0].place() == "menu Count" {
            if self.games.len() > 2 || self.games[1].seats.two() {
                self.press(0, DOWN);
            }
            self.press(0, FIRE);
        }
        if self.games[0].place() == "menu Level" {
            self.press(0, FIRE);
        }
        let start = Instant::now();
        while self.games[0].code().is_none() {
            self.wait(1);
            assert!(start.elapsed() < Duration::from_secs(5), "{:?}", self.at());
        }
        self.shot(0, "o_code");
        let code = self.games[0].code().unwrap();
        self.join(1, &code);
    }

    fn join(&mut self, who: usize, code: &str) {
        self.page(who);
        self.shot(who, "o_page");
        self.point(who, "JOIN GAME");
        self.press(who, FIRE);
        assert_eq!(self.games[who].place(), "entry Code");
        code.chars().take(3).for_each(|c| self.games[who].press(Key::Letter(c.to_ascii_lowercase())));
        self.shot(who, "o_entry");
        self.games[who].paste(code);
        self.games[who].press(Key::Start(Device::Keyboard, None));
        self.wait(2);
        self.shot(who, "o_join");
    }

    fn hire(&mut self) {
        self.until(["hire", "hire"]);
        self.wait(100);
        self.shot(1, "o_hire_wait");
        self.press(1, FIRE);
        self.press(0, FIRE);
        self.shot(1, "o_hire_turn");
        self.press(1, FIRE);
        self.press(0, FIRE);
        self.until(["level A", "level A"]);
        self.wait(80);
    }

    /// Out through the pause menu.
    fn leave(&mut self, who: usize) {
        self.games[who].press(Key::Pause);
        self.wait(25);
        assert!(self.at().iter().all(|p| p.starts_with("paused") || p.starts_with("menu")), "{:?}", self.at());
        self.press(who, UP);
        self.shot(who, "o_pause");
        self.press(who, FIRE);
    }

    fn save(&self, who: usize) -> Option<String> {
        std::fs::read_to_string(self.dirs[who].join("save1.txt")).ok()
    }
}

#[test]
#[ignore]
fn host_join_play_pause_and_leave() {
    let mut t = Two::new("play");
    t.meet("HOST NEW GAME");
    t.hire();
    t.shot(0, "o_play0");
    t.shot(1, "o_play1");
    assert!(t.save(0).unwrap().contains("level A") && t.save(1).is_none(), "the host keeps the save");
    // Each moves his own character, and both see it.
    let place = |g: &Game| [0, 1].map(|i| (g.players()[i].body.x, g.players()[i].body.y));
    let before = place(&t.games[0]);
    for _ in 0..25 {
        t.tick([NOTHING, Input { walk: Some(Dir8::E), ..NOTHING }]);
    }
    t.wait(30);
    let after = place(&t.games[0]);
    assert_eq!(after, place(&t.games[1]));
    assert!(after[1] != before[1] && after[0] == before[0], "{before:?} {after:?}");
    // The keys for testing do nothing here.
    t.games[0].press(Key::Finish);
    t.games[0].press(Key::Skip(1));
    t.wait(20);
    assert_eq!(t.at(), ["level A", "level A"]);
    // Either pauses, either goes on.
    for (one, two) in [(0, 1), (1, 0)] {
        t.games[one].press(Key::Start(Device::Pad(1), Some(1)));
        t.wait(40);
        assert_eq!(t.at(), ["paused A", "paused A"]);
        t.games[two].press(Key::Escape);
        t.wait(40);
        assert_eq!(t.at(), ["level A", "level A"]);
    }
    t.leave(1);
    t.until(["level A", "menu Main"]);
    t.shot(0, "o_alone");
    let before = place(&t.games[0]);
    for _ in 0..60 {
        t.tick([Input { walk: Some(Dir8::E), ..NOTHING }, NOTHING]);
    }
    assert_ne!(place(&t.games[0])[0], before[0]);
    // By himself he can do as at home.
    t.games[0].press(Key::Finish);
    assert_eq!(t.games[0].place(), "after A");
}

#[test]
#[ignore]
fn the_guest_plays_on_when_the_host_goes() {
    let mut t = Two::new("guest");
    t.meet("HOST NEW GAME");
    t.hire();
    t.leave(0);
    t.until(["menu Main", "level A"]);
    t.wait(20);
    let place = |g: &Game| [0, 1].map(|i| (g.players()[i].body.x, g.players()[i].body.y));
    let before = place(&t.games[1]);
    for _ in 0..60 {
        t.tick([NOTHING, Input { walk: Some(Dir8::E), ..NOTHING }]);
    }
    assert_ne!(place(&t.games[1])[1], before[1], "he still has the second character");
    assert!(!t.games[1].seats.any());
    // Someone beside him can take the first.
    t.games[1].press(Key::Start(Device::Pad(2), Some(1)));
    let before = place(&t.games[1]);
    for _ in 0..40 {
        t.games[1].tick(&[NOTHING, Input { walk: Some(Dir8::W), ..NOTHING }]).unwrap();
    }
    let after = place(&t.games[1]);
    assert!(after[0] != before[0] && after[1] == before[1], "{before:?} {after:?}");
    t.games[1].press(Key::Finish);
    t.wait(70);
    t.press(1, FIRE);
    assert_eq!((t.games[1].place().as_str(), t.save(1)), ("level B", None));
}

#[test]
#[ignore]
fn a_saved_game_is_gone_on_with() {
    let mut t = Two::new("saved");
    t.meet("HOST NEW GAME");
    t.hire();
    t.games.iter_mut().for_each(|g| g.press(Key::Pause));
    t.wait(25);
    assert_eq!(t.at(), ["paused A", "paused A"], "both at once mean one pause");
    t.press(0, UP);
    t.press(0, FIRE);
    t.until(["menu Main", "level A"]);
    t.leave_alone(1);
    t.games.iter_mut().for_each(|g| {
        // Up to the title and down again.
        g.press(Key::Escape);
    });
    let mut again = Two::new("saved2");
    std::fs::create_dir_all(&again.dirs[0]).unwrap();
    std::fs::write(again.dirs[0].join("save1.txt"), t.save(0).unwrap().replace("level A", "level C")).unwrap();
    let data = std::env::var_os("CHAOS_DATA").unwrap();
    let mut host = Game::new(GameData::open(std::path::Path::new(&data)).unwrap(), Slots(Some(again.dirs[0].clone())), Sound::new(None).0).unwrap();
    host.server = format!("127.0.0.1:{}", again.server.port);
    host.press(Key::Escape);
    again.games[0] = host;
    again.meet("HOST SAVED GAME");
    again.until(["level C", "level C"]);
}

impl Two {
    fn leave_alone(&mut self, who: usize) {
        self.games[who].press(Key::Pause);
        self.wait(25);
        self.press(who, UP);
        self.press(who, FIRE);
        assert_eq!(self.games[who].place(), "menu Main");
    }
}

#[test]
#[ignore]
fn one_who_is_cut_off_is_missed_and_replaced() {
    let mut t = Two::new("cut");
    t.meet("HOST NEW GAME");
    t.hire();
    let gone = Instant::now();
    let mut shown = false;
    while !t.games[0].alone() {
        t.games[0].tick(&[NOTHING; 2]).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        if !shown && gone.elapsed() > Duration::from_secs(3) {
            t.shot(0, "o_waiting");
            shown = true;
        }
        assert!(gone.elapsed() < Duration::from_secs(12));
    }
    assert!(gone.elapsed() > Duration::from_secs(6));
    assert_eq!(t.games[0].place(), "level A");
    // He comes back to a game that has gone on without him.
    let back = Instant::now();
    while !t.games[1].alone() && t.games[1].place() != "menu Main" {
        t.wait(1);
        assert!(back.elapsed() < Duration::from_secs(12), "{:?}", t.at());
    }
}

#[test]
#[ignore]
fn wrong_codes_and_ways_out() {
    let mut t = Two::new("wrong");
    t.page(1);
    t.point(1, "JOIN GAME");
    t.press(1, FIRE);
    t.games[1].paste("AAAAA");
    t.games[1].press(Key::Start(Device::Keyboard, None));
    t.until(["title", "lobby THERE IS NO GAME WITH THIS CODE"]);
    t.wait(20);
    t.shot(1, "o_wrong");
    t.press(1, FIRE);
    assert_eq!(t.games[1].place(), "menu Online");
    // While choosing, whoever is not asked can only leave, and is asked whether he means it.
    t.meet("HOST NEW GAME");
    t.until(["hire", "hire"]);
    t.wait(100);
    t.games[1].press(Key::Escape);
    t.wait(20);
    assert_eq!(t.at(), ["hire", "hire"]);
    t.games[1].press(Key::Escape);
    t.until(["hire", "menu Main"]);
    t.wait(60);
    for _ in 0..3 {
        t.press(0, FIRE);
    }
    assert_eq!(t.games[0].place(), "level A", "he chooses for the computer then");
    // The host goes back while hiring: that is the end for both.
    let mut t = Two::new("back");
    t.meet("HOST NEW GAME");
    t.until(["hire", "hire"]);
    t.wait(100);
    t.press(0, BACK);
    t.until(["menu Main", "menu Main"]);
    // No server at all.
    let mut t = Two::new("none");
    t.games[0].server = "127.0.0.1:9".into();
    t.page(0);
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.until(["lobby THE SERVER DOES NOT ANSWER", "title"]);
    // Leaving the waiting room.
    let mut t = Two::new("room");
    t.page(0);
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.until(["lobby WAITING FOR YOUR FRIEND", "title"]);
    t.wait(20);
    t.press(0, BACK);
    assert_eq!(t.games[0].place(), "menu Online");
}

#[test]
#[ignore]
fn the_server_is_typed_in() {
    let mut t = Two::new("typed");
    t.games[0].server.clear();
    t.page(0);
    assert_eq!(t.games[0].pointed().as_deref(), Some("SERVER"), "nothing else can be done yet");
    t.shot(0, "o_none");
    t.press(0, FIRE);
    "example.com:7000".chars().for_each(|c| t.games[0].press(Key::Letter(c)));
    t.games[0].press(Key::Erase);
    t.shot(0, "o_server");
    t.games[0].press(Key::Start(Device::Keyboard, None));
    t.wait(20);
    assert_eq!((t.games[0].place().as_str(), t.games[0].server.as_str()), ("menu Online", "EXAMPLE.COM:700"));
    assert_eq!(Slots(Some(t.dirs[0].clone())).server(), "EXAMPLE.COM:700");
}

#[test]
#[ignore]
fn a_server_for_this_time_only_is_not_kept() {
    let mut t = Two::new("once");
    t.games[0].press(Key::FullScreen);
    let kept = std::fs::read_to_string(t.dirs[0].join("options.txt")).unwrap();
    assert!(kept.contains("full_screen on") && !kept.contains("127.0.0.1"), "{kept}");
}

#[test]
#[ignore]
fn closing_the_window_leaves_the_other_playing() {
    for n in 0..6 {
        let mut t = Two::new(&format!("close{n}"));
        t.meet("HOST NEW GAME");
        t.hire();
        t.wait(n * 7);
        let guest = t.games.pop();
        drop(guest);
        for _ in 0..60 {
            t.games[0].tick(&[NOTHING; 2]).unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(t.games[0].alone() && t.games[0].place() == "level A", "{}", t.games[0].place());
    }
}

/// Host and two guests, who have all chosen and play.
fn three(tag: &str) -> Two {
    let mut t = Two::of(tag, 3);
    t.meet("HOST NEW GAME");
    t.until(["lobby WAITING FOR ANOTHER PLAYER", "lobby WAITING FOR THE HOST TO BEGIN", "title"]);
    t.shot(0, "o3_lobby");
    t.shot(1, "o3_guest");
    let code = t.games[0].code().unwrap();
    t.join(2, &code);
    t.until(["hire"; 3]);
    t.wait(60);
    for who in [0, 1, 2, 0] {
        t.press(who, FIRE);
    }
    t.until(["level A"; 3]);
    t.wait(80);
    t
}

fn places(g: &Game) -> Vec<(i32, i32)> {
    g.players().iter().map(|p| (p.body.x, p.body.y)).collect()
}

#[test]
#[ignore]
fn three_play_and_leave_one_by_one() {
    let mut t = three("three");
    assert!(t.save(0).unwrap().contains("save 3") && t.save(1).is_none() && t.save(2).is_none());
    for who in 0..3 {
        let before = places(&t.games[0]);
        let mut inputs = [NOTHING; 3];
        inputs[who] = Input { walk: Some(if who == 2 { Dir8::E } else { Dir8::W }), ..NOTHING };
        for _ in 0..15 {
            t.tick(inputs);
        }
        t.wait(40);
        let after = places(&t.games[0]);
        assert_eq!((0..3).filter(|&i| after[i] != before[i]).collect::<Vec<_>>(), [who]);
        assert!(t.games.iter().all(|g| places(g) == after));
    }
    t.shot(2, "o3_play");
    // The host goes; the two guests go on with each other.
    t.leave(0);
    t.until(["menu Main", "level A", "level A"]);
    t.wait(50);
    t.shot(1, "o3_two_left");
    assert!(!t.games[1].alone() && !t.games[2].alone());
    let before = places(&t.games[1]);
    for _ in 0..25 {
        t.tick([NOTHING, NOTHING, Input { walk: Some(Dir8::E), ..NOTHING }]);
    }
    t.wait(60);
    assert_ne!(places(&t.games[1])[2], before[2]);
    // Then one of those; the last one has both of the others from the computer.
    t.leave(1);
    t.until(["menu Main", "menu Main", "level A"]);
    t.wait(20);
    assert!(t.games[2].alone());
    use ce_sim::Control::{Human, Partner};
    assert_eq!(t.games[2].controls(), [Partner, Partner, Human]);
}

#[test]
#[ignore]
fn a_window_that_closes_leaves_two_together() {
    let mut t = three("closed");
    // The second one's program ends in the ordinary way.
    drop(t.games.remove(1));
    let start = Instant::now();
    while t.games[0].controls()[1] != ce_sim::Control::Partner || t.games[1].controls()[1] != ce_sim::Control::Partner {
        t.wait(1);
        assert!(start.elapsed() < Duration::from_secs(3));
    }
    t.wait(200);
    assert!(!t.games[0].alone() && !t.games[1].alone());
    let before = places(&t.games[0]);
    for _ in 0..25 {
        t.tick([NOTHING, Input { walk: Some(Dir8::S), ..NOTHING }]);
    }
    assert_ne!(places(&t.games[0])[2], before[2]);
}

#[test]
#[ignore]
fn the_host_need_not_wait_for_a_third() {
    let mut t = Two::of("early", 3);
    t.meet("HOST NEW GAME");
    t.until(["lobby WAITING FOR ANOTHER PLAYER", "lobby WAITING FOR THE HOST TO BEGIN", "title"]);
    t.wait(100);
    t.press(1, FIRE);
    assert_eq!(t.games[1].place(), "lobby WAITING FOR THE HOST TO BEGIN", "a guest cannot");
    t.press(0, FIRE);
    t.until(["hire", "hire", "title"]);
    t.wait(30);
    for who in [0, 1, 0, 0] {
        t.press(who, FIRE);
    }
    t.until(["level A", "level A", "title"]);
    use ce_sim::Control::{Human, Partner};
    assert!(t.games[..2].iter().all(|g| g.controls() == [Human, Human, Partner]));
}

#[test]
#[ignore]
fn a_guest_who_goes_in_the_last_moment_strands_nobody() {
    for delay in 0..12 {
        let mut t = Two::of(&format!("last{delay}"), 3);
        t.meet("HOST NEW GAME");
        t.until(["lobby WAITING FOR ANOTHER PLAYER", "lobby WAITING FOR THE HOST TO BEGIN", "title"]);
        let code = t.games[0].code().unwrap();
        t.join(2, &code);
        let start = Instant::now();
        'all: loop {
            for i in 0..3 {
                t.games[i].tick(&[NOTHING]).unwrap();
                if t.games[0].place() == "hire" {
                    break 'all;
                }
            }
            std::thread::sleep(Duration::from_millis(1));
            assert!(start.elapsed() < Duration::from_secs(15), "{:?}", t.at());
        }
        // The second one's program ends while the third has or has not heard that it begins.
        for _ in 0..delay {
            t.games[0].tick(&[NOTHING]).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(t.games.remove(1));
        t.until(["hire", "hire"]);
        let start = Instant::now();
        while t.games.iter().any(|g| g.controls()[1] != ce_sim::Control::Partner) {
            t.wait(1);
            assert!(start.elapsed() < Duration::from_secs(4), "{delay}");
        }
        assert!(!t.games[0].alone() && !t.games[1].alone(), "{delay}");
    }
}

#[test]
#[ignore]
fn whoever_comes_as_it_begins_is_told() {
    for wait in [0, 5, 20, 40] {
        let mut t = Two::of(&format!("late{wait}"), 3);
        t.meet("HOST NEW GAME");
        t.until(["lobby WAITING FOR ANOTHER PLAYER", "lobby WAITING FOR THE HOST TO BEGIN", "title"]);
        t.wait(60);
        let code = t.games[0].code().unwrap();
        // The third one types it, and the host does not wait.
        t.page(2);
        t.point(2, "JOIN GAME");
        t.press(2, FIRE);
        t.games[2].paste(&code);
        t.games[2].press(Key::Start(Device::Keyboard, None));
        t.wait(wait);
        t.press(0, FIRE);
        let start = Instant::now();
        loop {
            t.wait(1);
            let at = t.at();
            let told = at[2] == "lobby THE GAME HAS BEGUN WITHOUT YOU" || at[2] == "lobby SOMEONE ELSE HAS JOINED THIS GAME";
            if at[0] == "hire" && at[1] == "hire" && (at[2] == "hire" || told) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(8), "{wait}: {at:?}");
        }
    }
}

/// The second player's controller, where the first one has another.
const SECOND: Key = Key::Start(Device::Pad(2), Some(1));

impl Two {
    /// What the second one at this machine does.
    fn second(&mut self, who: usize, input: Input, ticks: u32) {
        for _ in 0..ticks {
            for (n, g) in self.games.iter_mut().enumerate() {
                g.tick(&[NOTHING, if n == who { input } else { NOTHING }]).unwrap();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Two sit at one machine; all have chosen and play.
    fn pair(tag: &str, two: usize) -> Two {
        let mut t = Two::new(tag);
        t.page(two);
        t.games[two].press(SECOND);
        assert!(t.games[two].seats.two() && t.games[two].place() == "menu Online");
        t.shot(two, "p_page");
        t.meet("HOST NEW GAME");
        assert!(t.games[0].place().starts_with("lobby") || t.games[0].place() == "hire", "{:?}", t.at());
        t.until(["hire", "hire"]);
        t.wait(60);
        t.shot(two, "p_hire");
        // Host pair: 1, 2, friend. Guest pair: host, 2, 3.
        for player in 0..3 {
            let (who, second) = if two == 0 { (player / 2, player == 1) } else { ((player + 1) / 2, player == 2) };
            if second {
                t.second(who, FIRE, 3);
                t.wait(22);
            } else {
                t.press(who, FIRE);
            }
        }
        t.press(0, FIRE);
        t.until(["level A", "level A"]);
        t.wait(20);
        t.shot(two, "p_ready");
        t.wait(80);
        t
    }
}

#[test]
#[ignore]
fn two_here_and_one_online() {
    use ce_sim::Control::{Human, Partner};
    for two in 0..2 {
        let mut t = Two::pair(&format!("pair{two}"), two);
        assert!(t.games.iter().all(|g| g.controls() == [Human; 3]));
        assert!(t.save(0).unwrap().contains("save 3") && t.save(1).is_none());
        // Each moves his own character.
        let (first, second) = if two == 0 { (0, 1) } else { (1, 2) };
        for who in [first, second, if two == 0 { 2 } else { 0 }] {
            let before = places(&t.games[0]);
            let walk = Input { walk: Some(if who == 2 { Dir8::E } else { Dir8::W }), ..NOTHING };
            if who == second {
                t.second(two, walk, 15);
            } else {
                let mut inputs = [NOTHING; 2];
                inputs[if who == first { two } else { 1 - two }] = walk;
                (0..15).for_each(|_| t.tick(inputs));
            }
            t.wait(40);
            let after = places(&t.games[0]);
            assert_eq!((0..3).filter(|&i| after[i] != before[i]).collect::<Vec<_>>(), [who], "{two}");
            assert_eq!(after, places(&t.games[1]));
        }
        t.shot(two, "p_play");
        // The second one goes, by his own Start or because his controller does, and comes back.
        for gone in [SECOND, Key::Lost(2)] {
            t.games[two].press(gone);
            t.wait(40);
            let mut left = [Human; 3];
            left[second] = Partner;
            assert!(t.games.iter().all(|g| g.controls() == left && g.place() == "level A"), "{:?}", t.at());
            t.shot(1 - two, "p_second_gone");
            t.games[two].press(SECOND);
            t.wait(40);
            assert!(t.games.iter().all(|g| g.controls() == [Human; 3]));
        }
        // The first one's Start stops it for all.
        t.games[two].press(Key::Start(Device::Pad(1), Some(1)));
        t.wait(40);
        assert_eq!(t.at(), ["paused A", "paused A"]);
        t.games[two].press(Key::Escape);
        t.wait(40);
        // The friend goes; the pair plays on with the computer.
        t.leave(1 - two);
        t.until(if two == 0 { ["level A", "menu Main"] } else { ["menu Main", "level A"] });
        t.wait(20);
        let mut left = [Human; 3];
        left[if two == 0 { 2 } else { 0 }] = Partner;
        assert!(t.games[two].alone() && t.games[two].controls() == left);
        let before = places(&t.games[two]);
        t.second(two, Input { walk: Some(Dir8::S), ..NOTHING }, 20);
        assert_ne!(places(&t.games[two])[second], before[second]);
        // From now on he is told of here, with the number that he has.
        t.games[two].press(SECOND);
        assert_eq!(t.games[two].noted(), Some(format!("PLAYER {} HAS LEFT", second + 1)));
    }
}

#[test]
#[ignore]
fn a_controller_that_drops_out_while_waiting_comes_back() {
    use ce_sim::Control::Human;
    for two in 0..2 {
        let mut t = Two::new(&format!("drop{two}"));
        t.page(two);
        t.games[two].press(SECOND);
        // A host by himself, who has three characters, waits for more; so does the guest of one.
        if two == 0 {
            t.wait(20);
            t.point(0, "HOST NEW GAME");
            t.press(0, FIRE);
            t.press(0, FIRE);
        } else {
            t.games[1].press(Key::Lost(2));
            t.page(0);
            t.press(0, FIRE);
            t.press(0, DOWN);
            t.press(0, FIRE);
            t.press(0, FIRE);
        }
        let start = Instant::now();
        while t.games[0].code().is_none() {
            t.wait(1);
            assert!(start.elapsed() < Duration::from_secs(5), "{:?}", t.at());
        }
        let code = t.games[0].code().unwrap();
        if two == 0 {
            t.games[0].press(Key::Lost(2));
            t.wait(5);
            t.games[0].press(SECOND);
            t.join(1, &code);
        } else {
            t.join(1, &code);
            t.until(["lobby WAITING FOR ANOTHER PLAYER", "lobby WAITING FOR THE HOST TO BEGIN"]);
            t.games[1].press(SECOND);
        }
        t.until(["hire", "hire"]);
        assert!(t.games.iter().all(|g| g.controls() == [Human; 3]), "{two}");
    }
}

#[test]
#[ignore]
fn a_pair_and_a_single_friend_who_come_together_all_play() {
    use ce_sim::Control::Human;
    let mut t = Two::of("crowd", 3);
    t.page(1);
    t.games[1].press(SECOND);
    t.page(2);
    t.page(0);
    t.press(0, FIRE);
    t.press(0, DOWN);
    t.press(0, FIRE);
    t.press(0, FIRE);
    let start = Instant::now();
    while t.games[0].code().is_none() {
        t.wait(1);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let code = t.games[0].code().unwrap();
    for who in [1, 2] {
        t.point(who, "JOIN GAME");
        t.press(who, FIRE);
        t.games[who].paste(&code);
    }
    t.games[1].press(Key::Start(Device::Keyboard, None));
    t.games[2].press(Key::Start(Device::Keyboard, None));
    t.until(["hire"; 3]);
    assert!(t.games.iter().all(|g| g.controls() == [Human; 3] && !g.seats.any()));
}

#[test]
#[ignore]
fn a_pair_goes_and_the_friend_plays_on() {
    use ce_sim::Control::{Human, Partner};
    for two in 0..2 {
        let mut t = Two::pair(&format!("goes{two}"), two);
        t.leave(two);
        t.until(if two == 0 { ["menu Main", "level A"] } else { ["level A", "menu Main"] });
        t.wait(20);
        t.shot(1 - two, "p_pair_gone");
        assert_eq!(t.games[1 - two].controls(), if two == 0 { [Partner, Partner, Human] } else { [Human, Partner, Partner] });
    }
}

#[test]
#[ignore]
fn a_second_player_joins_on_the_page_for_online_games() {
    let mut t = Two::new("second");
    t.page(0);
    // Without a controller for the first one there is nothing left for a second.
    t.point(0, "ONE PLAYER LOCAL");
    t.press(0, FIRE);
    assert_eq!(t.games[0].pointed().as_deref(), Some("ONE PLAYER LOCAL"));
    t.games[0].first_pad = Some(1);
    t.press(0, FIRE);
    assert_eq!((t.games[0].pointed().as_deref(), t.games[0].seats.owner(Device::Keyboard)), (Some("TWO PLAYERS LOCAL"), 1));
    t.press(0, FIRE);
    assert!(!t.games[0].seats.any());
    // Enter still chooses, and so does the first one's Start.
    t.point(0, "SERVER");
    t.games[0].press(Key::Start(Device::Keyboard, Some(1)));
    t.wait(5);
    assert_eq!(t.games[0].place(), "entry Server");
    t.games[0].press(Key::Escape);
    t.games[0].press(SECOND);
    assert_eq!(t.games[0].seats.owner(Device::Pad(2)), 1);
    t.games[0].press(Key::Lost(2));
    assert!(!t.games[0].seats.any());
    t.point(0, "ONE PLAYER LOCAL");
    // With two here it is a game of three: there is nothing to ask.
    t.games[0].press(SECOND);
    t.point(0, "HOST NEW GAME");
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.until(["lobby WAITING FOR YOUR FRIEND", "title"]);
    t.shot(0, "p_lobby");
}

#[test]
#[ignore]
fn a_pair_that_finds_one_place_only_plays_with_one() {
    use ce_sim::Control::Human;
    // The host wants two characters, and two come.
    let mut t = Two::new("many");
    t.page(1);
    t.games[1].press(SECOND);
    t.page(0);
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.press(0, FIRE);
    t.until(["lobby WAITING FOR YOUR FRIEND", "menu Online"]);
    let start = Instant::now();
    while t.games[0].code().is_none() {
        t.wait(1);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let code = t.games[0].code().unwrap();
    t.join(1, &code);
    t.until(["hire", "hire"]);
    t.shot(1, "p_one_place");
    assert!(t.games.iter().all(|g| g.controls() == [Human; 2]) && !t.games[1].seats.any());
    // Two pairs: the host's is complete.
    let mut t = Two::new("four");
    for who in 0..2 {
        t.page(who);
        t.games[who].press(SECOND);
    }
    t.meet("HOST NEW GAME");
    t.until(["hire", "hire"]);
    assert!(t.games.iter().all(|g| g.controls() == [Human; 3]) && t.games[0].seats.any() && !t.games[1].seats.any());
}

#[test]
#[ignore]
fn a_pair_goes_on_with_a_save_for_three_only() {
    let t = Two::pair("save3", 0);
    let three = t.save(0).unwrap();
    for (text, there) in [(three.replace("level A", "level C"), true), (String::new(), false)] {
        let mut again = Two::new("save3b");
        std::fs::create_dir_all(&again.dirs[0]).unwrap();
        let text = if there { text } else {
            let mut one = Two::new("save2");
            one.meet("HOST NEW GAME");
            one.hire();
            one.save(0).unwrap()
        };
        std::fs::write(again.dirs[0].join("save1.txt"), text).unwrap();
        let data = std::env::var_os("CHAOS_DATA").unwrap();
        let mut host = Game::new(GameData::open(std::path::Path::new(&data)).unwrap(), Slots(Some(again.dirs[0].clone())), Sound::new(None).0).unwrap();
        host.server = format!("127.0.0.1:{}", again.server.port);
        host.press(Key::Escape);
        again.games[0] = host;
        again.page(0);
        again.games[0].press(SECOND);
        if there {
            again.meet("HOST SAVED GAME");
            again.until(["level C", "level C"]);
        } else {
            again.point(0, "JOIN GAME");
            for _ in 0..8 {
                again.press(0, UP);
                assert_ne!(again.games[0].pointed().as_deref(), Some("HOST SAVED GAME"));
            }
        }
    }
}
