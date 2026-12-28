# Finish a Level Implementation Plan (stage 4a of 6)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Start where the original starts, open the way with triggers and keys, activate the nodes, and leave by the exit to the next level.

**Architecture:** `ce-data` reads the level's triggers, changes, pickups, objects, starts and exits. `ce-sim`'s `World` owns the changeable map and raises events; `ce-app` draws the world's cells and loads the next level when the world says it is finished.

**Tech Stack:** Rust, `sdl3 = "0.24"`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`. Formats: `docs/formats.md`.

## Global Constraints
- Windows and Linux. Whole-number scaling, no smoothing.
- `ce-sim`: integers only, no clocks, no hash iteration, no SDL; `World` is `Clone`; all tuning in `tuning.rs`; every changing field is in `checksum()`.
- One input per character per tick.
- No original game data in the repository.
- Work on branch `2026-12-28-04a-finish-a-level`.

## From the original
- Trigger squares and keys raise numbered events, each once. An event changes 3x3 blocks of scenery.
- Exits open once enough nodes are active. Some levels have several exits, leading to different places.
- An exit to the same level is a teleporter.

## My calls (say if you want any different)
- Either character can set off a trigger or key, the computer partner included.
- The level ends as soon as one character enters an open exit; both go through.
- A node takes shots like a monster and cannot be walked through while standing.
- The level restarting (both down) puts back scenery, nodes, keys and events.
- Keys are collected now. Other pickups are drawn but do nothing until 4b.
- Monsters stay as the lizard men, placed as now, until 4c.
- Level P's gate needs the final boss, so P is not finishable until 4c. The last exit goes back to level A for now.

## Review Focus
1. Scenery changing while a character, monster or bullet is on it: nobody is left stuck in a solid cell.
2. Two exits opening on the same level: each leads to its own level and entrance.
3. Both characters touching a key or trigger on the same tick: one event, one key.
4. Restarting after events and nodes: the level is exactly as first loaded.
5. A teleporter exit: both characters move together, and nodes and scenery are kept.

---

### Task 1: Read the level's contents

**Files:** Create `ce-data/src/{contents.rs, archive.rs}`; modify `ce-data/src/{lib.rs, gfx.rs}`; test `ce-data/tests/real_data.rs`

**Produces:**
- `Contents { stamps: Vec<[u16; 9]>, triggers: Vec<Trigger>, changes: Vec<Change>, pickups: Vec<Pickup>, objects: Vec<Object>, starts: Vec<(u16, u16)>, exits: Vec<Exit> }`
- `Trigger { x, y, event, condition: u16 }`, `Change { x, y: u16, when: When, stamp: i8 }`, `enum When { Event(u16), Nodes { needed: u8, exit: u8 } }`, `Pickup { x, y, under, cell: u16 }`, `Object { x, y: u16, kind: u16, strength: u8, event: u8 }`, `Exit { level: char, entrance: u16 }`
- `GameData::contents(letter) -> Result<Contents, DataError>`, `GameData::nodes() -> Result<Vec<Sprite>, _>`; `GameData::tiles` also returns the pickup tiles from 0x17C

- [ ] **Step 1: Failing tests** on hand-made bytes for each record, including short records giving `Err`; and on real data (ignored): level A has 3 nodes, start (152, 1234), one exit needing 3 nodes to `('B', 0)`; every level parses, its exits name levels A-P, and every stamp number exists.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 2: Events and changing scenery

**Files:** Create `ce-sim/src/events.rs`; modify `ce-sim/src/{lib.rs, map.rs}`

**Produces:** `World::new(map, setup: Setup)` with `Setup` holding the same data in `ce-sim`'s own types; `World::cell(x, y) -> u16` for drawing; private `raise(event: u16)`.

- [ ] **Step 1: Failing tests:** `trigger_fires_its_event_once`, `event_restores_the_original_scenery`, `event_with_negative_stamp_draws_it`, `entrance_condition_holds_back_a_trigger`, `key_is_collected_and_fires_its_trigger`, `both_on_one_key_collect_it_once`, `nobody_is_left_inside_changed_scenery` (moved to the nearest open cell), `restart_puts_everything_back`.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 3: Nodes and exits

**Files:** Create `ce-sim/src/node.rs`; modify `ce-sim/src/{lib.rs, bullet.rs, partner.rs}`

**Produces:** `World::nodes() -> &[Node]` with `Node { x, y, health, active }`, `World::nodes_left() -> u8` (until the next exit opens), `World::finished() -> Option<Exit>`

- [ ] **Step 1: Failing tests:** `node_activates_after_its_strength_in_hits`, `active_node_raises_its_event`, `exit_opens_at_its_node_count`, `closed_exit_does_nothing`, `open_exit_finishes_with_its_own_destination`, `teleporter_moves_both_and_keeps_the_level`, `partner_shoots_a_node_it_can_see` (when no monster is in sight).
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 4: On screen

**Files:** Modify `ce-app/src/{main.rs, compose.rs}`, `README.md`

- Draw `World::cell`, nodes (idle and active frames from `NODES.BIN`), pickups with see-through backgrounds, and the real bullet graphics from `SP8X8.BIN`.
- Show how many nodes are left as a small number at the top until the 4b panel.
- Start both characters at the entrance's start. On `finished()`, load that level and entrance, keeping characters and who is playing. Back and `[` `]` still skip levels.

- [ ] **Step 1: Failing tests** in `compose.rs`: `pickup_colour_zero_shows_the_floor`, `node_count_is_drawn`.
- [ ] **Step 2:** Implement; pass; commit.
- [ ] **Step 3: Whole-game check** (ignored test, real data): on every level A-O, walking reach grown by raising each reachable trigger's and node's event arrives at an exit to the next level. Any level that does not is looked at and the reason written down.
- [ ] **Step 4: Manual check:** play level A from start to exit and arrive on level B.

## Not in this stage
Effects of pickups other than keys, status panel, lives (4b). Real monsters, generators, explosions, weapon levels (4c). Character hire, bonus and equip screens, saves (4d). Sound (4e).
