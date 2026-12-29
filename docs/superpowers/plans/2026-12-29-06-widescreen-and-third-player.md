# Stage 6: Widescreen and Third Player Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The game fills a wide screen, and up to three characters play, each driven by a person here, a person online, or the computer.

**Architecture:** The picture becomes a fixed 480x270 frame, of which each window shows as much as fits at a whole-number scale. What counts as "on screen" for the rules is one fixed size on every machine. In `ce-sim`, pairs become a party of two or three (`Seats<T>`), so that a game of two takes the same path as before. Online becomes a mesh of up to three machines, with a handover when one of them goes.

**Tech Stack:** as before (Rust, SDL3, ggrs 0.13).

**Spec:** docs/superpowers/specs/2026-12-28-chaos-engine-port-design.md, "Picture", "Third player", "Online".

## Decisions

**Widescreen**
- **Frame 480x270**, pixels as they were. It fills 1080p (4x) and 4K (8x) exactly. The middle **424x264 is safe**: the scale is the largest at which the safe part fits. A Steam Deck (1280x800) shows 426x266 at 3x; 1440p shows all of it at 5x with borders. Panels, words and menus stay in the safe part.
- **The rules use fixed sizes, whatever the window:** people are held together within the safe part; dens, "the computer's character is off the screen" and abilities that reach the whole screen go by the full 480x270. Otherwise two machines online would not agree.
- **After the user's answers (2026-12-29), these go before anything else in this plan:**
  - Pages (title, menus, hiring, shop, summary, buying back) are 320x200 and get the largest whole scale of their own: 4x on a Deck, which fills it, 5x on 1080p. The rest is black. Story and ending keep 320x256.
  - The level has no panel. Faces and numbers float over it, in the bottom corners and, with three, in the middle of the bottom; nodes and treasure at the top. A block fades while somebody stands behind it.
  - The level's scale is the smallest that fills the window, if 424x240 then still fits; else the largest at which it does. 1440p: 6x with 427x240; 4K: 8x with 480x270.
  - An option for the level's shape: automatic, 16:9 or 16:10; black where it does not fill the window.
  - People are held within 424x240, which both shapes show on all usual screens.
  - Hiring and summary for three: the user's own pictures (`Screens/2-blank/* 3rd Character.png`), read from beside the game files, not kept in the repository. The other screens stay as they are, turn by turn.
- Every level is large enough (the narrowest is 864 wide, the lowest 896 high).
- Pictures made for 320x200 (story, title, menu) stand in the middle on black. The four screens of the game follow the user's sketches; until those exist they stand in the middle too.
- No switch back to the old view, unless asked for.

**Third player**
- **Two or three characters is chosen when a new game starts** and stays so for that game, saves included. Old saves load as games of two.
- People and computer in any mix with at least one person. A second or third person joins with Start or Enter, as now, and takes the first character that the computer has.
- Hiring goes in turn; whoever is alone picks for the computer as well.
- The camera follows the people, between the outermost two. Nobody can walk further from any other person than fits on the screen.
- **Two computer characters:** each prefers a target the other does not shoot at, and the second keeps further back, so that they do not stand in each other.
- **Their abilities:** the one button serves both. A tap: the one nearer to you who has power uses his. Held with "switch": that one's next ability. A mark on the panel shows which one it is.
- **Balance, only with three:** treasure is worth half as much again when it is shared out, so that each gets what he would in a game of two; dens send half as many again (at most 36 about instead of 24). Monsters stay as strong as they are. These are numbers in `tuning.rs`, to be set by playing.
- Treasure is shared by what each did among people, equally if the computer plays, as now with two.
- Buying back: each fallen one is asked about in turn; his own money first, then the richest's.

**Online**
- One host and up to two others with the same code. The host sees who has come and starts when he likes; empty places go to the computer.
- One person at each machine. **Later, asked for by the user: two at one machine and one online.** The packets must leave room for it: a machine may have more than one seat.
- When somebody goes, the others play on together and the computer has his character. That is new: with two, the game simply went on alone.
- The protocol becomes version 2: game and server must both be new.

## Global Constraints

- A game of two characters keeps its rules. Only what comes from the wider view may change it.
- `ce-sim`: integers only, no clocks, no hash iteration; every changing field in `checksum()`.
- Each machine has the same rules whatever its window; nothing about the window enters `ce-sim`.
- Nothing from the network may crash, hang or fill the memory of game or server.
- No data of the original in the repository or on the network.
- 50 ticks a second on a Steam Deck and with three online, rollback included.

## Review Focus

1. A monster or den that comes to life in full view, or something that stands still at the edge of the wide picture.
2. Three people pulling in different directions, one in a dead end or behind a door: nobody is stuck for good.
3. Any one of three leaves, at any moment (hiring, shop, pause, level change), as host or guest, politely or by pulling the plug: the other two go on and stay in step.
4. Two of three die, or both computer characters die: buying back, shop, camera and game over.
5. Old saves, and a save of three opened in an online game.

---

## Part A: widescreen (delivered and played by itself)

### Task 1: The frame and the window

**Files:** Modify `ce-app/src/{compose,scale,main,text,show,screens,panel}.rs`.

**Interfaces:** `compose::{WIDTH: 480, HEIGHT: 270, SAFE: Rect { x: 28, y: 3, w: 424, h: 264 }}`; `scale::fit(win_w, win_h) -> Option<Viewport>` whose rectangle may be larger than the window (then the edge is cut off evenly); `scale::initial_scale` by the frame.

- [ ] Failing tests: `fit(1920,1080)` = 0,0 1920x1080; `fit(3840,2160)` = 8x; `fit(1280,800)` = -80,-5 1440x810; `fit(2560,1440)` = 80,45 2400x1350; `fit(1366,768)` = 2x centred; smaller than the safe part: 1x, cut off evenly; 0 is `None`.
- [ ] Failing tests: old pictures and all centred words lie in the middle of the frame; the note at the top and the panel lie in `SAFE`.
- [ ] Implement; every place that says 160, 320, 232 or 256 for the screen goes by the frame. Commit.

### Task 2: The rules' view

**Files:** Modify `ce-sim/src/{tuning,view,den,ability,lib,monster}.rs`.

**Interfaces:** `tuning::SEEN: (480, 270)`, `tuning::ROOM: (424, 240)` (safe part above the panel), `MAX_APART: (392, 200)`; `World::view() -> (i32, i32)` is the top left of `SEEN`, kept inside the level; people always lie in `ROOM`.

- [ ] Failing tests: at the edge of a level no black shows and people stay in `ROOM`, for all 16 levels and every corner; a den whose mouth is in `SEEN` never opens for the first time while in view unless its original trigger says so; monsters inside `SEEN` move (`STIRS` is at least the far corner); `too_many` counts round the middle of `SEEN`.
- [ ] Implement. Count monsters and hits on levels A, F and K over three scripted minutes, before and after: if the wide view wakes many more, narrow `WAKE_DISTANCE`'s use, not `SEEN`. Commit.

### Task 3: Play it, look at it, deliver

- [ ] Pictures of every screen at 1920x1080, 1280x800 and 2560x1440, looked at one by one.
- [ ] Independent review, one round of fixes, new Deck package and source to the user's folder.

## Part B: three characters at one machine

### Task 4: A party of two or three

**Files:** Create `ce-sim/src/seats.rs`; modify `party.rs`, `run.rs`, `hire.rs`, `interlude/{mod,shop}.rs`, `partner.rs`, `lib.rs`; `ce-app/src/{save,scene}.rs`.

**Interfaces:** `Seats<T>`: two or three of something, `Copy` if `T` is, `iter()`, `get(i)`, `len()`, `map()`, `Hash`; `Start { characters: Seats<usize>, party: Party { members: Seats<Member>, .. } }`; `Run::hire(controls: Seats<Control>, apart, stock)`; `Run::step(&[Press], levels)`; `Interlude::{shares, made, tally}` give `Seats`.

- [ ] Failing test first: record checksums of a game of two (hire, A, B with shop, C) **before** the change; the same presses give the same afterwards (the checksum itself takes the count in only for three).
- [ ] Failing tests for three: hiring by three people, by two and the computer, by one; undo at each step; nobody can take what is taken; `driver` of the computer's characters is the first person; leaving and joining at every stage.
- [ ] Failing tests for the shares: nothing lost to rounding; three people by what each did; with three the sum is half as much again; buying back with one and with two fallen, own money first, then the richest's; no money at all.
- [ ] Saves: version 2 holds 2 or 3 characters; version 1 loads as two; damaged ones are refused as before.
- [ ] Implement; `1 - i` and `[_; 2]` for people disappear from `ce-sim`. Commit.

### Task 5: Three in a level

**Files:** Modify `ce-sim/src/{view,lib,partner,orders,den,ability,player}.rs`, `tests_party.rs`.

**Interfaces:** `partner::think(world, player) -> Input` for any seat; `World::ordered() -> Option<usize>`, the computer character that an order would go to now.

- [ ] Failing tests: camera with three; no two people further apart than `MAX_APART`; three people in different dead ends can always come together again (random walks on all levels, 10 minutes each); arriving on every level and entrance in three free places.
- [ ] Failing tests: two computer characters choose different targets when there are two; they do not stand in the same place for more than a second when idle; both follow through every level's doors; `ordered` is the nearer one with power; a tap uses one ability, never two.
- [ ] Failing tests: "party" pickups and abilities, tokens, sharing lives, last one standing and game over with three; dens at 36.
- [ ] Implement; measure a step and the thinking for three (goal: under twice that of two). Commit.

### Task 6: Joining and the menu

**Files:** Modify `ce-app/src/{seats,game,main,sound}.rs`, `ce-sim/src/menu.rs`, `tests_game.rs`.

**Interfaces:** `seats::Seats { others: [Option<Device>; 2] }`, `owner(device) -> usize`, `toggle(device, first_pad, characters) -> bool`.

- [ ] Failing tests: "New game" asks TWO CHARACTERS or THREE; two controllers and the keyboard as three people; the second leaves and the third stays third; a controller that is unplugged gives its character to the computer; a fourth is ignored.
- [ ] Implement. Commit.

### Task 7: Panel and screens for three

**Files:** Modify `ce-app/src/{panel,screens}.rs`; create `ce-app/src/layout.rs` (every place of the screens, for two and for three, in one file).

**From the user:** pictures for hiring (right half, three round windows) and for the summary (three columns). They have more colours than the originals, so they are read as they are. Without the files: the originals, with a third face beside the two.

- [ ] Failing tests: nothing lies outside `SAFE`; no two things overlap, for two and three; each number shows its largest value.
- [ ] The panel's picture for "destroy nodes" is empty in the original file: use the shop's.
- [ ] Implement, look at every screen, compare with the sketches. Commit.
- [ ] Play all sixteen levels by script with three. Independent review, one round of fixes, deliver.

## Part C: three online

### Task 8: Server and packets

**Files:** Modify `ce-net/src/lib.rs`, `ce-server/src/lib.rs`, `docs/online.md`.

**Interfaces:** `VERSION: 2`; `Packet::Host { .., places: u8 }`; `Packet::Paired { seat, other: u8, secret, public, local }`, one for each pair, each pair with its own secret; `Packet::Relay { token, to: u8, inside }`, `Relayed { from: u8, inside }`; `Packet::Close { token }` from the host: nobody else comes in.

- [ ] Failing tests: three meet; a fourth is refused; a guest goes before the start and another takes the place, with new secrets; packets reach only whom they are for; limits hold for each player and target; an old game gets the refusal for its version.
- [ ] Implement. Commit.

### Task 9: Lines, lobby and session for three

**Files:** Modify `ce-app/src/online/{link,lobby,session,together,entry,check}.rs`, `game.rs`.

**Interfaces:** `Line` holds up to two `Other`; `state()` lists who is connected; `Session::new(run, me, seats: Seats<Who>, delay, lines)`; the delay goes by the worst pair.

- [ ] Failing tests: host starts with one or two guests; seats without a person go to the computer; one pair straight and another through the server; three sessions over a made-up line (150 ms, uneven, 5% lost) are the same after 10 minutes.
- [ ] Implement. Commit.

### Task 10: Somebody goes

The riskiest part, so it is built and tried before the screens for it.

**Files:** Create `ce-app/src/online/handover.rs`; modify `session.rs`, `together.rs`, `ce-net` (`Body::Handover`).

**How:** those who stay stop, and tell each other up to which tick they have the lost one's presses, and send what the other lacks. The later tick counts. Both go back to the last tick certain to both, play up to that one, hand the character to the computer, and begin a new session from there. Each keeps its states back to the last tick that the others have confirmed. If they cannot reach each other either, each goes on alone as now.

- [ ] Failing tests: every one of the three goes, politely and silently, during hiring, play, pause, shop, level change and on the last level, on a poor line: the two left have the same checksums for a minute; both go at once: the last one goes on alone; one who was only asleep and comes back is told that the game went on without him; made-up and damaged handover packets do nothing.
- [ ] Implement. Commit.

### Task 11: Real programs, review, deliver

- [ ] Server and three real copies for ten minutes on a poor line; each leaves in turn.
- [ ] Independent review, one round of fixes, all tests; Deck package, source, notes on updating the server.
