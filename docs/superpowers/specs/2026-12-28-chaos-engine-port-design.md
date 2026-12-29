# Chaos Engine port: design

## Intent
A modern version of the CD32 release of The Chaos Engine for playing co-op, locally or online.
It keeps the original pixel art and should look and feel right to someone who remembers it.
Small differences are fine, including in monster behaviour.

## Goals
- Windows and Linux.
- Original graphics, scaled by whole numbers with no smoothing.
- Controller play, with better firing while standing still.
- One or two players, local or online, with the computer partner when playing alone.
- Optional third player, human or computer.

## Not goals
- Exact reproduction of the original's timing, AI or randomness.
- Redrawn art or new levels. (A wider view was one of these until 2026-12-29.)
- Shipping any original game data.

## Would count as failure
- It feels like a different game.
- Online play is laggy or drifts out of sync.
- The third player is bolted on so that one and two player games get worse.

## Approaches considered
1. Translate the original program's logic from a disassembly. Most faithful, far the most work.
2. **Chosen:** new game code in Rust that reads the original data. Behaviour is matched by watching
   the CD32 version in an emulator; the disassembly is a lookup for things that can't be judged by
   eye (damage, costs, level triggers). Chosen because exactness is not required.
3. Run the original in an embedded emulator and patch it. Least work for one and two players, but
   new aiming, a third player and rollback netcode would all fight the original code.

## Design
**Data.** The player supplies their own CD32 data. A converter reads the files and the disc image
(RNC-compressed assets, IFF animations, levels, text, 13 CD audio tracks) into a local cache.
Formats beyond the file headers are not yet verified. Kroah's Chaos Engine Viewer shows the CD32
maps and sprites have been decoded before.

**Picture.** Original pixels in a wide frame of 480x270, whole-number scaling, borders where needed.
Everything that matters stays in the middle 424x264, which a Steam Deck shows. (Until 2026-12-29:
original view and aspect.)

**Controls.** Left stick or d-pad moves. Right stick turns the character in eight directions without
moving or firing. The right trigger or a fire button shoots the way you face, moving or standing.
A lock button holds facing for strafing. Buttons for special ability, cycle special, and the
partner's specials. (Changed after playing stage 2: the right stick no longer fires.)

**Rules.** Six characters, four worlds of four levels, nodes and exits, keys, treasure, food,
Death Zone tokens, lives, bonus and equip screens, as in the manual (ENGLISH.TXT).

**Core.** A deterministic simulation (integers or fixed point, seeded randomness, stable ordering),
separate from drawing, sound and input. It takes one input per character per tick. Human, computer
partner and remote player all produce the same kind of input.

**Online.** Rollback with GGRS; only inputs are sent. Both screens show the same shared view.

**Third player.** The core supports up to three from the start: camera follows the group, third
status panel, shop and bonus screens for three. Balance changes apply only with three.

**Tools.** Rust, SDL3, GGRS.

## Order of work
1. Read and display the data. 2. One playable level with controller and one player.
3. Partner and two local players. 4. Whole game. 5. Online. 6. Third player.

## Builder's choices (made by me, change any)
- Online joining by room code (Matchbox), with a hosted matchmaking server. Agreed 2026-12-28.
  Some home routers also need a relay (TURN) server for players to connect; decide in the online stage.
- Save slots replace passwords.
- English first; the other languages in the data can follow.
- "PC" means Windows. Keyboard works as a fallback.
