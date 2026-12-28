# Dens and the Baron Implementation Plan (stage 4c, second half)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Monsters come out of dens and ambushes as in the original, the gates on O and P open, and beating the Baron ends the game: all sixteen levels can be finished.

**Architecture:** `ce-data` reads what each den sends out into the same record as a placed object. `ce-sim/src/den.rs` holds each den's state and gives the world monsters or nodes to add. The Baron is one more family in `monster.rs`' place, in his own file.

**Tech Stack:** Rust, `sdl3 = "0.24"`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`. Formats: `docs/formats.md`.

## Global Constraints
- Windows and Linux. Whole-number scaling, no smoothing.
- `ce-sim`: integers only, no clocks, no hash iteration, no SDL; `World` is `Clone`; tuning in `tuning.rs`; every changing field is in `checksum()`.
- No original game data in the repository. Work on branch `2026-12-28-04c2-dens-and-baron`.

## My calls
- Dens work near the screen only, and never while somebody stands on them, as in the original.
- At most 24 monsters from dens are alive at once. An endless den has one out at a time.
- What comes out hunts at once, but does not hurt or shoot for its first 25 ticks; a puff shows where.
- A den that has been shot to pieces sends nothing more.
- Damage stays at a third, the Baron's included.
- Copies of the players (K) look like the two characters being played, use a rock-thrower's shot, and are killed like any monster.
- When the Baron dies everything else dies with him. "THE END" shows, then fire starts a new game. The original's closing pictures come with the other screens (4d).

## Review Focus
1. A den partly inside scenery or beside a wall: what comes out always stands somewhere it can walk from.
2. Two people or a person and the computer standing on or near a den for a long time: not stuck, not flooded.
3. Starting again, teleporting, and coming back from a fall, with dens half used.
4. Event chains on O and P: each gate opens however the monsters die, and `gone_on` works for events raised by other events.
5. The Baron dying at the same moment as the last player.

---

### Task 1: Read what dens send out

**Files:** Modify `ce-data/src/contents.rs`; test `ce-data/tests/real_data.rs`

**Produces:** `Thing` gains `den: Option<Den>`; `Den { sends: Object, count: u8, pause: u16, hidden_puff: bool }` with `sends.event` from word 16 and `sends.x, sends.y` the middle of its 3x3 cells; `GameData::baron() -> Result<[Object; 3], _>` for his shots.

- [ ] Failing tests: script step 2 makes a den; count and pause; A has 24 dens, K 79; P's den at 34,31 sends kind 41 on event 16. See failure; implement; pass; commit.

### Task 2: Dens at work

**Files:** Create `ce-sim/src/den.rs`; modify `ce-sim/src/{lib.rs, scenery.rs, monster.rs, tuning.rs}`

- [ ] Failing tests: `an_ambush_waits_for_its_trigger`, `sends_out_its_number_then_stops`, `waits_while_someone_stands_on_it`, `sleeps_off_the_screen`, `a_broken_den_sends_nothing`, `what_comes_out_can_walk`, `newcomers_do_no_harm_at_first`, `never_more_than_the_most_at_once`, `a_node_can_come_out`, `deaths_raise_the_dens_event`, `starting_again_refills_dens`, `chained_events_take_monsters_away`.
- [ ] See failure; implement; pass; commit.

### Task 3: The rest of the monsters

Kinds seen only from dens: 12, 15, 18, 19, 22, 26, 32, 34, 35, 36, 37, 42. Machinery (8): steam from the pipes of O and P.

- [ ] Failing tests: `each_kind_moves_and_hurts`, `copies_look_like_the_players`, `machinery_stops_when_its_event_comes`. See failure; implement; pass; commit.

### Task 4: The Baron and the end

**Files:** Create `ce-sim/src/baron.rs`; modify `ce-sim/src/lib.rs`, `ce-app/src/{main.rs, panel.rs, effects.rs}`

- [ ] Failing tests: `he_comes_when_his_room_is_entered`, `his_arm_turns_and_hurts`, `he_shoots_three_ways_in_line`, `his_death_wins_the_game`, `winning_beats_falling_at_the_same_moment`. See failure; implement; pass; commit.

### Task 5: Play it all

- [ ] The bot finishes all sixteen levels, dens included.
- [ ] Fights near each group of dens; losses per level in the ledger, used to set the most at once and the grace.
- [ ] Every new kind looked at on its own level. Timing on the busiest level.

## Changed while building
- The Baron's health counts eight times over: at its plain value the best weapons kill him in under a second. His shots fly at the height of the floor around his throne, straight at people.
- Dens whose monsters matter for getting on ignore the limit of 24.
- The sparks on O across doorways kill, as in the original (even at a third).

## Not in this stage
Special abilities, shop, bonus screens, pictures, saves (4d). Sound (4e).
