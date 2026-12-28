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
