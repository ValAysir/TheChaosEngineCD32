# Stage 4d2: Title, Menu, Hiring, Saves, Story and Endings

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Start the program to a story, title and menu; hire characters; carry on from a save; see the closing scene.

**Architecture:** ce-data reads the pictures, animations and texts. ce-sim gains a deterministic hiring screen beside `Interlude`, driven by the same inputs. ce-app gets a `Stage` state machine (story, title, menu, hire, play, between, ending) in place of the loose flags in `main.rs`, and a save file.

**Tech Stack:** Rust, SDL3; no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`

## Global Constraints
- No original game data in the repo. ce-sim: integers, no clocks, no SDL, deterministic.
- Save slots replace passwords (spec).
- Works with a controller alone and with a keyboard alone.
- Animations stream or decode a frame at a time; the longest is 695 KB.

## From the original
- Story: engine picture, then `A-MANOR`, `A-BARON`, `A-MUTANT`, `A-BARON2` pictures with their animations and the five texts, then the six characters. Any button skips.
- Title with "CD 32 VERSION"; hiring screen with all six, their attributes, weapon and a report on each.
- Player 1 picks first; alone, also the computer's partner. Nobody can be picked twice.
- Closing texts over the face from `AM_OUTR0..2`, then the credits.

## My calls
- **Saves:** the game saves by itself as each level starts. Three slots, each showing characters, level and lives. Game over goes back to that save: the level starts again with what you had then.
- **Menu:** New Game, Continue, Options, Quit. Options: full screen, controls shown, skip the story.
- **Pause menu:** Resume, Start level again, Quit to menu. R/Back alone no longer restarts by accident: it opens this menu.
- **Joining:** a second controller can press Start on the hiring screen and pick; joining in mid-level works as now.
- The character change button (Y, C, V) goes: characters are hired. Testing keys (`[`, `]`, F2) stay.
- The on-disc manual (`ENGLISH.TXT`) and the other languages are left out.
- Silent for now: sound is stage 4e.

## Review Focus
1. A save file that is missing, damaged, from another version or not writable: a plain message, the game still plays.
2. Unplugging or joining on every screen, the pause menu included; no screen without a way out.
3. A button held across two screens never answers the second one.
4. Old party data against new kits: money, skill, abilities and a dead partner all come back from a save exactly.
5. Animations whose data ends early or refers outside the picture: an error or a still, never a crash.

---

### Task 1: Read pictures, animations and texts
**Files:** Create `ce-data/src/{story.rs, anim.rs}`; modify `ce-data/src/lib.rs`, `docs/formats.md`; test `ce-data/tests/real_data.rs`

**Produces:** `GameData::hire_art()`, `title_art()`, `story() -> Vec<Scene>` with `Scene { picture: Image, colours: Vec<u32>, frames: Animation, text: Vec<String> }`, `ending()`, `reports(character) -> Vec<String>`; `Animation::apply(&mut self, frame: usize, &mut Image) -> Result<(), DataError>`.
- [ ] Failing tests: hand-made ANIM (IFF `FORM ILBM ANHD DLTA`, method 5) with skip, run and copy; truncated and out-of-range data is an error; every real animation plays to its end. See failure; implement; pass; look at each picture with its palette (hiring 19, title 17, group 71); commit.

### Task 2: Hiring
**Files:** Create `ce-sim/src/hire.rs`
**Produces:** `Hire::new(controls)`, `step(&[Input])`, `set_control`, `chosen() -> Option<[usize; 2]>`, `cursor()`, `back() -> bool`.
- [ ] Failing tests: `first_player_picks_first`, `alone_picks_both`, `nobody_twice`, `can_take_a_pick_back`, `joining_and_leaving`, `exit_only_with_two`. See failure; implement; pass; commit.

### Task 3: Saves
**Files:** Create `ce-app/src/save.rs`
**Produces:** `Save { level: char, entrance: u8, characters: [usize; 2], party: Party }`, `Slots::{open, read, write}` under SDL's preferences folder; plain text with a version line, written to a second file and then renamed.
- [ ] Failing tests: `comes_back_exactly`, `damaged_or_newer_is_ignored`, `a_failed_write_keeps_the_old_one`, `values_out_of_range_are_refused`. See failure; implement; pass; commit.

### Task 4: Stages and menus
**Files:** Create `ce-app/src/{stage.rs, menu.rs}`; modify `ce-app/src/{main.rs, screens.rs, input.rs}`
- [ ] Failing tests on the state machine without SDL: every stage can be left with each device; held buttons do not carry over; unplugging pauses; game over offers the save. See failure; implement; pass; commit.

### Task 5: Story and ending on screen
**Files:** Modify `ce-app/src/screens.rs`, `README.md`
- [ ] Texts in the game's own letters, timed as in the original and skippable; ending after the Baron, then credits, then the title. Look at every screen. Commit.

### Task 6: From start to finish
- [ ] Drive the real program by keys: story, title, menu, hire, play, save, quit, continue, pause, game over, ending. Independent review, one fix pass, deliver.

## Not in this stage
Sound and music (4e), online play (5), a third player (6), polishing the controls (at the end).
