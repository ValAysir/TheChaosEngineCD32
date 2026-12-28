mod compose;
mod effects;
mod input;
mod panel;
mod scale;
mod screens;
mod seats;

use ce_data::contents::{Contents, Exit};
use ce_data::gfx::{Image, Sprite, Tile};
use ce_data::level::Level;
use ce_data::panel::Panel;
use ce_data::{GameData, Palette, CHARACTERS};
use compose::{Drawn, HEIGHT, WIDTH};
use effects::Pool;
use ce_data::shop::{Art, Prices};
use ce_sim::{partner, tuning, Control, Input, Interlude, Kit, Party, World};
use seats::{next_character, Device, Seats};
use input::{dir8, Orders, Pads};
use panel::Status;
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button};
use sdl3::keyboard::{Keycode, Scancode};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{FRect, ScaleMode};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// PAL update rate.
const TICK: Duration = Duration::from_millis(20);
const TRIGGER: i16 = 8000;
/// How long "GET READY" and "GAME OVER" stay at least.
const READY_TICKS: u32 = 50;
/// Node images: shut, then the first of four as it opens up.
const NODE_SHUT: usize = 0;
const NODE_OPEN: usize = 3;
/// The mortar's shots come from its own pictures.
const MORTAR: u16 = 13;
/// Money for each on skipping a level.
const GIFT: u32 = 500;
const WHITE: Palette = Palette([0xFF_FFFF; 16]);
const USAGE: &str = "usage: ce-app --data <CD32 data folder>   (or set CHAOS_DATA)";

/// One character's graphics on the current level.
struct Look {
    sprites: Vec<Sprite>,
    palette: Palette,
    /// The same while nothing can hurt them, and while they are stronger.
    shielded: Palette,
    powered: Palette,
    face: Image,
    kit: Kit,
}

/// Everything shown for the current level and characters.
struct Scene {
    letter: u8,
    characters: [usize; 2],
    level: Level,
    tiles: Vec<Tile>,
    looks: [Look; 2],
    contents: Contents,
    nodes: Vec<Image>,
    pool: Pool,
    tile_pal: Palette,
    panel: Panel,
    panel_pals: [Palette; 2],
    /// "GET READY" and "PAUSED".
    signs: [Image; 2],
    signs_pal: Palette,
}

impl Scene {
    fn load(data: &GameData, letter: u8, characters: [usize; 2]) -> Result<Scene, Box<dyn std::error::Error>> {
        let look = |character: usize| -> Result<Look, Box<dyn std::error::Error>> {
            let name = CHARACTERS[character];
            let sprites = data.sprites(name)?;
            if sprites.is_empty() {
                return Err(format!("{name}.BIN holds no sprites").into());
            }
            let palette = data.sprite_palette(letter as char, character)?;
            Ok(Look {
                sprites,
                shielded: screens::tint(&palette, 0xA0_D0FF),
                powered: screens::tint(&palette, 0xFF_C040),
                palette,
                face: data.face(character)?,
                kit: Kit {
                    stamina: data.stamina(character)?,
                    growth: data.growth(character)?,
                    abilities: data.abilities(character)?,
                    weapon: data.weapon(character)?,
                },
            })
        };
        let looks = [look(characters[0])?, look(characters[1])?];
        let level = data.level(letter as char)?;
        let contents = data.contents(letter as char)?;
        let nodes = data.nodes()?;
        if nodes.len() <= NODE_OPEN + 3 {
            return Err("the node file is too short".into());
        }
        let mut sheets = BTreeMap::new();
        let kinds: BTreeSet<u16> = {
            let sent = contents.things.iter().filter_map(|t| t.den).map(|d| d.sends.kind);
            contents.objects.iter().map(|o| o.kind).chain(sent).chain([MORTAR]).collect()
        };
        for kind in kinds {
            if let Some(sheet) = data.sheet(letter as char, kind)? {
                sheets.insert(kind, sheet);
            }
        }
        let (large, huge) = data.bursts()?;
        let palette = data.things_palette(letter as char)?;
        let ice = sheets.iter().map(|(&kind, sheet)| (kind, screens::tint(&sheet.palette, 0x60_A0FF))).collect();
        let pool = Pool { small: data.small()?, large, huge, shells: data.shells()?, lightning: data.lightning()?, palette, ice, sheets };
        let tiles = data.tiles(letter as char)?;
        let tile_pal = data.tile_palette(letter as char)?;
        Ok(Scene {
            letter,
            characters,
            level,
            tiles,
            looks,
            contents,
            nodes,
            pool,
            tile_pal,
            panel: data.panel()?,
            panel_pals: data.panel_palettes(letter as char)?,
            signs: data.signs()?,
            signs_pal: data.signs_palette(letter as char)?,
        })
    }

    /// A new world, with both characters coming in by this entrance.
    fn world(&self, entrance: usize, party: Party) -> World {
        let mut world = World::open(&self.level, self.letter as char, self.contents.clone(), entrance);
        // The second character is always there; the computer has it until someone joins.
        world.add_player(Control::Partner);
        world.set_party(party);
        for (i, look) in self.looks.iter().enumerate() {
            world.set_kit(i, look.kit.clone());
        }
        world
    }

    /// Everything on the level that is not scenery. `ticks` is for what blinks.
    fn things(&self, world: &World, ticks: u32) -> Vec<Drawn<'_>> {
        let pool = &self.pool;
        let mut drawn: Vec<Drawn> = Vec::new();
        for monster in world.monsters() {
            drawn.extend(pool.arm(monster));
            if let Some(look) = monster.copy_of().and_then(|i| self.looks.get(i)) {
                let palette = match monster.hurt {
                    0 if world.frozen() => &look.shielded,
                    0 => &look.palette,
                    _ => &WHITE,
                };
                let pictures = monster.pictures().into_iter();
                drawn.extend(pictures.filter_map(|(n, at)| Some(Drawn::sprite(look.sprites.get(n)?, at, palette))));
            } else if let Some(sheet) = pool.sheets.get(&monster.kind) {
                let ice = pool.ice.get(&monster.kind).filter(|_| world.frozen() && monster.freezes());
                let palette = if monster.hurt > 0 { &WHITE } else { ice.unwrap_or(&sheet.palette) };
                let pictures = monster.pictures().into_iter();
                drawn.extend(pictures.filter_map(|(n, at)| Some(Drawn::image(sheet.images.get(n)?, at, palette))));
            }
            drawn.extend(monster.smoulders().and_then(|(at, ticks)| pool.smoulder(at, ticks)));
        }
        for node in world.nodes() {
            let index = if node.active() { NODE_OPEN + node.raised() } else { NODE_SHUT };
            drawn.push(Drawn::image(&self.nodes[index], (node.x, node.y), &pool.palette));
        }
        drawn.extend(world.gadgets().iter().filter_map(|g| pool.gadget(g)));
        drawn.extend(world.coins().iter().filter_map(|c| pool.coin(c)));
        for (player, look) in world.players().iter().zip(&self.looks) {
            // Anyone who cannot be hurt just now flickers.
            if !player.standing() || player.hurt == 0 && player.immune / 3 % 2 == 1 {
                continue;
            }
            let body = &player.body;
            // The flash frames are standing poses, so only use them when standing.
            let index = body.frame(player.flash() && body.walking_ticks == 0);
            let sprite = look.sprites.get(index).unwrap_or(&look.sprites[0]);
            let palette = match ticks / 4 % 2 {
                _ if player.hurt > 0 => &WHITE,
                0 if world.shielded() => &look.shielded,
                1 if world.powered() => &look.powered,
                _ => &look.palette,
            };
            drawn.push(Drawn::sprite(sprite, (body.x, body.y), palette));
            drawn.extend(pool.flash(player).filter(|_| player.flash()));
        }
        drawn.extend(world.bullets().iter().flat_map(|b| pool.shot(b)));
        drawn.extend(world.sights().iter().filter_map(|s| pool.sight(s)));
        drawn
    }

    /// The whole picture except for signs over it.
    fn draw(&self, world: &World, art: &Art, between: Option<&Interlude>, ticks: u32, frame: &mut [u32]) {
        if let Some(it) = between {
            screens::draw(art, it, self.characters, frame);
            return;
        }
        if world.map_open() {
            screens::map(world, &self.contents, &self.tiles, &self.tile_pal, ticks / 12 % 2 == 0, frame);
        } else {
            let mut drawn = self.things(world, ticks);
            let cells = |x, y| (world.map().cell(x, y), world.floor(x, y));
            compose::frame(cells, &self.tiles, &self.tile_pal, world.view(), &mut drawn, frame);
            screens::flash(world.flash(), frame);
        }
        let who: Vec<Status> = world
            .players()
            .iter()
            .zip(&self.looks)
            .enumerate()
            .map(|(i, (p, look))| Status {
                face: &look.face,
                lives: p.lives,
                score: p.score,
                special: p.special,
                ability: world.ability(i).map(|a| a.index()),
                stamina: if p.standing() { p.health } else { 0 },
                most: p.most,
            })
            .collect();
        panel::draw(&self.panel, &self.panel_pals, &who, world.nodes_left(), world.treasure(), frame);
    }

    /// For a new game.
    fn party(&self, lives: u8) -> Party {
        Party::of([&self.looks[0].kit, &self.looks[1].kit], lives)
    }
}

/// What everyone has after going straight to another level: for testing, with something to spend.
fn skipped(world: &World, between: Option<(Interlude, Exit)>, steps: i32) -> Party {
    let mut party = between.map_or_else(|| world.leave_with(), |(it, _)| it.party());
    for member in &mut party.members {
        member.lives = member.lives.max(1);
        if steps > 0 {
            member.money = member.money.saturating_add(GIFT);
            member.special = tuning::MOST_SPECIAL;
        }
    }
    party
}

fn control(seats: &Seats) -> Control {
    if seats.two_people() {
        Control::Human
    } else {
        Control::Partner
    }
}

fn data_dir() -> Result<PathBuf, String> {
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(flag) if flag == "--data" => args.next().map(PathBuf::from).ok_or_else(|| USAGE.into()),
        Some(_) => Err(USAGE.into()),
        None => std::env::var_os("CHAOS_DATA").map(PathBuf::from).ok_or_else(|| USAGE.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Read the data before opening a window, so a bad folder fails with just a message.
    let data = GameData::open(&data_dir()?)?;
    let mut scene = Scene::load(&data, b'A', [0, 1])?;
    let lives = data.first_lives()?;
    let (art, prices): (Art, Prices) = (data.shop_art()?, data.prices()?);
    // The screens after a level, and where that led.
    let mut between: Option<(Interlude, Exit)> = None;
    let mut world = scene.world(0, scene.party(lives));
    let mut seats = Seats::default();

    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let gamepads = sdl.gamepad()?;
    let desktop = video.get_primary_display().and_then(|d| d.get_usable_bounds());
    let zoom = desktop.map_or(3, |r| scale::initial_scale(r.width(), r.height()));
    // High pixel density: otherwise a scaled desktop stretches, and so blurs, the picture.
    let window = video
        .window("Chaos Engine", WIDTH as u32 * zoom, HEIGHT as u32 * zoom)
        .position_centered()
        .resizable()
        .high_pixel_density()
        .build()?;
    let mut canvas = window.into_canvas();
    // SAFETY: the renderer is alive for as long as `canvas`.
    let vsync = unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), 1) };
    let creator = canvas.texture_creator();
    let mut texture = creator.create_texture_streaming(PixelFormat::XRGB8888, WIDTH as u32, HEIGHT as u32)?;
    texture.set_scale_mode(ScaleMode::Nearest);

    let mut events = sdl.event_pump()?;
    let mut pads = Pads::default();
    let mut frame = vec![0u32; WIDTH * HEIGHT];
    let mut bytes = vec![0u8; WIDTH * HEIGHT * 4];
    let mut fullscreen = false;
    let mut last = Instant::now();
    let mut owed = Duration::ZERO;
    let mut paused = false;
    // Ticks for which "GET READY" still holds everything up.
    let mut ready = READY_TICKS;
    // Ticks since the game was over, and whether fire has been let go since.
    let (mut over, mut let_go) = (0u32, false);
    // For what blinks.
    let mut ticks = 0u32;
    // The computer's ability is used when the button for it comes up, unless it was held to switch.
    let mut orders = Orders::default();
    let mut order = Input::default();

    loop {
        let mut level_step = 0i32;
        // For testing: straight to the screens after this level.
        let mut give_up = false;
        let mut changed = [false; 2];
        for event in events.poll_iter() {
            match event {
                Event::Quit { .. } => return Ok(()),
                // SDL also reports controllers that were already connected at start.
                Event::GamepadAdded { which, .. } => match gamepads.open(which) {
                    Ok(pad) => pads.insert(which.raw(), pad),
                    Err(e) => eprintln!("could not open controller: {e}"),
                },
                Event::GamepadRemoved { which, .. } => {
                    pads.remove(which.raw());
                    if seats.unplugged(which.raw()) {
                        world.set_control(1, Control::Partner);
                        if let Some((it, _)) = &mut between {
                            it.set_control(1, Control::Partner);
                        }
                    }
                }
                Event::GamepadButtonDown { which, button, .. } => match button {
                    Button::Back if between.is_none() => {
                        world.start_again();
                        ready = READY_TICKS;
                    }
                    Button::Start if seats.pauses(which.raw(), pads.first()) => paused = !paused,
                    Button::Start => {
                        if seats.toggle(Device::Pad(which.raw()), pads.first()) {
                            world.set_control(1, control(&seats));
                            if let Some((it, _)) = &mut between {
                                it.set_control(1, control(&seats));
                            }
                        }
                    }
                    Button::North => changed[seats.owner(Device::Pad(which.raw()))] = true,
                    _ => {}
                },
                Event::KeyDown { keycode: Some(key), repeat: false, .. } => match key {
                    Keycode::Escape => return Ok(()),
                    Keycode::R if between.is_none() => {
                        world.start_again();
                        ready = READY_TICKS;
                    }
                    Keycode::P => paused = !paused,
                    Keycode::LeftBracket => level_step -= 1,
                    Keycode::RightBracket => level_step += 1,
                    Keycode::Return => {
                        if seats.toggle(Device::Keyboard, pads.first()) {
                            world.set_control(1, control(&seats));
                            if let Some((it, _)) = &mut between {
                                it.set_control(1, control(&seats));
                            }
                        }
                    }
                    Keycode::F2 => give_up = true,
                    Keycode::C => changed[0] = true,
                    Keycode::V => changed[1] = true,
                    Keycode::F11 => {
                        fullscreen = !fullscreen;
                        canvas.window_mut().set_fullscreen(fullscreen)?;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if between.is_some() {
            changed = [false; 2];
        }
        if level_step != 0 || changed != [false; 2] {
            let letter = b'A' + (i32::from(scene.letter - b'A') + level_step).rem_euclid(16) as u8;
            let mut characters = scene.characters;
            for i in 0..2 {
                if changed[i] {
                    characters[i] = next_character(characters[i], characters[1 - i], CHARACTERS.len());
                }
            }
            match Scene::load(&data, letter, characters) {
                Ok(next) => {
                    if next.letter != scene.letter {
                        world = next.world(0, skipped(&world, between.take(), level_step));
                        world.set_control(1, control(&seats));
                        ready = READY_TICKS;
                        println!("level {}", next.letter as char);
                    } else {
                        for (i, look) in next.looks.iter().enumerate().filter(|&(i, _)| changed[i]) {
                            world.change_character(i, look.kit.clone());
                        }
                    }
                    scene = next;
                }
                Err(e) => eprintln!("{e}"),
            }
        }

        let keys = events.keyboard_state();
        let held = |code| keys.is_scancode_pressed(code);
        let axis = |code| i16::from(held(code));
        let mut inputs = [Input::default(); 2];
        let mut ask = held(Scancode::D);
        for (id, pad) in pads.iter() {
            let button = |b| i16::from(pad.button(b));
            let dpad = dir8(
                (button(Button::DPadRight) - button(Button::DPadLeft)) * i16::MAX,
                (button(Button::DPadDown) - button(Button::DPadUp)) * i16::MAX,
            );
            let input = &mut inputs[seats.owner(Device::Pad(id))];
            input.walk = input.walk.or(dpad).or_else(|| dir8(pad.axis(Axis::LeftX), pad.axis(Axis::LeftY)));
            input.aim = input.aim.or_else(|| dir8(pad.axis(Axis::RightX), pad.axis(Axis::RightY)));
            input.fire |= pad.button(Button::South) || pad.axis(Axis::TriggerRight) > TRIGGER;
            input.lock |= pad.button(Button::LeftShoulder) || pad.axis(Axis::TriggerLeft) > TRIGGER;
            input.special |= pad.button(Button::East);
            input.switch |= pad.button(Button::West);
            ask |= pad.button(Button::RightShoulder);
        }
        let input = &mut inputs[seats.owner(Device::Keyboard)];
        input.walk = input.walk.or_else(|| {
            dir8(
                (axis(Scancode::Right) - axis(Scancode::Left)) * i16::MAX,
                (axis(Scancode::Down) - axis(Scancode::Up)) * i16::MAX,
            )
        });
        input.fire |= held(Scancode::Z);
        input.lock |= held(Scancode::X);
        input.special |= held(Scancode::A);
        input.switch |= held(Scancode::S);
        if seats.two_people() {
            (orders, order) = (Orders::default(), Input::default());
        } else {
            orders.read(ask, &mut inputs[0], &mut order);
        }

        // Fixed-rate movement; drop time lost to a stall instead of catching up.
        let now = Instant::now();
        owed = (owed + (now - last)).min(TICK * 5);
        last = now;
        while owed >= TICK {
            owed -= TICK;
            if paused {
                order = Input::default();
                continue;
            }
            ticks = ticks.wrapping_add(1);
            if let Some((it, _)) = &mut between {
                it.step(&inputs);
                order = Input::default();
                continue;
            }
            if ready > 0 {
                ready -= 1;
                order = Input::default();
                continue;
            }
            if world.game_over() || world.won() {
                // Explosions still come to an end.
                world.step(&[]);
                order = Input::default();
                over += 1;
                let fire = inputs.iter().any(|i| i.fire);
                let_go |= !fire;
                if over >= READY_TICKS && let_go && fire {
                    scene = Scene::load(&data, b'A', scene.characters)?;
                    world = scene.world(0, scene.party(lives));
                    world.set_control(1, control(&seats));
                    ready = READY_TICKS;
                }
                continue;
            }
            (over, let_go) = (0, false);
            if !seats.two_people() {
                inputs[1] = partner::think(&world, 1);
                partner::obey(&world, 1, &mut inputs[1], &mut order);
            }
            world.step(&inputs);
        }
        let playing = between.is_none() && !world.game_over() && !world.won();
        let next = (give_up && scene.letter < b'P').then(|| Exit { level: (scene.letter + 1) as char, entrance: 0 });
        if let Some(exit) = world.finished().or(next).filter(|_| playing) {
            between = Some((Interlude::after(&world, scene.letter as char, prices), exit));
        }
        if let Some((it, exit)) = between.take_if(|(it, _)| it.done()) {
            // Stops here if the next level cannot be read.
            scene = Scene::load(&data, exit.level as u8, scene.characters)?;
            world = scene.world(exit.entrance.into(), it.party());
            world.set_control(1, control(&seats));
            ready = READY_TICKS;
            println!("level {}", exit.level);
        }

        scene.draw(&world, &art, between.as_ref().map(|(it, _)| it), ticks, &mut frame);
        if paused {
            panel::sign(&scene.signs[1], &scene.signs_pal, &mut frame);
        } else if world.game_over() {
            panel::sign(&panel::game_over(), &WHITE, &mut frame);
        } else if world.won() {
            panel::sign(&panel::the_end(), &WHITE, &mut frame);
        } else if ready > 0 && between.is_none() {
            panel::sign(&scene.signs[0], &scene.signs_pal, &mut frame);
        }
        for (out, pixel) in bytes.chunks_exact_mut(4).zip(&frame) {
            out.copy_from_slice(&pixel.to_ne_bytes());
        }
        texture.update(None, &bytes, WIDTH * 4)?;
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        let (w, h) = canvas.output_size()?;
        if let Some(v) = scale::fit(w, h) {
            let dst = FRect::new(v.x as f32, v.y as f32, v.w as f32, v.h as f32);
            canvas.copy(&texture, None, Some(dst))?;
        }
        canvas.present();
        // A minimised window may not wait for vsync; do not spin.
        if !vsync || now.elapsed() < Duration::from_millis(2) {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}
