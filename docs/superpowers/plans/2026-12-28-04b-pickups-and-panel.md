# Pickups and Status Panel Implementation Plan (stage 4b of 6)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pickups work, characters have stamina, lives and a score, falling costs a life, and the original status panel shows it all.

**Architecture:** `ce-data` reads the pickup table, character stamina and panel graphics. `ce-sim` holds stamina, lives, special power, score and the shared treasure, and hands a `Party` from one level to the next. `ce-app` draws the panel over the bottom 24 lines and adds pause and game over.

**Tech Stack:** Rust, `sdl3 = "0.24"`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`. Formats: `docs/formats.md`.

## Global Constraints
- Windows and Linux. Whole-number scaling, no smoothing.
- `ce-sim`: integers only, no clocks, no hash iteration, no SDL; `World` is `Clone`; all tuning in `tuning.rs`; every changing field is in `checksum()`.
- One input per character per tick.
- No original game data in the repository.
- Work on branch `2026-12-28-04b-pickups-and-panel`.

## From the original
- Stamina: Navvie and Thug 30, Brigand and Mercenary 25, Gentleman and Preacher 20. Food gives 5 or 15.
- Three lives each, 31 at most. Up to six special power each. Treasure is shared.
- A fallen character stays out until the other touches a Death Zone token, the other falls too, or the level ends. Each return costs a life. The level is not reset; they come back at the last token touched, or the start.

## My calls (say if you want any different)
- Playing alone, when you fall the computer's character does not carry on without you: you both go back to the last token at once, and only you lose a life.
- The computer leaves food alone unless it is hurt, and leaves special power, extra lives and full-stamina pickups to you. It does pick up treasure and keys.
- Stamina is refilled at the start of each level.
- Starting a level again (Back or R) puts lives, score and treasure back to what you came in with, so it never costs anything.
- When nobody has a life left it is game over: fire starts again from level A with three lives.
- Start pauses for whoever plays the first character; P on the keyboard.
- The second character's Start still joins and leaves.
- A character without lives can be bought back on a screen that comes in 4d. Until then they return with one life at the next level.

## Review Focus
1. Both fall on the same tick: each loses one life, once, and both return.
2. The last person falls with no lives while the computer still has some, and the reverse.
3. A token touched when the other has no lives left: nobody returns, no life goes below zero.
4. Joining, leaving or unplugging while a character is out: lives and score stay with the character.
5. Finishing a level while one is out: they are back on the next level, one life fewer, never with a negative count.

---

### Task 1: Read the table, stamina and panel

**Files:** Create `ce-data/src/{pickups.rs, panel.rs}`; modify `ce-data/src/{lib.rs, gfx.rs}`; test `ce-data/tests/real_data.rs`

**Produces:**
- `enum Effect { None, Treasure(u16), Food(u8), FullStamina, Life, SpecialPower, Token, Bring, Key, WeaponPower, Special(u8) }`; `PickupKind { effect: Effect, score: u16 }`; `GameData::pickup_kinds(letter) -> Result<Vec<PickupKind>, DataError>` (40, in tile order)
- `GameData::stamina(character: usize) -> Result<u8, _>`, `GameData::first_lives() -> Result<u8, _>`
- `Panel { back: Image, large: Vec<Image>, small: Vec<Image>, pips: [Image; 2], palette: Palette }`, `GameData::panel(letter)`, `GameData::face(character) -> Result<Image, _>`, `GameData::signs() -> Result<[Image; 2], _>` (get ready, paused)

- [ ] **Step 1: Failing tests** on hand-made bytes (short data gives `Err`), and on real data (ignored): world 1 tile 13 is `Food(5)`, 15 is `Treasure(5)`, 19 is `Life`; world 2 tile 19 is `Treasure(100)`; stamina by name as above; three lives; every pickup placed on every level has an effect other than `None`.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 2: Pickups in the core

**Files:** Create `ce-sim/src/party.rs`; modify `ce-sim/src/{lib.rs, player.rs, scenery.rs, tuning.rs}`

**Produces:** `Member { stamina: u8, lives: u8, special: u8, score: u32 }`, `Party { members: [Member; 2], treasure: u32 }`; `World::open(level, letter, contents, kinds, party, entrance)`; `World::treasure() -> u32`; `Player` gains `most: u8`, `lives`, `special`, `score`.

- [ ] **Step 1: Failing tests:** `treasure_goes_to_the_party`, `food_heals_up_to_the_most`, `extra_life_stops_at_31`, `special_power_stops_at_six`, `full_stamina_is_for_both`, `bring_moves_the_other_here`, `keys_and_tokens_score`, `each_pickup_is_taken_once`, `the_computer_leaves_food_unless_hurt`, `what_does_nothing_yet_stays_on_the_floor` (weapon power and special abilities).
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 3: Lives and tokens

**Files:** Modify `ce-sim/src/{lib.rs, player.rs, party.rs, view.rs}`

**Produces:** `World::game_over() -> bool`, `World::leave_with() -> Party`; removes the three-second return and `deaths()`.

- [ ] **Step 1: Failing tests:** `fallen_waits_for_a_token`, `token_brings_back_the_fallen_beside_it_for_one_life`, `both_down_return_at_the_last_token`, `the_level_is_not_reset`, `no_lives_means_no_return`, `alone_the_computer_goes_back_too`, `game_over_when_nobody_has_a_life`, `finishing_brings_back_the_fallen`, `starting_again_gives_back_what_you_came_with`, and one for each Review Focus line.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 4: Panel, pause and game over

**Files:** Create `ce-app/src/panel.rs`; modify `ce-app/src/{main.rs, compose.rs}`, `ce-sim/src/tuning.rs` (view 320x232), `README.md`

- Panel at the places in `docs/formats.md`, replacing the health bars and the node number. The view is the 232 lines above it; the furthest apart two people can be shrinks by 24 to match.
- "GET READY" for one second at the start of a level, "PAUSED" while paused, "GAME OVER" in plain letters.
- `Party` carried on `finished()`; characters changed with Y or C keep their lives and score.

- [ ] **Step 1: Failing tests** in `panel.rs`: `digits_are_at_their_places`, `bar_is_half_the_stamina`, `pips_fill_with_special_power`, `large_numbers_do_not_overflow`; in `view.rs`: the bottom row of a map is visible above the panel.
- [ ] **Step 2:** Implement; pass; commit.
- [ ] **Step 3:** The play-through of every real level still passes. Screen check on levels A, E, I and M for the panel's colours.
- [ ] **Step 4: Manual check:** collect, fall, return by token, game over, start again.

## Not in this stage
Weapon power-ups, coins from monsters, real monsters and their damage and points (4c). Using special power, abilities, shop, bonus and resurrect screens, saves (4d). Sound (4e).
