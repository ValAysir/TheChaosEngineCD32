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
  end; 0, 20 and 22 take one byte (sound, puff, wait); 2, 12, 18, 24 none.

An open exit is entered by walking into a cell of kind 5. Doorways are at most two
cells each way; the exit is the one placed at the doorway's top left cell. Many
teleporters have an empty stamp, their doorway being drawn by an event.
Word 26 with neither bit: a barrier; the word is the shooting it takes.

A shot flies at the height of the shooter's floor: over anything lower, stopped by
anything higher, and by kinds 1, 3 and 5 at the same height (byte 91518).
The computer's character does not set off triggers (byte 129864).

## `SNGARC.BIN`

29 u32 offsets, then RNC-packed entries.
- 7-22: objects placed on levels A-P. u16 byte length, then 20-byte records:
  x, y (pixels, top-left, 0), health (4), event that removes it (8), index into the level's
  object kinds (11), event raised when destroyed (17).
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
