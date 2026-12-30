//! The whole game from the story to the credits, without any window: controls in, pictures out.

use crate::compose::{Frame, LOW, WIDTH};
use crate::hud;
use crate::online::entry::{Done, Entry, What};
use crate::online::lobby::{Deal, Lobby, Same, Step};
use crate::online::session::{Link, GIVE_UP};
use crate::online::together::{Parted, Together};
use crate::scale::{self, Fit, Shape};
use crate::save::{Intro, Options, Place, Save, Slots, LOUDEST, SLOTS};
use crate::scene::{Library, Scene, WHITE};
use crate::screens::{self, NAMES};
use crate::seats::{Device, Seats};
use crate::show::{Finale, Story};
use crate::sound::{Now, Sound};
use crate::text::{self, Small};
use crate::three::Three;
use ce_data::shop::Art;
use ce_data::story::{Menu, Painting};
use ce_data::{GameData, CHARACTERS};
use ce_sim::menu::{Choice, Line, List};
use ce_sim::run::{self, End};
use ce_sim::{Control, Difficulty, Few, Hire, Input, Kit, Noise, Press, Run, Stock};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

type Error = Box<dyn std::error::Error>;

/// The part of a level that the original shows at once.
const OLD_VIEW: (i32, i32) = (320, 232);
/// How long the ending shows before a button ends it.
const SEEN_TICKS: u32 = 50;
/// Ticks in which leaving has to be asked for twice.
const SURE_TICKS: u32 = 150;
/// How long a note stays.
const NOTE_TICKS: u32 = 200;
const PALE: u32 = 0xF0_D8_A0;
/// As the original showed them while it loaded; the files of this version do not have them.
const WORLDS: [&str; 4] = ["THE FOREST", "THE WORKSHOPS", "FORTESQUE MANSION", "THE CELLARS"];
const LEVELS: [&str; 16] = [
    "THE BEGINNING",
    "MUD RIVERS",
    "RINGS",
    "THE ROCKIES",
    "MAZE",
    "TRAPS",
    "STEAM",
    "QUARTERS",
    "THE PITS",
    "CONFUSION",
    "REVERSE",
    "WAY OUT",
    "SEWER",
    "PUMP ROOM",
    "HALL OF MACHINES",
    "TIME FOR CHAOS",
];
const HOW_HARD: [&str; 3] = ["EASY", "NORMAL", "HARD"];

const CONTROLS: [(&str, &str); 14] = [
    ("RUN", "LEFT STICK / ARROWS"),
    ("AIM", "RIGHT STICK"),
    ("FIRE", "R2 OR A / Z"),
    ("STRAFE", "HOLD L2 / X"),
    ("USE SPECIAL", "R1 OR X / A"),
    ("NEXT SPECIAL", "L1 OR Y / S"),
    ("PARTNER 1", "PAD UP USE, LEFT NEXT"),
    ("PARTNER 2", "PAD DOWN USE, RIGHT NEXT"),
    ("ON KEYBOARD", "I, J AND K, L"),
    ("MENUS: BACK", "B / ESC"),
    ("ABOUT HIM", "HOLD Y / S IN HIRING"),
    ("PAUSE", "START / P"),
    ("JOIN, LEAVE", "OWN START / ENTER"),
    ("WINDOW, MUTE", "F11, M"),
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
    /// Typed, where something is asked for.
    Letter(char),
    Erase,
    /// For testing: other levels, and the end of this one.
    Skip(i32),
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    /// How many characters.
    Count,
    /// How hard.
    Level,
    /// Which save to go on from, or to write over.
    Load,
    Replace,
    Options,
    Controls,
    Online,
}

/// A run through the game, and what goes with it on this machine.
struct Live {
    core: Core,
    /// Which player the first one at this machine is.
    me: usize,
    /// How many players of an online game have their place at this machine.
    here: usize,
    /// Whether the game is saved here: a guest's is not.
    owner: bool,
    /// Pressed, but not taken into an online game yet.
    pending: [Press; 2],
    /// The level that shows, and how many have begun.
    scene: Option<Rc<Scene>>,
    begun: u32,
    /// Whether "continue" would lead to this level.
    saved: bool,
}

enum Core {
    Here(Run),
    Together(Box<Together>),
}

impl Live {
    fn new(core: Core, me: usize, saved: bool) -> Live {
        let here = if let Core::Together(t) = &core { t.own().len() } else { 1 };
        Live { core, me, here, owner: me == 0, pending: Default::default(), scene: None, begun: 0, saved }
    }

    fn run(&self) -> &Run {
        match &self.core {
            Core::Here(run) => run,
            Core::Together(t) => t.run(),
        }
    }

    /// Unless it is shared with another machine.
    fn own(&mut self) -> Option<&mut Run> {
        if let Core::Here(run) = &mut self.core { Some(run) } else { None }
    }

    fn together(&self) -> Option<&Together> {
        if let Core::Together(t) = &self.core { Some(t) } else { None }
    }
}

enum Stage {
    Story(Box<Story>),
    Title,
    Menu(Page, List),
    Entry(Entry),
    Lobby(Box<Lobby>),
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
    /// Characters in the next new game.
    count: usize,
    difficulty: Difficulty,
    /// Screens that only a game of three has.
    pub three: Three,
    pub quit: bool,
    stage: Stage,
    /// Ticks in this stage; what blinks goes by it too.
    ticks: u32,
    note: Option<(String, u32)>,
    /// What everyone held on the last tick, for the screens that any button ends.
    held: bool,
    /// Somebody wants to read about the character they point at.
    about: bool,
    /// Start or Enter was pressed, which chooses in menus.
    confirm: bool,
    /// Where to find other players, and what of that is kept: not one from the command line.
    pub server: String,
    kept_server: String,
    /// The controller that player 1 would use.
    pub first_pad: Option<u32>,
    /// Whether what is being chosen is for playing online.
    hosting: bool,
    /// Leaving has been asked for once, and this many ticks are left to do it again.
    sure: u32,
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
            server: slots.server(),
            kept_server: slots.server(),
            first_pad: None,
            hosting: false,
            sure: 0,
            slots,
            sound,
            muted: false,
            visits: 0,
            slot: 0,
            options,
            seats: Seats::default(),
            count: 2,
            difficulty: Difficulty::Normal,
            three: Three::default(),
            quit: false,
            stage: Stage::Title,
            ticks: 0,
            note: None,
            held: true,
            about: false,
            confirm: false,
            library: Library::new(data.clone()),
            data,
        };
        if options.intro != Intro::Skip {
            let custom = options.intro == Intro::Custom;
            game.sound.use_custom(custom);
            let story = Story::new(game.data.story()?, game.sound.narration());
            game.go(Stage::Story(Box::new(story)));
            if custom && !game.sound.has_custom() {
                game.say("NO CUSTOM.MP3 FOUND: THE USUAL SOUND");
            } else if !custom && game.sound.narration().is_none() {
                game.say("NO DISC IMAGE FOUND: NO VOICE HERE");
            }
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

    fn page(&mut self, page: Page) {
        let lines = match page {
            Page::Main => {
                let saved = self.saves.iter().any(|s| matches!(s, Place::Saved(_)));
                let words = ["NEW GAME", "CONTINUE", "PLAY ONLINE", "OPTIONS", "QUIT"];
                words.map(|w| Line::new(w).open(w != "CONTINUE" || saved)).to_vec()
            }
            Page::Load => self
                .saves
                .iter()
                .enumerate()
                .map(|(n, place)| match place {
                    Place::Saved(s) if self.hosting && self.seats.two() && s.characters.len() < 3 => {
                        slot_line(n, place).with("FOR TWO ONLY: NO ROOM FOR A FRIEND").open(false)
                    }
                    _ => slot_line(n, place),
                })
                .collect(),
            Page::Replace => self.saves.iter().enumerate().map(|(n, place)| slot_line(n, place).open(true)).collect(),
            Page::Options => {
                let on = |on: bool| if on { "ON" } else { "OFF" };
                let full = on(self.options.full_screen);
                let volume = |what: &str, n: u8| Line::new(format!("{what} {n}")).with("LEFT AND RIGHT CHANGE IT");
                vec![
                    Line::new(format!("FULL SCREEN {full}")),
                    volume("MUSIC", self.options.music),
                    volume("EFFECTS", self.options.effects),
                    match self.options.intro {
                        Intro::Play => Line::new("INTRO PLAY").with("WHEN THE GAME STARTS"),
                        Intro::Skip => Line::new("INTRO DON'T PLAY").with("STRAIGHT TO THE TITLE"),
                        Intro::Custom if self.sound.has_custom() => Line::new("INTRO CUSTOM").with("WITH YOUR OWN MUSIC, CUSTOM.MP3"),
                        Intro::Custom => Line::new("INTRO CUSTOM").with("PUT CUSTOM.MP3 NEAR THE GAME FILES"),
                    },
                    Line::new(match self.options.shape {
                        Shape::Auto => "LEVELS FIT WINDOW",
                        Shape::Wide => "LEVELS 16 BY 9",
                        Shape::Tall => "LEVELS 16 BY 10",
                    }),
                    match self.options.stand {
                        false => Line::new("FIRE WHILE RUNNING").with("OR ONLY STANDING, AS IN THE ORIGINAL"),
                        true => Line::new("STAND TO FIRE").with("AS IN THE ORIGINAL"),
                    },
                    Line::new("CONTROLS"),
                    Line::new("BACK"),
                ]
            }
            Page::Controls => vec![Line::new("BACK")],
            Page::Count => vec![
                Line::new("TWO CHARACTERS").with("AS IN THE ORIGINAL"),
                Line::new("THREE CHARACTERS").with("MORE TREASURE, AND MORE MONSTERS"),
                Line::new("BACK"),
            ],
            Page::Level => {
                let what = ["LIVES ARE NEVER LOST, SLOWER MONSTERS", "AS IT IS MEANT TO BE", "MORE MONSTERS"];
                HOW_HARD.iter().zip(what).map(|(name, what)| Line::new(*name).with(what)).chain([Line::new("BACK")]).collect()
            }
            Page::Online => {
                self.seats.at_most(2);
                let two = self.seats.two();
                let saved = self.saves.iter().any(|s| matches!(s, Place::Saved(s) if !two || s.characters.len() > 2));
                let known = !self.server.is_empty();
                vec![
                    Line::new("HOST NEW GAME").open(known).with("YOU GET A CODE TO TELL YOUR FRIENDS"),
                    Line::new("HOST SAVED GAME").open(known && saved).with("YOU ARE PLAYER 1"),
                    Line::new("JOIN GAME").open(known).with("WITH THE CODE THAT YOUR FRIEND TELLS YOU"),
                    match two {
                        true => Line::new("TWO PLAYERS LOCAL").with("FIRE OR HIS START: PLAYER 2 LEAVES"),
                        false => Line::new("ONE PLAYER LOCAL").with("PLAYER 2: START, OR FIRE FOR KEYBOARD"),
                    }
                    .open(known),
                    Line::new("SERVER").with(if known { self.server.as_str() } else { "TYPE THE NAME OF A SERVER FIRST" }),
                    Line::new("BACK"),
                ]
            }
        };
        let mut list = List::new(lines);
        if page == Page::Main && self.saves.iter().any(|s| matches!(s, Place::Saved(_))) {
            list = list.at(1);
        }
        self.go(Stage::Menu(page, list));
    }

    fn set_options(&mut self) {
        if self.slots.set_options(self.options, &self.kept_server).is_err() {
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
                self.set_controls();
                self.online_again();
                // Someone else's going away stops nothing: the computer takes over.
                if theirs.is_none() {
                    self.pause();
                }
            }
            Key::Menu | Key::Pause | Key::Escape => match &mut self.stage {
                Stage::Run(live) => match live.own() {
                    Some(run) if run.play().is_some() => run.pause(),
                    Some(run) if key != Key::Pause => run.undo(),
                    Some(_) => {}
                    None => self.press_together(key),
                },
                _ if key == Key::Pause => {}
                Stage::Entry(_) | Stage::Lobby(_) => self.page(Page::Online),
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
                    let Some(run) = live.own() else {
                        return;
                    };
                    run.skip(steps, &self.library);
                    live.saved = false;
                }
                self.follow();
            }
            Key::Finish => {
                if let Stage::Run(live) = &mut self.stage {
                    if let Some(noise) = live.own().and_then(Run::finish) {
                        self.hear(&[noise]);
                    }
                }
            }
            Key::Letter(c) => {
                if let Stage::Entry(entry) = &mut self.stage {
                    entry.letter(c);
                }
            }
            Key::Erase => {
                if let Stage::Entry(entry) = &mut self.stage {
                    entry.erase();
                }
            }
        }
    }

    /// Whether a level shows that has not begun.
    #[cfg(test)]
    pub fn waits(&self) -> bool {
        matches!(&self.stage, Stage::Run(live) if live.run().play().is_some_and(|p| p.waits && p.pause.is_none()))
    }

    /// Whether letters are being typed, so that they mean nothing else.
    pub fn typing(&self) -> bool {
        matches!(self.stage, Stage::Entry(_))
    }

    /// Everything that is there goes, and this comes instead.
    pub fn paste(&mut self, text: &str) {
        if let Stage::Entry(entry) = &mut self.stage {
            entry.paste(text);
        }
    }

    /// In an online game, what is pressed goes into it with the next tick.
    fn press_together(&mut self, key: Key) {
        let Stage::Run(live) = &mut self.stage else {
            return;
        };
        let Some(together) = live.together() else {
            return;
        };
        let over = matches!(together.run().stage(), run::Stage::Over(_));
        let waits = together.link() != Link::Good || over;
        let elsewhere = matches!(together.run().stage(), run::Stage::Hire(h) if !(live.me..live.me + live.here).contains(&h.driver()));
        let playing = together.run().play().is_some();
        if key == Key::Pause {
            live.pending[0].pause |= playing;
        } else if waits || elsewhere {
            // Nothing that is pressed here has any effect: this is the way out.
            if self.sure > 0 {
                self.page(Page::Main);
            } else {
                self.sure = SURE_TICKS;
                self.say("PRESS AGAIN TO LEAVE THE GAME");
            }
        } else if playing {
            live.pending[0].pause = true;
        } else {
            live.pending.iter_mut().for_each(|p| p.undo = true);
        }
    }

    fn start(&mut self, device: Device, first: Option<u32>) {
        if let Stage::Run(live) = &self.stage {
            if live.together().is_some() && live.here == 1 {
                let going = live.run().play().is_some_and(|p| p.pause.is_none() && p.between.is_none() && !p.waits);
                if going && device != Device::Keyboard {
                    self.press(Key::Pause);
                } else {
                    self.confirm = true;
                }
                return;
            }
        }
        // Of an online game only the places at this machine can be taken.
        let count = match &self.stage {
            Stage::Run(live) if live.together().is_some() => live.here,
            Stage::Run(live) => live.run().controls().len(),
            _ => 2,
        };
        let may_join = match &self.stage {
            Stage::Menu(page, _) => *page == Page::Online,
            // His controller may have dropped out while they wait.
            Stage::Lobby(lobby) => !lobby.news().1,
            _ => false,
        };
        if may_join && device != Device::Keyboard && self.seats.toggle(device, first, count).is_some() {
            return self.online_again();
        }
        let playing = matches!(&self.stage, Stage::Run(live) if live.run().play().is_some());
        let joins = matches!(&self.stage, Stage::Run(live) if live.run().play().is_none_or(|p| p.pause.is_none()));
        let pauses = match device {
            Device::Pad(id) => self.seats.pauses(id, first, count),
            Device::Keyboard => false,
        };
        // At "GET READY" it is a button like any other.
        let waits = matches!(&self.stage, Stage::Run(live) if live.run().play().is_some_and(|p| p.waits));
        if joins && pauses && playing && !waits {
            self.press(Key::Pause);
        } else if let Some((who, there)) = (joins && !(waits && (pauses || self.seats.owner(device) > 0))).then(|| self.seats.toggle(device, first, count)).flatten() {
            self.set_controls();
            if matches!(&self.stage, Stage::Run(live) if live.together().is_some()) {
                // The others hear of it, too: it is said once it is so.
                return;
            }
            // The first one here need not be player 1 after an online game.
            let me = if let Stage::Run(live) = &self.stage { live.me } else { 0 };
            self.say(format!("PLAYER {} HAS {}", (who + me) % count + 1, if there { "JOINED" } else { "LEFT" }));
        } else {
            self.confirm = true;
        }
    }

    /// The page for online games says how many are here.
    fn online_again(&mut self) {
        if let Stage::Menu(Page::Online, list) = &self.stage {
            let line = list.cursor;
            self.page(Page::Online);
            if let Stage::Menu(_, list) = &mut self.stage {
                list.cursor = line;
            }
        }
    }

    /// Tells the run who has joined and who has left.
    fn set_controls(&mut self) {
        if let Stage::Run(live) = &mut self.stage {
            let me = live.me;
            if let Some(run) = live.own() {
                let now = run.controls();
                for (seat, &control) in self.seats.controls(now.len()).iter().enumerate() {
                    let i = (seat + me) % now.len();
                    if now[i] != control {
                        run.set_control(i, control);
                    }
                }
            }
        }
    }

    fn pause(&mut self) {
        if let Stage::Run(live) = &mut self.stage {
            if let Some(run) = live.own() {
                run.stop();
            } else if !self.paused() {
                self.press(Key::Pause);
            }
        }
    }

    fn back(&mut self, page: Page) {
        self.page(match page {
            Page::Controls => Page::Options,
            Page::Level if !(self.hosting && self.seats.two()) => Page::Count,
            Page::Count | Page::Level | Page::Load | Page::Replace if self.hosting => Page::Online,
            _ => Page::Main,
        });
    }

    /// One tick, with what each player does.
    pub fn tick(&mut self, inputs: &[Input]) -> Result<(), Error> {
        let stands = self.options.stand && matches!(self.stage, Stage::Run(_));
        let inputs: Vec<Input> = inputs.iter().map(|&i| if stands { standing(i) } else { i }).collect();
        let inputs = &inputs[..];
        // Nothing blinks while the game stands still.
        if !self.paused() {
            self.ticks = self.ticks.wrapping_add(1);
        }
        let confirm = std::mem::take(&mut self.confirm);
        self.sure = self.sure.saturating_sub(1);
        if let Some((_, left)) = &mut self.note {
            *left -= 1;
            self.note.take_if(|(_, left)| *left == 0);
        }
        self.about = inputs.iter().any(|i| i.switch);
        let any = inputs.iter().any(|i| i.fire || i.special || i.switch || i.back);
        let pressed = !std::mem::replace(&mut self.held, any) && any && self.ticks > 10 || confirm;
        // Anybody may answer a menu.
        let both = run::any_of(inputs);
        if let Stage::Lobby(lobby) = &mut self.stage {
            let over = lobby.news().1;
            let begin = pressed && !both.back;
            match lobby.poll(Instant::now(), begin, self.seats.two()) {
                Step::Ready(deal) => self.together(deal)?,
                Step::Going if pressed && (over || both.back) => self.page(Page::Online),
                Step::Going => {}
            }
        }
        match &mut self.stage {
            Stage::Lobby(_) => {}
            Stage::Entry(entry) => {
                let done = entry.step(&both).or((confirm && entry.full()).then_some(Done::Yes));
                match (done, entry.what) {
                    (Some(Done::Yes), What::Code) => {
                        let code = ce_net::code(entry.text());
                        self.lobby(code, None);
                    }
                    (Some(Done::Yes), What::Server) => {
                        self.server = entry.text().to_owned();
                        self.kept_server.clone_from(&self.server);
                        self.set_options();
                        self.page(Page::Online);
                    }
                    (Some(Done::Back), _) => self.page(Page::Online),
                    (None, _) => {}
                }
            }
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
                let press = |i: usize| {
                    let input = inputs.get(i).copied().unwrap_or_default();
                    Press { input, confirm, ..Press::default() }
                };
                let me = live.me;
                let Some(run) = live.own() else {
                    return self.tick_together([press(0), press(1)]);
                };
                let mut presses: Vec<Press> = (0..run.controls().len()).map(press).collect();
                presses.rotate_right(me);
                run.step(&presses, &self.library);
                let noises = run.noises().to_vec();
                self.follow();
                self.hear(&noises);
            }
        }
        self.sound.hush(self.paused());
        self.sound.follow(&self.data, self.now());
        Ok(())
    }

    /// One tick of an online game.
    fn tick_together(&mut self, mut presses: [Press; 2]) -> Result<(), Error> {
        let Stage::Run(live) = &mut self.stage else {
            return Ok(());
        };
        let Core::Together(together) = &mut live.core else {
            return Ok(());
        };
        for (press, pending) in presses.iter_mut().zip(&mut live.pending) {
            pending.confirm |= press.confirm;
            *press = Press { input: press.input, ..*pending };
        }
        if live.here > 1 {
            // Until the game knows it, too.
            let (there, known) = (self.seats.two(), together.run().controls()[live.me + 1] == Control::Human);
            (presses[1].gone, presses[1].back) = (known && !there, there && !known);
        }
        let (tick, parted) = together.tick(&presses[..live.here], &self.library);
        if tick.taken {
            live.pending = Default::default();
        }
        let owner = live.owner;
        self.follow();
        self.hear(&tick.noises);
        if let Some(start) = tick.begun.filter(|_| owner) {
            self.keep(start);
        }
        for (who, how) in tick.gone.iter().map(|&w| (w, "LEFT")).chain(tick.back.iter().map(|&w| (w, "JOINED"))) {
            self.say(format!("PLAYER {} HAS {how}", who + 1));
        }
        match parted {
            Some(how @ (Parted::Alone | Parted::LeftOut | Parted::Over)) => self.apart(how),
            Some(Parted::Left) => self.page(Page::Main),
            Some(Parted::Differ) => {
                self.page(Page::Main);
                self.say("THE GAMES DID NOT STAY THE SAME");
            }
            None => {}
        }
        self.sound.hush(self.paused());
        self.sound.follow(&self.data, self.now());
        Ok(())
    }

    /// The online game goes on as one at this machine.
    fn apart(&mut self, how: Parted) {
        let Stage::Run(live) = &mut self.stage else {
            return;
        };
        let Core::Together(together) = &live.core else {
            return;
        };
        let (mut run, me, others) = (together.run().clone(), live.me, together.others());
        run.at_one_machine();
        let over = matches!(run.stage(), run::Stage::Over(_));
        let left = matches!(run.stage(), run::Stage::Over(End::Left));
        live.core = Core::Here(run);
        self.set_controls();
        self.follow();
        if !over {
            self.say(match others[..] {
                _ if how == Parted::LeftOut => "THE OTHERS WENT ON WITHOUT YOU".into(),
                [one] => format!("PLAYER {} HAS LEFT", one + 1),
                _ => "THE OTHERS HAVE LEFT".into(),
            });
        } else if left && me > 0 {
            // Whoever chooses first can go back from there.
            self.say("SOMEBODY HAS ENDED THE GAME");
        }
    }

    /// Waits for the others, as the host or with his code.
    fn lobby(&mut self, code: Option<ce_net::Code>, save: Option<Save>) {
        // A guest hears from the host how hard it will be.
        let difficulty = if code.is_some() { Difficulty::Normal } else { self.difficulty };
        let same = self.data.sum().map(|data| Same { rules: crate::online::rules(), data });
        match same.map_err(Error::from).and_then(|same| Ok(Lobby::new(&self.server, code, save, save.map_or(self.count, |s| s.characters.len()), difficulty, self.seats.two(), same)?)) {
            Ok(lobby) => self.go(Stage::Lobby(Box::new(lobby))),
            Err(e) => {
                eprintln!("online: {e}");
                self.page(Page::Online);
                self.say("THERE IS NO NETWORK");
            }
        }
    }

    /// Everybody is there.
    fn together(&mut self, deal: Deal) -> Result<(), Error> {
        let Stage::Lobby(lobby) = &mut self.stage else {
            return Ok(());
        };
        let (machine, line) = (lobby.me(), lobby.hand_over());
        let own: Vec<usize> = (0..deal.homes.len()).filter(|&i| deal.homes[i] == Some(machine)).collect();
        let me = own.first().copied().unwrap_or(0);
        let turned_away = self.seats.two() && own.len() < 2;
        self.seats.at_most(own.len().max(1));
        let stock = self.stock.clone();
        let controls = Few::from_fn(deal.homes.len(), |i| if deal.homes[i].is_some() { Control::Human } else { Control::Partner });
        let run = match deal.save {
            Some(save) => Run::resume(save, controls, true, stock, &self.library),
            None => Run::hire(controls, true, stock).as_hard_as(deal.difficulty),
        };
        match Together::new(run, machine, &deal.homes, deal.delay, line) {
            Some(together) => {
                self.go(Stage::Run(Box::new(Live::new(Core::Together(Box::new(together)), me, deal.save.is_some()))));
                self.follow();
                if turned_away {
                    self.say("THERE WAS ONLY ROOM FOR ONE OF YOU");
                }
            }
            None => self.page(Page::Online),
        }
        Ok(())
    }

    fn paused(&self) -> bool {
        matches!(&self.stage, Stage::Run(live) if live.run().play().is_some_and(|p| p.pause.is_some()))
    }

    fn hear(&mut self, noises: &[Noise]) {
        if let Stage::Run(live) = &self.stage {
            if let Some(play) = live.run().play() {
                self.sound.hear(noises, &play.start.characters);
            }
        }
    }

    /// Catches up with the run: another level to show and to save, or its end.
    fn follow(&mut self) {
        let Stage::Run(live) = &mut self.stage else {
            return;
        };
        // An online one takes leave of the other machine first.
        if let Some(run::Stage::Over(end)) = live.own().map(|r| r.stage()) {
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
        let (run, together) = (live.run(), live.together().is_some());
        let begun = run.begun();
        let Some(play) = run.play().filter(|_| begun != live.begun) else {
            return;
        };
        // Which of the levels of an online game are certain, it says itself.
        let (start, fresh) = (play.start, play.fresh && live.owner && !together);
        live.begun = begun;
        self.visits += 1;
        self.ticks = 0;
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
            Stage::Title | Stage::Menu(..) | Stage::Entry(_) | Stage::Lobby(_) => Now::Title,
            Stage::Finale(finale) => finale.part(),
            Stage::Run(live) => match live.run().play() {
                Some(play) if play.between.is_none() && play.world.won() => Now::Silence,
                Some(play) if play.between.is_none() => {
                    // The original goes by the middle of its screen.
                    let (x, y) = play.world.view_of(OLD_VIEW);
                    let (x, y) = (x + OLD_VIEW.0 / 2, y + OLD_VIEW.1 / 2);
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
            (Page::Main | Page::Online, 0) => {
                self.hosting = page == Page::Online;
                // Two here and one elsewhere: that settles it.
                if self.hosting && self.seats.two() { self.of(3) } else { self.page(Page::Count) }
            }
            (Page::Count, 2) | (Page::Level, 3) => self.back(page),
            (Page::Level, _) => {
                self.difficulty = Difficulty::ALL[n];
                self.find_place();
            }
            (Page::Count, _) => self.of(2 + n),
            (Page::Main | Page::Online, 1) => {
                self.hosting = page == Page::Online;
                self.page(Page::Load);
            }
            (Page::Main, 2) => self.page(Page::Online),
            (Page::Main, 3) => self.page(Page::Options),
            (Page::Online, 2) => self.go(Stage::Entry(Entry::new(What::Code, ""))),
            (Page::Online, 3) => {
                // For whoever has no Start of his own.
                if self.seats.two() {
                    self.seats.at_most(1);
                } else if self.first_pad.is_none() || self.seats.toggle(Device::Keyboard, self.first_pad, 2).is_none() {
                    self.say("CONNECT A CONTROLLER FIRST");
                }
                self.online_again();
            }
            (Page::Online, 4) => self.go(Stage::Entry(Entry::new(What::Server, &self.server))),
            (Page::Main, _) => self.quit = true,
            (Page::Replace, n) => {
                self.slot = n;
                self.begin();
            }
            (Page::Load, n) => {
                if let Place::Saved(save) = self.saves[n] {
                    self.slot = n;
                    if self.hosting {
                        self.lobby(None, Some(save));
                        return Ok(());
                    }
                    self.seats.at_most(save.characters.len());
                    let run = Run::resume(save, self.seats.controls(save.characters.len()), false, self.stock.clone(), &self.library);
                    self.go(Stage::Run(Box::new(Live::new(Core::Here(run), 0, true))));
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
                self.options.intro = self.options.intro.next();
                self.set_options();
                self.options_at(3);
            }
            (Page::Options, 4) => {
                self.options.shape = self.options.shape.next();
                self.set_options();
                self.options_at(4);
            }
            (Page::Options, 5) => {
                self.options.stand = !self.options.stand;
                self.set_options();
                self.options_at(5);
            }
            (Page::Options, 6) => self.page(Page::Controls),
            (Page::Options | Page::Controls | Page::Online, _) => self.back(page),
        }
        Ok(())
    }

    /// A new game of so many characters; how hard is still to be said.
    fn of(&mut self, count: usize) {
        self.count = count;
        self.page(Page::Level);
        if let Stage::Menu(_, list) = &mut self.stage {
            list.cursor = Difficulty::Normal as usize;
        }
    }

    /// In a free slot if there is one.
    fn find_place(&mut self) {
        match self.saves.iter().position(|s| *s == Place::Empty) {
            Some(free) => {
                self.slot = free;
                self.begin();
            }
            None => self.page(Page::Replace),
        }
    }

    /// A new game in the slot that has been chosen.
    fn begin(&mut self) {
        if self.hosting {
            return self.lobby(None, None);
        }
        self.seats.at_most(self.count);
        let run = Run::hire(self.seats.controls(self.count), false, self.stock.clone()).as_hard_as(self.difficulty);
        self.go(Stage::Run(Box::new(Live::new(Core::Here(run), 0, false))));
        if self.count > 2 && !self.three.whole() {
            self.say("SCREENS FOR THREE NOT FOUND");
        }
    }

    /// Draws what shows in a window of this size, and says how large.
    pub fn draw(&self, window: (u32, u32), out: &mut Frame) -> Fit {
        let level = scale::level(window, self.options.shape);
        self.show(level.size, out);
        out.whole();
        let shown = (out.width, out.height);
        if shown == level.size { level } else { scale::page(window, shown) }
    }

    fn show(&self, size: (usize, usize), out: &mut Frame) {
        match &self.stage {
            Stage::Story(story) => story.draw(&self.small, out),
            Stage::Finale(finale) => finale.draw(&self.small, out),
            Stage::Title => {
                screens::painting(&self.title, out);
                if self.ticks / 25 % 2 == 1 {
                    self.small.centred("PRESS FIRE OR START", 188, PALE, out);
                }
            }
            Stage::Menu(page, list) => {
                screens::painting(&self.menu.back, out);
                let top = if *page == Page::Controls {
                    screens::dim(out);
                    self.small.draw("CONTROLLER / KEYBOARD", (120, 6), 0x90_D0_F0, out);
                    for (n, (what, how)) in CONTROLS.iter().enumerate() {
                        self.small.draw(what, (8, 18 + 11 * n as i32), 0xFF_FFFF, out);
                        self.small.draw(how, (116, 18 + 11 * n as i32), PALE, out);
                    }
                    174
                } else {
                    100 - pace(list) * list.lines.len() as i32 / 2
                };
                let heading = match page {
                    Page::Replace => "NO FREE PLACE. WHICH GAME MAY GO?",
                    Page::Load => "GO ON FROM",
                    Page::Count => "THE COMPUTER PLAYS THE OTHERS",
                    Page::Level => "DIFFICULTY",
                    Page::Online => "TWO OR THREE PLAYERS",
                    _ => "",
                };
                self.small.centred(heading, 20, PALE, out);
                self.list(list, top, out);
            }
            Stage::Run(live) => self.draw_run(live, size, out),
            Stage::Entry(entry) => self.draw_entry(entry, out),
            Stage::Lobby(lobby) => self.draw_lobby(lobby, out),
        }
        if let Some((text, _)) = &self.note {
            out.top();
            // Over a level, nodes and treasure are at the very top.
            let over_level = (out.width, out.height) == size;
            self.small.centred(text, if over_level { 19 } else { 4 }, 0xFF_6040, out);
        }
    }

    fn draw_run(&self, live: &Live, size: (usize, usize), out: &mut Frame) {
        let (play, scene) = match (live.run().stage(), &live.scene) {
            (run::Stage::Hire(hire), _) => {
                self.draw_hire(hire, live.together().map(|_| live.me..live.me + live.here), out);
                return self.draw_link(live, out);
            }
            (run::Stage::Play(play), Some(scene)) => (play, scene),
            _ => {
                out.clear((WIDTH, LOW));
                return self.small.centred("ONE MOMENT", 96, PALE, out);
            }
        };
        let between = play.between.as_ref().map(|(it, _)| it);
        scene.draw(&play.world, &self.art, &self.three, between, self.ticks, size, out);
        out.page();
        if let Some(list) = &play.pause {
            screens::dim(out);
            if play.world.game_over() {
                hud::sign_at(&hud::game_over(), &WHITE, 40, out);
            }
            let mut list = list.clone();
            for line in list.lines.iter_mut().filter(|l| l.text == run::LEAVE) {
                let detail = if live.together().is_some() {
                    "THE OTHERS GO ON WITHOUT YOU"
                } else if !live.owner {
                    "ONLY THE HOST HAS THIS GAME SAVED"
                } else if !live.saved {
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
                hud::sign(&hud::game_over(), &WHITE, out);
            } else if play.waits {
                self.announce(play.start.level, scene, out);
                if live.together().is_some() {
                    let text = match live.here {
                        1 => format!("YOU ARE PLAYER {}, THE {}", live.me + 1, NAMES[play.start.characters[live.me]]),
                        _ => format!("YOU ARE PLAYERS {} AND {}", live.me + 1, live.me + 2),
                    };
                    self.small.centred(&text, 152, 0xFF_FFFF, out);
                }
            }
        }
        self.draw_link(live, out);
    }

    /// Which world and level this is, and that somebody has to begin.
    fn announce(&self, level: char, scene: &Scene, out: &mut Frame) {
        screens::dim(out);
        let n = (level as usize).saturating_sub('A' as usize).min(LEVELS.len() - 1);
        self.small.centred(&format!("WORLD {}", n / 4 + 1), 26, PALE, out);
        text::big(&self.menu, WORLDS[n / 4], 36, false, false, out);
        self.small.centred(&format!("LEVEL {}", n % 4 + 1), 62, PALE, out);
        text::big(&self.menu, LEVELS[n], 72, true, false, out);
        hud::sign_at(&scene.signs[0], &scene.signs_pal, 98, out);
        if self.ticks / 25 % 2 == 0 {
            self.small.centred("PRESS FIRE", 166, 0xFF_FFFF, out);
        }
    }

    /// What there is to say about the line to the other machine.
    fn draw_link(&self, live: &Live, out: &mut Frame) {
        let Some(together) = live.together() else {
            return;
        };
        out.page();
        match together.link() {
            Link::Starting => self.small.centred("STARTING", 120, PALE, out),
            Link::Settling => {
                screens::dim(out);
                self.small.centred("SOMEBODY HAS GONE. ONE MOMENT", 112, 0xFF_FFFF, out);
            }
            Link::Waiting(who, silent) => {
                screens::dim(out);
                self.small.centred(&format!("WAITING FOR {}", players(&together.at(who))), 112, 0xFF_FFFF, out);
                let left = GIVE_UP.saturating_sub(silent).as_secs();
                self.small.centred(&format!("THE COMPUTER TAKES OVER IN {left}"), 126, PALE, out);
            }
            Link::Good if together.poor() => self.small.centred("SLOW LINE", 30, 0xFF_6040, out),
            Link::Good => {}
        }
    }

    fn draw_entry(&self, entry: &Entry, out: &mut Frame) {
        screens::painting(&self.menu.back, out);
        screens::dim(out);
        out.page();
        let blink = self.ticks / 12 % 2 == 0;
        match entry.what {
            What::Code => {
                self.small.centred("THE CODE OF YOUR FRIEND'S GAME", 70, PALE, out);
                // A cell of three letters' width for each.
                for n in 0..ce_net::CODE {
                    let letter = entry.text().chars().nth(n);
                    let mut word = [' '; ce_net::CODE * 2 - 1];
                    word[n * 2] = letter.unwrap_or(' ');
                    let here = n == entry.cursor();
                    text::big(&self.menu, &word.iter().collect::<String>(), 108, here, false, out);
                    if letter.is_none() || here && blink {
                        let mut line = [' '; ce_net::CODE * 4 - 3];
                        line[n * 4] = '-';
                        self.small.centred(&line.iter().collect::<String>(), 128, if here { 0xFF_FFFF } else { PALE }, out);
                    }
                }
                self.small.centred("TYPE IT, OR UP AND DOWN FOR A LETTER", 170, PALE, out);
                self.small.centred("FIRE FOR THE NEXT ONE. ESC OR B: BACK", 184, PALE, out);
            }
            What::Server => {
                self.small.centred("THE SERVER WHERE PLAYERS MEET", 70, PALE, out);
                self.small.centred(&format!("{}{}", entry.text(), if blink { "-" } else { " " }), 112, 0xFF_FFFF, out);
                self.small.centred("TYPE A NAME OR ADDRESS ON THE KEYBOARD,", 156, PALE, out);
                self.small.centred("OR PASTE IT WITH CTRL AND V", 170, PALE, out);
                self.small.centred("ENTER: DONE. ESC: BACK", 184, PALE, out);
            }
        }
    }

    fn draw_lobby(&self, lobby: &Lobby, out: &mut Frame) {
        screens::painting(&self.menu.back, out);
        screens::dim(out);
        out.page();
        let (news, over) = lobby.news();
        if let Some(code) = lobby.code() {
            self.small.centred("TELL YOUR FRIENDS THIS CODE", 60, PALE, out);
            let wide: String = code.chars().flat_map(|c| [c, ' ']).collect();
            text::big(&self.menu, wide.trim_end(), 84, true, false, out);
        }
        let (there, begin) = lobby.there();
        if !over && lobby.difficulty() != Difficulty::Normal {
            self.small.centred(&format!("DIFFICULTY: {}", HOW_HARD[lobby.difficulty() as usize]), 40, PALE, out);
        }
        if !over && !there.is_empty() {
            let word = if there.len() > 1 { "ARE" } else { "IS" };
            self.small.centred(&format!("{} {word} HERE", players(&there)), 118, 0x90_D0_F0, out);
        }
        if !over && self.seats.two() {
            let own = lobby.own();
            let text = if own.len() > 1 { format!("YOU ARE {}", players(&own)) } else { "TWO PLAYERS LOCAL".into() };
            self.small.centred(&text, 132, 0x90_D0_F0, out);
        }
        if begin {
            self.small.centred("FIRE: BEGIN WITHOUT A THIRD PERSON", 164, PALE, out);
        }
        let dots = if over { 0 } else { (self.ticks / 20 % 4) as usize };
        self.small.centred(&format!("{news}{:<3}", ".".repeat(dots)), 150, 0xFF_FFFF, out);
        self.small.centred(if over { "ANY BUTTON: BACK" } else { "ESC OR B: BACK" }, 184, PALE, out);
    }

    fn list(&self, list: &List, top: i32, out: &mut Frame) {
        for (n, line) in list.lines.iter().enumerate() {
            text::big(&self.menu, &line.text, top + pace(list) * n as i32, n == list.cursor, !line.open, out);
        }
        if let Some(line) = list.lines.get(list.cursor) {
            self.small.centred(&line.detail, top + pace(list) * list.lines.len() as i32 + 6, PALE, out);
        }
    }

    /// `here`: which players sit here, if others are elsewhere.
    fn draw_hire(&self, hire: &Hire, here: Option<Range<usize>>, out: &mut Frame) {
        screens::hire(&self.art, &self.three, &self.hire, hire, &self.stock.kits, self.stock.lives, out);
        let full = hire.full();
        let mine = here.as_ref().is_none_or(|h| h.contains(&hire.driver()));
        let choose = |who: usize| format!("PLAYER {}: CHOOSE YOUR CHARACTER", who + 1);
        let ask: &str = &match hire.turn() {
            _ if !mine => format!("PLAYER {} IS CHOOSING", hire.driver() + 1),
            Some((_, Control::Human)) if here.is_some_and(|h| h.len() == 1) => "CHOOSE YOUR CHARACTER".into(),
            Some((who, Control::Human)) => choose(who),
            Some(_) => "NOW CHOOSE THE COMPUTER'S CHARACTER".into(),
            None => "FIRE TO BEGIN, B OR ESC TO GO BACK".into(),
        };
        let hint = !full && mine && self.ticks / 125 % 3 == 2;
        self.small.centred(if hint { "HOLD Y, OR S ON A KEYBOARD: ABOUT HIM" } else { ask }, 191, 0xFF_FFFF, out);
        if let Some(report) = self.reports.get(hire.cursor()).filter(|_| self.about && !full) {
            screens::dim(out);
            screens::dim(out);
            for (n, line) in text::wrap(&report.join(" "), 37).iter().enumerate() {
                self.small.centred(line, 60 + 12 * n as i32, 0xFF_FFFF, out);
            }
        }
    }
}

/// Whoever fires does not walk; the stick turns him instead.
fn standing(input: Input) -> Input {
    if input.fire { Input { walk: None, aim: input.aim.or(input.walk), ..input } } else { input }
}

/// One or two of them, in words.
fn players(which: &[usize]) -> String {
    let all: Vec<String> = which.iter().map(|n| (n + 1).to_string()).collect();
    format!("PLAYER{} {}", if all.len() > 1 { "S" } else { "" }, all.join(" AND "))
}

/// Lines from one choice to the next: closer together where there are many.
fn pace(list: &List) -> i32 {
    match list.lines.len() {
        0..=5 => 26,
        6 | 7 => 22,
        _ => 20,
    }
}

fn slot_line(n: usize, place: &Place) -> Line {
    match place {
        Place::Saved(s) => {
            let all: Vec<String> = s.characters.iter().zip(s.party.members.iter()).map(|(&c, m)| format!("{} {}", NAMES[c], m.lives)).collect();
            let detail = if all.len() > 2 { all.join(", ") } else { format!("{} LIVES", all.join(" / ")) };
            let difficulty = match s.party.difficulty {
                Difficulty::Normal => String::new(),
                other => format!(" {}", HOW_HARD[other as usize]),
            };
            Line::new(format!("{} LEVEL {}{difficulty}", n + 1, s.level)).with(detail)
        }
        Place::Empty => Line::new(format!("{} EMPTY", n + 1)).open(false),
        Place::Strange => Line::new(format!("{} UNREADABLE", n + 1)).with("THIS SAVE CANNOT BE READ").open(false),
    }
}

#[cfg(test)]
impl Game {
    pub fn save_of(&self, slot: usize) -> Place {
        self.saves[slot]
    }

    /// Where things stand, in words.
    pub fn place(&self) -> String {
        match &self.stage {
            Stage::Story(_) => "story".into(),
            Stage::Title => "title".into(),
            Stage::Menu(page, _) => format!("menu {page:?}"),
            Stage::Finale(_) => "ending".into(),
            Stage::Entry(e) => format!("entry {:?}", e.what),
            Stage::Lobby(l) => format!("lobby {}", l.news().0),
            Stage::Run(live) => match live.run().play() {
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
            live.own().expect("not online").end(won);
        }
    }

    fn play(&self) -> &run::Play {
        let Stage::Run(live) = &self.stage else { panic!("not playing") };
        live.run().play().expect("not playing")
    }

    pub fn noted(&self) -> Option<String> {
        self.note.as_ref().map(|n| n.0.clone())
    }

    /// The line of the menu that is pointed at.
    pub fn pointed(&self) -> Option<String> {
        let Stage::Menu(_, list) = &self.stage else { return None };
        Some(list.lines[list.cursor].text.clone())
    }

    pub fn code(&self) -> Option<String> {
        let Stage::Lobby(lobby) = &self.stage else { return None };
        lobby.code()
    }

    pub fn players(&self) -> &[ce_sim::Player] {
        self.play().world.players()
    }

    pub fn controls(&self) -> Vec<Control> {
        let Stage::Run(live) = &self.stage else { panic!("not playing") };
        live.run().controls().to_vec()
    }

    /// Whether the run is this machine's only.
    pub fn alone(&self) -> bool {
        matches!(&self.stage, Stage::Run(live) if live.together().is_none())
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
