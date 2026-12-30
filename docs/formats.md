# CD32 data formats (as used by this port)

Big-endian throughout. Offsets are into the unpacked program unless stated.

| What | Format |
|------|--------|
| Packed files | Rob Northen method 1 (`RNC\x01`) |
| Program | `ACHAOS`, packed image from byte 628, unpacks to 696328 bytes |
| Tiles | `LEVnBAK.BIN`: 16x16, 4 bitplanes interleaved by line |
| Tile banks | A-D: 1. E-H: 2. I-L: 3. M-N: 4+5. O-P: 4+6 |
| Characters | 32x32, two pixels per byte, high nibble left |
| Levels | 16 u32 section offsets; section 0: width, height, id, cells. Tile = cell & 0x1FF |
| Level id | high byte: world (O-P are 5). Low byte: palette number |
| Palettes | pointer table at 0x222D8; each entry: u16 count, count R,G,B triples |
| Last level | uses palette 41 instead of the one its id names |
| Scenery colours | bank 0 of the level's palette |
| Character colours | banks: Brigand 1, Gentleman 4, Mercenary 5, Navvie 6, Preacher 7, Thug 8 |

The character banks were read from the table of character files near byte 98182.
Not yet compared side by side with the game running in an emulator.

## Level cells

`cell >> 9`: bits 0-1 height (0..3), bits 2-4 movement kind, bit 5 trigger.

From the movement test at byte 130804 of the unpacked program (it masks the
high byte with 0x38):

| Kind | Effect on movement |
|---|---|
| 0, 6 | floor: open to an actor of the same height, or one on stairs, who takes its height |
| 1, 3 | blocked |
| 2 | stairs: open, and the actor takes the cell's height |
| 5 | doorway: blocked, but a player who walks into an open exit's leaves by it |
| 4, 7 | open |

Sections 2-5 each start with u16 record count and u16 record size.
## Level section 2: placements

62-byte records of scenery that does something; see "2: things" below.

## Program file table

Before each file name near byte 98200 of the unpacked program: u16 width in
words?, u16 sprite count, u16 id, u8 colour bank, u8 colour bank. The counts
and banks match the files checked (characters 49 frames; `LIZMAN` 32, bank 15).
`LIZMAN.BIN` holds four walk frames for each direction, in the order N, NE, E,
SE, S, SW, W, NW.


## Level sections 1 and 3-5 (scenery that changes)

Read from the program (trigger handler at byte 132196, events at 127474, loader
at 128104-128944). Offsets in bytes.

- **1: stamps.** u16 count, then 3x3 blocks of cells (18 bytes). A cell with bit
  15 set (0xFFFE) leaves the map as it is.
- **3: triggers.** x, y, event, condition. Stepping on the cell raises the event,
  once per event. Condition 0: always. 1-8: only if the level has been entered by
  entrance n-1. 9-16: only on visit number n-9 to entrance 1. More: always.
- **4: changes.** 30 bytes: x, y (0), 9 words of scratch (8), word at 26, one byte
  at 28 (puff of smoke), signed stamp number at 29.
  Stamp >= 0: drawn over the map at load; the event brings the original back.
  Stamp < 0: the event draws stamp -n.
  Word 26, bit 15 clear and bit 13 set: event number is 0x10000 - (word | 0xC000).
  Bit 15 set: an exit. Low byte: nodes needed. Bits 8-12: exit number. It opens
  like an event when enough nodes are active.
- **5: pickups.** x, y, cell underneath, pickup cell. The map's height bits and
  trigger bit are kept. Pickup tiles are numbered from 0x17C.
- **2: things** (62 bytes): x, y, strength (8), script number (12), object kind it
  sends out (14), event those raise when they die (16), event that breaks it (18),
  event it raises when broken (54), and if negative (56), minus the event that
  wakes it. Shots into its cells of kind 3 use up its strength.
  Scripts: u32 at 0x40 of `LEVSDAT.BIN` points to the table, four u32 offsets
  each: idle, awake, broken, worn out. Steps: 8 n and 16 n draw stamp n (0:
  nothing, 0xFF: the map underneath), 14 raises its event, 4 repeats, 6 and 10
  end; 0, 20 and 22 take one byte (wait, puff, sound); 2, 12, 18, 24 none.

An open exit is entered by walking into a cell of kind 5. Doorways are at most two
cells each way; the exit is the one placed at the doorway's top left cell. Many
teleporters have an empty stamp, their doorway being drawn by an event.
Word 26 with neither bit: a barrier; the word is the shooting it takes.

A shot flies at the height of the shooter's floor: over anything lower, stopped by
anything higher, and by kinds 1, 3 and 5 at the same height (byte 91518).
It hits only what stands at exactly that height (byte 78018).
A character with 32x32 sprites takes up two cells side by side, and one row (from byte
92034): gaps of one cell are shut to people. Stairs lead to floor of any height only
upwards and downwards, not sideways. Pickups at another height block the way.
A block that is drawn marks its top left cell with bit 15. A shot that strikes a cell of
kind 3 or 5 looks for that mark in the cell above, above left, itself, left, two up and
two left, and so on (byte 93896), and counts against the thing or change placed there.
It does not matter whether a thing is awake: one that is not to be broken looks like rock.
So two blocks that wake each other are a choice: breaking one makes rock of the other.
A thing's awake script can put the map back (draw 0xFF), raise its event, and end it (6).
A trigger works only while its cell has bit 14: many are covered by a stamp at first.
Targets that pop up: idle draws 0xFF, awake draws one stamp, waits, and starts over; down for
as many steps as byte 59 of the record says. Shots count with their damage against things.
Object kind 8 is a pylon, or a node that is only for show: pictures 3-6 of `NODES.BIN` in turn
while it shoots, 0 while it is shut, 3 after its event, which does not take it away.
Only an exit to another level is announced; for a teleporter there is sound 0x25 (byte 129214).
Pictures of `EXPL1616.BIN`: a mine that is set is 42 for five steps and 43 for two. A bomb sends
out eight stars, `SP8X8.BIN` 28-30, that go through whatever they hit.
The computer's character does not set off triggers (byte 129864).

## `SNGARC.BIN`

29 u32 offsets, then RNC-packed entries.
- 0-3: songs of worlds 1-4, 4: of the shop and menus; see "Songs and effects".
- 7-22: objects placed on levels A-P. u16 byte length, then 20-byte records:
  x, y (pixels, top-left, 0), health (4), event that removes it (8), index into the level's
  object kinds (11), event raised when destroyed (17).
- 5, 6: see "Screens between levels".
- 23-26: the 40 pickup tiles of worlds 1-4, same format as the scenery tiles.

## `LEVSDAT.BIN` (packed)

u32 0 points to a table of 16 u32 pointers, one per level, each to:
object kinds, starts, exits (u32 each), world (u16).
- Object kind: 10 words; the first is what it is (7 = node).
- Start: x, y in pixels, one per entrance.
- Exit: level letter (ASCII), entrance, flag. An exit to its own level is a
  teleporter: the level carries on as it was.

## More graphics

`NODES.BIN`: 12 sprites of 16x48. `SP8X8.BIN`: 164 of 8x8, bullets included.
`EXPL1616.BIN`: 103 of 16x16. All four bitplanes interleaved by line, like tiles.
The pickup table (counter, amount, handler, sound, cash per tile) starts at byte
132530 of the program, one row of seven pointers per world.

## Pickup effects (program table at byte 132530)

Same tile numbers in every world for these; 20 more is the half-hidden copy.
| Tile | Effect |
|---|---|
| 0 | both characters back to full stamina |
| 2 | Death Zone token |
| 4 | brings the other character here (worlds 2-4) |
| 6, 8 | silver and gold key |
| 11 | one special power, up to 6 |
| 12 | weapon power-up |
| 13, 14 | food: 5 or 15 stamina, up to the character's most |
| 15-18, 20 | 5, 10, 15, 20, 10 treasure; 35-39: 5, 10, 15, 30, 10 |
| 19 | world 1: extra life, up to 31; other worlds: 100 treasure |
| 10, 30 | world 2: extra life (world 1: 39 none; world 4: 37) |
| 1, 3, 5, 7, 9, 10 | special abilities that go off when touched |
World 4 rearranges 32-37 and has 200 treasure at 39. Read the table, not this list.
Handlers: 130472 life, 130506 token, 130634/130638 food, 130688 special power,
130196 full stamina, 130270 bring. The table's fourth column adds to the score.

## Lives (bytes 8404, 107038, 130506)

A fallen character stays out until the other touches a token, the other falls
too, or the level ends. Each return costs a life. They come back at the last
token touched, or the level's start; the level itself is not reset.
`LEVSDAT.BIN`: u32 at 12 points to settings; word 8 of them is the lives at the
start (3). u32 at 8 points to six offsets of 14-byte character records in file
table order (Brigand, Mercenary, Gentleman, Navvie, Thug, Preacher); byte 7 is
their stamina.

## `PANEL.BIN` (packed), colour bank 2; bank 3 is the same dimmed

- 0: strips 16x24, four planes by line, 192 bytes each. 0-11 from x = 24;
  0-5 again from x = 224. Faces (sprite 48 of the character file, top 24 rows)
  at x = 0 and 192.
- 0x900: two 32x24 backs for the special ability. 0x1138: fourteen 16x16 icons.
- 0xC00: digits 8x7, 56 bytes; 0xE68: digits 8x9, 72 bytes; 0xE30 and 0xE40: a
  full and an empty pip, 8x2. In these only every second byte is used.
- Places, from each block's x (24 or 224): lives 0,3 (large digits, 7 apart);
  score 21,5 (six small, 6 apart); pips 86,3 (six, 3 lines apart); stamina bar
  8,18 (5 lines, one pixel for two points). Nodes left 137,6 (large);
  treasure 171,7 (small, four).

`GETREADY.BIN`: 7 pieces of 32x48, two pixels per byte, bank 9: "GET READY" (4)
and "PAUSED" (3).

## Monsters

Program, byte 0x216C6: 30 bytes per object kind: u32 animation, u32 routine that
moves it, u32 file entry (sprite size, count, number, colour bank as four u16,
then the name; 0 for none). Sprite sizes: 3 is 16x16 and 5 is 16x32, both four
planes by line; 4 is 32x32 and 8 is 32x48, two pixels per byte.

| Kind | File | | Kind | File | | Kind | File |
|---|---|---|---|---|---|---|---|
| 0 | SEWER | | 16 | FIRE_MAN | | 29 | STONEWAT |
| 3 | BEETLE | | 17 | EMPLACMT | | 30 | COCOON |
| 9 | DHTURRET | | 18 | MECHANIC | | 31 | LOBBER |
| 10 | BLOB | | 19 | GYRO_BIG | | 32 | HAND |
| 11 | ROCKMAN | | 20 | FROGGER | | 33 | MACE |
| 12 | SPIDER | | 21 | LIZMAN | | 34 | RAT |
| 13 | THUMPER | | 22 | SLUG | | 35 | ENGYBALL |
| 14 | COMPOST | | 23 | GUARD | | 36 | ROBOT |
| 15 | MISSLINK | | 25 | DUSTDEVL | | 37 | HALFTRAK |
| | | | 26, 27, 28 | KANGAROO, BEAST, STEAMJET | | 40, 41 | REVDOME, THEBARON |

Walking sheets: 32 images are four for each of eight directions, clockwise from
up; 40 are five each; 25 are three each and one more; GUARD has 28.

Placed object records, the rest (see `SNGARC.BIN`). One of the original's steps is
two of our ticks.
5 pixels it walks each step; 6 how eagerly it re-aims; 7 first image; 8 event that
takes it away; 9 round it walks (0: none), or for what stands still one more than the
direction it faces (0: turns to people); 12 shot type (0: does not shoot); 13 steps
between shots; 14 pixels a shot moves each step; 15 its range in cells; 16 damage.
Points for a kill: u32 at 14 of a level's entry in `LEVSDAT.BIN` points to a word for
each of the level's object kinds. Kind 39 has pictures but is hidden fire.

`LEVSDAT.BIN`: u32 at 0x10 points to rounds: u16 offsets, then a byte for each step
up to 0xFF (1 up, 2 down, 4 left, 8 right). u32 at 0x48: a byte for each of 43 kinds,
1 if it leaves a coin (5 for a small one, 10 for a large one). Word 9 of the settings
(u32 at 12): steps that a coin lies there.

Pictures of shots by type: `EXPL1616.BIN` 13 and 19: 92, 15: 72, 22: 65, 21: 61,
24 and 36: 32, 25: 77, 28: 36, 33: 44; `SP8X8.BIN` 11: 17, 12: 40 (eight directions),
29: 5 with 6 and 7 behind, 1 and 27: 1, 31: 143, 34: 147, 35: 151; 14, 30 and 39: `EMPLGUN.BIN`, three for each direction;
16: `THUMPER.BIN` from 4. 13, 19 and 25 go in all eight directions; 16 and 28 are thrown.
Coins: `SP8X8.BIN` 120 (silver) and 128 (gold), eight each. Bursts: `EXPL1616.BIN` 0-9
and stars 12-19, flashes 20-27; `EXPL3232.BIN` (32x32, two pixels per byte) 0-9, rings 10-17.

### Dens (things whose awake script has step 2)

Step 2 sends a monster out; 12 waits for the next one and wakes the script; 18 puffs.
Word 14 of the thing is an index into the level's object kinds, whose ten words are:
kind, health (low byte), speed, shot type, steps between shots, damage, shot speed and
range (a byte each), how eagerly it re-aims, round, first image. Word 16: event raised
when what came out dies. Word 58: how many in all (255: no end) and steps between them.
A den works only within three cells of the screen, and not while somebody stands on it.
Step 24 (in broken scripts) starts the first node that is not active yet: this is how
the four machines on P count. Word 56, if positive, is steps before the first one.
Kind 7 comes out as a node. Kind 8 sprays sparks along a doorway until its event. Kind 42 is a copy of the players' own characters.

### The Baron (kind 41, level P)

He comes from the den at 34,31, woken by event 16. His three shots are at u32 0x38 of
`LEVSDAT.BIN`, five words each: type (38, 39, 33), steps between (15, 30, 20), damage
(12, 26, 26), speed (5, 6, 7), range (9, 12, 12). He also turns an arm of lightning
(`BARONGUN.BIN`) through eight directions. His death ends the game (byte 79614).

## Characters' weapons

Word 0 of a character's record is the shot type: Brigand 5, Mercenary 2, Navvie 3,
Thug 7, Preacher 8, Gentleman 10. Tables in the program, one entry for each level of power:
- 3 and 5: straight, one more barrel every four levels up to four. Damage (words) at
  0x1470A and 0x147C4, going through (bytes) 0x1472C and 0x147E4, pictures (words)
  0x1473E and 0x147F4.
- 2 and 7: scattered. Damage 0x1469A and 0x149C6, shots less one 0x146A7 and 0x149D6,
  bits of scatter less three 0x146B4 and 0x149E6 (bytes).
- 8: a beam of five. Damage 0x14B1E, picture less 31 at 0x14B2A, distance apart 0x14B36.
- 10: a ball with two behind it, two of them from level 4. Damage 0x14CF2; pictures
  0x14D00, 0x14D04, 0x14D08.

## Screens between levels

`AM_BACK`, `AM_DEAD`, `AM_EQUIP`, `AM_OUTR0`, `AM_TITLE` (`.BIN`): 320x200, five whole
planes one after the other. So is entry 5 of `SNGARC.BIN`, the bonus screen. Entry 6 holds
the pieces for all of these, planes by line (four, or five where it says so):

- 2240 lamps 16x16 (5); 3920 arrows 16x19 (5); 6084 weapons 80x24; 11844 bars 48x8, full,
  half and empty; 12420 letters 16x8 (5), A to Z, dash, gap, 1, 2; 15700 levers and frames
  32x32 (5); 19540 fourteen abilities 16x18 (5) on green, 22060 the same on wood; 26500
  digits 16x8, each followed by a half-turned one; 29060 portraits 48x48; 37124 faces 32x32.
- Palettes by number, 256 colours: shop 43, bonus 47, `AM_DEAD` 45. Five planes use colours
  0-31; four planes a bank of sixteen: portraits and faces 2 to 7 in the order given below,
  weapons and the shop's bars 10, digits 11, the bonus screen's bars 12.

`STATIC.BIN` is not used by the shop: it holds shots and explosions. Palettes in the program are u16 count, then three bytes a colour:
32 colours from 141560 to 143226, 256 from 143324.

Attributes: u32 at 0x1C of `LEVSDAT.BIN`. For each of six characters (Brigand,
Mercenary, Gentleman, Navvie, Thug, Preacher) eleven levels of skill, five bytes each:
most weapon power, how many special abilities, most stamina, speed, wisdom.
Prices, u32 each, at 326 from there: number 3 life 500, 4 skill 300, 5 five stamina 75,
6 speed 250, 7 wisdom 80, 9 weapon power 250, 11 special power 150; special abilities
from number 20 by their number. At 466, four bytes for each character from the second
on: the ability they start with and up to three they can buy.

Special abilities: 1 bomb, 2 shot burst, 3 map, 4 destroy nodes, 5 repel monsters,
6 first aid, 7 freeze monsters, 8 shield, 9 party power, 10 air burst, 11 distract
monsters, 12 molotov, 13 ground mine, 14 dynamite. Up to six special powers; using an
ability takes one.

Those that lie on the floor (routines in the pickup table): 90392 freeze, 90418 repel, 90444
shield, 130262 molotov, 130334 party power, 130342 map, 130350 destroy nodes, 130358 shot
burst, 130366 bomb, 130380 dynamite, 130394 air burst, 130420 mine, 130446 distract. How long
they last, in the original's steps, from the settings at u32 0x0C: +0x14 distract 130, +0x16
shield 150, +0x1A repel 100, +0x1C freeze 110, +0x1E party power 150, +0x20 mine 300.

Skill can be bought once the rest, each as a part of what the present skill allows, comes to
85 percent on average (u16 at u32 0x30, + 4); wisdom counts only for the computer.

## Songs and effects

`RJP1SMOD` (Richard Joseph's player; the code is at byte 175548 of the program), then seven
chunks, each a u32 length and its data:

0. Instruments, 32 bytes: u32 sample, u32 vibrato and u32 tremolo curve (0: none), u16 envelope
   offset, volume, start, length, loop start, loop length (words), then start and end of both curves.
1. Envelopes, 6 bytes: first volume, highest, ticks between, volume to stay at, ticks to that,
   ticks to fade.
2. Songs, 4 bytes: a sequence for each channel, 0 for none.
3. and 4. u32 offsets of sequences and patterns.
5. Sequences: pattern numbers. 0 0 ends, 0 n goes back n, 0 n (from 0x80) m goes to sequence m.
6. Patterns: below 0x80 twice the number of a note (periods at 0x2B814); 0x80 end, 0x81 end of
   the note, 0x82 n ticks a row, 0x83 n rows a note, 0x84 n instrument, 0x85 n volume, 0x86 n and
   an s32: slide for n ticks by so many 65536ths of a period, 0x87 rest.

50 ticks a second. Sample offsets count from byte 4 of the instrument files: for worlds
`LEV9.INS` and then `LEVn.INS`; for entry 4 `SHOP.INS`; for `SHOP1.SNG`, the ending, `SHOP.INS`
with `SHOP1.INS` from 0x1721E. Songs of the ending: 19 the voice, 20 from when he goes, through the credits.

- **Music by area:** level section 6 has a byte for each 4x4 cells, low nibble the zone at the
  middle of the view (0: no change). Program 0x1DC10, 32 bytes a world: song of zones 1-15 from
  byte 0, disc track from byte 16 (0: none); both play together. From byte 128 the zone each
  level begins with. A song waits for the bar: ticks by world at 0x5BDE.
- **Effects** are single patterns of the world's songs. `LEVSDAT.BIN`, u32 at 0x20, 4 bytes each
  from number 1: flags, pattern, volume, priority. Flags: low nibble the worlds that have it (0:
  all), 0x20 any one of a list, 0x40 a list in order. Pattern 255 or volume 0: silent. Priority
  0x80: silences the rest. Lists: u32 at 0x24, u16 offsets, then words: pattern and volume, with
  a count first (any) or 65535 last (in order).
- **What has which:** pickups by the fifth pointer of their table, u16 each; abilities from
  0x20D04, u16 each; monsters' shots by type from 0x14546; coin 32, something out of a den 36,
  what else dens and scenery do by their scripts (99, 100); a shot at a den is 43: silent.
  Spoken: 62 "players activated" and 94 "player activated" after "GET READY", 63 "level complete",
  64 "world complete". Others: see `ce-app/src/sound.rs`.

## The disc

Track 1 is data, 2 the story, 3 shop and hiring, 4 title and menus, 5-14 levels. The story's
pictures go by the list at 0x9990, in ticks. In a CHD a frame is 2352 bytes and 96 of subcode;
tracks fill up to four frames; samples have the high byte first.

## Story, title, hiring and ending

- `ENGINPIC.PIC` (112x464), `A-BARON2`, `A-BARON`, `A-MANOR`, `A-MUTANT`, `GROUP` (`.PIC`, 320x200):
  eight whole planes, in this order with palettes 49, 53, 51, 59, 61, 71.
- `.ANI`: `FORM ILBM` after `FORM ILBM`, each with `ANHD` (method 5) and `DLTA`: eight u32 to
  the planes, then for each byte column a count of steps: 1-127 skip lines, 0 n b repeat,
  128+n copy. Each frame changes the one before the last.
- `SNGARC.BIN` 27 is the hiring screen (palette 19), 28 the title (17): five whole planes.
- `AM_BACK` with palette 11 is behind the menu. `AM_FONT.BIN`: 16x16, five planes by line:
  A-Z, gap, 0-9, `&`, `#`, arrow, END, arrow, dot; from 43 the same lit. `AM_ITEXT.BIN` from
  3072: 8x8, one plane, A-Z `& ( ) - .` 1 9 9 3.
- Texts in the program end lines with bytes that are not letters, and the whole with 0: story
  43297, 43348, 43447, 43609; reports 43738 to 44478; ending 48120; credits 68297.
- Ending, palette 37: `AM_OUTR0` behind; `AM_OUTR1` seven faces 80x96 at 119,48; `AM_OUTR2` ten
  mouths 48x48 at 137,102, from 14400 three upper eyes 48x16 at 138,81, from 15840 lower at 137,91.
  From 48264 of the program three bytes a step choose mouth, upper and lower, counted from one.
  He starts 21 ticks after the voice; a step is two ticks.
