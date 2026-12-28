# Chaos Engine port

A new program for playing the Amiga CD32 version of The Chaos Engine.
You supply your own game files; none are included here.

So far (stage 2 of 6): one player can walk any level with walls and heights,
aim and shoot with twin sticks, and fight monsters. There are no items, exits,
sound, partner or menus yet.

## Run

    cargo run --release -p ce-app -- --data "F:\Projects\Chaos Engine\ChaosEngine CD32"

Or set `CHAOS_DATA` to that folder and leave `--data` off.

## Controls

| Action | Controller | Keyboard |
|--------|------------|----------|
| Walk | left stick or d-pad | arrow keys |
| Turn without moving | right stick | |
| Fire the way you face (moving or standing) | R2 / right trigger, or A | Z |
| Hold facing, to strafe | left shoulder or left trigger | X |
| Previous / next level | Back / Start | `[` `]` |
| Change character | top face button (Y on Xbox) | C |
| Full screen | | F11 |
| Quit | | Esc |

Bullets are drawn as plain dots for now: the original bullet graphics
(`SP8X8.BIN`) are not decoded yet.

On level A you can fight the lizard men. Health is shown in the window title;
at zero the level starts again. The start position is chosen by hand, only one
kind of monster is used, and other levels borrow it.

## Building

Needs Rust 1.85 or newer, CMake and a C compiler (SDL3 is built from source).

- **Windows:** Rust (MSVC toolchain), Visual Studio Build Tools with the
  "Desktop development with C++" workload, and CMake on PATH.
- **Linux:** CMake, gcc or clang, and SDL's development packages. On Ubuntu:
  `libasound2-dev libpulse-dev libx11-dev libxext-dev libxrandr-dev
  libxcursor-dev libxfixes-dev libxi-dev libxss-dev libxtst-dev
  libxkbcommon-dev libwayland-dev wayland-protocols libegl1-mesa-dev
  libgl1-mesa-dev libdbus-1-dev libudev-dev libdecor-0-dev`

## Tests

    cargo test
    cargo test -- --include-ignored    # also needs CHAOS_DATA
