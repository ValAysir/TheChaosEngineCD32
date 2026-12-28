# First Playable Level Implementation Plan (stage 2 of 6)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One player walks level A with walls and heights, turns and animates, shoots with twin-stick controls, and fights one kind of monster.

**Architecture:** A new `ce-sim` crate holds all game state and rules, deterministic and free of SDL, so rollback netcode can use it in stage 5. `ce-app` turns devices into `Input`, steps the world at 50 Hz and draws it.

**Tech Stack:** Rust, `sdl3 = "0.24"`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`. Formats so far: `docs/formats.md`.

## Global Constraints
- Windows and Linux. Whole-number scaling, no smoothing.
- `ce-sim` uses integers only, no clocks, no `HashMap`/`HashSet` iteration, no SDL; `World` is `Clone`.
- No original game data in the repository (tests of real data are `#[ignore]` and hold only counts and CRCs).
- Work on branch `2026-12-28-02-first-playable`.
- Look and feel matter; exact reproduction does not. All tuning numbers live in `crates/ce-sim/src/tuning.rs`.

## Review Focus
1. Pushing diagonally into a wall: the character slides along it, and never gets stuck inside.
2. Actor or bullet at the map edge: no wrap-around or panic.
3. Fire held with no aim direction: shoots the way the character faces.
4. Two worlds fed the same inputs stay identical, including after `clone`.
5. Changing level or character mid-action: bullets and monsters are reset, no stale indices.

## What is known about level cells (seen on screen, not yet confirmed in the program)
`cell >> 9`: bits 0-1 height (0..2; 3 = joins heights), bit 2 solid, bit 3 stairs/ladder, bit 5 trigger.

---

### Task 1: Cell attributes and level sections

**Files:** Modify `crates/ce-data/src/level.rs`, `tests/real_data.rs`, `docs/formats.md`

**Produces:**
- `Level::cell(x: u16, y: u16) -> Option<Cell>`; `Cell { tile: u16, height: u8, solid: bool, stairs: bool, trigger: bool }`
- `Level::section(n: usize) -> &[u8]` (the 16 offsets; keep the raw bytes)
- `level::records(section: &[u8]) -> Result<Vec<&[u8]>, DataError>` (u16 count, u16 size, then records; sections 2..=5)

- [ ] **Step 1: Confirm the movement rule in the program.** In the unpacked `ACHAOS`, the level loader is near byte 96060 and the map pointer is `$b1c(a5)`. Find the code that tests a cell before moving an actor. Record the rule in `docs/formats.md`; if it differs from the table above, follow the program.
- [ ] **Step 2: Failing tests**
```rust
// cell 0x0A05 = 5<<9 | 5 : tile 5, height 1, solid
assert_eq!(l.cell(0,0), Some(Cell{tile:5, height:1, solid:true, stairs:false, trigger:false}));
// records: [0,2, 0,4, 1,2,3,4, 5,6,7,8] -> two 4-byte records; a short body is Err
// real data, level A: records(section(3)).len()==105, (4)==15, (5)==18, (2)==30
```
- [ ] **Step 3:** Run, see failure; implement; run `cargo test -- --include-ignored`; commit.

### Task 2: Simulation core and collision

**Files:** Create `crates/ce-sim/{Cargo.toml, src/{lib.rs, map.rs, dir.rs, tuning.rs}}`; move `Dir8` out of `ce-app`.

**Produces:**
- `Dir8 { N, NE, E, SE, S, SW, W, NW }` (this order; `index()` gives 0..8), `Dir8::step()`
- `Map::from_level(&Level) -> Map`
- `Input { walk: Option<Dir8>, aim: Option<Dir8>, fire: bool, lock: bool }`
- `Actor { x: i32, y: i32, height: u8, facing: Dir8, walking_ticks: u32 }` (x, y = sprite top-left in pixels)
- `World::new(map: Map, start: (i32, i32)) -> World`, `World::step(&mut self, inputs: &[Input])`, `World::player(&self) -> &Actor`, `World::checksum(&self) -> u64`

Rules: collision box is x+8..x+24, y+16..y+30. Axes move separately (sliding). Walk speed 2 px per tick. A solid cell or off-map always blocks; otherwise entry is allowed when the heights match, or either cell is height 3 or stairs (adjust to Task 1's finding). The actor takes the height of the cell under its box centre.

- [ ] **Step 1: Failing tests** on small hand-built maps: `stops_at_solid`, `slides_along_wall_on_diagonal`, `cannot_leave_map`, `cannot_step_to_other_height`, `stairs_change_height`, `same_inputs_same_checksum_including_clone`.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 3: Twin-stick controls, facing and animation

**Files:** Modify `ce-sim/src/lib.rs`, `ce-app/src/{main.rs,input.rs,compose.rs}`, `README.md`

**Produces:** `Actor::frame(&self, firing: bool) -> usize`

Frames (seen in `NAVVIE.BIN`, directions in `Dir8` order): standing `d`; walking `8 + 4*d + step`, step advancing every 6 ticks; firing `40 + d`; 48 is a portrait.

Facing: with `lock` held it does not change; else `aim`, else `walk`, else unchanged.

Controller: left stick/d-pad walk; right stick aims and fires while pushed; A fires the way faced; left shoulder or left trigger locks; Start/Back next/previous level; Y character. Keyboard: arrows walk, Z fires, X locks, `[` `]` level, C character.

- [ ] **Step 1: Failing tests:** `aim_overrides_walk_for_facing`, `lock_keeps_facing`, `frame_numbers` (N standing = 0, E walking first step = 16, W firing = 46), `fire_without_aim_uses_facing`.
- [ ] **Step 2:** Implement; all frames loaded into the scene, not just the first; pass; update README; commit.
- [ ] **Step 3: Manual check** with a controller: strafing and standing fire feel right.

### Task 4: Shooting

**Files:** Create `ce-sim/src/bullet.rs`; modify `compose.rs`

**Produces:** `Bullet { x: i32, y: i32, dir: Dir8, life: u8 }`, `World::bullets(&self) -> &[Bullet]`

Tuning: 6 px per tick, one shot per 10 ticks while fire or aim is held, life 40 ticks, from the box centre pushed 12 px along facing. Solid cells and the map edge remove a bullet; height does not.

- [ ] **Step 1: Failing tests:** `held_fire_shoots_every_ten_ticks`, `bullet_stops_at_wall`, `bullet_removed_at_map_edge`, `bullet_expires`.
- [ ] **Step 2:** Implement. Draw the original bullet graphic if `SP8X8.BIN` (82 records of 64 bytes, unverified) decodes cleanly; otherwise a 4x4 dot, noted in the README. Commit.

### Task 5: Find the monsters and the start position

The second unknown. The loader stores section pointers at `$f38` (section 2), `$f3c` (3), `$f40` (4), `$f44` (5), `$750` (6). Working guesses to test: 2 = monster placements (30 records of 62 bytes, starting x, y in cells), 3 = trigger cells [?, x, y, id], 4 = what each trigger id does, 5 = items and nodes.

**Files:** Create `ce-data/src/spawn.rs`; modify `lib.rs`, `docs/formats.md`

**Produces:** `GameData::spawns(letter) -> Result<Vec<Spawn>, DataError>` (`Spawn { x: u16, y: u16, kind: u16 }`, in cells), `GameData::start(letter) -> Result<(u16, u16), DataError>`, `GameData::monster(letter, kind) -> Result<(Vec<Sprite>, Palette), DataError>`

- [ ] **Step 1:** Trace the code reading each pointer; find the player start position and the file and colour bank for each monster kind.
- [ ] **Step 2:** If a part stalls after a few hours, hand-enter only that part for level A (positions I choose, file picked by eye), and say so in the README.
- [ ] **Step 3: Failing tests** (real data): every spawn on A is on the map and on a non-solid cell; `start('A')` is non-solid; the monster sprites load.
- [ ] **Step 4:** Implement, document, commit.

### Task 6: One monster

**Files:** Create `ce-sim/src/monster.rs`; modify `lib.rs`, `compose.rs`, `main.rs`

**Produces:** `World::add_monster(x: i32, y: i32)`, `World::monsters(&self) -> &[Monster]`

Tuning: wakes within 160 px, walks 1 px per tick toward the player with the Task 2 collision, dies after 3 hits, touching costs 1 of 20 health with 25 ticks of immunity. At 0 health the player returns to the start with full health and monsters reset.

- [ ] **Step 1: Failing tests:** `sleeps_until_near`, `does_not_walk_through_walls`, `three_hits_kill`, `touch_hurts_once_per_immunity`, `death_resets_level`.
- [ ] **Step 2:** Implement and draw (health in the window title for now). Changing level or character builds a new `World`. Commit.
- [ ] **Step 3: Manual check:** play level A.

---

## Not in this stage
Items, keys, nodes, exits, other monster kinds, sound, partner, menus, status panel.
