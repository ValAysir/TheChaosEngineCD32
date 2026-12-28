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
| 0, 6 | floor: open only to an actor of the same height |
| 1, 3 | blocked |
| 2 | stairs: open, and the actor takes the cell's height |
| 5 | blocked to monsters; the player has a special case (not decoded) |
| 4, 7 | open |

Sections 2-5 each start with u16 record count and u16 record size.
## Level section 2: placements

62-byte records. Word 0 = x cell, word 1 = y cell, word 6 = kind (meaning not
decoded). Checked by drawing them on levels A: they sit on spawn holes, rock
dens and open ground.

## Program file table

Before each file name near byte 98200 of the unpacked program: u16 width in
words?, u16 sprite count, u16 id, u8 colour bank, u8 colour bank. The counts
and banks match the files checked (characters 49 frames; `LIZMAN` 32, bank 15).
`LIZMAN.BIN` holds four walk frames for each direction, in the order N, NE, E,
SE, S, SW, W, NW.

Unknown: the player start position; sections 1 and 3-6.
