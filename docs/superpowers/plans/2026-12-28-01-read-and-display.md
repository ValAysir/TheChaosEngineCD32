# Read and Display Implementation Plan (milestone 1 of 6)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust program that reads the CD32 files and shows any level with a character on it, sharply scaled, scrolled with a controller.

**Architecture:** `ce-data` is a pure library (no SDL) that unpacks and decodes the original files. `ce-app` composes a 320x256 frame in memory and SDL3 only scales it to the window and reads input.

**Tech Stack:** Rust (stable), `sdl3 = "0.24"` with feature `build-from-source-static`, `thiserror`.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`

## Global Constraints
- Windows and Linux.
- Original graphics, scaled by whole numbers with no smoothing.
- No original game data in the repository, including test fixtures, screenshots and palette tables.
- Data folder comes from `--data <dir>` or `CHAOS_DATA` (here: `F:\Projects\Chaos Engine\ChaosEngine CD32`). Never write into it.
- The repository root is `F:\Projects\Chaos Engine\port`.
- Tests that need real data are `#[ignore]`; run them with `cargo test -- --ignored`.
- All multi-byte values in the data are big-endian unless stated.
- Deviation from the spec: files are small, so they are decoded at startup with no on-disk cache. Cutscenes, text and CD audio come in later plans.

## Review Focus
1. Wrong or missing data folder: a message naming the folder and the first missing file, no panic. (Task 3)
2. File names in different case on Linux (`navvie.bin` for `NAVVIE.BIN`): still found. (Task 3)
3. Truncated or damaged packed file: an error naming the file, no panic. (Task 1)
4. Window smaller than 320x256, or minimised to 0x0: no panic or divide by zero. (Task 4)
5. Controller unplugged and replugged while running: input resumes. (Task 4)

## Files
- `Cargo.toml` (workspace), `.gitignore`
- `crates/ce-data/src/{lib.rs, rnc.rs, gfx.rs, level.rs, palette.rs}`, `tests/real_data.rs`
- `crates/ce-app/src/{main.rs, scale.rs, compose.rs, input.rs}`

---

### Task 1: Workspace and RNC unpacker

**Files:** Create workspace, `.gitignore` (`target/`, `_to_delete/`, `recon/`), `crates/ce-data/src/{lib.rs,rnc.rs}`, `tests/real_data.rs`

**Produces:** `rnc::is_packed(&[u8]) -> bool`, `rnc::unpack(&[u8]) -> Result<Vec<u8>, RncError>`, `rnc::crc16(&[u8]) -> u16`

A working Python version, checked against these files, is in `docs/superpowers/reference/rnc.py`. Port it, with every index bounds-checked.

- [ ] **Step 1:** `git init` in `port`, create the workspace.
- [ ] **Step 2: Failing tests**

```rust
#[test] fn crc_is_arc() { assert_eq!(rnc::crc16(b"123456789"), 0xBB3D); }
#[test] fn rejects_damaged_input() {
    assert!(rnc::unpack(b"RNC\x01").is_err());
    assert!(rnc::unpack(b"nope").is_err());
    let mut h = b"RNC\x01".to_vec(); h.extend([0xFF; 14]); // absurd lengths
    assert!(rnc::unpack(&h).is_err());
}
// real_data.rs, #[ignore]
// GROUP.PIC -> 64000 bytes; LEVSDAT.BIN -> 15918; PREACHER.BIN -> 25088;
// ACHAOS[628..] -> 696328 bytes with crc16 == 0x683F
```
- [ ] **Step 3:** `cargo test -p ce-data` fails to compile.
- [ ] **Step 4: Implement.** Header: `RNC\x01`, u32 unpacked len, u32 packed len, u16 unpacked CRC, u16 packed CRC, 2 bytes, then data. Verify both CRCs. Cap unpacked length at 4 MiB.
- [ ] **Step 5:** `cargo test -p ce-data -- --include-ignored` passes. Commit `feat: RNC unpacker`.

### Task 2: Tiles, sprites and level maps

**Files:** Create `gfx.rs`, `level.rs`

**Produces:**
- `pub struct Tile(pub [u8; 256]);` `pub struct Sprite(pub [u8; 1024]);` (row-major colour indices 0..15)
- `gfx::decode_tiles(&[u8]) -> Result<Vec<Tile>, DataError>`, `gfx::decode_sprites(&[u8]) -> Result<Vec<Sprite>, DataError>`
- `Level { width: u16, height: u16, id: u16, cells: Vec<u16> }`, `Level::parse(&[u8]) -> Result<Level, DataError>`, `Level::tile_at(&self, x: u16, y: u16) -> Option<u16>`

Formats (confirmed by rendering):
- Tile: 16x16, 128 bytes, 4 bitplanes interleaved by line (row 0 planes 0..3, two bytes each, then row 1), leftmost pixel is the top bit. Plane 0 is bit 0.
- Character sprite: 32x32, 512 bytes, two pixels per byte, high nibble on the left.
- Level (`A1CHAOS.CAS` .. `P1CHAOS.CAS`): 16 u32 section offsets. Section 0 is u16 width, u16 height, u16 id, then width*height u16 cells. Tile number = `cell & 0x1FF`. The upper 7 bits are not yet understood; keep the whole cell.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn tile_planes() {
    let mut d = [0u8; 128]; d[0] = 0x80; d[6] = 0x80; // planes 0 and 3, pixel 0
    let t = gfx::decode_tiles(&d).unwrap();
    assert_eq!((t[0].0[0], t[0].0[1]), (9, 0));
}
#[test] fn sprite_nibbles() {
    let mut d = [0u8; 512]; d[0] = 0xAE;
    let s = gfx::decode_sprites(&d).unwrap();
    assert_eq!((s[0].0[0], s[0].0[1]), (10, 14));
}
#[test] fn partial_record_is_error() {
    assert!(gfx::decode_tiles(&[0; 127]).is_err());
    assert!(gfx::decode_sprites(&[0; 511]).is_err());
    assert!(Level::parse(&[0; 10]).is_err());
}
// real_data.rs, #[ignore]
// LEV1BAK.BIN: 380 tiles, sum of all indices == 996054
// NAVVIE.BIN: 49 sprites, sum of all indices == 298906
// A1CHAOS.CAS: 66 x 84, id 259, cells[0..4] == [2721; 4]
// E1CHAOS.CAS: 60 x 120, id 512
// P1CHAOS.CAS (packed): 70 x 90, id 1289
```
- [ ] **Step 2:** Run, confirm failure.
- [ ] **Step 3:** Implement the three decoders, all returning errors on short input.
- [ ] **Step 4:** `cargo test -p ce-data -- --include-ignored` passes. Commit.

### Task 3: Opening the data folder

**Files:** Modify `lib.rs`; create `palette.rs`

**Consumes:** Tasks 1 and 2.
**Produces:**
- `GameData::open(dir: &Path) -> Result<GameData, DataError>`
- `GameData::file(&self, name: &str) -> Result<Vec<u8>, DataError>` (any case; unpacks if packed)
- `GameData::level(&self, letter: char) -> Result<Level, DataError>` ('A'..='P')
- `GameData::tiles(&self, letter: char) -> Result<Vec<Tile>, DataError>`
- `GameData::sprites(&self, name: &str) -> Result<Vec<Sprite>, DataError>`
- `pub struct Palette(pub [u32; 16]);` (0x00RRGGBB), `Palette::grey() -> Palette`

Tilesets: A-D `LEV1BAK`, E-H `LEV2BAK`, I-L `LEV3BAK`, M-P `LEV4BAK` (240 tiles) followed by `LEV5BAK` (140). The M-P pairing is inferred from the counts; `LEV6BAK` also has 140 and is confirmed or swapped in Task 4.

- [ ] **Step 1: Failing tests** (temp folders with synthetic files)

```rust
#[test] fn finds_files_in_any_case()   // write "navvie.bin", file("NAVVIE.BIN") is Ok
#[test] fn names_folder_and_file()     // empty dir: error text contains the dir and "A1CHAOS.CAS"
#[test] fn damaged_file_is_named()     // "X.BIN" = b"RNC\x01junk": error text contains "X.BIN"
#[test] fn bad_level_letter()          // level('Q') is Err
// real_data.rs: every letter A..=P: each cell & 0x1FF < tiles(letter).len()
```
- [ ] **Step 2:** Run, confirm failure.
- [ ] **Step 3:** Implement. `open` checks for the 16 level files, 6 tilesets and 6 character files (`NAVVIE`, `THUG`, `MERCENRY`, `GENTLMAN`, `BRIGAND`, `PREACHER`, all `.BIN`).
- [ ] **Step 4:** Tests pass. Commit.

### Task 4: Window, scaling and scrolling

**Files:** Create `crates/ce-app/src/{main.rs,scale.rs,compose.rs,input.rs}`

**Consumes:** `GameData`, `Level`, `Tile`, `Sprite`, `Palette`.
**Produces:**
- `scale::fit(win_w: u32, win_h: u32) -> Option<Viewport>`, `Viewport { x: i32, y: i32, w: u32, h: u32 }`
- `compose::frame(level: &Level, tiles: &[Tile], sprite: &Sprite, pos: (i32, i32), tile_pal: &Palette, sprite_pal: &Palette, out: &mut [u32])` (320x256; `pos` is the sprite's top-left in map pixels; camera centres on it, clamped to the map; sprite index 0 is transparent)
- `compose::camera(level: &Level, pos: (i32, i32)) -> (i32, i32)`
- `input::dir8(x: i16, y: i16) -> Option<Dir8>` (dead zone: length < 8000)

The 320x256 view is a placeholder for the original's visible area; check it against the game in an emulator and change the constant if needed.

- [ ] **Step 1: Failing tests**

```rust
assert_eq!(fit(1920, 1080), Some(Viewport { x: 320, y: 28, w: 1280, h: 1024 }));
assert_eq!(fit(320, 256),   Some(Viewport { x: 0, y: 0, w: 320, h: 256 }));
assert_eq!(fit(300, 200),   Some(Viewport { x: -10, y: -28, w: 320, h: 256 })); // cropped, 1x
assert_eq!(fit(0, 0), None);
// camera on a 66x84 level
assert_eq!(camera(&level, (0, 0)), (0, 0));
assert_eq!(camera(&level, (9999, 9999)), (66*16 - 320, 84*16 - 256));
assert_eq!(dir8(0, 0), None);
assert_eq!(dir8(32767, 0), Some(Dir8::E));
assert_eq!(dir8(23000, -23000), Some(Dir8::NE));
```
- [ ] **Step 2:** Run, confirm failure.
- [ ] **Step 3:** Implement. Streaming texture, nearest-neighbour scale mode, vsync, fixed 50 Hz update (PAL). Handle gamepad added/removed events. Left stick or d-pad or arrow keys move 2 px per tick; shoulder buttons or `[` `]` change level; `C` or the north button changes character; Esc quits. Fullscreen on F11.
- [ ] **Step 4:** `cargo test` passes; `cargo run -p ce-app -- --data "<dir>"` shows level A in grey.
- [ ] **Step 5: Manual checks.** Resize and minimise; replug the controller; view levels M-P and, if scenery is garbled, swap `LEV5BAK` for `LEV6BAK` per level.
- [ ] **Step 6:** Commit.

### Task 5: Real colours

The one unknown. The unpacked program (`ACHAOS` from byte 628) has an AGA copper list at offset 655788 whose colour values are zero and filled in while running.

**Files:** Modify `palette.rs`, `main.rs`; create `docs/formats.md`

**Produces:** `GameData::tile_palette(&self, letter: char) -> Result<Palette, DataError>`, `GameData::sprite_palette(&self, letter: char) -> Result<Palette, DataError>`

- [ ] **Step 1:** Disassemble the unpacked program (Python `capstone`, 68000 and 68020) and find the code that writes into the copper list at 655788. Follow it back to the source tables.
- [ ] **Step 2:** If that stalls after a few hours, stop and ask for emulator screenshots of one level per world; match colour indices to screen colours instead.
- [ ] **Step 3: Failing test** (`#[ignore]`): for every letter, both palettes load, colour 0 is in range `0x000000..=0xFFFFFF`, and at least 12 of 16 entries differ. Add exact values for level A once found, as a CRC of the table, not the colours themselves.
- [ ] **Step 4:** Implement, reading the tables from the player's `ACHAOS` at run time.
- [ ] **Step 5:** Compare levels A, E, I, M side by side with the emulator. Record offsets and format in `docs/formats.md`. Commit.

---

## Later plans
2. One playable level. 3. Partner and two players. 4. Whole game. 5. Online. 6. Third player.
