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

Unknown: upper seven bits of a level cell; level sections 1-6.
