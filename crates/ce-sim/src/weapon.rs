use crate::bullet::{Look, Pictures, FINE};
use crate::chance::pick;
use crate::tuning::{BULLET_LIFE, BULLET_SPEED};
use crate::{Actor, Bullet, Map};
use ce_data::weapons::Shape;
pub(crate) use ce_data::weapons::Volley;

/// For a player who has not been given a weapon.
pub(crate) const PLAIN: Volley =
    Volley { shots: 1, damage: 1, pierces: false, shape: Shape::Row, image: 40, turns: true };
/// Pixels between shots side by side, and how far out scatter is measured.
const APART: i32 = 10;
const SCATTER_AT: i32 = 128;

/// One volley, still at the middle of whoever fires it.
pub(crate) fn fire(volley: &Volley, body: &Actor, by: usize, map: &Map, seed: &mut u32) -> Vec<Bullet> {
    let (cx, cy) = body.centre();
    let (dx, dy) = body.facing.step();
    let mut look = Look { turns: volley.turns, ..Look::new(Pictures::Small, volley.image, 1) };
    match volley.shape {
        Shape::Beam { gap } => (look.tail, look.gap) = ([Some(volley.image); 4], gap),
        Shape::Flame { tail: [a, b] } => (look.tail, look.gap) = ([Some(a), Some(b), None, None], 8),
        _ => {}
    }
    let shots = i32::from(volley.shots);
    (0..shots)
        .map(|n| {
            let (mut side, mut miss) = ((2 * n + 1 - shots) * APART / 2, (0, 0));
            if let Shape::Fan(bits) = volley.shape {
                let most = 1 << bits;
                let mut off = || (pick(seed, most) as i32 - most as i32 / 2) * BULLET_SPEED * FINE / SCATTER_AT;
                (side, miss) = (0, (off(), off()));
            }
            // Close to a wall the outer ones come in.
            while side != 0 && map.stops_shot(cx - dy * side, cy + dx * side, body.height) {
                side -= side.signum();
            }
            Bullet {
                x: cx - dy * side,
                y: cy + dx * side,
                rest: (0, 0),
                speed: (dx * BULLET_SPEED * FINE + miss.0, dy * BULLET_SPEED * FINE + miss.1),
                dir: body.facing,
                height: body.height,
                life: BULLET_LIFE,
                age: 0,
                by: Some(by),
                damage: volley.damage,
                look,
                pierces: volley.pierces,
                through: Vec::new(),
                inside: false,
                lob: None,
                over: false,
                dropped: false,
            }
        })
        .collect()
}
