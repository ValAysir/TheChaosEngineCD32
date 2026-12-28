# Monsters and Weapons Implementation Plan (stage 4c, first half)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every monster placed on a level is the right one, with its own looks, health, movement, shots, damage and points; each character fires their own weapon, which power-ups improve.

**Architecture:** `ce-data` reads monster and weapon records and sprite sheets. In `ce-sim` a monster is a record plus one of a few ways of behaving; shots carry owner, damage and kind. `ce-app` draws any sheet by size and colour bank, and short explosions.

**Tech Stack:** Rust, `sdl3 = "0.24"`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`. Formats: `docs/formats.md`.

## Global Constraints
- Windows and Linux. Whole-number scaling, no smoothing.
- `ce-sim`: integers only, no clocks, no hash iteration, no SDL, any randomness from a seed kept in `World`; `World` is `Clone`; tuning in `tuning.rs`; every changing field is in `checksum()`.
- One input per character per tick.
- No original game data in the repository.
- Work on branch `2026-12-28-04c-monsters`.

## Two halves
- **This half (4c1):** placed monsters, their shots, damage, points and coins, explosions, characters' weapons and power-ups.
- **Second half (4c2):** dens that keep sending monsters out, the gates on O that wait for them, the final boss, and the ending of P. Its own plan.

## From the original
- Which monster stands where, its health, how often it shoots, its damage relative to others, its patrol, and its points.
- Six different weapons with 12 to 17 levels of power.
- Killed monsters drop a coin worth 5 or 10, which goes after a while.

## My calls (say if you want any different)
- **How monsters move** is my version in five families, not a copy of 23 routines:
  - *Walkers* patrol until they see you, then come after you round corners: Rockman, Lizard man, Beast, Sewer beast, Missing link, Guard, Kangaroo, Robot, Halftrack, Hand, Fire man, Mechanic, Beetle, Spider, Rat, Slug. The Frog does it in leaps.
  - *Turrets* stay put and shoot: Turret, Gun emplacement, Compost, Stone head, Cocoon, Dome.
  - *Bouncers* keep moving and rebound off walls: Gyro, Mace, Energy ball, Dust devil.
  - *Traps* hurt at set moments: Thumper, Steam jet, Blob.
  - *Lobbers* throw over walls.
- **Damage is a third of the original's.** There, two or three touches can kill. A third gives about ten touches early on and three or four near the end. It is one number to change.
- Every character starts at power 1. Power is kept between levels and when you fall.
- Shots do not hurt the other character.
- The computer partner picks up weapon power only when you have more than it.
- Monsters off the screen and out of sight stay asleep, as now.

## Review Focus
1. A fast or large monster beside a wall, in a one-cell gap or on stairs: never stuck in scenery, never through it.
2. Many monsters and shots at once on the busiest level (C has 53 placed): a tick stays well under 20 ms, and eight ticks too, for online play later.
3. A monster whose death opens the way, killed by any means or knocked out of the level by changing scenery: its event still happens.
4. Coming back from a fall among monsters or shots: time to get away.
5. A coin dropped where nobody can stand, or on top of a key or pickup: nothing is lost or blocked.

---

### Task 1: Read monsters and weapons

**Files:** Create `ce-data/src/monsters.rs`; modify `ce-data/src/{contents.rs, gfx.rs, lib.rs}`; test `ce-data/tests/real_data.rs`

**Produces:** `Object` gains `speed_class, first_image, patrol, shot, reload, shot_speed, damage: u8` and `points: u16`; `Sheet { images: Vec<Image>, palette: Palette }`, `GameData::sheet(letter, kind) -> Result<Sheet, _>`; `GameData::patrols(letter) -> Result<Vec<Vec<Step>>, _>`; `GameData::weapon(character) -> Result<Weapon, _>` with `Weapon { most: u8, levels: Vec<Volley> }`, `Volley { shots: Vec<ShotSpec>, reload: u8 }`

- [ ] **Step 1: Failing tests** on hand-made bytes, and on real data: every placed kind on every level has a sheet; Lizard man on C has 5 health or more, 32 images of 32x32 and shot damage 9; the Emplacement's images are 32x48; every weapon's levels are never weaker than the one before.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 2: The five families

**Files:** Create `ce-sim/src/monsters/{mod.rs, walker.rs, turret.rs, bouncer.rs, trap.rs, lobber.rs}`; modify `ce-sim/src/{lib.rs, path.rs, tuning.rs}`

- [ ] **Step 1: Failing tests,** one or more per family: `walker_patrols_then_comes_round_a_corner`, `frog_moves_in_leaps`, `turret_stays_and_faces_you`, `bouncer_rebounds_off_walls`, `trap_hurts_only_at_its_moment`, `lobber_reaches_over_a_wall`, `small_monsters_fit_one_cell_gaps`, `monsters_do_not_pile_into_one`, `sleeping_until_near`.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 3: Shots, damage, coins and points

**Files:** Modify `ce-sim/src/{bullet.rs, player.rs, lib.rs, scenery.rs}`

- [ ] **Step 1: Failing tests:** `monster_shot_hurts_by_its_damage`, `shots_do_not_hurt_partners`, `kill_scores_for_who_fired`, `coin_drops_and_goes_after_a_while`, `coin_leaves_pickups_and_scenery_alone`, `returning_character_is_safe_from_shots`, `death_event_happens_once_however_it_dies`.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 4: Weapons

**Files:** Create `ce-sim/src/weapon.rs`; modify `ce-sim/src/{lib.rs, party.rs, partner.rs}`

- [ ] **Step 1: Failing tests:** `each_character_fires_its_own_volley`, `power_up_raises_power_to_its_most`, `strong_shots_go_through`, `power_is_kept_between_levels`, `the_computer_takes_power_only_when_behind`, `changing_character_changes_the_weapon`.
- [ ] **Step 2:** Run, see failure; implement; pass; commit.

### Task 5: On screen, and a play-through

**Files:** Modify `ce-app/src/{main.rs, compose.rs}`, `README.md`

- Draw every sheet by kind and direction, monster shots, coins, and explosions from `EXPL1616.BIN`, `EXPL3232.BIN`.
- [ ] **Step 1:** Contact sheet and one screen per level looked at by eye.
- [ ] **Step 2:** The bot plays every level with monsters fighting back; its losses per level go in the ledger and are used to set the damage and speeds.
- [ ] **Step 3:** Timing check for Review Focus 2 on level C, in a release build.

### Task 6: Effects (asked for on approval)

- Shots meeting walls, hits on monsters, people and nodes, kills large and small, nodes starting, pickups, money, changing scenery, coming back. The rules hold them (they must survive the rewinding of online play); `ce-app/src/effects.rs` draws them.

## Changed while building
- Every weapon table could be read, so nothing is set by feel.
- Weapons fire at one rate, as before.
- Thumper is a mortar, so it belongs with the turrets. The Mace walks a set round.
- Hidden fire (kind 39) comes out of the floor; a flicker gives it away first.
- K has nothing placed on it, and N very little: their monsters come from dens (4c2).

## Left for later
- An event raised by another event does not take monsters away (`gone_on`); needed for O in 4c2.
- A walker blocked on its round drifts off it a little.

## Not in this stage
Dens, O's gates, the boss (4c2). Special abilities, shop, bonus screens, saves (4d). Sound (4e).
