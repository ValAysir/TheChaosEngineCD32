//! The whole flow, on the real data.

use crate::game::{Game, Key};
use crate::save::Slots;
use crate::seats::Device;
use ce_data::GameData;
use ce_sim::{Dir8, Input};
use std::path::PathBuf;

const FIRE: Input = Input { walk: None, aim: None, fire: true, lock: false, special: false, switch: false };
const NOTHING: Input = Input { fire: false, ..FIRE };
const BACK: Input = Input { special: true, ..NOTHING };
const DOWN: Input = Input { walk: Some(Dir8::S), ..NOTHING };

struct Player {
    game: Game,
    dir: PathBuf,
    frame: Vec<u32>,
}

impl Player {
    fn new(tag: &str) -> Player {
        let dir = std::env::temp_dir().join(format!("ce-flow-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Player { game: Player::open(&dir), dir, frame: crate::game::blank() }
    }

    fn open(dir: &std::path::Path) -> Game {
        let data = std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA");
        Game::new(GameData::open(std::path::Path::new(&data)).unwrap(), Slots(Some(dir.to_owned()))).unwrap()
    }

    fn wait(&mut self, ticks: u32) {
        for t in 0..ticks {
            self.game.tick(&[NOTHING; 2], false).unwrap();
            if t % 20 == 0 {
                self.game.draw(&mut self.frame);
            }
        }
    }

    /// Lets everything go, then presses this.
    fn press(&mut self, input: Input) {
        self.wait(30);
        self.game.tick(&[input, NOTHING], false).unwrap();
        self.game.draw(&mut self.frame);
    }

    fn hire(&mut self) {
        for _ in 0..3 {
            self.press(FIRE);
        }
    }

    fn at(&self) -> String {
        self.game.place()
    }

    #[allow(dead_code)]
    fn shot(&mut self, name: &str) {
        use crate::compose::{HEIGHT, WIDTH};
        self.game.draw(&mut self.frame);
        let mut out = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        for p in &self.frame {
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
        p.press(FIRE);
        assert_eq!(p.at(), "menu Options");
        p.shot("f_options");
        p.press(DOWN);
        p.press(DOWN);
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
    p.game.lose();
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
    p.game.win();
    p.wait(160);
    assert_eq!(p.at(), "ending");
    for n in 0..4 {
        p.wait(200);
        p.shot(&format!("f_end{n}"));
    }
    p.wait(130);
    p.shot("f_end4");
    p.wait(500);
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
    p.game.press(Key::Start(Device::Pad(2), Some(1)));
    assert!(p.game.seats.two_people());
    p.press(FIRE);
    p.press(FIRE);
    assert_eq!(p.at(), "hire", "the second pick is not the first player's");
    p.wait(30);
    p.game.tick(&[NOTHING, FIRE], false).unwrap();
    p.press(FIRE);
    assert_eq!(p.at(), "level A");
    p.game.press(Key::Lost(2));
    assert_eq!((p.at().as_str(), p.game.seats.two_people()), ("level A", false));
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
