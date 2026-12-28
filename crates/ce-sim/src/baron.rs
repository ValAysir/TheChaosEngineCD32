//! The last boss: he stays in the middle, turning an arm of lightning, and shoots along it.

use crate::monster::{heading, Monster};
use crate::tuning::{self, ARM_TICKS};
use crate::{Actor, Bullet, Dir8};
use crate::chance::pick;
use ce_data::contents::Object;

pub(crate) const BARON: u16 = 41;
/// How far from his middle each piece of the arm is.
const PIECES: [i32; 3] = [26, 40, 54];

impl Monster {
    /// Pieces of his lightning: the direction, clockwise from up, and the middle of each.
    pub fn arm(&self) -> Option<(Dir8, [(i32, i32); 3])> {
        if self.kind != BARON || self.young > 0 {
            return None;
        }
        // Against the clock, as in the original.
        let dir = Dir8::ALL[7 - usize::from(self.clock / ARM_TICKS % 8)];
        let ((x, y), (dx, dy)) = (self.body.centre(), dir.step());
        // Slanted steps are longer.
        let along = |d: i32| if dx != 0 && dy != 0 { d * 7 / 10 } else { d };
        Some((dir, PIECES.map(|d| (x + dx * along(d), y - 6 + dy * along(d)))))
    }

    pub(crate) fn arm_touches(&self, person: &Actor) -> bool {
        let (px, py) = person.centre();
        self.arm().is_some_and(|(_, all)| all.iter().any(|&(x, y)| (x - px).abs() < 13 && (y - py).abs() < 13))
    }

    pub(crate) fn rule(&mut self, shots: &[Object], (dx, dy): (i32, i32), seed: &mut u32) -> Vec<Bullet> {
        let mut fired = Vec::new();
        let toward = heading(dx, dy);
        let along = self.arm().map(|(dir, _)| dir);
        for (wait, shot) in self.waits.iter_mut().zip(shots) {
            *wait = wait.saturating_sub(1);
            let reach = i32::from(shot.shot_range) * 16;
            // One at a time, and only when his arm points at somebody.
            if *wait == 0 && fired.is_empty() && toward.is_some() && toward == along && dx.abs().max(dy.abs()) <= reach {
                *wait = shot.reload + pick(seed, 16) as u16;
                fired.push(shot);
            }
        }
        let shots: Vec<Object> = fired.into_iter().copied().collect();
        let mut bullets: Vec<Bullet> =
            shots.iter().flat_map(|shot| self.shoot_as(shot, toward.unwrap_or(Dir8::S), (dx, dy), seed)).collect();
        let far = dx.abs().max(dy.abs()).max(1);
        for bullet in &mut bullets {
            // Straight at them, and over the edge of his sunken throne.
            let speed = bullet.speed.0.abs().max(bullet.speed.1.abs());
            bullet.speed = (dx * speed / far, dy * speed / far);
            bullet.height = tuning::BARON_REACH;
        }
        bullets
    }
}
