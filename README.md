# The Chaos Engine (CD32), a modern port

A new program, written in Rust, that plays the Amiga CD32 version of **The Chaos Engine** on
Windows, Linux and Steam Deck. The pixels stay sharp at any window size, the controls are made for
modern controllers, and up to three can play, on one machine or over the internet.

> **You need your own copy of the CD32 game.** Its files are not included here.

## What it adds

- **Sharp pixels, wide screen.** Whole-pixel scaling without smoothing; levels fill the window, or take 16:9 or 16:10.
- **Twin-stick controls.** Aim on the spot, strafe, fire while running. The original's "stand to fire" is an option.
- **Up to three characters**, each played by a person or the computer. People can join and leave at any time.
- **Online play** for two or three machines, also with two people at one of them.
- **Smarter computer partners** that fetch coins and food, and whose specials you can call on.
- **Easy, normal and hard**, and saving before every level.
- The whole game: story, hiring, all sixteen levels, the shops, the Baron, the ending, music and speech.

## Play

Download the package for your system and unpack it:

- **Windows:** [ChaosEngine-Windows.zip](../../raw/downloads/ChaosEngine-Windows.zip)
- **Linux and Steam Deck:** [ChaosEngine-Linux-SteamDeck.tar.gz](../../raw/downloads/ChaosEngine-Linux-SteamDeck.tar.gz)

Then:

1. Copy the folder with your CD32 game files into it, named `ChaosEngine CD32`.
2. For the music and the story's voice, also copy in an image of the disc: `.chd`, or `.cue` with
   its `.bin` files. Without one the game plays the songs in its files, and the story is text only.
3. Start `Play.bat` on Windows, or `play.sh` on Linux.

**Steam Deck:** in Desktop Mode, add `play.sh` in Steam as a non-Steam game, then start it from
Gaming Mode. Steam's own gamepad layout is right as it is.

**Windows** may warn about an unknown publisher the first time, as the program is not signed.

**Your own intro music:** put an MP3 called `Custom.mp3` into the same folder, and set Intro to
Custom on the options page.

## Controls

| Action | Controller | Keyboard |
|--------|------------|----------|
| Run | left stick | arrow keys |
| Aim without moving | right stick | |
| Fire the way you face (moving or standing) | R2 / right trigger, or A | Z |
| Hold facing, to strafe | L2 / left trigger | X |
| Use your special | R1 / right shoulder, or X | A |
| Next special: yours, then those of the computer's characters | L1 / left shoulder, or Y | S |
| First computer partner: next special, use it | d-pad left, up | J, I |
| Second computer partner: next special, use it | d-pad right, down | L, K |
| Join or leave as player 2 or 3 | Start on another controller | Enter (when player 1 has a controller) |
| Pause menu | Start on player 1's controller, or Back | P, Esc or R |
| Read about the character you point at, in hiring | hold Y | hold S |
| Full screen | | F11 |
| Sound off and on | | M |
| Menus: move | left stick or d-pad | arrow keys |
| Menus: choose, go back | A or Start, B | Z or Enter, Esc or A |

How everything else works, from specials to the shop, is in [docs/playing.md](docs/playing.md).

## Online

All machines need the same version of this program and the same game files. A small server, included
as `ce-server`, brings them together; you or a friend runs it. See [docs/online.md](docs/online.md).

## Building

Needs Rust 1.89 or newer, CMake and a C compiler (SDL3 is built from source).

- **Windows:** Rust (MSVC toolchain), Visual Studio Build Tools with the
  "Desktop development with C++" workload, and CMake on PATH.
- **Linux:** CMake, gcc or clang, and SDL's development packages. On Ubuntu:
  `libasound2-dev libpulse-dev libx11-dev libxext-dev libxrandr-dev
  libxcursor-dev libxfixes-dev libxi-dev libxss-dev libxtst-dev
  libxkbcommon-dev libwayland-dev wayland-protocols libegl1-mesa-dev
  libgl1-mesa-dev libdbus-1-dev libudev-dev libdecor-0-dev`

Then run it with the folder of your game files:

    cargo run --release -p ce-app -- --data "path/to/ChaosEngine CD32"

Or set `CHAOS_DATA` to that folder and leave `--data` off. Without `--release` there are keys for trying
things out: `[` and `]` go to another level, and F2 ends this one.

| Folder | What it is |
|--------|------------|
| `crates/ce-data` | Reads the original's files; [docs/formats.md](docs/formats.md) describes them |
| `crates/ce-sim` | The game's rules, the same on every machine |
| `crates/ce-app` | Window, pictures, sound, controllers and online play |
| `crates/ce-net`, `crates/ce-server` | Network packets and the matchmaking server |

## Tests

    cargo test
    cargo test --release -- --include-ignored    # also needs CHAOS_DATA, and CHAOS_DISC (the image) for the music; plays every level

## Licence

The code is under the [MIT licence](LICENSE). That does not cover anything of the original game.

## Credits

The Chaos Engine was made by The Bitmap Brothers. The game, its name, pictures, music and sound
belong to their owners. This is an unofficial fan project, not connected with or approved by them.
