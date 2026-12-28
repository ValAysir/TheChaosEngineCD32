# Chaos Engine port

A new program for playing the Amiga CD32 version of The Chaos Engine.
You supply your own game files; none are included here.

So far (stage 4c of 6): one or two players, with a computer partner, can play all
sixteen levels from the start to the Baron. Monsters are placed or come out of
dens and ambushes, each character has their own weapon, and pickups, lives, score
and the original status panel work. There is no shop, sound or menu yet, special
abilities do nothing, and winning shows only "THE END".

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
| Pause | Start on player 1's controller | P |
| Start the level again | Back | R |
| Skip to another level | | `[` `]` |
| Full screen | | F11 |
| Quit | | Esc |

Shoot a node until it opens up. The left of the
two numbers in the middle of the panel is how many are still needed before the next exit opens; walk into the open doorway to leave. Some
doorways lead to another part of the same level. Keys and hidden trigger spots
change the scenery, and some blocks are switches to shoot. Some ways close behind you, as in
the original: if you are cut off from what you still need, start the level again.
Shots fly over lower ground, such as slime, but not into higher ground. The other number
is your shared treasure.

Food gives stamina, shown by the bar under your score. If you fall, you wait
until your partner touches a Death Zone token, falls too, or finishes the level;
coming back costs a life. Playing alone, you go straight back to the last token,
or the start; if you have no lives, you take one of the computer's. When nobody has a life left, press fire for a new game. Starting
the level again costs nothing. Special power is counted by the six marks on the
panel, but there is no use for it yet. Special abilities stay on the floor for now.

Dens and ambushes send monsters out near the screen, though never while you stand on
them; many can be shot to pieces. What comes out does no harm for half a second. The
Baron waits at the end of level P, behind four machines that have to be shot.

Monsters leave coins, which go after about three seconds. Weapon power-ups make your
own weapon stronger and are kept, even after a fall. Your shots do not hurt your
partner. While you flicker you cannot be hurt.

A second character is always with you: the computer plays it until someone
joins. It leaves extra lives and special power for you, and food unless it is
hurt. Two people share one screen and cannot walk further apart than it.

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
