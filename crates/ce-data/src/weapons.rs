//! What each character fires at each level of power, from tables in the program.
//! See `docs/formats.md`.

use crate::DataError;

/// How the shots of one volley leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Side by side.
    Row,
    /// Scattered; the number is how many bits of scatter at the end of the flight.
    Fan(u8),
    /// One long shot, its parts this many pixels apart.
    Beam { gap: u8 },
    /// A ball with two more behind it, by their images.
    Flame { tail: [u8; 2] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Volley {
    pub shots: u8,
    pub damage: u8,
    /// Goes on through what it hits.
    pub pierces: bool,
    pub shape: Shape,
    /// Number among the 8x8 images.
    pub image: u8,
    /// Whether the seven images after that are the other directions, clockwise from up.
    pub turns: bool,
}

/// The volleys of a shot type, weakest first.
pub(crate) fn parse(program: &[u8], shot: u16) -> Result<Vec<Volley>, DataError> {
    let bytes = |at: usize, n: usize| program.get(at..at + n).ok_or(DataError::BadWeapons);
    let words = |at: usize, n: usize| Ok::<Vec<u8>, DataError>(bytes(at, n * 2)?.chunks_exact(2).map(|w| w[1]).collect());
    // Straight shots gain a barrel every four levels.
    let row = |n: usize, damage: usize, pierces: usize, images: usize| {
        let (damage, pierces, images) = (words(damage, n)?, bytes(pierces, n)?, words(images, n)?);
        let volley = |i: usize| Volley {
            shots: (i / 4 + 1).min(4) as u8,
            damage: damage[i],
            pierces: pierces[i] != 0,
            shape: Shape::Row,
            image: images[i],
            turns: true,
        };
        Ok((0..n).map(volley).collect())
    };
    let fan = |n: usize, damage: usize, more: usize, spread: usize| {
        let (damage, more, spread) = (bytes(damage, n)?, bytes(more, n)?, bytes(spread, n)?);
        let volley = |i: usize| Volley {
            shots: more[i] + 1,
            damage: damage[i],
            pierces: false,
            shape: Shape::Fan(spread[i] + 3),
            image: 16,
            turns: false,
        };
        Ok((0..n).map(volley).collect())
    };
    match shot {
        2 => fan(13, 0x1469A, 0x146A7, 0x146B4),
        3 => row(17, 0x1470A, 0x1472C, 0x1473E),
        5 => row(16, 0x147C4, 0x147E4, 0x147F4),
        7 => fan(16, 0x149C6, 0x149D6, 0x149E6),
        8 => {
            let (damage, image, gap) = (bytes(0x14B1E, 12)?, bytes(0x14B2A, 12)?, bytes(0x14B36, 12)?);
            let volley = |i: usize| Volley {
                shots: 1,
                damage: damage[i],
                pierces: true,
                shape: Shape::Beam { gap: gap[i] },
                image: image[i] + 31,
                turns: false,
            };
            Ok((0..12).map(volley).collect())
        }
        10 => {
            let (damage, looks) = (bytes(0x14CF2, 14)?, bytes(0x14D00, 12)?);
            let volley = |i: usize| {
                let look = if i < 4 { i.min(3) } else { (i - 4).min(3) };
                Volley {
                    shots: if i < 4 { 1 } else { 2 },
                    damage: damage[i],
                    pierces: true,
                    shape: Shape::Flame { tail: [looks[4 + look], looks[8 + look]] },
                    image: looks[look],
                    turns: false,
                }
            };
            Ok((0..14).map(volley).collect())
        }
        _ => Err(DataError::BadWeapons),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barrels_and_scatter() {
        let mut program = vec![0u8; 0x15000];
        program[0x1470B] = 8;
        program[0x1472C] = 1;
        program[0x1473F] = 40;
        let navvie = parse(&program, 3).unwrap();
        let first = Volley { shots: 1, damage: 8, pierces: true, shape: Shape::Row, image: 40, turns: true };
        assert_eq!((navvie.len(), navvie[0]), (17, first));
        assert_eq!([3, 4, 8, 12, 16].map(|i| navvie[i].shots), [1, 2, 3, 4, 4]);
        program[0x149D6 + 15] = 6;
        program[0x149E6 + 15] = 5;
        let thug = parse(&program, 7).unwrap()[15];
        assert_eq!((thug.shots, thug.shape), (7, Shape::Fan(8)));
        assert!(parse(&program, 4).is_err());
        assert!(parse(&program[..0x14000], 3).is_err());
    }
}
