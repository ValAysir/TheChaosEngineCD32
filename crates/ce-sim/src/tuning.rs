//! Numbers to adjust by playing.

/// Collision box inside the 32x32 sprite: left, top, width, height.
pub const BOX: (i32, i32, i32, i32) = (8, 16, 16, 14);
/// Left and width of a player's box where it meets the scenery. In the original they take up two
/// whole cells: what stands a cell apart is shut to them. A little less moves more freely, and
/// comes to the same.
pub const WIDE: (i32, i32) = (4, 24);
/// How near a coin has to be to the middle of a player to be picked up.
pub const COIN_REACH: (i32, i32) = (18, 14);
/// How far aside a player who walks against a corner is led round it.
pub const ROUND_CORNERS: i32 = 12;
/// Player pixels per tick at ordinary speed, and by how much of a pixel (in 256) each step of
/// speed changes that.
pub const WALK_SPEED: i32 = 2;
pub const SPEED: u8 = 7;
pub const SPEED_STEP: i32 = 44;
pub const MOST_SPEED: u8 = 10;
/// The computer's when nothing else is said; and what it lacks costs so many ticks before it shoots.
pub const WISDOM: u8 = 10;
pub const MOST_WISDOM: u8 = 10;
pub const SLOW_WITS: u8 = 1;
/// Ticks each frame of the walk cycle is shown.
pub const STEP_TICKS: u32 = 6;
/// Bullet pixels per tick, and how many ticks one lasts.
pub const BULLET_SPEED: i32 = 6;
pub const BULLET_LIFE: u8 = 40;
/// Ticks between shots, and how long the muzzle flash shows.
pub const RELOAD: u8 = 10;
pub const FLASH: u8 = 3;
/// How far in front of the box centre a bullet starts.
pub const MUZZLE: i32 = 12;
/// How high above the floor characters hold their guns: only for the picture.
pub const GUN: i32 = 7;
/// Monsters: pixels per tick, hits to kill, and how close wakes one.
pub const MONSTER_SPEED: i32 = 1;
pub const MONSTER_HEALTH: u16 = 3;
pub const WAKE_DISTANCE: i32 = 160;
/// Stamina and lives when nothing else is said, and ticks of safety after a touch.
pub const STAMINA: u8 = 20;
pub const LIVES: u8 = 3;
/// The most lives and special power that one character can hold.
pub const MOST_LIVES: u8 = 31;
pub const MOST_SPECIAL: u8 = 6;
pub const IMMUNITY: u8 = 25;
/// Players: how far apart a newcomer appears, and grace after returning.
pub const BESIDE: i32 = 20;
pub const RETURN_GRACE: u8 = 100;
/// What counts as the screen: the same on every machine, whatever a window shows of it. Windows
/// show at least `ROOM` around the middle of it, and the furthest two people may be apart is so
/// that both are always in there.
pub const SEEN: (i32, i32) = (480, 270);
pub const ROOM: (i32, i32) = (424, 240);
pub const MAX_APART: (i32, i32) = (392, 200);
/// The partner starts after the player beyond the far distance and stops inside the near one.
pub const FOLLOW_FAR: i32 = 64;
pub const FOLLOW_NEAR: i32 = 40;
/// How much further back the second one of two keeps, and how near one may stand to the other.
pub const FOLLOW_BEHIND: i32 = 26;
pub const APART: i32 = 18;
/// Ticks a partner may be off screen before it is brought back.
pub const LOST_TICKS: u8 = 150;
/// The partner sees this far and this much further with each step of wisdom, counts this much sideways error as on target,
/// and will go this far from the player to get a shot.
pub const SIGHT: i32 = 142;
pub const WISER_SIGHT: i32 = 6;
pub const LINE_SLACK: i32 = 8;
/// How far beside a line something that walks may be for the computer to shoot all the same.
pub const WIDE_SLACK: i32 = 18;
/// From this wisdom on it shoots at where something will be.
pub const FORESIGHT: u8 = 4;
/// It goes this many cells for a coin, and one more for each step of wisdom; not further from the
/// person than this; and leaves one that a monster is as near to as this for each step of wisdom.
pub const COIN_CELLS: usize = 4;
pub const COIN_FROM_PERSON: (i32, i32) = (176, 104);
/// The same while the person walks on.
pub const COIN_ON_THE_WAY: (i32, i32) = (120, 72);
pub const COIN_DANGER: i32 = 3;
/// Cells as for coins, for food: that does not go away.
pub const FOOD_CELLS: usize = 7;
pub const TETHER: i32 = 96;
/// The same while the person walks.
pub const KEEP_UP: i32 = 80;
/// Top of a node's foot, from the top of its sprite. The foot is as deep as a person's box.
pub const NODE_FOOT: i32 = 34;
/// Triggers that shut the way back for good, on levels where that can leave too few nodes for the
/// only way out from there: level, event, nodes that must be on already, and the cell in which
/// a node stands that does not count, as it is reached only afterwards.
/// The original lets people walk into it; here the way stays open until they have enough.
pub const POINTS_OF_NO_RETURN: [(char, u16, usize, (i32, i32)); 3] =
    [('G', 32, 3, (96, 7)), ('G', 48, 3, (96, 7)), ('J', 48, 2, (56, 16))];
/// A change that is left out if a node is still off, as it takes away the only way to that and
/// every node is needed: level, event, place of the change, and the cell in which the node stands.
/// Here the stairs in the middle of the level.
pub const STAYS_FOR_NODE: (char, u16, (u16, u16), (i32, i32)) = ('G', 30, (68, 34), (90, 42));
/// From the middle of an arrival point to the first character's sprite.
pub const ARRIVE: (i32, i32) = (-32, -24);
/// Monsters do one part in this many of the damage they did in the original.
pub const DAMAGE_SHARE: u8 = 3;
/// The computer's character takes this much of what a person would, as in the original.
pub const PARTNER_SHARE: (u8, u8) = (2, 5);
/// Half pixels per tick, and ticks between shots, whatever the level says.
pub const FASTEST: u8 = 5;
pub const SOONEST_RELOAD: u16 = 24;
/// Monsters' shots go this much faster than in the original.
pub const SHOT_PACE: (i32, i32) = (5, 4);
/// Monsters further off than this do nothing at all: nobody on the screen is.
pub const STIRS: i32 = 480;
/// How far monsters keep from each other, and how long one stops after hurting someone.
pub const ELBOW_ROOM: i32 = 14;
pub const PAUSE: u16 = 20;
/// What shoots comes no nearer than this if its shots reach so far.
pub const KEEP_OFF: i32 = 72;
/// What walks and shoots takes this much of the time between shots that the level says.
pub const EAGER: (u16, u16) = (3, 4);
/// How near something thrown must land to hurt.
pub const LOB_REACH: i32 = 14;
/// Ticks for which something hit shows it.
pub const HURT_SHOWS: u8 = 4;
/// Ticks for which something hit staggers at a quarter of its pace, and from that until it can again:
/// many guns do not hold it off for ever.
pub const STAGGER: u8 = 7;
pub const STAGGER_AGAIN: u8 = 18;
/// What the coin of a small monster is worth, and of a large one.
pub const COIN: (u8, u8) = (5, 10);
/// Dens: how far outside the screen they work, ticks between opening, sending and closing,
/// how many monsters from them may be about at once, and for how long those do no harm.
pub const DEN_NEAR: i32 = 48;
pub const DEN_GAP: u16 = 10;
pub const MOST_SENT: usize = 24;
/// The same with three characters; and by how much more the treasure is worth then.
pub const MOST_SENT_AT_THREE: usize = 36;
pub const MONEY_FOR_THREE: (u32, u32) = (3, 2);
pub const GRACE: u8 = 25;
/// The last boss: how many times the health in the files he has, by difficulty; half more
/// against three.
pub const BARON_ARMOUR: [u16; 3] = [28, 36, 44];
/// How far his lines reach in each round, and how far they turn in a tick, in 4096ths.
pub const BEAMS: [(i32, u16); 3] = [(60, 9), (86, 11), (160, 13)];
/// They begin this far from him, are so wide to each side, go no further than this across and
/// down, take so many ticks to grow, and hurt so many times as much as he does.
pub const BEAM_INNER: i32 = 26;
pub const BEAM_WIDTH: i32 = 10;
pub const BEAM_EDGE: (i32, i32) = (132, 106);
pub const UNFOLDS: u16 = 50;
pub const BEAM_DAMAGE: u8 = 2;
/// Ticks at least between two of his shots.
pub const BETWEEN: u16 = 30;
/// In the second and third round: least and most shots at once, and ticks between; how far they
/// are apart, in 4096ths of a turn; bombs at once in a normal game, and ticks between.
pub const VOLLEYS: [(i32, i32, u16); 2] = [(1, 3, 42), (3, 5, 50)];
pub const SPREAD: i32 = 190;
pub const BOMBS: [(i32, u16); 2] = [(3, 80), (5, 70)];
/// Who guards him, by difficulty: globes first, then the others. And globes for the last round.
pub const GLOBES: [u8; 3] = [5, 7, 10];
pub const GUARDS: [u8; 3] = [10, 14, 18];
pub const LAST_GLOBES: u8 = 4;
/// Ticks until the first of them comes, ticks between, and how many may be about at once.
pub const SENDS: u16 = 50;
pub const SEND_GAP: u16 = 14;
pub const MOST_GUARDS: usize = 12;
/// Half his platform, across and down.
pub const ARENA: (i32, i32) = (152, 128);
/// Longer than this need not be counted.
pub const LONG: u16 = 1000;
/// The height his shots fly at: his throne is lower than the floor around it.
pub const BARON_REACH: u8 = 3;
/// Abilities: how long they last, in ticks.
pub const DECOY: u16 = 260;
pub const REPEL: u16 = 200;
pub const FREEZE: u16 = 220;
pub const SHIELD: u16 = 300;
pub const PARTY_POWER: u16 = 300;
/// How far something is thrown, how long that and the fuse take, and how long a rocket climbs.
pub const THROW: i32 = 72;
pub const THROW_TICKS: u16 = 28;
pub const FUSE: u16 = 40;
pub const ROCKET: u16 = 24;
/// Damage, and how far from the middle it reaches.
pub const BOMB_DAMAGE: u8 = 40;
pub const BOMB_REACH: i32 = 52;
/// Small bursts around the large one, this far out.
pub const BOMB_RING: i32 = 34;
pub const SHAKES: u8 = 20;
/// The original's stars, but twice as strong.
pub const STAR_DAMAGE: u8 = 20;
pub const STAR_SPEED: i32 = 5;
pub const STAR_LIFE: u8 = 60;
/// The sound of scenery that shows from underneath.
pub const UNCOVERED: u8 = 0x25;
pub const MINE_DAMAGE: u8 = 60;
pub const MINE_TOUCH: i32 = 16;
pub const MINE_REACH: i32 = 44;
pub const DYNAMITE_DAMAGE: u8 = 130;
pub const FLASH_TICKS: u8 = 10;
/// Fires of a molotov: how long they burn, and how often they hurt.
pub const FLAME: u16 = 150;
pub const FLAME_EVERY: u16 = 10;
pub const FLAME_DAMAGE: u8 = 5;
pub const FLAME_REACH: i32 = 14;
pub const SEEKER_SPEED: i32 = 5;
pub const MOST_GADGETS: usize = 40;
/// Monsters run from people who are nearer than this while they are repelled.
pub const REPEL_REACH: i32 = 170;
/// Ticks before the computer helps itself to another ability.
pub const COMPOSED: u8 = 60;
/// For how many ticks it looks where the last boss's lines will be.
pub const LOOKS_AHEAD: u16 = 22;
/// Monsters this near are trouble for the computer.
pub const TROUBLE: i32 = 90;
/// In an easy game monsters and their shots go at this part of their pace.
pub const EASY_PACE: (u8, u8) = (2, 3);
/// In a hard one there is another for each so many that walk about from the start; dens send this
/// many times as many, and so many may be about; and how far from the first the other one stands.
pub const TWIN: usize = 2;
pub const MORE: (usize, usize) = (3, 2);
pub const TWIN_NEAR: i32 = 20;
/// Effects shown at once.
pub const MOST_SIGHTS: usize = 120;
