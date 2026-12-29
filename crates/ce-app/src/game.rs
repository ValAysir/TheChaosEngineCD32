//! The whole game from the story to the credits, without any window: controls in, pictures out.

use crate::compose::{HEIGHT, WIDTH};
use crate::panel;
use crate::save::{Options, Place, Save, Slots, LOUDEST, SLOTS};
use crate::scene::{Library, Scene, WHITE};
use crate::screens::{self, NAMES};
use crate::seats::{Device, Seats};
use crate::show::{Finale, Story};
use crate::sound::{Now, Sound};
use crate::text::{self, Small};
use ce_data::shop::Art;
use ce_data::story::{Menu, Painting};
use ce_data::{GameData, CHARACTERS};
use ce_sim::menu::{Choice, Line, List};
use ce_sim::run::{self, End};
use ce_sim::{tuning, Control, Hire, Input, Kit, Noise, Press, Run, Stock};
use std::rc::Rc;
use std::sync::Arc;

type Error = Box<dyn std::error::Error>;

/// How long the ending shows before a button ends it.
const SEEN_TICKS: u32 = 50;
/// How long a note stays.
const NOTE_TICKS: u32 = 200;
const PALE: u32 = 0xF0_D8_A0;
const CONTROLS: [(&str, &str); 11] = [
    ("WALK", "LEFT STICK / ARROWS"),
    ("TURN", "RIGHT STICK"),
    ("FIRE", "R2 OR A / Z"),
    ("STRAFE", "L1 OR L2 / X"),
    ("ABILITY", "B / A"),
    ("NEXT ABILITY", "X / S"),
    ("PARTNER'S", "TAP R1 / TAP D"),
    ("HIS NEXT", "HOLD R1, X / HOLD D, S"),
    ("PAUSE", "START / P"),
    ("SECOND PLAYER", "HIS START / ENTER"),
    ("FULL SCREEN / MUTE", "F11 / M"),
];

/// What controllers and keyboard ask for besides moving and firing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    /// Start, or Enter; with the controller that player 1 would use.
    Start(Device, Option<u32>),
    /// Back, or R.
    Menu,
    Pause,
    Escape,
    /// A controller has gone.
    Lost(u32),
    FullScreen,
    Mute,
    /// For testing: other levels, and the end of this one.
    Skip(i32),
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    /// Which save to go on from, or to write over.
    Load,
    Replace,
    Options,
    Controls,
}

/// A run through the game, and what goes with it on this machine.
struct Live {
    run: Run,
    /// The level that shows, and how many have begun.
    scene: Option<Rc<Scene>>,
    begun: u32,
    /// Whether "continue" would lead to this level.
    saved: bool,
}

impl Live {
    fn new(run: Run, saved: bool) -> Live {
        Live { run, scene: None, begun: 0, saved }
    }
}

enum Stage {
    Story(Box<Story>),
    Title,
    Menu(Page, List),
    Run(Box<Live>),
    Finale(Box<Finale>),
}

pub struct Game {
    data: Rc<GameData>,
    library: Library,
    stock: Arc<Stock>,
    art: Art,
    small: Small,
    menu: Menu,
    title: Painting,
    hire: Painting,
    reports: Vec<Vec<String>>,
    slots: Slots,
    saves: [Place; SLOTS],
    sound: Sound,
    muted: bool,
    /// How many times a level has begun.
    visits: u32,
    slot: usize,
    pub options: Options,
    pub seats: Seats,
    pub quit: bool,
    stage: Stage,
    /// Ticks in this stage; what blinks goes by it too.
    ticks: u32,
    note: Option<(String, u32)>,
    /// What everyone held on the last tick, for the screens that any button ends.
    held: bool,
    /// Start or Enter was pressed, which chooses in menus.
    confirm: bool,
}

impl Game {
    pub fn new(data: GameData, slots: Slots, sound: Sound) -> Result<Game, Error> {
        let kit = |c: usize| -> Result<Kit, Error> {
            Ok(Kit { stamina: data.stamina(c)?, growth: data.growth(c)?, abilities: data.abilities(c)?, weapon: data.weapon(c)? })
        };
        let kits = [kit(0)?, kit(1)?, kit(2)?, kit(3)?, kit(4)?, kit(5)?];
        let reports: Result<_, _> = (0..CHARACTERS.len()).map(|c| data.report(c)).collect();
        let options = slots.options();
        let data = Rc::new(data);
        let mut game = Game {
            art: data.shop_art()?,
            small: Small(data.small_letters()?),
            menu: data.menu()?,
            title: data.title()?,
            hire: data.hire_screen()?,
            stock: Arc::new(Stock { kits, prices: data.prices()?, lives: data.first_lives()? }),
            reports: reports?,
            saves: slots.read(),
            slots,
            sound,
            muted: false,
            visits: 0,
            slot: 0,
            options,
            seats: Seats::default(),
            quit: false,
            stage: Stage::Title,
            ticks: 0,
            note: None,
            held: true,
            confirm: false,
            library: Library::new(data.clone()),
            data,
        };
        if options.story {
            let story = Story::new(game.data.story()?, game.sound.narration());
            game.go(Stage::Story(Box::new(story)));
        }
        game.sound.volumes(options, false);
        Ok(game)
    }

    fn go(&mut self, stage: Stage) {
        (self.stage, self.ticks, self.held, self.confirm) = (stage, 0, true, false);
    }

    fn say(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), NOTE_TICKS));
    }

    fn control(&self) -> Control {
        if self.seats.two_people() { Control::Human } else { Control::Partner }
    }

    fn page(&mut self, page: Page) {
        let lines = match page {
            Page::Main => {
                let saved = self.saves.iter().any(|s| matches!(s, Place::Saved(_)));
                let words = ["NEW GAME", "CONTINUE", "OPTIONS", "QUIT"];
                words.map(|w| Line::new(w).open(w != "CONTINUE" || saved)).to_vec()
            }
            Page::Load => self.saves.iter().enumerate().map(|(n, place)| slot_line(n, place)).collect(),
            Page::Replace => self.saves.iter().enumerate().map(|(n, place)| slot_line(n, place).open(true)).collect(),
            Page::Options => {
                let on = |on: bool| if on { "ON" } else { "OFF" };
                let (full, story) = (on(self.options.full_screen), on(self.options.story));
                let volume = |what: &str, n: u8| Line::new(format!("{what} {n}")).with("LEFT AND RIGHT CHANGE IT");
                vec![
                    Line::new(format!("FULL SCREEN {full}")),
                    volume("MUSIC", self.options.music),
                    volume("EFFECTS", self.options.effects),
                    Line::new(format!("STORY {story}")),
                    Line::new("CONTROLS"),
                    Line::new("BACK"),
                ]
            }
            Page::Controls => vec![Line::new("BACK")],
        };
        let mut list = List::new(lines);
        if page == Page::Main && self.saves.iter().any(|s| matches!(s, Place::Saved(_))) {
            list = list.at(1);
        }
        self.go(Stage::Menu(page, list));
    }

    fn set_options(&mut self) {
        if self.slots.set_options(self.options).is_err() {
            self.say("OPTIONS COULD NOT BE SAVED");
        }
    }

    pub fn press(&mut self, key: Key) {
        match key {
            Key::FullScreen => {
                self.options.full_screen = !self.options.full_screen;
                self.set_options();
                if matches!(self.stage, Stage::Menu(Page::Options, _)) {
                    self.page(Page::Options);
                }
            }
            Key::Mute => {
                self.muted = !self.muted;
                self.sound.volumes(self.options, self.muted);
                self.say(if self.muted { "SOUND OFF" } else { "SOUND ON" });
            }
            Key::Start(device, first) => self.start(device, first),
            Key::Lost(id) => {
                let theirs = self.seats.unplugged(id);
                self.set_control();
                // Someone else's going away stops nothing: the computer takes over.
                if !theirs {
                    self.pause();
                }
            }
            Key::Menu | Key::Pause | Key::Escape => match &mut self.stage {
                Stage::Run(live) => {
                    if live.run.play().is_some() {
                        live.run.pause();
                    } else if key != Key::Pause {
                        live.run.undo();
                    }
                }
                _ if key == Key::Pause => {}
                Stage::Menu(page, list) => {
                    let page = *page;
                    // On the first page there is only the way out.
                    if page == Page::Main { list.cursor = list.lines.len() - 1 } else { self.back(page) }
                }
                Stage::Story(_) | Stage::Finale(_) => self.go(Stage::Title),
                Stage::Title => self.page(Page::Main),
            },
            Key::Skip(steps) => {
                if let Stage::Run(live) = &mut self.stage {
                    live.run.skip(steps, &self.library);
                    live.saved = false;
                }
                self.follow();
            }
            Key::Finish => {
                if let Stage::Run(live) = &mut self.stage {
                    live.run.finish();
                }
            }
        }
    }

    fn start(&mut self, device: Device, first: Option<u32>) {
        let playing = matches!(&self.stage, Stage::Run(live) if live.run.play().is_some());
        let joins = matches!(&self.stage, Stage::Run(live) if live.run.play().is_none_or(|p| p.pause.is_none()));
        let pauses = match device {
            Device::Pad(id) => self.seats.pauses(id, first),
            Device::Keyboard => false,
        };
        if joins && pauses && playing {
            self.press(Key::Pause);
        } else if joins && self.seats.toggle(device, first) {
            self.set_control();
            self.say(if self.seats.two_people() { "PLAYER 2 HAS JOINED" } else { "PLAYER 2 HAS LEFT" });
        } else {
            self.confirm = true;
        }
    }

    fn set_control(&mut self) {
        let control = self.control();
        if let Stage::Run(live) = &mut self.stage {
            live.run.set_control(1, control);
        }
    }

    fn pause(&mut self) {
        if let Stage::Run(live) = &mut self.stage {
            live.run.stop();
        }
    }

    fn back(&mut self, page: Page) {
        self.page(if page == Page::Controls { Page::Options } else { Page::Main });
    }

    /// One tick. `ask` is the button for the computer's ability.
    pub fn tick(&mut self, inputs: &[Input; 2], ask: bool) -> Result<(), Error> {
        // Nothing blinks while the game stands still.
        if !self.paused() {
            self.ticks = self.ticks.wrapping_add(1);
        }
        let confirm = std::mem::take(&mut self.confirm);
        if let Some((_, left)) = &mut self.note {
            *left -= 1;
            self.note.take_if(|(_, left)| *left == 0);
        }
        let any = inputs.iter().any(|i| i.fire || i.special || i.switch);
        let pressed = !std::mem::replace(&mut self.held, any) && any && self.ticks > 10 || confirm;
        // Either person may answer a menu.
        let both = {
            let [a, b] = *inputs;
            Input { walk: a.walk.or(b.walk), aim: a.aim.or(b.aim), fire: a.fire || b.fire, special: a.special || b.special, ..Input::default() }
        };
        match &mut self.stage {
            Stage::Story(story) => {
                if !story.tick() || pressed {
                    self.go(Stage::Title);
                }
            }
            Stage::Finale(finale) => {
                if !finale.tick() || pressed && self.ticks > SEEN_TICKS {
                    self.go(Stage::Title);
                }
            }
            Stage::Title => {
                if pressed {
                    self.page(Page::Main);
                }
            }
            Stage::Menu(page, list) => {
                let page = *page;
                let choice = list.step(&both).or(list.confirm().filter(|_| confirm));
                let (line, side) = (list.cursor, list.sideways());
                match choice {
                    Some(Choice::Pick(n)) => self.picked(page, n)?,
                    Some(Choice::Back) => self.press(Key::Escape),
                    None if page == Page::Options && side != 0 => self.louder(line, side),
                    None => {}
                }
            }
            Stage::Run(live) => {
                // At one machine it does not matter who presses what is not on the sticks.
                let press = |i: usize| Press { input: inputs[i], ask, confirm, ..Press::default() };
                live.run.step(&[press(0), press(1)], &self.library);
                let noises = live.run.noises().to_vec();
                self.follow();
                self.hear(&noises);
            }
        }
        self.sound.hush(self.paused());
        self.sound.follow(&self.data, self.now());
        Ok(())
    }

    fn paused(&self) -> bool {
        matches!(&self.stage, Stage::Run(live) if live.run.play().is_some_and(|p| p.pause.is_some()))
    }

    fn hear(&mut self, noises: &[Noise]) {
        if let Stage::Run(live) = &self.stage {
            if let Some(play) = live.run.play() {
                self.sound.hear(noises, play.start.characters);
            }
        }
    }

    /// Catches up with the run: another level to show and to save, or its end.
    fn follow(&mut self) {
        let Stage::Run(live) = &mut self.stage else {
            return;
        };
        if let run::Stage::Over(end) = live.run.stage() {
            match end {
                End::Left => self.page(Page::Main),
                End::Broken => {
                    self.page(Page::Main);
                    self.say("THE LEVEL COULD NOT BE READ");
                }
                End::Won => match self.data.ending() {
                    Ok(ending) => self.go(Stage::Finale(Box::new(Finale::new(ending)))),
                    Err(e) => {
                        eprintln!("the ending: {e}");
                        self.go(Stage::Title);
                    }
                },
            }
            return;
        }
        let Some(play) = live.run.play().filter(|_| live.run.begun() != live.begun) else {
            return;
        };
        live.begun = live.run.begun();
        self.visits += 1;
        self.ticks = 0;
        let (start, fresh) = (play.start, play.fresh);
        let scene = self.library.scene(&start).ok();
        let shown = live.scene.as_ref().map(|s| (s.letter, s.characters));
        // The same level again is not another one.
        let new = shown != Some((start.level as u8, start.characters));
        live.scene = scene;
        if new {
            println!("level {}", start.level);
        }
        if fresh && new {
            self.keep(start);
        }
    }

    /// Saves the start of a level.
    fn keep(&mut self, save: Save) {
        let kept = self.slots.write(self.slot, &save);
        if let Stage::Run(live) = &mut self.stage {
            live.saved = kept.is_ok();
        }
        match kept {
            Ok(()) => self.saves[self.slot] = Place::Saved(save),
            Err(e) => {
                eprintln!("could not save: {e}");
                self.say("THE GAME COULD NOT BE SAVED");
            }
        }
    }

    /// What the music goes by.
    fn now(&self) -> Now {
        match &self.stage {
            Stage::Story(_) => Now::Story,
            Stage::Title | Stage::Menu(..) => Now::Title,
            Stage::Finale(finale) => finale.part(),
            Stage::Run(live) => match live.run.play() {
                Some(play) if play.between.is_none() && play.world.won() => Now::Silence,
                Some(play) if play.between.is_none() => {
                    let (x, y) = play.world.view();
                    let (x, y) = (x + tuning::VIEW.0 / 2, y + tuning::VIEW.1 / 2);
                    Now::Level { letter: play.start.level as u8, visit: self.visits, x, y }
                }
                _ => Now::Shop,
            },
        }
    }

    /// Changes the volume on this line of the options, if it is one.
    fn louder(&mut self, line: usize, by: i32) {
        let volume = match line {
            1 => &mut self.options.music,
            2 => &mut self.options.effects,
            _ => return,
        };
        let new = (i32::from(*volume) + by).clamp(0, LOUDEST.into()) as u8;
        if std::mem::replace(volume, new) == new {
            return;
        }
        self.muted = false;
        self.sound.volumes(self.options, false);
        if line == 2 {
            self.sound.sample(&self.data);
        }
        self.set_options();
        // The list stays, so that a held direction runs on.
        let (music, effects) = (self.options.music, self.options.effects);
        if let Stage::Menu(Page::Options, list) = &mut self.stage {
            list.lines[1].text = format!("MUSIC {music}");
            list.lines[2].text = format!("EFFECTS {effects}");
        }
    }

    /// The page of options as it is now, on the same line.
    fn options_at(&mut self, line: usize) {
        self.page(Page::Options);
        if let Stage::Menu(_, list) = &mut self.stage {
            list.cursor = line;
        }
    }

    fn picked(&mut self, page: Page, n: usize) -> Result<(), Error> {
        match (page, n) {
            (Page::Main, 0) => match self.saves.iter().position(|s| *s == Place::Empty) {
                Some(free) => {
                    self.slot = free;
                    self.begin();
                }
                None => self.page(Page::Replace),
            },
            (Page::Main, 1) => self.page(Page::Load),
            (Page::Main, 2) => self.page(Page::Options),
            (Page::Main, _) => self.quit = true,
            (Page::Replace, n) => {
                self.slot = n;
                self.begin();
            }
            (Page::Load, n) => {
                if let Place::Saved(save) = self.saves[n] {
                    self.slot = n;
                    let run = Run::resume(save, [Control::Human, self.control()], false, self.stock.clone(), &self.library);
                    self.go(Stage::Run(Box::new(Live::new(run, true))));
                    self.follow();
                }
            }
            (Page::Options, 0) => self.press(Key::FullScreen),
            (Page::Options, 1 | 2) => {
                // One up, and from the loudest round to nothing.
                let now = if n == 1 { self.options.music } else { self.options.effects };
                self.louder(n, if now == LOUDEST { -i32::from(LOUDEST) } else { 1 });
            }
            (Page::Options, 3) => {
                self.options.story = !self.options.story;
                self.set_options();
                self.options_at(3);
            }
            (Page::Options, 4) => self.page(Page::Controls),
            (Page::Options | Page::Controls, _) => self.back(page),
        }
        Ok(())
    }

    /// A new game in the slot that has been chosen.
    fn begin(&mut self) {
        let run = Run::hire([Control::Human, self.control()], false, self.stock.clone());
        self.go(Stage::Run(Box::new(Live::new(run, false))));
    }

    pub fn draw(&self, out: &mut [u32]) {
        match &self.stage {
            Stage::Story(story) => story.draw(&self.small, out),
            Stage::Finale(finale) => finale.draw(&self.small, out),
            Stage::Title => {
                screens::painting(&self.title, (0, 20), out);
                if self.ticks / 25 % 2 == 1 {
                    self.small.centred("PRESS FIRE OR START", 232, PALE, out);
                }
            }
            Stage::Menu(page, list) => {
                out.fill(0);
                screens::painting(&self.menu.back, (0, 28), out);
                let top = if *page == Page::Controls {
                    screens::dim(out);
                    self.small.draw("CONTROLLER / KEYBOARD", (136, 14), 0x90_D0_F0, out);
                    for (n, (what, how)) in CONTROLS.iter().enumerate() {
                        self.small.draw(what, (24, 36 + 14 * n as i32), 0xFF_FFFF, out);
                        self.small.draw(how, (136, 36 + 14 * n as i32), PALE, out);
                    }
                    208
                } else {
                    128 - 13 * list.lines.len() as i32
                };
                let heading = match page {
                    Page::Replace => "NO FREE PLACE. WHICH GAME MAY GO?",
                    Page::Load => "GO ON FROM",
                    _ => "",
                };
                self.small.centred(heading, 48, PALE, out);
                self.list(list, top, out);
            }
            Stage::Run(live) => self.draw_run(live, out),
        }
        if let Some((text, _)) = &self.note {
            self.small.centred(text, 4, 0xFF_6040, out);
        }
    }

    fn draw_run(&self, live: &Live, out: &mut [u32]) {
        let (play, scene) = match (live.run.stage(), &live.scene) {
            (run::Stage::Hire(hire), _) => return self.draw_hire(hire, out),
            (run::Stage::Play(play), Some(scene)) => (play, scene),
            _ => return out.fill(0),
        };
        let between = play.between.as_ref().map(|(it, _)| it);
        scene.draw(&play.world, &self.art, between, self.ticks, out);
        if let Some(list) = &play.pause {
            screens::dim(out);
            if play.world.game_over() {
                panel::sign_at(&panel::game_over(), &WHITE, 40, out);
            }
            let mut list = list.clone();
            for line in list.lines.iter_mut().filter(|l| l.text == run::LEAVE) {
                let detail = if !live.saved {
                    "THIS LEVEL COULD NOT BE SAVED"
                } else if between.is_some() {
                    "THIS LEVEL WILL HAVE TO BE PLAYED AGAIN"
                } else {
                    "CONTINUE BRINGS YOU BACK TO THIS LEVEL"
                };
                line.detail = detail.into();
            }
            self.list(&list, 90, out);
        } else if between.is_none() {
            if play.world.game_over() {
                panel::sign(&panel::game_over(), &WHITE, out);
            } else if play.ready > 0 {
                panel::sign(&scene.signs[0], &scene.signs_pal, out);
            }
        }
    }

    fn list(&self, list: &List, top: i32, out: &mut [u32]) {
        for (n, line) in list.lines.iter().enumerate() {
            text::big(&self.menu, &line.text, top + 26 * n as i32, n == list.cursor, !line.open, out);
        }
        if let Some(line) = list.lines.get(list.cursor) {
            self.small.centred(&line.detail, top + 26 * list.lines.len() as i32 + 8, PALE, out);
        }
    }

    fn draw_hire(&self, hire: &Hire, out: &mut [u32]) {
        screens::hire(&self.art, &self.hire, hire, &self.stock.kits, self.stock.lives, out);
        let full = hire.picks().len() == 2;
        let ask = match (hire.picks().len(), hire.driver()) {
            (0, _) => "PLAYER 1: CHOOSE YOUR CHARACTER",
            (1, 1) => "PLAYER 2: CHOOSE YOUR CHARACTER",
            (1, _) => "NOW CHOOSE THE COMPUTER'S CHARACTER",
            _ => "FIRE TO BEGIN, B OR ESC TO GO BACK",
        };
        self.small.centred(ask, 203, 0xFF_FFFF, out);
        let report = self.reports.get(hire.cursor()).filter(|_| !full).map(|r| r.join(" ")).unwrap_or_default();
        for (n, line) in text::wrap(&report, 39).iter().enumerate() {
            self.small.centred(line, 213 + 9 * n as i32, PALE, out);
        }
    }
}

fn slot_line(n: usize, place: &Place) -> Line {
    match place {
        Place::Saved(s) => {
            let [a, b] = s.characters.map(|c| NAMES[c]);
            let [x, y] = s.party.members.map(|m| m.lives);
            Line::new(format!("{} LEVEL {}", n + 1, s.level)).with(format!("{a} {x} / {b} {y} LIVES"))
        }
        Place::Empty => Line::new(format!("{} EMPTY", n + 1)).open(false),
        Place::Strange => Line::new(format!("{} UNREADABLE", n + 1)).with("THIS SAVE CANNOT BE READ").open(false),
    }
}

/// A blank picture of the right size.
pub fn blank() -> Vec<u32> {
    vec![0; WIDTH * HEIGHT]
}

#[cfg(test)]
impl Game {
    /// Where things stand, in words.
    pub fn place(&self) -> String {
        match &self.stage {
            Stage::Story(_) => "story".into(),
            Stage::Title => "title".into(),
            Stage::Menu(page, _) => format!("menu {page:?}"),
            Stage::Finale(_) => "ending".into(),
            Stage::Run(live) => match live.run.play() {
                None => "hire".into(),
                Some(p) => {
                    let what = if p.pause.is_some() { "paused" } else if p.between.is_some() { "after" } else { "level" };
                    format!("{what} {}", p.start.level)
                }
            },
        }
    }

    pub fn end(&mut self, won: bool) {
        if let Stage::Run(live) = &mut self.stage {
            live.run.end(won);
        }
    }

    fn play(&self) -> &run::Play {
        let Stage::Run(live) = &self.stage else { panic!("not playing") };
        live.run.play().expect("not playing")
    }

    /// The first player on the level.
    pub fn first(&self) -> &ce_sim::Player {
        &self.play().world.players()[0]
    }

    /// Whose turn it is in the shop, and the first one's money.
    pub fn shopping(&self) -> Option<(usize, u32)> {
        let it = &self.play().between.as_ref()?.0;
        let ce_sim::interlude::Phase::Shop(i) = it.phase() else { return None };
        Some((i, it.member(0).money))
    }

    /// What the sound was told since the last time.
    pub fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sound.said)
    }

    pub fn lost(&self) -> bool {
        self.play().world.game_over()
    }
}
