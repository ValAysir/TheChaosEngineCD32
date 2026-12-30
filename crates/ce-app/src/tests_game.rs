//! The whole flow, on the real data.

use crate::compose::Frame;
use crate::game::{Game, Key};
use crate::save::Slots;
use crate::scale::Shape;
use crate::seats::Device;
use crate::sound::Sound;
use ce_data::disc::Disc;
use ce_data::GameData;
use ce_sim::{Dir8, Input};
use std::path::PathBuf;

const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false, back: false, pad: None };
const NOTHING: Input = Input { fire: false, ..FIRE };
const BACK: Input = Input { back: true, ..NOTHING };
const DOWN: Input = Input { walk: Some(Dir8::S), ..NOTHING };

/// A Steam Deck's screen.
const DECK: (u32, u32) = (1280, 800);

struct Player {
    game: Game,
    dir: PathBuf,
    frame: Frame,
}

impl Player {
    fn new(tag: &str) -> Player {
        let dir = std::env::temp_dir().join(format!("ce-flow-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Player { game: Player::open(&dir), dir, frame: Frame::new(1, 1) }
    }

    fn open(dir: &std::path::Path) -> Game {
        let data = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
        let disc = std::env::var_os("CHAOS_DISC").and_then(|d| Disc::open(std::path::Path::new(&d)));
        let (sound, _) = Sound::new(disc);
        Game::new(GameData::open(std::path::Path::new(&data)).unwrap(), Slots(Some(dir.to_owned())), sound).unwrap()
    }

    /// A long wait goes past "GET READY", with a press in the middle.
    fn wait(&mut self, ticks: u32) {
        for t in 0..ticks {
            let begins = t == 30 && ticks >= 60 && self.game.waits();
            self.game.tick(&[if begins { FIRE } else { NOTHING }, NOTHING]).unwrap();
            if t % 20 == 0 {
                self.game.draw(DECK, &mut self.frame);
            }
        }
    }

    /// Lets everything go, then presses this.
    fn press(&mut self, input: Input) {
        self.wait(30);
        self.game.tick(&[input, NOTHING]).unwrap();
        self.game.draw(DECK, &mut self.frame);
    }

    fn hire(&mut self) {
        // With the number of characters asked about first.
        for _ in 0..if self.at() == "menu Count" { 5 } else { 3 } {
            self.press(FIRE);
        }
    }

    fn at(&self) -> String {
        self.game.place()
    }

    #[allow(dead_code)]
    fn shot(&mut self, name: &str) {
        self.game.draw(DECK, &mut self.frame);
        self.keep(name);
    }

    fn keep(&self, name: &str) {
        let mut out = format!("P6 {} {} 255\n", self.frame.width, self.frame.height).into_bytes();
        for p in &self.frame.pixels {
            out.extend(&p.to_be_bytes()[1..]);
        }
        if let Some(dir) = std::env::var_os("CHAOS_SHOTS") {
            std::fs::write(PathBuf::from(dir).join(format!("{name}.ppm")), out).unwrap();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A game that starts with this in its options, with or without music of the player's own.
fn starting(tag: &str, options: &str, custom: bool) -> (Game, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ce-intro-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("options.txt"), options).unwrap();
    let data = GameData::open(std::path::Path::new(&std::env::var_os("CHAOS_DATA").unwrap())).unwrap();
    let path = dir.join("custom.mp3");
    let sound = Sound::new(None).0.with_custom(custom.then_some(path));
    (Game::new(data, Slots(Some(dir.clone())), sound).unwrap(), dir)
}

#[test]
#[ignore]
fn the_intro_plays_or_not_or_with_other_music() {
    for (n, (options, custom, place, music, note)) in [
        ("", true, "story", "track Some(2)", Some("NO DISC IMAGE FOUND: NO VOICE HERE")),
        ("intro play\n", true, "story", "track Some(2)", Some("NO DISC IMAGE FOUND: NO VOICE HERE")),
        ("intro skip\n", true, "title", "track None", None),
        ("story off\n", true, "title", "track None", None),
        ("intro custom\n", true, "story", "custom", None),
        ("intro custom\n", false, "story", "track Some(2)", Some("NO CUSTOM.MP3 FOUND: THE USUAL SOUND")),
    ].into_iter().enumerate() {
        let (mut game, dir) = starting(&n.to_string(), options, custom);
        assert_eq!((game.place().as_str(), game.noted().as_deref()), (place, note), "{options}");
        game.tick(&[NOTHING]).unwrap();
        let said = game.said();
        assert!(place == "title" || said.iter().any(|s| s == music), "{options}: {said:?}");
        assert_eq!(said.iter().any(|s| s == "custom"), music == "custom");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
#[ignore]
fn from_the_story_to_a_saved_game_and_back() {
    let mut p = Player::new("whole");
    assert_eq!(p.at(), "story");
    for n in 0..6 {
        p.wait([200, 420, 380, 300, 500, 500][n]);
        p.shot(&format!("f_story{n}"));
    }
    p.press(FIRE);
    assert_eq!(p.at(), "title");
    p.wait(30);
    p.shot("f_title");
    p.press(FIRE);
    assert_eq!(p.at(), "menu Main");
    p.shot("f_menu");
    p.press(FIRE);
    p.press(FIRE);
    p.press(FIRE);
    assert_eq!(p.at(), "hire");
    p.shot("f_hire0");
    p.press(FIRE);
    p.press(DOWN);
    p.shot("f_hire1");
    p.press(FIRE);
    p.shot("f_hire2");
    p.press(FIRE);
    assert_eq!(p.at(), "level A");
    p.wait(60);
    p.game.press(Key::Finish);
    assert_eq!(p.at(), "after A");
    p.wait(60);
    p.press(FIRE);
    assert_eq!(p.at(), "level B");
    // Away and back again, in a new run of the program.
    p.game = Player::open(&p.dir);
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.shot("f_menu_saved");
    p.press(FIRE);
    assert_eq!(p.at(), "menu Load");
    p.shot("f_load");
    p.press(FIRE);
    assert_eq!(p.at(), "level B");
}

#[test]
#[ignore]
fn pause_offers_a_way_on_and_a_way_out() {
    let mut p = Player::new("pause");
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.hire();
    p.wait(60);
    for key in [Key::Pause, Key::Escape, Key::Menu, Key::Lost(7), Key::Start(Device::Pad(3), Some(3))] {
        p.game.press(key);
        assert_eq!(p.at(), "paused A", "{key:?}");
        p.press(BACK);
        assert_eq!(p.at(), "level A", "{key:?}");
    }
    p.game.press(Key::Pause);
    p.shot("f_pause");
    p.press(DOWN);
    p.press(DOWN);
    p.press(FIRE);
    assert_eq!(p.at(), "menu Main");
    // Pausing between levels works too, and holds.
    p.press(FIRE);
    p.press(FIRE);
    p.wait(60);
    p.game.press(Key::Finish);
    p.game.press(Key::Pause);
    assert_eq!(p.at(), "paused A");
    p.press(FIRE);
    assert_eq!(p.at(), "after A");
}

#[test]
#[ignore]
fn every_menu_page_can_be_left() {
    let mut p = Player::new("pages");
    p.game.press(Key::Escape);
    p.press(FIRE);
    for back in 0..2 {
        p.press(DOWN);
        p.press(DOWN);
        p.press(FIRE);
        assert_eq!(p.at(), "menu Options");
        p.shot("f_options");
        for _ in 0..6 {
            p.press(DOWN);
        }
        p.press(FIRE);
        assert_eq!(p.at(), "menu Controls");
        p.shot("f_controls");
        let leave = |p: &mut Player| if back == 0 { p.press(BACK) } else { p.game.press(Key::Escape) };
        leave(&mut p);
        assert_eq!(p.at(), "menu Options");
        leave(&mut p);
        assert_eq!(p.at(), "menu Main");
    }
    p.press(FIRE);
    p.press(BACK);
    assert_eq!(p.at(), "menu Main");
    p.press(BACK);
    p.press(FIRE);
    assert!(p.game.quit, "going back from the first page points at the way out");
}

#[test]
#[ignore]
fn game_over_goes_back_to_the_start_of_the_level() {
    let mut p = Player::new("over");
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.hire();
    p.wait(60);
    p.game.end(false);
    p.wait(120);
    assert_eq!(p.at(), "paused A");
    p.shot("f_over");
    p.press(BACK);
    assert_eq!(p.at(), "paused A", "there is no going back to that");
    p.press(FIRE);
    p.wait(60);
    assert_eq!((p.at().as_str(), p.game.lost()), ("level A", false));
}

#[test]
#[ignore]
fn winning_leads_to_the_ending_and_the_title() {
    let mut p = Player::new("won");
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.hire();
    p.game.press(Key::Skip(-1));
    assert_eq!(p.at(), "level P");
    p.wait(60);
    p.game.end(true);
    p.wait(160);
    assert_eq!(p.at(), "ending");
    // Eyes and mouth at work in each sentence, then he goes.
    for (n, ticks) in [50, 80, 130, 125].into_iter().enumerate() {
        p.wait(ticks);
        p.shot(&format!("f_end{n}"));
    }
    p.wait(150);
    p.shot("f_end4");
    p.wait(300);
    p.shot("f_end5");
    p.wait(2000);
    assert_eq!(p.at(), "title");
}

#[test]
#[ignore]
fn a_second_person_joins_while_hiring() {
    let mut p = Player::new("join");
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.press(FIRE);
    p.press(FIRE);
    p.game.press(Key::Start(Device::Pad(2), Some(1)));
    assert!(p.game.seats.any());
    p.press(FIRE);
    p.press(FIRE);
    assert_eq!(p.at(), "hire", "the second pick is not the first player's");
    p.wait(30);
    p.game.tick(&[NOTHING, FIRE]).unwrap();
    p.press(FIRE);
    assert_eq!(p.at(), "level A");
    p.game.press(Key::Lost(2));
    assert_eq!((p.at().as_str(), p.game.seats.any()), ("level A", false));
}

#[test]
#[ignore]
fn no_place_to_save_is_no_reason_to_stop() {
    let mut p = Player::new("nowhere");
    std::fs::write(&p.dir, "in the way").unwrap();
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.hire();
    p.wait(60);
    p.shot("f_note");
    assert_eq!(p.at(), "level A");
    p.game.press(Key::Skip(1));
    assert_eq!(p.at(), "level B");
    let _ = std::fs::remove_file(&p.dir);
}

#[test]
#[ignore]
fn a_fourth_game_asks_which_to_replace() {
    let mut p = Player::new("full");
    p.game.press(Key::Escape);
    for n in 0..4 {
        // The menu points at "continue" once there is something to continue.
        p.press(FIRE);
        if n > 0 {
            p.press(Input { walk: Some(Dir8::N), ..NOTHING });
            p.press(FIRE);
        } else {
            p.press(FIRE);
        }
        assert_eq!(p.at(), "menu Count");
        p.press(FIRE);
        assert_eq!((p.at().as_str(), p.game.pointed().as_deref()), ("menu Level", Some("NORMAL")));
        p.press(FIRE);
        if n == 3 {
            assert_eq!(p.at(), "menu Replace");
            p.press(FIRE);
        }
        assert_eq!(p.at(), "hire", "{n}");
        p.hire();
        assert_eq!(p.at(), "level A");
        p.game.press(Key::Pause);
        p.press(DOWN);
        p.press(DOWN);
        p.press(FIRE);
        p.game.press(Key::Escape);
        p.game = Player::open(&p.dir);
        p.game.press(Key::Escape);
    }
}

impl Player {
    fn hold(&mut self, input: Input, ticks: u32) {
        for _ in 0..ticks {
            self.game.tick(&[input, NOTHING]).unwrap();
        }
    }

    /// On level A, just begun, with something to spend.
    fn playing(tag: &str) -> Player {
        let mut p = Player::new(tag);
        p.game.press(Key::Escape);
        p.press(FIRE);
        p.press(FIRE);
        p.hire();
        p.game.press(Key::Skip(1));
        p.wait(80);
        p
    }
}

#[test]
#[ignore]
fn what_closes_a_menu_does_nothing_else() {
    let mut p = Player::playing("closes");
    p.game.press(Key::Pause);
    p.wait(20);
    // On the keyboard one key is both.
    const BOTH: Input = Input { special: true, ..BACK };
    p.hold(BOTH, 8);
    assert_eq!((p.at().as_str(), p.game.first().special), ("level B", 6));
    p.wait(1);
    p.hold(BOTH, 2);
    assert_eq!(p.game.first().special, 5, "but the next press counts");
    p.game.press(Key::Finish);
    p.wait(60);
    p.press(FIRE);
    p.wait(40);
    for input in [FIRE, BACK] {
        p.game.press(Key::Pause);
        p.wait(20);
        p.hold(input, 8);
        assert_eq!((p.at().as_str(), p.game.shopping()), ("after B", Some((0, 500))));
        p.wait(5);
    }
}

#[test]
#[ignore]
fn a_direction_held_from_before_moves_nothing() {
    let mut p = Player::playing("stick");
    p.hold(DOWN, 10);
    p.game.press(Key::Pause);
    p.hold(DOWN, 60);
    p.press(FIRE);
    p.wait(3);
    assert_eq!(p.at(), "level B");
    p.game.end(false);
    p.hold(DOWN, 200);
    p.hold(Input { fire: true, ..DOWN }, 1);
    assert_eq!((p.at().as_str(), p.game.lost()), ("level B", false), "that was: try again");
}

#[test]
#[ignore]
fn the_end_of_a_game_always_offers_its_choices() {
    let mut p = Player::playing("dead");
    p.game.end(false);
    p.wait(120);
    for key in [Key::Pause, Key::Escape, Key::Menu] {
        p.game.press(key);
        assert_eq!(p.at(), "paused B", "{key:?}");
    }
}

#[test]
#[ignore]
fn a_save_that_cannot_be_read_is_not_written_over() {
    let mut p = Player::new("strange");
    std::fs::create_dir_all(&p.dir).unwrap();
    let path = p.dir.join("save1.txt");
    std::fs::write(&path, "chaos-engine-save 9\n").unwrap();
    p.game = Player::open(&p.dir);
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.shot("f_strange");
    p.press(FIRE);
    p.hire();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "chaos-engine-save 9\n");
    assert!(p.dir.join("save2.txt").exists());
}

#[test]
#[ignore]
fn start_and_enter_answer_the_front_screens() {
    for device in [Device::Pad(1), Device::Keyboard] {
        let mut p = Player::new(if device == Device::Keyboard { "enter" } else { "start" });
        let first = (device != Device::Keyboard).then_some(1);
        for place in ["title", "menu Main", "menu Count", "menu Level", "hire", "hire", "hire", "level A"] {
            p.game.press(Key::Start(device, first));
            p.wait(20);
            assert_eq!(p.at(), place);
        }
        assert!(!p.game.seats.any());
        // In a menu over the game it chooses, and nobody joins by that.
        p.game.press(Key::Pause);
        p.wait(20);
        p.game.press(Key::Start(Device::Pad(2), Some(1)));
        p.wait(3);
        assert_eq!((p.at().as_str(), p.game.seats.any()), ("level A", false));
    }
}

#[test]
#[ignore]
fn skipping_for_a_test_leaves_the_save_alone() {
    let p = Player::playing("skip");
    assert!(std::fs::read_to_string(p.dir.join("save1.txt")).unwrap().contains("level A"));
}

impl Player {
    /// Orders for music and effects since the last time, without the volumes.
    fn said(&mut self) -> Vec<String> {
        self.game.said().into_iter().filter(|s| !s.starts_with("volumes")).collect()
    }
}

#[test]
#[ignore]
fn music_goes_with_what_is_shown() {
    if std::env::var_os("CHAOS_DISC").is_none() {
        println!("CHAOS_DISC is not set");
        return;
    }
    let mut p = Player::new("music");
    p.wait(100);
    assert_eq!(p.said(), ["quiet", "song None Now", "track Some(2)"]);
    // Skipped, the voice stops with it.
    p.press(FIRE);
    assert_eq!(p.said(), ["quiet", "song None Now", "track Some(4)"]);
    p.press(FIRE);
    p.press(DOWN);
    p.press(FIRE);
    p.press(BACK);
    assert_eq!((p.at().as_str(), p.said().len()), ("menu Main", 0));
    p.press(FIRE);
    p.press(FIRE);
    p.press(FIRE);
    assert_eq!(p.at(), "hire");
    p.wait(1);
    assert_eq!(p.said(), ["song None Now", "track Some(3)"]);
    p.hire();
    p.wait(1);
    let level = p.said();
    assert_eq!(level[0], "quiet");
    assert!(level[1].starts_with("song Some(") && level[1].ends_with("Rising(64)") && level[2].starts_with("track"), "{level:?}");
    p.wait(60);
    p.said();
    // Paused, and gone on with.
    p.game.press(Key::Pause);
    p.wait(2);
    p.game.press(Key::Pause);
    p.wait(2);
    assert_eq!(p.said(), ["hush true", "hush false"]);
    // From the pause to the start of the level again.
    p.game.press(Key::Pause);
    p.press(DOWN);
    p.press(FIRE);
    p.wait(1);
    assert_eq!(p.said()[..4], [vec!["hush true".to_owned()], vec!["hush false".to_owned()], level[..2].to_vec()].concat());
    p.game.press(Key::Finish);
    p.wait(2);
    assert_eq!(p.said(), ["effect 63", "song None Now", "track Some(3)"], "level complete");
    p.wait(60);
    p.press(FIRE);
    assert_eq!(p.at(), "level B");
    assert!(p.said().iter().any(|s| s.ends_with("Rising(64)")));
    p.wait(60);
    p.said();
    p.game.end(true);
    p.wait(200);
    assert_eq!(p.at(), "ending");
    // What blew up with him is still heard.
    assert_eq!(p.said(), ["song None Now", "track None", "quiet", "track None", "song Some(19) Now"]);
    p.wait(1000);
    assert_eq!(p.said(), ["quiet", "song Some(20) Now"]);
}

#[test]
#[ignore]
fn effects_and_music_of_a_level() {
    let mut p = Player::new("effects");
    p.press(FIRE);
    p.press(FIRE);
    p.press(FIRE);
    p.hire();
    p.wait(60);
    p.said();
    let mut all = Vec::new();
    for t in 0..3000u32 {
        let way = Dir8::ALL[(t / 90 * 3 % 8) as usize];
        p.game.tick(&[Input { walk: Some(way), fire: true, ..NOTHING }, NOTHING]).unwrap();
        all.extend(p.said());
        if p.at() != "level A" {
            break;
        }
    }
    let count = |what: &str| all.iter().filter(|s| *s == what).count();
    assert!(count("effect 31") > 3 && count("effect 2") + count("effect 4") > 0, "{all:?}");
    // Each world's own sounds load, and every part of every level finds its music.
    for _ in 1..16 {
        p.game.press(Key::Skip(1));
        p.wait(60);
        let said = p.said();
        assert!(said.iter().any(|s| s.starts_with("song Some(") && s.ends_with("Rising(64)")), "{} {said:?}", p.at());
    }
}

#[test]
#[ignore]
fn volumes_change_on_the_page_of_options() {
    let mut p = Player::new("volumes");
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(DOWN);
    p.press(DOWN);
    p.press(FIRE);
    p.press(DOWN);
    p.shot("f_volumes");
    let (east, west) = (Input { walk: Some(Dir8::E), ..NOTHING }, Input { walk: Some(Dir8::W), ..NOTHING });
    p.game.said();
    for _ in 0..4 {
        p.press(east);
    }
    assert_eq!((p.game.options.music, p.game.options.effects), (10, 8));
    assert_eq!(p.game.said(), ["volumes 0.81 0.64", "volumes 1.00 0.64"]);
    p.press(FIRE);
    assert_eq!(p.game.options.music, 0);
    p.press(DOWN);
    p.press(west);
    assert_eq!(p.game.options.effects, 7);
    assert_eq!(p.game.said().last().unwrap(), "effect 32");
    p.game.press(Key::Mute);
    assert_eq!(p.game.said(), ["volumes 0.00 0.00"]);
    let kept = Player::open(&p.dir).options;
    assert_eq!((kept.music, kept.effects), (0, 7));
}

#[test]
#[ignore]
fn a_held_direction_runs_through_the_volumes() {
    let mut p = Player::new("held");
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(DOWN);
    p.press(DOWN);
    p.press(FIRE);
    p.press(DOWN);
    p.wait(20);
    for _ in 0..70 {
        p.game.tick(&[Input { walk: Some(Dir8::W), ..NOTHING }, NOTHING]).unwrap();
    }
    assert_eq!(p.game.options.music, 0);
    // And quick taps all count.
    for _ in 0..4 {
        p.wait(3);
        for _ in 0..3 {
            p.game.tick(&[Input { walk: Some(Dir8::E), ..NOTHING }, NOTHING]).unwrap();
        }
    }
    assert_eq!(p.game.options.music, 4);
}

#[test]
#[ignore]
fn a_level_has_the_shape_that_is_chosen() {
    let mut p = Player::new("shape");
    let (deck, monitor) = ((1280, 800), (1920, 1080));
    let at_deck = |p: &mut Player| p.game.draw(deck, &mut p.frame).size;
    p.game.press(Key::Escape);
    p.press(FIRE);
    let mut shapes = Vec::new();
    for _ in 0..3 {
        p.press(DOWN);
        p.press(DOWN);
        p.press(FIRE);
        for _ in 0..4 {
            p.press(DOWN);
        }
        shapes.push(p.game.pointed().unwrap());
        p.press(FIRE);
        p.press(BACK);
    }
    assert_eq!(shapes, ["LEVELS FIT WINDOW", "LEVELS 16 BY 9", "LEVELS 16 BY 10"]);
    // Menus and what comes before a level fill the smaller screen.
    assert_eq!(at_deck(&mut p), (320, 200));
    p.press(FIRE);
    p.shot("w_count");
    p.press(FIRE);
    p.press(FIRE);
    assert_eq!(p.at(), "hire");
    p.shot("w_hire");
    p.wait(30);
    p.game.tick(&[Input { switch: true, ..NOTHING }, NOTHING]).unwrap();
    p.shot("w_about");
    p.hire();
    p.wait(20);
    p.shot("w_ready");
    p.press(FIRE);
    assert!(!p.game.waits() && p.game.said().contains(&"effect 62".to_owned()), "players activated");
    p.wait(100);
    for (shape, sizes) in [(Shape::Auto, [(427, 267), (480, 270)]), (Shape::Wide, [(427, 240), (480, 270)]), (Shape::Tall, [(427, 267), (432, 270)])] {
        p.game.options.shape = shape;
        assert_eq!([deck, monitor].map(|w| p.game.draw(w, &mut p.frame).size), sizes);
        assert_eq!(p.frame.pixels.len(), p.frame.width * p.frame.height);
    }
    p.game.options.shape = Shape::Auto;
    // A note leaves the numbers above it alone.
    p.wait(1);
    let above = |p: &mut Player| {
        p.game.draw(deck, &mut p.frame);
        p.frame.pixels[..16 * p.frame.width].to_vec()
    };
    let before = above(&mut p);
    p.game.press(Key::Mute);
    assert!(before == above(&mut p));
    p.shot("w_note");
    p.game.press(Key::Mute);
    p.game.press(Key::Skip(1));
    for t in 0..700 {
        p.game.tick(&[Input { walk: Some(if t / 40 % 2 == 0 { Dir8::N } else { Dir8::NE }), ..FIRE }, NOTHING]).unwrap();
    }
    p.shot("w_level_deck");
    p.game.draw(monitor, &mut p.frame);
    p.keep("w_level_pc");
    p.game.press(Key::Pause);
    p.shot("w_pause");
    p.press(FIRE);
    p.game.press(Key::Finish);
    p.wait(80);
    p.shot("w_bonus");
    p.press(FIRE);
    p.wait(20);
    p.shot("w_shop");
}

/// With the pictures for three beside the game files, if CHAOS_SCREENS says where they are.
#[test]
#[ignore]
fn three_people_come_and_go() {
    let mut p = Player::new("three");
    if let Some(dir) = std::env::var_os("CHAOS_SCREENS") {
        p.game.three = crate::three::Three::find(&[PathBuf::from(dir)]);
        assert!(p.game.three.whole());
    }
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.press(DOWN);
    p.press(FIRE);
    p.press(FIRE);
    assert_eq!(p.at(), "hire");
    p.shot("t_hire0");
    p.game.press(Key::Start(Device::Pad(2), Some(1)));
    p.press(FIRE);
    p.wait(30);
    p.game.tick(&[NOTHING, FIRE]).unwrap();
    p.shot("t_hire2");
    // The first one picks for the computer, and begins.
    p.press(FIRE);
    p.shot("t_hire3");
    assert_eq!(p.at(), "hire");
    p.press(FIRE);
    assert_eq!(p.at(), "level A");
    let people = |p: &Player| p.game.controls().iter().filter(|c| **c == ce_sim::Control::Human).count();
    assert_eq!((people(&p), p.game.players().len()), (2, 3));
    p.wait(60);
    p.shot("t_level");
    p.game.press(Key::Start(Device::Keyboard, Some(1)));
    assert_eq!(people(&p), 3);
    p.game.press(Key::Lost(2));
    assert_eq!((people(&p), p.game.seats.owner(Device::Keyboard)), (2, 2));
    p.game.press(Key::Start(Device::Keyboard, Some(1)));
    assert_eq!(people(&p), 1);
    p.wait(100);
    p.shot("t_level_alone");
    p.game.press(Key::Skip(1));
    p.wait(60);
    p.game.press(Key::Finish);
    p.wait(80);
    p.shot("t_bonus");
    for turn in 0..3 {
        p.press(if turn == 0 { FIRE } else { BACK });
        assert_eq!(p.game.shopping().map(|s| s.0), Some(turn));
        p.shot(&format!("t_shop{turn}"));
    }
    p.press(BACK);
    assert_eq!(p.at(), "level C");
    // It was the shop that ended, so this level is kept, for three.
    p.game = Player::open(&p.dir);
    p.game.press(Key::Escape);
    p.press(FIRE);
    p.press(FIRE);
    p.shot("t_load");
    p.press(FIRE);
    assert_eq!((p.at().as_str(), p.game.players().len()), ("level C", 3));
}

#[test]
#[ignore]
fn at_get_ready_the_second_ones_start_begins_and_he_stays() {
    let mut p = Player::playing("second_ready");
    let his = Key::Start(Device::Pad(2), Some(1));
    p.game.press(his);
    assert!(p.game.seats.two());
    p.game.press(Key::Skip(1));
    p.wait(20);
    assert!(p.game.waits());
    p.game.press(his);
    p.wait(2);
    assert!(!p.game.waits() && p.game.seats.two());
}

#[test]
#[ignore]
fn every_level_says_its_name() {
    let mut p = Player::playing("names");
    p.game.press(Key::Skip(-1));
    for n in 0..16 {
        p.wait(2);
        assert!(p.game.waits());
        p.keep_in((1920, 1080), &format!("n_{n:02}"));
        // Start begins it, too.
        p.wait(20);
        p.game.press(Key::Start(Device::Pad(1), Some(1)));
        p.wait(2);
        assert!(!p.game.waits());
        p.game.press(Key::Skip(1));
    }
}

/// Pictures of what floats over a level, with the drawn frame if CHAOS_SCREENS says where it is.
#[test]
#[ignore]
fn three_with_their_frames() {
    let mut p = Player::new("frames");
    if let Some(dir) = std::env::var_os("CHAOS_SCREENS") {
        p.game.three = crate::three::Three::find(&[PathBuf::from(dir)]);
        assert!(p.game.three.hud.is_some());
    }
    p.game.press(Key::Escape);
    for input in [FIRE, FIRE, DOWN, FIRE, FIRE, FIRE, FIRE, FIRE, FIRE] {
        p.press(input);
    }
    assert_eq!(p.at(), "level A");
    for (n, name) in ["h_a", "h_b", "h_e"].iter().enumerate() {
        p.wait([200, 500, 500][n]);
        // Into whatever comes, so that somebody is hurt.
        for t in 0..900 {
            let walk = Some([ce_sim::Dir8::W, ce_sim::Dir8::N, ce_sim::Dir8::E, ce_sim::Dir8::N][t / 60 % 4]);
            p.game.tick(&[Input { walk, ..NOTHING }]).unwrap();
        }
        p.keep_in((1280, 800), &format!("{name}_deck"));
        p.keep_in((1920, 1080), &format!("{name}_wide"));
        p.game.press(Key::Skip([1, 4, 1][n]));
    }
    p.wait(100);
    p.keep_in((1280, 800), "h_last");
}

#[test]
#[ignore]
fn how_hard_is_asked_kept_and_shown() {
    let mut p = Player::new("hard");
    if let Some(dir) = std::env::var_os("CHAOS_SCREENS") {
        p.game.three = crate::three::Three::find(&[PathBuf::from(dir)]);
    }
    p.game.press(Key::Escape);
    p.press(FIRE);
    assert_eq!(p.at(), "menu Main");
    p.press(FIRE);
    p.press(FIRE);
    p.shot("d_level");
    // One up from normal.
    p.press(Input { walk: Some(ce_sim::Dir8::N), ..NOTHING });
    assert_eq!(p.game.pointed().as_deref(), Some("EASY"));
    for _ in 0..4 {
        p.press(FIRE);
    }
    assert_eq!(p.at(), "level A");
    p.wait(30);
    p.keep_in((1280, 800), "d_easy");
    p.game.press(Key::Menu);
    let text = std::fs::read_to_string(p.dir.join("save1.txt")).unwrap();
    assert!(text.contains("difficulty easy"));
    assert_eq!(Slots(Some(p.dir.clone())).read()[0], p.game.save_of(0));
    let mut p2 = Player::new("hard2");
    p2.game.press(Key::Escape);
    p2.press(FIRE);
    p2.press(DOWN);
    p2.press(DOWN);
    p2.press(FIRE);
    p2.shot("d_options");
    for name in ["i_play", "i_skip", "i_custom"] {
        (0..3).for_each(|_| p2.press(DOWN));
        p2.shot(name);
        p2.press(FIRE);
        (0..3).for_each(|_| p2.press(Input { walk: Some(ce_sim::Dir8::N), ..NOTHING }));
    }
    assert!(p2.game.options.intro == crate::save::Intro::Play);
    for _ in 0..5 {
        p2.press(DOWN);
    }
    assert_eq!(p2.game.pointed().as_deref(), Some("FIRE WHILE RUNNING"));
    p2.press(FIRE);
    assert!(p2.game.options.stand && p2.game.pointed().as_deref() == Some("STAND TO FIRE"));
    p2.shot("d_stand");
    p2.press(DOWN);
    p2.press(FIRE);
    assert_eq!(p2.at(), "menu Controls");
    p2.shot("d_controls");
}

/// With the option, whoever fires stands and turns; strafing holds even that.
#[test]
#[ignore]
fn as_in_the_original_nobody_runs_and_fires() {
    let mut p = Player::playing("stand");
    p.wait(20);
    p.press(FIRE);
    p.wait(20);
    let run = Input { walk: Some(ce_sim::Dir8::E), ..NOTHING };
    for stand in [false, true] {
        p.game.options.stand = stand;
        let at = |p: &Player| (p.game.first().body.x, p.game.first().body.y);
        let before = at(&p);
        for _ in 0..10 {
            p.game.tick(&[run]).unwrap();
        }
        assert_ne!(at(&p), before, "it runs without firing");
        for way in [ce_sim::Dir8::W, ce_sim::Dir8::S] {
            let before = at(&p);
            for _ in 0..10 {
                p.game.tick(&[Input { fire: true, walk: Some(way), ..NOTHING }]).unwrap();
            }
            assert_eq!((at(&p) == before, p.game.first().body.facing), (stand, way));
            assert!(p.game.first().firing);
        }
    }
}

impl Player {
    fn keep_in(&mut self, window: (u32, u32), name: &str) {
        let fit = self.game.draw(window, &mut self.frame);
        if self.frame.cards.is_empty() {
            return self.keep(name);
        }
        // As the window shows it.
        let (left, top, ..) = fit.place(window);
        let mut whole = Frame::new(window.0 as usize, window.1 as usize);
        for (n, pixel) in whole.pixels.iter_mut().enumerate() {
            let at = |n: usize, from: i32, scale: u32| (n as i32 - from) as usize / scale as usize;
            let (x, y) = (at(n % whole.width, left, fit.scale), at(n / whole.width, top, fit.scale));
            *pixel = self.frame.pixels[y * self.frame.width + x];
        }
        for card in &self.frame.cards {
            let (x, y, w, h) = crate::plate::place(card.player, &fit, window);
            for (n, c) in crate::plate::sized(card, (w, h)).into_iter().enumerate() {
                let under = &mut whole.pixels[(y as usize + n / w as usize) * window.0 as usize + x as usize + n % w as usize];
                let mix = |s: u32| ((c >> s & 0xFF) * (c >> 24) + (*under >> s & 0xFF) * (255 - (c >> 24))) / 255 << s;
                *under = mix(16) | mix(8) | mix(0);
            }
        }
        std::mem::swap(&mut self.frame, &mut whole);
        self.keep(name);
        self.frame = whole;
    }
}
