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
fn places_the_start_and_monsters_of_level_a() {
    let data = GameData::open(&data_dir()).unwrap();
    let level = data.level('A').unwrap();
    let spawns = data.spawns('A').unwrap();
    assert_eq!(spawns.len(), 30);
    assert!(spawns.iter().all(|s| level.cell(s.x, s.y).is_some()));
    assert!(spawns.iter().filter(|s| level.cell(s.x, s.y).unwrap().kind == 0).count() >= 15);
    let (x, y) = data.start('A').unwrap();
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        assert_eq!(level.cell(x + dx, y + dy).unwrap().kind, 0);
    }
    assert_eq!(data.monster('A').unwrap().0.len(), 32);
}
