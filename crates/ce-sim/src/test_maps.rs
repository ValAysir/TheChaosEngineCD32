use super::*;
use ce_data::level::Level;

/// Rows of: `.` floor, `#` wall, `1` floor at height 1, `s` stairs to height 1, `z` stairs to height 0.
pub fn map(rows: &[&str]) -> Map {
    Map::from_level(&level(rows))
}

pub fn level(rows: &[&str]) -> Level {
    let cells = rows
        .iter()
        .flat_map(|r| r.chars())
        .map(|c| match c {
            '.' => 0,
            '#' => 1 << 11,
            '1' => 1 << 9,
            '3' => 3 << 9,
            's' => 2 << 11 | 1 << 9,
            'z' => 2 << 11,
            _ => panic!("unknown cell {c}"),
        })
        .collect();
    let mut file = 64u32.to_be_bytes().to_vec();
    file.resize(64, 0);
    let (w, h) = (rows[0].len() as u16, rows.len() as u16);
    for v in [w, h, 0] {
        file.extend(v.to_be_bytes());
    }
    let cells: Vec<u16> = cells;
    for c in cells {
        file.extend(c.to_be_bytes());
    }
    Level::parse(&file).unwrap()
}

/// The same with those cells marked that can set something off.
pub fn level_for(rows: &[&str], contents: &ce_data::contents::Contents) -> Level {
    let mut level = level(rows);
    for t in &contents.triggers {
        if let Some(cell) = level.cells.get_mut(usize::from(t.y) * rows[0].len() + usize::from(t.x)) {
            *cell |= 0x4000;
        }
    }
    level
}

/// Where to put a player's sprite so that it takes up this cell and the next.
pub fn at_cells(x: i32, y: i32) -> (i32, i32) {
    (x * 16, y * 16 - tuning::BOX.1)
}

/// Where to put a sprite so that its box starts at this cell's top-left.
pub fn at_cell(x: i32, y: i32) -> (i32, i32) {
    (x * 16 - tuning::BOX.0, y * 16 - tuning::BOX.1)
}
