//! What each pickup does, from a table in the program. See `docs/formats.md`.

use crate::shop::Ability;
use crate::DataError;

/// Pickup tiles in each world.
pub const COUNT: usize = 40;
const TABLE: usize = 132_530;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Treasure(u16),
    /// Stamina for whoever takes it.
    Food(u8),
    /// Both characters back to full stamina.
    FullStamina,
    Life,
    SpecialPower,
    /// A Death Zone token.
    Token,
    /// Brings the other character here.
    Bring,
    Key,
    WeaponPower,
    /// Goes off when touched.
    Special(Ability),
    /// Not a pickup, or one that we do not know.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickupKind {
    pub effect: Effect,
    pub score: u16,
}

fn effect(routine: u32) -> Effect {
    match routine {
        0 => Effect::None,
        130_196 => Effect::FullStamina,
        130_270 => Effect::Bring,
        130_472 => Effect::Life,
        130_504 => Effect::Key,
        130_506 => Effect::Token,
        130_584 => Effect::Treasure(5),
        130_588 => Effect::Treasure(10),
        130_592 => Effect::Treasure(15),
        130_596 => Effect::Treasure(20),
        130_600 => Effect::Treasure(30),
        130_604 => Effect::Treasure(40),
        130_608 => Effect::Treasure(60),
        130_612 => Effect::Treasure(100),
        130_616 => Effect::Treasure(200),
        130_634 => Effect::Food(5),
        130_638 => Effect::Food(15),
        130_688 => Effect::SpecialPower,
        130_754 => Effect::WeaponPower,
        90_392 => Effect::Special(Ability::FreezeMonsters),
        90_418 => Effect::Special(Ability::RepelMonsters),
        90_444 => Effect::Special(Ability::Shield),
        130_262 => Effect::Special(Ability::Molotov),
        130_334 => Effect::Special(Ability::PartyPower),
        130_342 => Effect::Special(Ability::Map),
        130_350 => Effect::Special(Ability::DestroyNodes),
        130_358 => Effect::Special(Ability::ShotBurst),
        130_366 => Effect::Special(Ability::Bomb),
        130_380 => Effect::Special(Ability::Dynamite),
        130_394 => Effect::Special(Ability::AirBurst),
        130_420 => Effect::Special(Ability::GroundMine),
        130_446 => Effect::Special(Ability::DistractMonsters),
        _ => Effect::None,
    }
}

/// The pickups of `world` (0 to 3), in tile order.
pub(crate) fn parse(program: &[u8], world: usize) -> Result<Vec<PickupKind>, DataError> {
    parse_at(program, TABLE + world * 28)
}

fn parse_at(program: &[u8], row: usize) -> Result<Vec<PickupKind>, DataError> {
    let long = |at: usize| {
        let b = program.get(at..at + 4).ok_or(DataError::BadPickups)?;
        Ok::<_, DataError>(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    // The fourth pointer is to the routines, the sixth to the score.
    let (routines, scores) = (long(row + 12)? as usize, long(row + 20)? as usize);
    (0..COUNT)
        .map(|i| {
            let score = *program.get(scores + i).ok_or(DataError::BadPickups)?;
            Ok(PickupKind { effect: effect(long(routines + i * 4)?), score: score.into() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_both_pointers() {
        let mut p = vec![0u8; 28];
        p[15] = 28;
        p[23] = 28 + 160;
        for routine in [130_634u32, 130_612, 130_262, 42].into_iter().chain([0; 36]) {
            p.extend(routine.to_be_bytes());
        }
        p.extend([0, 100, 7]);
        p.extend([0; 37]);
        let kinds = parse_at(&p, 0).unwrap();
        assert_eq!(kinds.len(), COUNT);
        assert_eq!(kinds[0], PickupKind { effect: Effect::Food(5), score: 0 });
        assert_eq!(kinds[1], PickupKind { effect: Effect::Treasure(100), score: 100 });
        assert_eq!(kinds[2], PickupKind { effect: Effect::Special(Ability::Molotov), score: 7 });
        assert_eq!((kinds[3].effect, kinds[4].effect), (Effect::None, Effect::None));
        assert!(parse_at(&p[..200], 0).is_err());
        assert!(parse_at(&p[..20], 0).is_err());
        assert!(parse(&p, 3).is_err());
    }
}
