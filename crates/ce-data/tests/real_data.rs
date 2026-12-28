use ce_data::rnc;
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
