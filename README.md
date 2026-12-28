# Chaos Engine port

A new program for playing the Amiga CD32 version of The Chaos Engine.
You supply your own game files; none are included here.

So far (stage 4a of 6): one or two players, with a computer partner, start where
the original starts, open the way with triggers, keys and switches, activate
nodes, and leave by the exit for the next level. Levels A to N can be finished.
O and P need monsters that come later. There is no treasure counting, status
panel, shop, sound or menus yet.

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
| Start the level again | Back | R |
| Skip to another level | | `[` `]` |
| Full screen | | F11 |
| Quit | | Esc |

Shoot a node until it opens up. The number at the top is how many are still
needed before the next exit opens; walk into the open doorway to leave. Some
doorways lead to another part of the same level. Keys and hidden trigger spots
change the scenery, and some blocks are switches to shoot. Some ways close behind you, as in
the original: if you are cut off from what you still need, start the level again.
Shots fly over lower ground, such as slime, but not into higher ground. Coins and other
pickups are shown but cannot be collected yet.

A second character is always with you: the computer plays it until someone
joins. Two people share one screen and cannot walk further apart than it. Health
bars are in the top corners. A character at zero health returns after three
seconds; the level starts again only if both are down. Every monster is a lizard
man for now.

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
    cargo test --release -- --include-ignored    # also needs CHAOS_DATA; plays every level
