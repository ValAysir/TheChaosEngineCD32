mod compose;
mod input;
mod scale;

use ce_data::gfx::{Sprite, Tile};
use ce_data::level::Level;
use ce_data::{GameData, Palette, CHARACTERS};
use compose::{HEIGHT, WIDTH};
use ce_sim::tuning::BOX;
use ce_sim::{Input, Map, World};
use input::{dir8, Pads};
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button};
use sdl3::keyboard::{Keycode, Scancode};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{FRect, ScaleMode};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// PAL update rate.
const TICK: Duration = Duration::from_millis(20);
const TRIGGER: i16 = 8000;
const USAGE: &str = "usage: ce-app --data <CD32 data folder>   (or set CHAOS_DATA)";

/// Everything shown for the current level and character.
struct Scene {
    letter: u8,
    character: usize,
    level: Level,
    tiles: Vec<Tile>,
    sprites: Vec<Sprite>,
    tile_pal: Palette,
    sprite_pal: Palette,
}

impl Scene {
    fn load(data: &GameData, letter: u8, character: usize) -> Result<Scene, Box<dyn std::error::Error>> {
        let name = CHARACTERS[character];
        let sprites = data.sprites(name)?;
        if sprites.is_empty() {
            return Err(format!("{name}.BIN holds no sprites").into());
        }
        let level = data.level(letter as char)?;
        let tiles = data.tiles(letter as char)?;
        let tile_pal = data.tile_palette(letter as char)?;
        let sprite_pal = data.sprite_palette(letter as char, character)?;
        Ok(Scene { letter, character, level, tiles, sprites, tile_pal, sprite_pal })
    }

    /// A new world with the player on the floor nearest the middle of the map.
    fn world(&self) -> World {
        let (w, h) = (i32::from(self.level.width), i32::from(self.level.height));
        let (x, y) = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| self.level.cell(x as u16, y as u16).is_some_and(|c| c.kind == 0))
            .min_by_key(|&(x, y)| (x - w / 2).pow(2) + (y - h / 2).pow(2))
            .unwrap_or((w / 2, h / 2));
        World::new(Map::from_level(&self.level), (x * 16 - BOX.0, y * 16 - BOX.1))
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
    let mut scene = Scene::load(&data, b'A', 0)?;
    let mut world = scene.world();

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

    loop {
        let (mut level_step, mut character_step) = (0i32, 0usize);
        for event in events.poll_iter() {
            match event {
                Event::Quit { .. } => return Ok(()),
                // SDL also reports controllers that were already connected at start.
                Event::GamepadAdded { which, .. } => match gamepads.open(which) {
                    Ok(pad) => pads.insert(which.raw(), pad),
                    Err(e) => eprintln!("could not open controller: {e}"),
                },
                Event::GamepadRemoved { which, .. } => pads.remove(which.raw()),
                Event::GamepadButtonDown { button, .. } => match button {
                    Button::Back => level_step -= 1,
                    Button::Start => level_step += 1,
                    Button::North => character_step += 1,
                    _ => {}
                },
                Event::KeyDown { keycode: Some(key), repeat: false, .. } => match key {
                    Keycode::Escape => return Ok(()),
                    Keycode::LeftBracket => level_step -= 1,
                    Keycode::RightBracket => level_step += 1,
                    Keycode::C => character_step += 1,
                    Keycode::F11 => {
                        fullscreen = !fullscreen;
                        canvas.window_mut().set_fullscreen(fullscreen)?;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if level_step != 0 || character_step != 0 {
            let letter = b'A' + (i32::from(scene.letter - b'A') + level_step).rem_euclid(16) as u8;
            let character = (scene.character + character_step) % CHARACTERS.len();
            match Scene::load(&data, letter, character) {
                Ok(next) => {
                    if next.letter != scene.letter {
                        world = next.world();
                        println!("level {}", next.letter as char);
                    }
                    scene = next;
                }
                Err(e) => eprintln!("{e}"),
            }
        }

        let keys = events.keyboard_state();
        let held = |code| keys.is_scancode_pressed(code);
        let axis = |code| i16::from(held(code));
        let mut input = Input {
            walk: None,
            aim: None,
            fire: held(Scancode::Z),
            lock: held(Scancode::X),
        };
        for pad in pads.values() {
            let button = |b| i16::from(pad.button(b));
            let dpad = dir8(
                (button(Button::DPadRight) - button(Button::DPadLeft)) * i16::MAX,
                (button(Button::DPadDown) - button(Button::DPadUp)) * i16::MAX,
            );
            input.walk = input.walk.or(dpad).or_else(|| dir8(pad.axis(Axis::LeftX), pad.axis(Axis::LeftY)));
            input.aim = input.aim.or_else(|| dir8(pad.axis(Axis::RightX), pad.axis(Axis::RightY)));
            input.fire |= pad.button(Button::South);
            input.lock |= pad.button(Button::LeftShoulder) || pad.axis(Axis::TriggerLeft) > TRIGGER;
        }
        input.walk = input.walk.or_else(|| {
            dir8(
                (axis(Scancode::Right) - axis(Scancode::Left)) * i16::MAX,
                (axis(Scancode::Down) - axis(Scancode::Up)) * i16::MAX,
            )
        });

        // Fixed-rate movement; drop time lost to a stall instead of catching up.
        let now = Instant::now();
        owed = (owed + (now - last)).min(TICK * 5);
        last = now;
        while owed >= TICK {
            world.step(&[input]);
            owed -= TICK;
        }

        let player = world.player();
        // The flash frames are standing poses, so only use them when standing.
        let index = player.frame(world.flash() && player.walking_ticks == 0);
        let sprite = scene.sprites.get(index).unwrap_or(&scene.sprites[0]);
        let pos = (player.x, player.y);
        compose::frame(&scene.level, &scene.tiles, sprite, pos, &scene.tile_pal, &scene.sprite_pal, &mut frame);
        for bullet in world.bullets() {
            compose::dot(&scene.level, pos, (bullet.x, bullet.y), &mut frame);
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
