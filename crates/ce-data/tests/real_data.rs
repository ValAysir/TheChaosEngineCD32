use ce_data::contents::{Exit, When, NODE};
use ce_data::{GameData, gfx, level::Level, rnc};
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("CHAOS_DATA").expect("set CHAOS_DATA to the CD32 data folder"))
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(data_dir().join(name)).unwrap()
}

#[test]
#[ignore]
fn unpacks_real_files() {
    for (name, len) in [("GROUP.PIC", 64000), ("LEVSDAT.BIN", 15918), ("PREACHER.BIN", 25088)] {
        assert_eq!(rnc::unpack(&read(name)).unwrap().len(), len, "{name}");
    }
    let exe = rnc::unpack(&read("ACHAOS")[628..]).unwrap();
    assert_eq!(exe.len(), 696328);
    assert_eq!(rnc::crc16(&exe), 0x683F);
}

#[test]
#[ignore]
fn decodes_real_graphics_and_levels() {
    let tiles = gfx::decode_tiles(&read("LEV1BAK.BIN")).unwrap();
    assert_eq!(tiles.len(), 380);
    assert_eq!(tiles.iter().flat_map(|t| t.0).map(u64::from).sum::<u64>(), 996054);
    let navvie = gfx::decode_sprites(&read("NAVVIE.BIN")).unwrap();
    assert_eq!(navvie.len(), 49);
    assert_eq!(navvie.iter().flat_map(|s| s.0).map(u64::from).sum::<u64>(), 298906);

    let a = Level::parse(&read("A1CHAOS.CAS")).unwrap();
    assert_eq!((a.width, a.height, a.id), (66, 84, 259));
    assert_eq!(a.cells[..4], [2721; 4]);
    let e = Level::parse(&read("E1CHAOS.CAS")).unwrap();
    assert_eq!((e.width, e.height, e.id), (60, 120, 512));
    let p = Level::parse(&rnc::unpack(&read("P1CHAOS.CAS")).unwrap()).unwrap();
    assert_eq!((p.width, p.height, p.id), (70, 90, 1289));
}

#[test]
#[ignore]
fn every_level_fits_its_tileset() {
    let data = GameData::open(&data_dir()).unwrap();
    for letter in 'A'..='P' {
        let level = data.level(letter).unwrap();
        let tiles = data.tiles(letter).unwrap().len();
        let max = level.cells.iter().map(|c| usize::from(c & 0x1FF)).max().unwrap();
        assert!(max < tiles, "level {letter}: tile {max} of {tiles}");
    }
}

fn crc_of(p: &ce_data::Palette) -> u16 {
    rnc::crc16(&p.0.iter().flat_map(|c| c.to_be_bytes()).collect::<Vec<u8>>())
}

#[test]
#[ignore]
fn every_level_and_character_has_colours() {
    let data = GameData::open(&data_dir()).unwrap();
    for letter in 'A'..='P' {
        let tiles = data.tile_palette(letter).unwrap();
        let distinct: std::collections::HashSet<_> = tiles.0.iter().collect();
        assert!(distinct.len() >= 12, "level {letter}");
        for character in 0..6 {
            let sprite = data.sprite_palette(letter, character).unwrap();
            let distinct: std::collections::HashSet<_> = sprite.0.iter().collect();
            assert!(distinct.len() >= 12, "level {letter} character {character}");
            assert!(sprite.0.iter().all(|&c| c <= 0xFF_FFFF));
        }
    }
}

#[test]
#[ignore]
fn level_a_colours_are_unchanged() {
    let data = GameData::open(&data_dir()).unwrap();
    assert_eq!(crc_of(&data.tile_palette('A').unwrap()), 0x4D2F);
    // Character 0 is the Navvie.
    assert_eq!(crc_of(&data.sprite_palette('A', 0).unwrap()), 0xB620);
}

#[test]
#[ignore]
fn reads_real_level_sections() {
    let a = Level::parse(&read("A1CHAOS.CAS")).unwrap();
    let count = |n| ce_data::level::records(a.section(n)).unwrap().len();
    assert_eq!([count(2), count(3), count(4), count(5)], [30, 105, 15, 18]);
    let mut by_kind = [0usize; 8];
    for y in 0..a.height {
        for x in 0..a.width {
            by_kind[usize::from(a.cell(x, y).unwrap().kind)] += 1;
        }
    }
    assert!(by_kind[1] > 500 && by_kind[0] > 500, "{by_kind:?}");
    // Level A is flat; the second world has ladders.
    let e = Level::parse(&read("E1CHAOS.CAS")).unwrap();
    assert!((0..e.height).any(|y| (0..e.width).any(|x| e.cell(x, y).unwrap().kind == 2)));
}

#[test]
#[ignore]
fn reads_what_level_a_holds() {
    let data = GameData::open(&data_dir()).unwrap();
    let a = data.contents('A').unwrap();
    let nodes: Vec<_> = a.objects.iter().filter(|o| o.kind == NODE).collect();
    assert_eq!(nodes.len(), 3);
    assert!(nodes.iter().all(|n| n.health > 0), "{nodes:?}");
    assert_eq!(a.starts[0], (152, 1234));
    assert_eq!(a.exits, [Exit { level: 'B', entrance: 0 }]);
    let gates: Vec<_> = a.changes.iter().filter(|c| matches!(c.when, When::Nodes { .. })).collect();
    assert_eq!(gates.len(), 1);
    assert_eq!(gates[0].when, When::Nodes { needed: 3, exit: 0 });
    assert_eq!(data.sheet('A', 21).unwrap().unwrap().images.len(), 32);
    assert_eq!((data.nodes().unwrap().len(), data.small().unwrap().len()), (12, 164));
}

#[test]
#[ignore]
fn every_level_holds_together() {
    let data = GameData::open(&data_dir()).unwrap();
    let all: Vec<_> = ('A'..='P').map(|l| (l, data.contents(l).unwrap())).collect();
    for (letter, c) in &all {
        let level = data.level(*letter).unwrap();
        for change in &c.changes {
            assert!(usize::from(change.stamp.unsigned_abs()) < c.stamps.len(), "{letter}: {change:?}");
            assert!(level.cell(change.x, change.y).is_some(), "{letter}: {change:?}");
        }
        assert!(c.triggers.iter().all(|t| level.cell(t.x, t.y).is_some()), "{letter}");
        assert!(c.pickups.iter().all(|p| level.cell(p.x, p.y).is_some()), "{letter}");
        for exit in &c.exits {
            let (_, there) = all.iter().find(|(l, _)| *l == exit.level).unwrap();
            let (x, y) = there.starts[usize::from(exit.entrance)];
            let there = data.level(exit.level).unwrap();
            assert!(there.cell(x / 16, y / 16).is_some(), "{letter}: {exit:?}");
        }
        let nodes = c.objects.iter().filter(|o| o.kind == NODE).map(|n| n.health).collect::<Vec<_>>();
        println!("{letter}: nodes {nodes:?} starts {} exits {}", c.starts.len(), c.exits.len());
    }
}

#[test]
#[ignore]
fn knows_what_pickups_do() {
    use ce_data::pickups::Effect;
    let data = GameData::open(&data_dir()).unwrap();
    let effect = |letter, tile: usize| data.pickup_kinds(letter).unwrap()[tile].effect;
    assert_eq!((effect('A', 13), effect('A', 15), effect('A', 19)), (Effect::Food(5), Effect::Treasure(5), Effect::Life));
    assert_eq!((effect('E', 19), effect('E', 10)), (Effect::Treasure(100), Effect::Life));
    for letter in 'A'..='P' {
        let kinds = data.pickup_kinds(letter).unwrap();
        for p in data.contents(letter).unwrap().pickups {
            let kind = kinds[usize::from(p.cell & 0x1FF) - ce_data::FIRST_PICKUP];
            assert_ne!(kind.effect, Effect::None, "{letter}: {p:?}");
        }
    }
}

#[test]
#[ignore]
fn reads_characters_and_panel() {
    let data = GameData::open(&data_dir()).unwrap();
    let stamina: Vec<u8> = (0..6).map(|c| data.stamina(c).unwrap()).collect();
    // Navvie, Thug, Mercenary, Gentleman, Brigand, Preacher.
    assert_eq!(stamina, [30, 30, 25, 20, 25, 20]);
    assert_eq!(data.first_lives().unwrap(), 3);
    assert_eq!(data.panel().unwrap().digits.len(), 10);
    assert_eq!(data.face(5).unwrap().pixels.len(), 32 * 24);
    assert_eq!(data.signs().unwrap().map(|s| (s.width, s.pixels.len())), [(128, 128 * 48), (96, 96 * 48)]);
}

#[test]
#[ignore]
fn every_monster_has_its_pictures() {
    let data = GameData::open(&data_dir()).unwrap();
    let size = |letter, kind| {
        let sheet = data.sheet(letter, kind).unwrap().unwrap();
        (sheet.images.len(), sheet.images[0].width, sheet.images[0].pixels.len() / sheet.images[0].width)
    };
    assert_eq!((size('C', 21), size('C', 3), size('E', 10), size('M', 17)), ((32, 32, 32), (25, 16, 16), (9, 16, 32), (16, 32, 48)));
    for letter in 'A'..='P' {
        for o in data.contents(letter).unwrap().objects.iter().filter(|o| o.kind != NODE && o.health > 0) {
            assert!(data.sheet(letter, o.kind).unwrap().is_some_and(|s| s.images.len() > 1), "{letter}: {o:?}");
        }
    }
    let burst = data.bursts().unwrap();
    assert_eq!((burst.0.len(), burst.1.len()), (103, 18));
}

#[test]
#[ignore]
fn monsters_come_with_their_numbers() {
    let data = GameData::open(&data_dir()).unwrap();
    let a = data.contents('A').unwrap();
    let rock = a.objects.iter().find(|o| o.kind == 11 && o.shot == 21 && o.health == 11).unwrap();
    assert_eq!((rock.speed, rock.damage, rock.points, rock.shot_range), (3, 7, 10, 8));
    assert_eq!(a.objects.iter().find(|o| o.kind == NODE).unwrap().points, 100);
    assert_eq!(a.coin_ticks, 160);
    assert!(a.leaves_coin[11] && !a.leaves_coin[9]);
    for letter in 'A'..='P' {
        let c = data.contents(letter).unwrap();
        assert!(c.objects.iter().all(|o| usize::from(o.patrol) < c.patrols.len()), "{letter}");
    }
    // Round the block: up first, and back to where it began.
    assert_eq!(a.patrols[1][0], (0, -1));
    assert!(a.patrols[0].is_empty());
}

#[test]
#[ignore]
fn each_character_has_a_weapon() {
    use ce_data::weapons::Shape;
    let data = GameData::open(&data_dir()).unwrap();
    // Navvie, Thug, Mercenary, Gentleman, Brigand, Preacher.
    let all: Vec<_> = (0..6).map(|c| data.weapon(c).unwrap()).collect();
    assert_eq!(all.iter().map(Vec::len).collect::<Vec<_>>(), [17, 16, 13, 14, 16, 12]);
    let first: Vec<_> = all.iter().map(|w| (w[0].shots, w[0].damage, w[0].pierces)).collect();
    assert_eq!(first, [(1, 8, false), (2, 4, false), (3, 4, false), (1, 5, true), (1, 7, false), (1, 5, true)]);
    assert!(matches!((all[0][0].shape, all[1][0].shape, all[5][0].shape), (Shape::Row, Shape::Fan(_), Shape::Beam { .. })));
    assert_eq!((all[0][16].shots, all[4][15].shots, all[1][15].shots), (4, 4, 7));
    for weapon in &all {
        assert!(weapon.iter().all(|v| usize::from(v.image) + 8 < 164));
        let strength = |v: &ce_data::weapons::Volley| u32::from(v.shots) * u32::from(v.damage);
        assert!(strength(weapon.last().unwrap()) > strength(&weapon[0]) * 2);
    }
}

#[test]
#[ignore]
fn dens_know_what_they_send() {
    let data = GameData::open(&data_dir()).unwrap();
    let dens = |letter| {
        let things = data.contents(letter).unwrap().things;
        things.into_iter().filter_map(|t| t.den.map(|d| (t, d))).collect::<Vec<_>>()
    };
    assert_eq!((dens('A').len(), dens('K').len()), (24, 79));
    let last = dens('P');
    let (baron, den) = last.iter().find(|(_, d)| d.sends.kind == 41).unwrap();
    assert_eq!((baron.x, baron.y, baron.wakes_on, den.count, den.sends.health), (34, 31, 16, Some(1), 128));
    assert!(last.iter().any(|(_, d)| d.sends.kind == 35 && d.count.is_none()));
    for letter in 'A'..='P' {
        for (thing, den) in dens(letter) {
            let kind = den.sends.kind;
            // Nodes have their own pictures; copies of the players use theirs.
            assert!(matches!(kind, NODE | 42) || data.sheet(letter, kind).unwrap().is_some(), "{letter} {thing:?}");
        }
    }
    let shots = data.baron().unwrap().map(|o| (o.shot, o.reload, o.damage, o.shot_speed, o.shot_range));
    assert_eq!(shots, [(38, 30, 12, 5, 9), (39, 60, 26, 6, 12), (33, 40, 26, 7, 12)]);
}

#[test]
#[ignore]
fn characters_grow_and_shop() {
    use ce_data::shop::Ability;
    let data = GameData::open(&data_dir()).unwrap();
    let grown = |c| {
        let g = data.growth(c).unwrap();
        [g[0], g[10]].map(|g| [g.power, g.abilities, g.stamina, g.speed, g.wisdom])
    };
    assert_eq!(grown(0), [[0, 1, 30, 6, 1], [16, 2, 100, 8, 8]]);
    assert_eq!(grown(3), [[0, 1, 20, 7, 2], [13, 4, 70, 10, 10]]);
    assert_eq!([1, 2, 4, 5].map(|c| data.growth(c).unwrap()[10].power), [15, 12, 15, 11]);
    for c in 0..6 {
        let growth = data.growth(c).unwrap();
        let abilities = data.abilities(c).unwrap();
        assert!(abilities.len() >= usize::from(growth[10].abilities), "{c}");
        assert_eq!(data.weapon(c).unwrap().len(), usize::from(growth[10].power) + 1, "{c}");
        assert!(growth.windows(2).all(|g| g[0].stamina <= g[1].stamina && g[0].power <= g[1].power));
    }
    assert_eq!(data.abilities(5).unwrap(), [Ability::FirstAid, Ability::Map, Ability::Shield, Ability::FreezeMonsters]);
    let p = data.prices().unwrap();
    assert_eq!([p.life, p.skill, p.stamina, p.speed, p.wisdom, p.weapon, p.special], [500, 300, 75, 250, 80, 250, 150]);
    assert_eq!([p.abilities[0], p.abilities[13]], [450, 575]);
}

#[test]
#[ignore]
fn shop_pictures_are_there() {
    let art = GameData::open(&data_dir()).unwrap().shop_art().unwrap();
    for (image, size) in [(&art.shop, 64000), (&art.bonus, 64000), (&art.portraits[5], 2304), (&art.weapons[5], 1920)] {
        let used: std::collections::BTreeSet<u8> = image.pixels.iter().copied().collect();
        assert!(image.pixels.len() == size && used.len() > 10, "{size}");
    }
    assert_eq!((art.letters.len(), art.digits.len(), art.for_sale.len()), (30, 10, 14));
    // Orange wood in all of them, and people who do not all look alike.
    for colours in [&art.shop_colours, &art.bonus_colours, &art.dead_colours] {
        assert_eq!((colours.len(), colours[2] >> 16 > 0xD0, colours[2] & 0xFF < 0x20), (256, true, true));
    }
    let bank = |i: &gfx::Image| i.pixels.iter().max().unwrap() / 16;
    assert_eq!(art.portraits.iter().map(bank).collect::<Vec<_>>(), [5, 6, 3, 4, 2, 7]);
}

#[test]
#[ignore]
fn thirteen_abilities_lie_on_the_floor() {
    use ce_data::pickups::Effect;
    let data = GameData::open(&data_dir()).unwrap();
    let mut found = std::collections::BTreeSet::new();
    for letter in ['A', 'E', 'I', 'M'] {
        let kinds = data.pickup_kinds(letter).unwrap();
        found.extend(kinds.iter().filter_map(|k| if let Effect::Special(a) = k.effect { Some(a) } else { None }));
    }
    assert_eq!(found.len(), 13);
}

#[test]
#[ignore]
fn story_plays_to_its_end() {
    use ce_data::story::Picture;
    let story = GameData::open(&data_dir()).unwrap().story().unwrap();
    let first: Vec<&str> = story.iter().map(|s| s.text[0].as_str()).collect();
    assert_eq!(first, ["SOMETIME IN THE LAST CENTURY,", "ALTHOUGH PRIMITIVE, THE MACHINE", "AND TURNED AGAINST ITS CREATOR", "ITS POWER TO CORRUPT TIME", "HUMANS AND ANIMALS WERE", "ENTER SIX HARD NAILED"]);
    // One tall picture, not two side by side: its halves differ.
    let Picture::Still(engine) = &story[0].picture else { panic!() };
    let rows: Vec<&[u8]> = engine.pixels.chunks(engine.width).collect();
    let twins = rows.iter().filter(|r| r[..r.len() / 2] == r[r.len() / 2..]).count();
    assert!(rows.len() == 464 && twins * 4 < rows.len());
    let mut frames = Vec::new();
    for scene in story {
        assert_eq!(scene.colours.len(), 256);
        if let Picture::Moving(mut film) = scene.picture {
            let before = film.image().pixels;
            let mut moved = false;
            while film.advance().unwrap() {
                moved |= film.image().pixels != before;
            }
            assert!(moved);
            frames.push(film.frames());
        }
    }
    assert_eq!(frames, [35, 19, 21, 137]);
}

#[test]
#[ignore]
fn title_hiring_and_ending_are_there() {
    let data = GameData::open(&data_dir()).unwrap();
    for painting in [data.hire_screen().unwrap(), data.title().unwrap(), data.menu().unwrap().back] {
        assert_eq!((painting.image.pixels.len(), painting.colours.len()), (64000, 256));
    }
    let reports: Vec<_> = (0..6).map(|c| data.report(c).unwrap().join(" ")).collect();
    for (report, word) in reports.iter().zip(["STRONGEST", "THUG", "MAD", "DAPPER", "BANDIT", "GOD"]) {
        assert!(report.contains(word), "{report}");
    }
    assert_eq!(data.small_letters().unwrap().len(), 31);
    let end = data.ending().unwrap();
    println!("{:?} {:?} {}", end.text, end.credits, end.speech.len());
    assert_eq!((end.faces.len(), end.mouths.len(), end.text.len()), (7, 10, 4));
    assert_eq!((end.text[0].as_str(), end.credits.first().map(String::as_str)), ("I HAVE GUIDED YOU HERE..", Some("DESIGN")));
    assert_eq!(end.speech.len(), 226);
    assert!(end.speech.iter().all(|&[m, upper, lower]| m <= 10 && upper <= 3 && lower <= 3));
    // Three looks of each half of the eyes, 16 high, and the first is that of the face itself.
    for (eyes, (left, top)) in end.eyes.iter().zip([(18, 43), (19, 33)]) {
        assert!(eyes.len() == 3 && eyes.iter().all(|e| e.pixels.len() == 48 * 16));
        let first = eyes[0].pixels.iter().enumerate().filter(|&(_, &v)| v != 0);
        let alike = first.clone().filter(|&(i, &v)| end.faces[0].pixels[(top + i / 48) * 80 + left + i % 48] == v).count();
        assert!(alike * 10 > first.count() * 9, "{alike}");
    }
}

#[test]
#[ignore]
fn songs_play_and_effects_are_heard() {
    let data = GameData::open(&data_dir()).unwrap();
    let mut all: Vec<_> = (0..4).map(|w| data.songs(w).unwrap()).collect();
    for songs in &all {
        for pattern in [1, 2, 3, 4, 5, 6, 7, 8, 12, 13, 14, 16, 17, 18, 19, 20, 21, 22, 24, 28, 30, 31, 32, 40, 45, 46, 47] {
            let clip = songs.effect(pattern, 22050);
            let loudest = clip.iter().fold(0f32, |a, v| a.max(v.abs()));
            assert!(clip.len() > 2000 && clip.len() < 22050 * 2 && loudest > 0.3, "{pattern}: {} {loudest}", clip.len());
        }
    }
    all.extend([data.shop_songs().unwrap(), data.ending_songs().unwrap()]);
    for (n, songs) in all.into_iter().map(std::sync::Arc::new).enumerate() {
        for song in 1..songs.count() {
            let mut out = vec![0f32; 2 * 8000 * 30];
            songs.play(song).mix(&mut out, 8000, 1.0);
            let loud = |part: &[f32]| (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt();
            println!("{n} {song}: {:.3} {:.3} {:.3}", loud(&out[..160_000]), loud(&out[160_000..320_000]), loud(&out[320_000..]));
            assert!(out.iter().all(|v| v.abs() < 1.5));
        }
    }
}

#[test]
#[ignore]
fn every_part_of_every_level_has_its_music() {
    use ce_data::sounds::{Choice, Music};
    let data = GameData::open(&data_dir()).unwrap();
    assert_eq!((0..4).map(|w| data.bar(w).unwrap()).collect::<Vec<_>>(), [160, 192, 192, 288]);
    let music = data.music(0).unwrap();
    assert_eq!(music[1], Music { song: Some(18), track: Some(6) });
    assert_eq!(music[0], Music { song: Some(18), track: None });
    for letter in 'A'..='P' {
        let world = (letter as usize - 'A' as usize) / 4;
        let (level, music) = (data.level(letter).unwrap(), data.music(world).unwrap());
        let songs = data.songs(world).unwrap();
        let mut zones = std::collections::BTreeSet::new();
        for y in (0..i32::from(level.height) * 16).step_by(64) {
            for x in (0..i32::from(level.width) * 16).step_by(64) {
                zones.insert(level.zone(x, y));
            }
        }
        assert!((1..=15).contains(&data.first_zone(letter).unwrap()), "{letter}");
        assert!(zones.iter().any(|&z| z > 0));
        for zone in zones.into_iter().filter(|&z| z > 0) {
            let music = music[usize::from(zone) - 1];
            assert!(usize::from(music.song.unwrap()) < songs.count());
            assert!(music.track.is_none_or(|t| (5..=14).contains(&t)));
        }
    }
    let effects = data.effects(2).unwrap();
    assert_eq!((effects[28].choice, &effects[28].parts[..]), (Choice::InOrder, &[(24, 50), (10, 50)][..]));
    assert_eq!((effects[4].choice, &effects[4].parts[..]), (Choice::Any, &[(3, 35), (2, 35)][..]));
    assert!(effects[17].parts.is_empty() && !data.effects(0).unwrap()[17].parts.is_empty());
    assert_eq!(data.ability_cues().unwrap()[..4], [45, 44, 49, 0]);
    assert_eq!(data.pickup_cues(0).unwrap()[..9], [54, 55, 61, 57, 53, 56, 88, 52, 34]);
}

/// `CHAOS_DISC` is an image of the disc.
#[test]
#[ignore]
fn the_disc_plays() {
    use ce_data::disc::Disc;
    let Some(path) = std::env::var_os("CHAOS_DISC") else {
        println!("CHAOS_DISC is not set");
        return;
    };
    let disc = Disc::open(std::path::Path::new(&path)).unwrap();
    // CRC-16 of the first million bytes, high byte first, of a raw copy of the disc.
    for (n, crc) in [(2, 0x5E6Cu16), (7, 0xD90D), (14, 0x681F)] {
        let mut out = vec![0i16; 500_000];
        disc.track(n).unwrap().read(&mut out).unwrap();
        let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_be_bytes()).collect();
        assert_eq!(rnc::crc16(&bytes), crc, "track {n}");
    }
    assert_eq!(disc.track(2).unwrap().ticks(), 3386);
    let mut track = disc.track(14).unwrap();
    let mut all = vec![0i16; 15480 * 1176 + 1000];
    track.read(&mut all).unwrap();
    assert!(all[..1000] == all[15480 * 1176..], "goes round");
}
