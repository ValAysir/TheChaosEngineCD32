# Special Abilities and Shop Implementation Plan (stage 4d, first half)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Characters have their special abilities and attributes, and after a level the party sees the bonus screen, can bring back a fallen partner, and shops with the money it collected.

**Architecture:** `ce-data` reads attributes, prices, ability lists and screen pictures. `ce-sim` gets abilities, attributes, and an `Interlude`: the bonus, revival and shop screens as a deterministic state machine that takes the same inputs as a level, so it will work online. `ce-app` draws it.

**Tech Stack:** Rust, `sdl3 = "0.24"`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md`. Formats: `docs/formats.md`.

## Global Constraints
- Windows and Linux. Whole-number scaling, no smoothing.
- `ce-sim`: integers only, no clocks, no hash iteration, no SDL; everything is `Clone`; tuning in `tuning.rs`; every changing field is in `checksum()`.
- No original game data in the repository. Work on branch `2026-12-28-04d1-specials-and-shop`.

## Two halves
- **This half (4d1):** abilities, attributes, bonus screen, revival, shop.
- **Second half (4d2):** title, menu, choosing characters, saves, story and closing pictures. Its own plan.

## From the original
- All 14 abilities, who starts with which and who can buy which. One special power for each use, six at most.
- Prices, and eleven levels of skill for each character that set how far the rest can go.
- Bonus screen after every level, shop after every second one. With one person the money is split equally; with two, by how each did.
- A partner with no lives left can be bought one: his money first, then yours. With one person this is not optional.

## My calls
- **Controls:** B uses your ability, X switches to the next one you own, right shoulder uses the computer partner's (hold it and press X to switch his). Keyboard: A, S and D.
- **What abilities do** comes from the manual, the pictures and what I can read of the program; strength is by feel where that is unclear.
- **Map** shows the whole level, with nodes, exits and people, while the game waits; any button closes it.
- **Speed** counts from now: today's walking pace is speed 7, so the Navvie and Thug start a little slower.
- **Wisdom** makes the computer partner aim, react and use his abilities better. He uses them himself only in trouble.
- **How each did** is the score they made on that level.
- With two people, each shops in turn on their own controller, as in the original.
- Skipping levels with `[` and `]` skips these screens and gives some money, for testing.

## Review Focus
1. Using an ability in the same tick as falling, finishing the level, a teleporter or the Baron's death.
2. Destroy nodes, dynamite and bombs next to things with events: every event still happens, and only once.
3. Money: no way below zero or to buy past a limit; the split adds up to what was collected.
4. Someone joining, leaving or unplugging a controller in the shop: the screen can always be left.
5. Freeze and distract on monsters that matter for getting on, on dens and on the Baron.

---

### Task 1: Read attributes, prices, abilities and screens
**Files:** Create `ce-data/src/shop.rs`, `ce-data/src/screens.rs`; modify `ce-data/src/lib.rs`; test `ce-data/tests/real_data.rs`

**Produces:** `GameData::growth(character) -> Result<[Growth; 11], _>` with `Growth { power, abilities, stamina, speed, wisdom: u8 }`; `GameData::prices() -> Result<Prices, _>`; `GameData::abilities(character) -> Result<Vec<Ability>, _>`; `Ability` with the 14 names; `GameData::screen(name) -> Result<(Image, Palette), _>`; `GameData::shop_pieces()`.
- [ ] Failing tests: Brigand's first and last level are (0,1,25,7,2) and (14 or 15,3,85,9,9); life 500, skill 300; Preacher starts with first aid; the shop screen is 320x200. See failure; implement; pass; commit.

### Task 2: Attributes at work
**Files:** Modify `ce-sim/src/{party.rs, player.rs, partner.rs, lib.rs}`
- [ ] Failing tests: `speed_sets_the_pace`, `food_fills_up_to_the_most`, `power_from_pickups_goes_past_skill`, `a_wiser_partner_reacts_sooner`, `attributes_are_kept_between_levels`. See failure; implement; pass; commit.

### Task 3: The fourteen abilities
**Files:** Create `ce-sim/src/ability.rs`; modify `ce-sim/src/{lib.rs, monster.rs, partner.rs, tuning.rs}`
- [ ] Failing tests, one or more for each ability, and `takes_one_special_power`, `nothing_without_power`, `abilities_on_the_floor_work_at_once`, `partner_uses_one_when_told`. See failure; implement; pass; commit.

### Task 4: Bonus, revival and shop
**Files:** Create `ce-sim/src/interlude/{mod.rs, bonus.rs, shop.rs}`
- [ ] Failing tests: `split_equally_for_one_person`, `split_by_score_for_two`, `shop_after_every_second_level`, `skill_opens_the_rest`, `cannot_buy_past_a_limit_or_without_money`, `all_buys_attributes_only`, `reviving_takes_his_money_first`, `each_shops_in_turn`, `can_always_be_left`. See failure; implement; pass; commit.

### Task 5: On screen
**Files:** Create `ce-app/src/screens.rs`; modify `ce-app/src/{main.rs, effects.rs, panel.rs, input.rs}`, `README.md`
- [ ] Each screen and each ability looked at next to the original's pictures. Ability shown on the panel.

### Task 6: Play it all
- [ ] The bot plays from A to P with these screens in between, buying as it goes; money, power and falls by level in the ledger.

## Not in this stage
Title, menu, character choice, saves, story, endings (4d2). Sound (4e).
