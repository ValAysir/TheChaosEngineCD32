# Chaos Engine port

A new program for playing the Amiga CD32 version of The Chaos Engine.
You supply your own game files; none are included here.

So far (stage 3 of 6): one or two players can walk any level with walls and
heights, aim and shoot, and fight monsters, with a computer partner filling the
second seat when only one person plays. There are no items, exits, sound or
menus yet.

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
| Join or leave as player 2 | Start on a second controller | Enter (when player 1 has a controller) |
| Change character | top face button (Y on Xbox) | C; V for player 2 |
| Change level | Back (next) | `[` `]` |
| Full screen | | F11 |
| Quit | | Esc |

Bullets are drawn as plain dots for now: the original bullet graphics
(`SP8X8.BIN`) are not decoded yet.

On level A you can fight the lizard men. A second character is always with you:
the computer plays it until someone joins. Two people share one screen and
cannot walk further apart than it. Health bars are in the top corners. A
character at zero health returns after three seconds; the level restarts only
if both are down. The start position is chosen by hand, only one kind of
monster is used, and other levels borrow it.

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
