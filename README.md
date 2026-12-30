# Chaos Engine port

A new program for playing the Amiga CD32 version of The Chaos Engine.
You supply your own game files; none are included here.

So far (stage 5 of 6): one or two players, together or over the internet, with a computer partner, can play the whole
game: story, menu, hiring characters, all sixteen levels with the shop between them, and
the ending, with music and effects. The game saves by itself.

## Run

    cargo run --release -p ce-app -- --data "F:\Projects\Chaos Engine\ChaosEngine CD32"

Or set `CHAOS_DATA` to that folder and leave `--data` off.

The story's voice and much of the music are on the disc itself. For those, put an image of it,
`.chd` or `.cue` with its `.bin` files, into the data folder or the one around it. Without
one the game plays the songs that are in its files, and the story is told in writing only.

On the options page the intro can be left out, or played with music of your own: put an MP3 file
called `Custom.mp3` in the folder of the game files or near it. It is only looked for when the game
starts.

Saves and options are small text files in your own application data folder
(`ChaosEnginePort\ChaosEngine`), or in the folder that `CHAOS_SAVES` names.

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
| Skip to another level | | `[` `]` |
| End this level, as if you had left it | | F2 |
| Read about the character you point at, in hiring | hold Y | hold S |
| Full screen | | F11 |
| Sound off and on | | M |
| Menus: move | left stick or d-pad | arrow keys |
| Menus: choose, go back | A or Start, B | Z or Enter, Esc or A |

A new game is for two characters or three; the computer plays those that nobody has joined
for, and people can come and go at any time. With three, each still gets as much treasure as in
a game of two, and dens may send half as many more monsters. 

A special borrowed from a computer partner stands in for yours until you go on to the next one or the level ends: it
is used where you are, but takes his special power, which your display then shows. A green lamp
marks him.

A new game is easy (no life is ever lost, and monsters and their shots go at two thirds of their
pace), normal, or hard (about two thirds more monsters). A saved game stays what it was. On the
options page "Stand to fire" brings back the original's way: whoever fires stands still, and the
stick turns him. That is each machine's own choice, online as well.

The screens for three (`character-selection-right-160x200 3rd Character.png` and
`level-summary 3rd Character.png`) are found anywhere near the folder with
the game files; without them the originals are used, and the game says so.

What a level shows about each character stands in a frame of its own, `PlayerHUD.png` (160x97),
which is found the same way: lives, ability, special power, health (green for what is left, orange
up to the most he can have now, black for what he can grow to) and money. Without it there are
plain faces and numbers. It is shown at two fifths of the
size of the level's own dots, in the finer dots of the window.

A new game takes the first free of three places; with none free it asks which one to
replace. Every level is saved as it starts, and "Continue" goes on from there. Alone you
hire both characters; a second player can press Start on the hiring screen and pick their own.

The picture keeps the original's pixels: every one is a square of whole pixels of your screen.
A level fills the window, wide or not; menus and shops are as large as fits. Under Options you
can give levels the shape 16:9 or 16:10 instead. In every window people can walk equally far
apart, so machines of any shape play together.

Every level begins with its name and waits until somebody presses fire, or Start.

Shoot a node until it opens up. The left of the
two numbers at the top of the screen is how many are still needed before the next exit opens; walk into the open doorway to leave. Some
doorways lead to another part of the same level. Keys and hidden trigger spots
change the scenery, and some blocks are switches to shoot. Of two or three blocks
side by side often only one can be had: the others turn to rock. People are two squares wide, so
pillars with a narrow gap between them are a wall. Some ways close behind you, as in the original,
but never so that you could not finish the level.
Shots fly over lower ground, such as slime, and over a node down there, unless nobody could ever
get down to it; specials hit it all the same. They do not go into higher ground. The other number
is your shared treasure.

Food gives stamina, shown by the bar under your score. If you fall, you wait
until your partner touches a Death Zone token, falls too, or finishes the level;
coming back costs a life. Playing alone, you go straight back to the last token,
or the start; if you have no lives, you take one of the computer's. When nobody has a life left, you can try the level again with what you had as it began. Starting
the level again costs nothing.

The picture beside your score shows your special ability; each use takes one of the six
marks of special power beside it. One that could do nothing is not used up. Abilities that
lie on the floor go off as soon as you touch them; a molotov is thrown the way you face. The map shows nodes in yellow, exits in
green and people in white; any button closes it. The computer uses its own ability only
when it is in trouble.

After every level the treasure is shared out: equally if you play alone, by the points each
made if two people play. A partner with no lives left can be bought one, first with his money
and then with yours; alone, you have no choice while there is enough. After every second level comes the shop: move with the stick, buy
with fire, and leave with B or the lever at the right. Alone you shop for both, one after
the other. Skill sets how far everything else can go, and can itself be raised only once the
rest is nearly there. The lever at the left buys as much of all that as your money allows.
Wisdom is for the computer: a wiser partner sees further, shoots sooner and at where things
will be, and goes further for coins and
food but not into trouble for them. A hurt partner fetches food unless a person needs it more. Skipping
levels leaves out these screens and gives everyone 500 to spend and all their special power.

Dens and ambushes send monsters out near the screen, though never while you stand on
them; many can be shot to pieces. What comes out does no harm for half a second. The
Baron waits at the end of level P, behind four machines that have to be shot.

Monsters leave coins, which go after about three seconds. Weapon power-ups make your
own weapon stronger and are kept, even after a fall. Your shots do not hurt your
partner. While you flicker you cannot be hurt.

A second character is always with you: the computer plays it until someone
joins. It leaves extra lives and special power for you, and food unless it is
hurt. Two people share one screen and cannot walk further apart than it.

Music and effects each have their own volume on the options page; left and right change it.
As on the CD32, the characters' guns make no sound; what they hit does.

Playing over the internet, each at home or two at one machine and one elsewhere, needs a small
server that you or a friend runs: see
[docs/online.md](docs/online.md).

## Building

Needs Rust 1.89 or newer, CMake and a C compiler (SDL3 is built from source).

- **Windows:** Rust (MSVC toolchain), Visual Studio Build Tools with the
  "Desktop development with C++" workload, and CMake on PATH.
- **Linux:** CMake, gcc or clang, and SDL's development packages. On Ubuntu:
  `libasound2-dev libpulse-dev libx11-dev libxext-dev libxrandr-dev
  libxcursor-dev libxfixes-dev libxi-dev libxss-dev libxtst-dev
  libxkbcommon-dev libwayland-dev wayland-protocols libegl1-mesa-dev
  libgl1-mesa-dev libdbus-1-dev libudev-dev libdecor-0-dev`

## Tests

    cargo test
    cargo test --release -- --include-ignored    # also needs CHAOS_DATA, and CHAOS_DISC (the image) for the music; plays every level
