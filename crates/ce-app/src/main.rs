mod compose;
mod custom;
mod effects;
mod game;
mod input;
mod mixer;
mod near;
mod plate;
mod online;
mod hud;
mod save;
mod scale;
mod scene;
mod screens;
mod seats;
mod show;
mod sound;
mod text;
mod three;
#[cfg(test)]
mod tests_game;
#[cfg(test)]
mod tests_online;
#[cfg(test)]
mod tests_three;

use ce_data::disc::Disc;
use ce_data::GameData;
use ce_sim::{Input, MOST};
use compose::{Frame, LOW, WIDTH};
use game::{Game, Key};
use input::{dir8, Pads};
use mixer::{Mixer, Order, RATE};
use save::Slots;
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button};
use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{BlendMode, FRect, ScaleMode};
use seats::Device;
use sound::Sound;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// PAL update rate.
const TICK: Duration = Duration::from_millis(20);
const TRIGGER: i16 = 8000;
/// Keys that go to another level or end this one. Only builds for working on the game have them.
fn for_trying(key: Keycode, on: bool) -> Option<Key> {
    match key {
        Keycode::LeftBracket => Some(Key::Skip(-1)),
        Keycode::RightBracket => Some(Key::Skip(1)),
        Keycode::F2 => Some(Key::Finish),
        _ => None,
    }
    .filter(|_| on)
}

const USAGE: &str = "usage: ce-app --data <CD32 data folder> [--server <name or address[:port]>]   (or set CHAOS_DATA)";

/// The data folder, and a server for this time only.
fn asked() -> Result<(PathBuf, Option<String>), String> {
    let (mut data, mut server) = (std::env::var_os("CHAOS_DATA").map(PathBuf::from), None);
    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(USAGE)?;
        match flag.to_str() {
            Some("--data") => data = Some(value.into()),
            Some("--server") => server = Some(value.into_string().map_err(|_| USAGE)?),
            _ => return Err(USAGE.into()),
        }
    }
    Ok((data.ok_or(USAGE)?, server))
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

/// Where saves go: `CHAOS_SAVES` if that is set, else the usual place for this system.
fn saves_dir() -> Option<PathBuf> {
    let usual = || sdl3::filesystem::get_pref_path("ChaosEnginePort", "ChaosEngine").ok();
    std::env::var_os("CHAOS_SAVES").map(PathBuf::from).or_else(usual)
}

struct Speaker {
    mixer: Mixer,
    out: Vec<f32>,
}

impl AudioCallback<f32> for Speaker {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        self.out.resize(requested.max(0) as usize, 0.0);
        self.mixer.fill(&mut self.out);
        let _ = stream.put_data_f32(&self.out);
    }
}

fn speaker(sdl: &sdl3::Sdl, orders: Receiver<Order>) -> Result<(sdl3::AudioSubsystem, AudioStreamWithCallback<Speaker>), sdl3::Error> {
    let audio = sdl.audio()?;
    let spec = AudioSpec { freq: Some(RATE as i32), channels: Some(2), format: Some(AudioFormat::f32_sys()) };
    let stream = audio.open_playback_stream(&spec, Speaker { mixer: Mixer::new(orders), out: Vec::new() })?;
    stream.resume()?;
    Ok((audio, stream))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Read the data before opening a window, so a bad folder fails with just a message.
    let (folder, server) = asked()?;
    let data = GameData::open(&folder)?;
    let around = near::folders(&folder);
    let images = || near::files(&around, |n| [".chd", ".cue"].iter().any(|e| n.to_ascii_lowercase().ends_with(e)));
    let disc = Disc::find(&folder).or_else(|| images().iter().find_map(|path| Disc::open(path)));
    match &disc {
        Some(disc) => println!("music from {}", disc.path().display()),
        None => println!("no usable image of the disc (.chd or .cue) near the game files: no voice in the story, and less music"),
    }
    let custom = near::files(&around, |n| n.eq_ignore_ascii_case(custom::NAME)).into_iter().find(|path| match custom::Tune::open(path) {
        Ok(_) => {
            println!("music for the intro from {}", path.display());
            true
        }
        Err(e) => {
            eprintln!("{} cannot be played: {e}", path.display());
            false
        }
    });
    let (sound, orders) = Sound::new(disc);
    let sound = sound.with_custom(custom);
    let mut game = Game::new(data, Slots(saves_dir()), sound)?;
    game.three = three::Three::find(&around);
    if let Some(server) = server {
        game.server = server.to_ascii_uppercase();
    }

    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let gamepads = sdl.gamepad()?;
    // It plays for as long as this is there.
    let _speaker = speaker(&sdl, orders).map_err(|e| println!("no sound: {e}"));
    let desktop = video.get_primary_display().and_then(|d| d.get_usable_bounds());
    let (across, down) = desktop.map_or((960, 540), |r| scale::opening(r.width(), r.height()));
    // High pixel density: otherwise a scaled desktop stretches, and so blurs, the picture.
    let window = video
        .window("Chaos Engine", across, down)
        .position_centered()
        .resizable()
        .high_pixel_density()
        .build()?;
    let mut canvas = window.into_canvas();
    // SAFETY: the renderer is alive for as long as `canvas`.
    let vsync = unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), 1) };
    let creator = canvas.texture_creator();
    // One for the size of the picture that shows now.
    let sheet = |(w, h): (usize, usize)| -> Result<_, Box<dyn std::error::Error>> {
        let mut texture = creator.create_texture_streaming(PixelFormat::XRGB8888, w as u32, h as u32)?;
        texture.set_scale_mode(ScaleMode::Nearest);
        Ok(texture)
    };
    let mut size = (WIDTH, LOW);
    let mut texture = sheet(size)?;
    let mut cards = Vec::new();

    let mut events = sdl.event_pump()?;
    let mut pads = Pads::default();
    let mut frame = Frame::new(WIDTH, LOW);
    let mut bytes = Vec::new();
    let mut full_screen = false;
    let mut typing = false;
    let mut last = Instant::now();
    let mut owed = Duration::ZERO;

    while !game.quit {
        for event in events.poll_iter() {
            // Player 1 has the first controller that nobody else plays with.
            let first = pads.first(|id| game.seats.owner(Device::Pad(id)) == 0);
            game.first_pad = first;
            match event {
                Event::Quit { .. } => return Ok(()),
                // SDL also reports controllers that were already connected at start.
                Event::GamepadAdded { which, .. } => match gamepads.open(which) {
                    Ok(pad) => pads.insert(which.raw(), pad),
                    Err(e) => eprintln!("could not open controller: {e}"),
                },
                Event::GamepadRemoved { which, .. } => {
                    pads.remove(which.raw());
                    game.press(Key::Lost(which.raw()));
                }
                Event::GamepadButtonDown { which, button, .. } => match button {
                    Button::Back => game.press(Key::Menu),
                    Button::Start => game.press(Key::Start(Device::Pad(which.raw()), first)),
                    _ => {}
                },
                Event::KeyDown { keycode: Some(key), keymod, repeat, .. } if game.typing() => match key {
                    Keycode::Escape | Keycode::Return | Keycode::KpEnter if repeat => {}
                    Keycode::Escape => game.press(Key::Escape),
                    Keycode::Return | Keycode::KpEnter => game.press(Key::Start(Device::Keyboard, first)),
                    Keycode::Backspace => game.press(Key::Erase),
                    Keycode::V if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD | Mod::LGUIMOD | Mod::RGUIMOD) => {
                        if let Ok(text) = video.clipboard().clipboard_text() {
                            game.paste(&text);
                        }
                    }
                    _ => {}
                },
                Event::TextInput { text, .. } if game.typing() => text.chars().for_each(|c| game.press(Key::Letter(c))),
                Event::KeyDown { keycode: Some(key), repeat: false, .. } => match key {
                    Keycode::Escape => game.press(Key::Escape),
                    Keycode::R => game.press(Key::Menu),
                    Keycode::P => game.press(Key::Pause),
                    Keycode::Return => game.press(Key::Start(Device::Keyboard, first)),
                    Keycode::M => game.press(Key::Mute),
                    Keycode::F11 => game.press(Key::FullScreen),
                    _ => {
                        if let Some(key) = for_trying(key, cfg!(debug_assertions)) {
                            game.press(key);
                        }
                    }
                },
                _ => {}
            }
        }
        if typing != game.typing() {
            typing = game.typing();
            // Letters as this keyboard has them, wherever they are on it.
            if typing { video.text_input().start(canvas.window()) } else { video.text_input().stop(canvas.window()) }
        }
        if full_screen != game.options.full_screen {
            full_screen = game.options.full_screen;
            canvas.window_mut().set_fullscreen(full_screen)?;
            // There is nothing to point at.
            sdl.mouse().show_cursor(!full_screen);
        }

        let keys = events.keyboard_state();
        let held = |code| keys.is_scancode_pressed(code);
        let axis = |code| i16::from(held(code));
        let mut inputs = [Input::default(); MOST];
        for (id, pad) in pads.iter() {
            let button = |b| i16::from(pad.button(b));
            let dpad = dir8(
                (button(Button::DPadRight) - button(Button::DPadLeft)) * i16::MAX,
                (button(Button::DPadDown) - button(Button::DPadUp)) * i16::MAX,
            );
            let owner = game.seats.owner(Device::Pad(id));
            let input = &mut inputs[owner];
            input.pad = input.pad.or(dpad);
            input.walk = input.walk.or_else(|| dir8(pad.axis(Axis::LeftX), pad.axis(Axis::LeftY)));
            input.aim = input.aim.or_else(|| dir8(pad.axis(Axis::RightX), pad.axis(Axis::RightY)));
            input.fire |= pad.button(Button::South) || pad.axis(Axis::TriggerRight) > TRIGGER;
            input.lock |= pad.axis(Axis::TriggerLeft) > TRIGGER;
            input.special |= pad.button(Button::West) || pad.button(Button::RightShoulder);
            input.switch |= pad.button(Button::North) || pad.button(Button::LeftShoulder);
            input.back |= pad.button(Button::East);
        }
        let owner = game.seats.owner(Device::Keyboard);
        let input = &mut inputs[owner];
        input.walk = input.walk.or_else(|| {
            dir8(
                (axis(Scancode::Right) - axis(Scancode::Left)) * i16::MAX,
                (axis(Scancode::Down) - axis(Scancode::Up)) * i16::MAX,
            )
        });
        if !game.typing() {
            input.fire |= held(Scancode::Z);
            input.lock |= held(Scancode::X);
            input.special |= held(Scancode::A);
            input.back |= held(Scancode::A);
            input.switch |= held(Scancode::S);
            input.pad = input.pad.or_else(|| {
                dir8(
                    (axis(Scancode::L) - axis(Scancode::J)) * i16::MAX,
                    (axis(Scancode::K) - axis(Scancode::I)) * i16::MAX,
                )
            });
        }

        // Fixed-rate movement; drop time lost to a stall instead of catching up.
        let now = Instant::now();
        owed = (owed + (now - last)).min(TICK * 5);
        last = now;
        while owed >= TICK {
            owed -= TICK;
            game.tick(&inputs)?;
        }
        let window = canvas.output_size()?;
        let fit = game.draw(window, &mut frame);
        if fit.size != size {
            size = fit.size;
            texture = sheet(size)?;
        }
        bytes.clear();
        bytes.extend(frame.pixels.iter().flat_map(|pixel| pixel.to_ne_bytes()));
        texture.update(None, &bytes, size.0 * 4)?;
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        let (x, y, w, h) = fit.place(window);
        canvas.copy(&texture, None, Some(FRect::new(x as f32, y as f32, w as f32, h as f32)))?;
        let block = |i: usize| plate::place(i, &fit, window);
        // As many as there are, each of the size that it has now.
        cards.truncate(frame.cards.len());
        for (n, card) in frame.cards.iter().enumerate() {
            let (x, y, w, h) = block(card.player);
            if cards.get(n).is_none_or(|(size, _)| *size != (w, h)) {
                let mut texture = creator.create_texture_streaming(PixelFormat::ARGB8888, w, h)?;
                texture.set_blend_mode(BlendMode::Blend);
                texture.set_scale_mode(ScaleMode::Nearest);
                cards.truncate(n);
                cards.push(((w, h), texture));
            }
            let texture = &mut cards[n].1;
            bytes.clear();
            bytes.extend(plate::sized(card, (w, h)).iter().flat_map(|pixel| pixel.to_ne_bytes()));
            texture.update(None, &bytes, w as usize * 4)?;
            canvas.copy(texture, None, Some(FRect::new(x as f32, y as f32, w as f32, h as f32)))?;
        }
        canvas.present();
        // A minimised window may not wait for vsync; do not spin.
        if !vsync || now.elapsed() < Duration::from_millis(2) {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    Ok(())
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn nobody_skips_levels_in_the_finished_game() {
        for key in [Keycode::LeftBracket, Keycode::RightBracket, Keycode::F2] {
            assert!(for_trying(key, false).is_none() && for_trying(key, true).is_some());
        }
    }
}
