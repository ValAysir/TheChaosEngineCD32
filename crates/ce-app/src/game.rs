//! The whole game from the story to the credits, without any window: controls in, pictures out.

use crate::compose::{HEIGHT, WIDTH};
use crate::input::Orders;
use crate::menu::{Choice, Line, List};
use crate::panel;
use crate::save::{Options, Place, Save, Slots, LOUDEST, SLOTS};
use crate::scene::{Scene, WHITE};
use crate::screens::{self, NAMES};
use crate::seats::{Device, Seats};
use crate::show::{Finale, Story};
use crate::sound::{Now, Sound};
use crate::text::{self, Small};
use ce_data::contents::Exit;
use ce_data::shop::{Art, Prices};
use ce_data::story::{Menu, Painting};
use ce_data::{GameData, CHARACTERS};
use ce_sim::{partner, tuning, Control, Hire, Input, Interlude, Kit, World};

type Error = Box<dyn std::error::Error>;

/// How long "GET READY" stays, and the explosions after the last boss.
const READY_TICKS: u32 = 50;
const WON_TICKS: u32 = 150;
/// How long a note stays.
const NOTE_TICKS: u32 = 200;
/// Money for each on skipping a level.
const GIFT: u32 = 500;
/// Lines of the pause menu that do something.
const AGAIN: &str = "TRY AGAIN";
const RESTART: &str = "RESTART LEVEL";
const LEAVE: &str = "MAIN MENU";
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

struct Play {
    scene: Scene,
    world: World,
    /// The screens after a level, and where that led.
    between: Option<(Interlude, Exit)>,
    /// Ticks for which "GET READY" still holds everything up.
    ready: u32,
    /// Ticks since it was all over, one way or the other.
    over: u32,
    pause: Option<List>,
    orders: Orders,
    order: Input,
    /// Buttons of both players, and the one for the computer, that were held as a menu closed:
    /// they count again once they have been let go.
    muted: [bool; 3],
    /// Whether "continue" would lead to this level.
    saved: bool,
}

impl Play {
    fn resume(&mut self) {
        (self.pause, self.muted, self.orders, self.order) = (None, [true; 3], Orders::default(), Input::default());
    }

    fn mute(&mut self, inputs: &mut [Input; 2], ask: &mut bool) {
        for (input, muted) in inputs.iter_mut().zip(&mut self.muted) {
            *muted &= input.fire || input.special || input.switch;
            if *muted {
                (input.fire, input.special, input.switch) = (false, false, false);
            }
        }
        self.muted[2] &= *ask;
        *ask &= !self.muted[2];
    }
}

enum Stage {
    Story(Box<Story>),
    Title,
    Menu(Page, List),
    Hire(Hire),
    Play(Box<Play>),
    Finale(Box<Finale>),
}

pub struct Game {
    data: GameData,
    art: Art,
    prices: Prices,
    lives: u8,
    small: Small,
    menu: Menu,
    title: Painting,
    hire: Painting,
    kits: [Kit; 6],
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
        let mut game = Game {
            art: data.shop_art()?,
            prices: data.prices()?,
            lives: data.first_lives()?,
            small: Small(data.small_letters()?),
            menu: data.menu()?,
            title: data.title()?,
            hire: data.hire_screen()?,
            kits,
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
                Stage::Play(play) if play.pause.is_some() => {
                    // There is nothing to go back to once it is over.
                    if !play.world.game_over() {
                        play.resume();
                    }
                }
                Stage::Play(_) => self.pause(),
                _ if key == Key::Pause => {}
                Stage::Menu(page, list) => {
                    let page = *page;
                    // On the first page there is only the way out.
                    if page == Page::Main { list.cursor = list.lines.len() - 1 } else { self.back(page) }
                }
                Stage::Hire(hire) => hire.undo(),
                Stage::Story(_) | Stage::Finale(_) => self.go(Stage::Title),
                Stage::Title => self.page(Page::Main),
            },
            Key::Skip(steps) => self.skip(steps),
            Key::Finish => {
                let prices = self.prices;
                if let Stage::Play(play) = &mut self.stage {
                    let playing = play.between.is_none() && play.pause.is_none() && !play.world.game_over() && !play.world.won();
                    if playing && play.scene.letter < b'P' {
                        let exit = Exit { level: (play.scene.letter + 1) as char, entrance: 0 };
                        play.between = Some((Interlude::after(&play.world, play.scene.letter as char, prices), exit));
                    }
                }
            }
        }
    }

    fn start(&mut self, device: Device, first: Option<u32>) {
        let joins = match &self.stage {
            Stage::Play(play) => play.pause.is_none(),
            Stage::Hire(_) => true,
            _ => false,
        };
        let pauses = match device {
            Device::Pad(id) => self.seats.pauses(id, first),
            Device::Keyboard => false,
        };
        if joins && pauses && matches!(self.stage, Stage::Play(_)) {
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
        match &mut self.stage {
            Stage::Play(play) => {
                play.world.set_control(1, control);
                (play.orders, play.order) = Default::default();
                if let Some((it, _)) = &mut play.between {
                    it.set_control(1, control);
                }
            }
            Stage::Hire(hire) => hire.set_control(1, control),
            _ => {}
        }
    }

    fn pause(&mut self) {
        if let Stage::Play(play) = &mut self.stage {
            if !play.world.won() {
                let leave = Line::new(LEAVE).with(if !play.saved {
                    "THIS LEVEL COULD NOT BE SAVED"
                } else if play.between.is_some() {
                    "THIS LEVEL WILL HAVE TO BE PLAYED AGAIN"
                } else {
                    "CONTINUE BRINGS YOU BACK TO THIS LEVEL"
                });
                let lines = if play.world.game_over() {
                    vec![Line::new(AGAIN).with("FROM THE START OF THIS LEVEL"), leave]
                } else {
                    vec![Line::new("RESUME"), Line::new(RESTART).open(play.between.is_none()), leave]
                };
                let settle = if play.world.game_over() { 25 } else { 8 };
                play.pause = Some(List::new(lines).after(settle));
            }
        }
    }

    fn back(&mut self, page: Page) {
        self.page(if page == Page::Controls { Page::Options } else { Page::Main });
    }

    /// One tick. `ask` is the button for the computer's ability.
    pub fn tick(&mut self, inputs: &[Input; 2], ask: bool) -> Result<(), Error> {
        // Nothing blinks while the game stands still.
        if !matches!(&self.stage, Stage::Play(p) if p.pause.is_some()) {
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
                if !finale.tick() || pressed && self.ticks > READY_TICKS {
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
            Stage::Hire(hire) => {
                let mut inputs = *inputs;
                inputs[hire.driver()].fire |= confirm;
                hire.step(&inputs);
                if let Some(characters) = hire.chosen() {
                    self.begin(characters)?;
                } else if hire.back() {
                    self.page(Page::Main);
                }
            }
            Stage::Play(_) => self.play(inputs, ask, &both, confirm)?,
        }
        self.sound.hush(matches!(&self.stage, Stage::Play(p) if p.pause.is_some()));
        self.sound.follow(&self.data, self.now());
        Ok(())
    }

    /// What the music goes by.
    fn now(&self) -> Now {
        match &self.stage {
            Stage::Story(_) => Now::Story,
            Stage::Title | Stage::Menu(..) => Now::Title,
            Stage::Hire(_) => Now::Shop,
            Stage::Finale(finale) => finale.part(),
            Stage::Play(play) if play.between.is_some() => Now::Shop,
            Stage::Play(play) if play.world.won() => Now::Silence,
            Stage::Play(play) => {
                let (x, y) = play.world.view();
                let (x, y) = (x + tuning::VIEW.0 / 2, y + tuning::VIEW.1 / 2);
                Now::Level { letter: play.scene.letter, visit: self.visits, x, y }
            }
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
                    self.go(Stage::Hire(Hire::new([Control::Human, self.control()])));
                }
                None => self.page(Page::Replace),
            },
            (Page::Main, 1) => self.page(Page::Load),
            (Page::Main, 2) => self.page(Page::Options),
            (Page::Main, _) => self.quit = true,
            (Page::Replace, n) => {
                self.slot = n;
                self.go(Stage::Hire(Hire::new([Control::Human, self.control()])));
            }
            (Page::Load, n) => {
                if let Place::Saved(save) = self.saves[n] {
                    self.slot = n;
                    self.enter(save, true)?;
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

    fn begin(&mut self, characters: [usize; 2]) -> Result<(), Error> {
        let party = ce_sim::Party::of(characters.map(|c| &self.kits[c]), self.lives);
        self.arrive(Save { level: 'A', entrance: 0, characters, party })
    }

    /// Onto a level, which is saved first.
    fn arrive(&mut self, save: Save) -> Result<(), Error> {
        // If the level cannot be read, what was saved before stays.
        self.enter(save, false)?;
        match self.slots.write(self.slot, &save) {
            Ok(()) => {
                self.saves[self.slot] = Place::Saved(save);
                if let Stage::Play(play) = &mut self.stage {
                    play.saved = true;
                }
            }
            Err(e) => {
                eprintln!("could not save: {e}");
                self.say("THE GAME COULD NOT BE SAVED");
            }
        }
        Ok(())
    }

    fn enter(&mut self, save: Save, saved: bool) -> Result<(), Error> {
        let scene = Scene::load(&self.data, save.level as u8, save.characters)?;
        let mut world = scene.world(save.entrance.into(), save.party);
        world.set_control(1, self.control());
        println!("level {}", save.level);
        self.visits += 1;
        let (orders, order) = Default::default();
        let play = Play { scene, world, between: None, ready: READY_TICKS, over: 0, pause: None, orders, order, muted: [false; 3], saved };
        self.go(Stage::Play(Box::new(play)));
        Ok(())
    }

    fn skip(&mut self, steps: i32) {
        let Stage::Play(play) = &mut self.stage else {
            return;
        };
        let level = (b'A' + (i32::from(play.scene.letter - b'A') + steps).rem_euclid(16) as u8) as char;
        let mut party = play.between.take().map_or_else(|| play.world.leave_with(), |(it, _)| it.party());
        for member in &mut party.members {
            member.lives = member.lives.max(1);
            if steps > 0 {
                member.money = member.money.saturating_add(GIFT);
                member.special = tuning::MOST_SPECIAL;
            }
        }
        let characters = play.scene.characters;
        if let Err(e) = self.enter(Save { level, entrance: 0, characters, party }, false) {
            eprintln!("{e}");
        }
    }

    fn play(&mut self, inputs: &[Input; 2], mut ask: bool, both: &Input, confirm: bool) -> Result<(), Error> {
        let alone = !self.seats.two_people();
        let Stage::Play(play) = &mut self.stage else {
            return Ok(());
        };
        let mut inputs = *inputs;
        if play.pause.is_none() {
            play.mute(&mut inputs, &mut ask);
        }
        if alone && play.pause.is_none() {
            play.orders.read(ask, &mut inputs[0], &mut play.order);
        }
        if let Some(list) = &mut play.pause {
            play.order = Input::default();
            match list.step(both).or(list.confirm().filter(|_| confirm)) {
                Some(Choice::Pick(n)) => {
                    let line = list.lines[n].text.as_str();
                    let again = line == RESTART || line == AGAIN;
                    if line == LEAVE {
                        self.page(Page::Main);
                        return Ok(());
                    }
                    play.resume();
                    if again {
                        play.world.start_again();
                        self.visits += 1;
                        (play.ready, play.over) = (READY_TICKS, 0);
                    }
                }
                Some(Choice::Back) if !play.world.game_over() => play.resume(),
                _ => {}
            }
            return Ok(());
        }
        if let Some((it, exit)) = &mut play.between {
            play.order = Input::default();
            it.step(&inputs);
            if it.done() {
                let save = Save { level: exit.level, entrance: exit.entrance as u8, characters: play.scene.characters, party: it.party() };
                return self.arrive(save);
            }
            return Ok(());
        }
        if play.ready > 0 {
            play.ready -= 1;
            play.order = Input::default();
            return Ok(());
        }
        if play.world.game_over() || play.world.won() {
            // Explosions still come to an end.
            play.world.step(&[]);
            play.over += 1;
            if play.world.won() && play.over >= WON_TICKS {
                let finale = Finale::new(self.data.ending()?);
                self.go(Stage::Finale(Box::new(finale)));
            } else if play.over == READY_TICKS && play.world.game_over() {
                self.pause();
            }
            return Ok(());
        }
        if alone {
            inputs[1] = partner::think(&play.world, 1);
            partner::obey(&play.world, 1, &mut inputs[1], &mut play.order);
        }
        play.world.step(&inputs);
        self.sound.hear(play.world.noises(), play.scene.characters);
        if let Some(exit) = play.world.finished() {
            self.sound.leave(play.scene.letter, exit.level);
            play.between = Some((Interlude::after(&play.world, play.scene.letter as char, self.prices), exit));
        }
        Ok(())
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
            Stage::Hire(hire) => self.draw_hire(hire, out),
            Stage::Play(play) => {
                let between = play.between.as_ref().map(|(it, _)| it);
                play.scene.draw(&play.world, &self.art, between, self.ticks, out);
                if let Some(list) = &play.pause {
                    screens::dim(out);
                    if play.world.game_over() {
                        panel::sign_at(&panel::game_over(), &WHITE, 40, out);
                    }
                    self.list(list, 90, out);
                } else if between.is_none() {
                    if play.world.game_over() {
                        panel::sign(&panel::game_over(), &WHITE, out);
                    } else if play.ready > 0 {
                        panel::sign(&play.scene.signs[0], &play.scene.signs_pal, out);
                    }
                }
            }
        }
        if let Some((text, _)) = &self.note {
            self.small.centred(text, 4, 0xFF_6040, out);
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
        screens::hire(&self.art, &self.hire, hire, &self.kits, self.lives, out);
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
            Stage::Hire(_) => "hire".into(),
            Stage::Finale(_) => "ending".into(),
            Stage::Play(p) => {
                let what = if p.pause.is_some() { "paused" } else if p.between.is_some() { "after" } else { "level" };
                format!("{what} {}", p.scene.letter as char)
            }
        }
    }

    pub fn lose(&mut self) {
        if let Stage::Play(p) = &mut self.stage {
            p.world.end(false);
        }
    }

    pub fn win(&mut self) {
        if let Stage::Play(p) = &mut self.stage {
            p.world.end(true);
        }
    }

    /// The first player on the level.
    pub fn first(&self) -> &ce_sim::Player {
        let Stage::Play(p) = &self.stage else { panic!("not playing") };
        &p.world.players()[0]
    }

    /// Whose turn it is in the shop, and the first one's money.
    pub fn shopping(&self) -> Option<(usize, u32)> {
        let Stage::Play(p) = &self.stage else { return None };
        let it = &p.between.as_ref()?.0;
        let ce_sim::interlude::Phase::Shop(i) = it.phase() else { return None };
        Some((i, it.member(0).money))
    }

    /// What the sound was told since the last time.
    pub fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sound.said)
    }

    pub fn lost(&self) -> bool {
        matches!(&self.stage, Stage::Play(p) if p.world.game_over())
    }
}
