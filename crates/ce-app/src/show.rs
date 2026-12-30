//! The story before the game and the ending after it.

use crate::compose::{set, Frame, HEIGHT, WIDTH};
use crate::sound::Now;
use crate::text::{wrap, Small};
use ce_data::gfx::Image;
use ce_data::story::{Ending, Picture, Scene};

const FADE: u32 = 15;
/// For each scene: how long it stays, hundredths of a tick for each frame, and whether it begins
/// again. From the program's own list, which goes by the voice that tells the story.
const PACE: [(u32, u32, bool); 6] = [(399, 100, false), (417, 710, true), (177, 585, false), (427, 623, true), (798, 553, false), (360, 100, false)];
/// The second one stands in a corner of its picture.
const SHIFTS: [(i32, i32); 6] = [(0, 0), (81, 34), (0, 0), (0, 0), (0, 0), (0, 0)];
/// Lines of a picture, and where the texts below begin.
const LINES: i32 = 200;
const TEXT_TOP: i32 = 206;
const TEXT: u32 = 0xF0_D8_A0;

pub struct Story {
    scenes: Vec<Scene>,
    at: usize,
    ticks: u32,
    /// How long the last scene stays.
    last: u32,
    /// The frame that shows, once it has been drawn.
    image: Option<Image>,
}

impl Story {
    /// `narration` is how long it is told, if it is: the last picture stays until then.
    pub fn new(scenes: Vec<Scene>, narration: Option<u32>) -> Story {
        let before: u32 = PACE[..PACE.len() - 1].iter().map(|p| p.0).sum();
        let own = PACE[PACE.len() - 1].0;
        let last = narration.map_or(own, |n| n.saturating_sub(before).clamp(own, own * 6));
        Story { scenes, at: 0, ticks: 0, last, image: None }
    }

    fn stay(&self) -> u32 {
        if self.at + 1 >= PACE.len() { self.last } else { PACE[self.at].0 }
    }

    /// Whether it goes on.
    pub fn tick(&mut self) -> bool {
        let stay = self.stay();
        let Some(scene) = self.scenes.get_mut(self.at) else {
            return false;
        };
        let (_, each, again) = PACE[self.at.min(PACE.len() - 1)];
        self.ticks += 1;
        if let Picture::Moving(film) = &mut scene.picture {
            if self.ticks * 100 / each != (self.ticks - 1) * 100 / each || self.image.is_none() {
                match film.advance() {
                    Ok(true) => self.image = Some(film.image()),
                    Ok(false) if again => film.rewind(),
                    // A damaged one stands still from here.
                    Ok(false) | Err(_) => {}
                }
            }
        }
        if self.ticks >= stay {
            (self.at, self.ticks, self.image) = (self.at + 1, 0, None);
        }
        self.at < self.scenes.len()
    }

    pub fn draw(&self, small: &Small, out: &mut Frame) {
        out.clear((WIDTH, HEIGHT));
        let Some(scene) = self.scenes.get(self.at) else {
            return;
        };
        let stay = self.stay();
        let light = self.ticks.min(stay.saturating_sub(self.ticks)).min(FADE);
        let image = match &scene.picture {
            Picture::Still(image) => Some(image),
            Picture::Moving(_) => self.image.as_ref(),
        };
        if let Some(image) = image {
            // A high one moves slowly by.
            let spare = (image.pixels.len() / image.width) as i32 - LINES;
            let from = (spare.max(0) * self.ticks as i32 / stay as i32) as usize;
            let (right, down) = SHIFTS[self.at.min(SHIFTS.len() - 1)];
            let left = (WIDTH as i32 - image.width.min(WIDTH) as i32) / 2 + right;
            for (y, row) in image.pixels.chunks_exact(image.width).skip(from).take(LINES as usize).enumerate() {
                for (x, &value) in row.iter().enumerate() {
                    set(out, left + x as i32, y as i32 + down, scene.colours[usize::from(value)]);
                }
            }
        }
        for (n, line) in scene.text.iter().enumerate() {
            small.centred(line, TEXT_TOP + 11 * n as i32, TEXT, out);
        }
        dim(light, FADE, out);
    }
}

fn dim(light: u32, full: u32, out: &mut Frame) {
    if light < full {
        for pixel in out.pixels.iter_mut() {
            let part = |shift: u32| (*pixel >> shift & 0xFF) * light / full << shift;
            *pixel = part(16) | part(8) | part(0);
        }
    }
}

/// Ticks before the face begins to speak, for each of its steps, before it goes, and for each
/// picture in which it does. The voice is one piece, and these keep time with it.
const BREATH: u32 = 21;
const STEP: u32 = 2;
const REST: u32 = 41;
const GOING: u32 = 7;
/// The steps with which the voice begins each sentence.
const SENTENCES: [usize; 4] = [0, 41, 112, 176];
/// Ticks for a line of the credits to move up by one.
const ROLL: u32 = 2;
/// Lines of the credits that say what somebody did.
const HEADINGS: [&str; 7] = ["DESIGN", "GRAPHICS", "CODE", "MUSIC", "MANAGEMENT", "TESTERS", "THANKS"];
const FACE: (i32, i32) = (119, 48);

pub struct Finale {
    ending: Ending,
    ticks: u32,
}

impl Finale {
    pub fn new(ending: Ending) -> Finale {
        Finale { ending, ticks: 0 }
    }

    /// What he is doing: speaking, going, or gone.
    pub fn part(&self) -> Now {
        if self.ticks < self.speaking() {
            Now::Speech
        } else if self.ticks < self.speaking() + self.going() {
            Now::Going
        } else {
            Now::Credits
        }
    }

    fn speaking(&self) -> u32 {
        BREATH + self.ending.speech.len() as u32 * STEP
    }

    fn going(&self) -> u32 {
        REST + self.ending.faces.len() as u32 * GOING
    }

    /// How many steps of the speech it has made.
    fn steps(&self) -> usize {
        (self.ticks.saturating_sub(BREATH) / STEP) as usize
    }

    fn sentence(&self) -> usize {
        SENTENCES.iter().filter(|&&s| s <= self.steps()).count() - 1
    }

    /// Whether it goes on.
    pub fn tick(&mut self) -> bool {
        self.ticks += 1;
        let credits = (HEIGHT as u32 + self.ending.credits.len() as u32 * 16 + 60) * ROLL;
        self.ticks < self.speaking() + self.going() + credits
    }

    pub fn draw(&self, small: &Small, out: &mut Frame) {
        out.clear((WIDTH, HEIGHT));
        let e = &self.ending;
        let mut put = |image: Option<&Image>, left: i32, top: i32| {
            let Some(image) = image else {
                return;
            };
            for (i, &value) in image.pixels.iter().enumerate().filter(|&(_, &v)| v != 0) {
                let (x, y) = ((i % image.width) as i32, (i / image.width) as i32);
                set(out, left + x, top + y, e.back.colours[usize::from(value)]);
            }
        };
        if self.ticks < self.speaking() + self.going() {
            let going = self.ticks.saturating_sub(self.speaking() + REST) / GOING;
            if going == 0 {
                put(Some(&e.back.image), 0, 0);
            }
            put(e.faces.get(going as usize), FACE.0, FACE.1);
            let done = &e.speech[..self.steps().min(e.speech.len())];
            if let Some([mouth, upper, lower]) = done.last().copied().filter(|_| going == 0) {
                // They are counted from one; none is the face as it is.
                let piece = |images: &'_ [Image], n: u8| usize::from(n).checked_sub(1).filter(|&n| n < images.len());
                put(piece(&e.mouths, mouth).map(|n| &e.mouths[n]), FACE.0 + 18, FACE.1 + 54);
                put(piece(&e.eyes[0], lower).map(|n| &e.eyes[0][n]), FACE.0 + 18, FACE.1 + 43);
                put(piece(&e.eyes[1], upper).map(|n| &e.eyes[1][n]), FACE.0 + 19, FACE.1 + 33);
            }
            let text = e.text.get(self.sentence());
            for (n, line) in text.iter().flat_map(|t| wrap(t, 38)).enumerate() {
                small.centred(&line, TEXT_TOP + 11 * n as i32, TEXT, out);
            }
            return;
        }
        let up = ((self.ticks - self.speaking() - self.going()) / ROLL) as i32;
        for (n, line) in e.credits.iter().enumerate() {
            let top = HEIGHT as i32 + 16 * n as i32 - up;
            if (-8..HEIGHT as i32).contains(&top) {
                let what = HEADINGS.iter().any(|h| line.contains(h));
                small.centred(line, top, if what { 0x90_D0_F0 } else { TEXT }, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_keeps_time_with_the_voice() {
        let blank = |width: usize, height: usize| Image { width, pixels: vec![0; width * height] };
        let mut finale = Finale::new(Ending {
            back: ce_data::story::Painting { image: blank(320, 200), colours: vec![0; 256] },
            faces: vec![blank(80, 96); 7],
            mouths: Vec::new(),
            eyes: [Vec::new(), Vec::new()],
            speech: vec![[1, 1, 1]; 226],
            text: ["A", "B", "C", "D"].map(String::from).to_vec(),
            credits: vec!["CODE".into()],
        });
        // When each sentence is heard in the voice, and when it is over, in ticks.
        let (mut seen, mut over) = (Vec::new(), 0);
        while finale.part() == Now::Speech {
            if seen.last().is_none_or(|&(n, _)| n != finale.sentence()) {
                seen.push((finale.sentence(), over));
            }
            finale.tick();
            over += 1;
        }
        assert_eq!(seen, [(0, 0), (1, 103), (2, 245), (3, 373)]);
        assert_eq!(over, 473);
    }

    fn scene(width: usize) -> Scene {
        let picture = Picture::Still(Image { width, pixels: vec![1; width * 232] });
        Scene { picture, colours: vec![0xFF_FFFF; 256], text: vec!["HELLO".into()] }
    }

    #[test]
    fn a_story_ends_and_draws_all_the_way() {
        let mut out = Frame::new(WIDTH, HEIGHT);
        let scenes = |count: usize| (0..count).map(|n| scene(if n % 2 == 0 { 224 } else { 400 })).collect::<Vec<_>>();
        let length = |mut story: Story| {
            let mut ticks = 1;
            while story.tick() {
                ticks += 1;
            }
            ticks
        };
        assert_eq!(length(Story::new(scenes(6), None)), 2578);
        assert_eq!(length(Story::new(scenes(6), Some(3386))), 3386);
        assert_eq!(length(Story::new(scenes(6), Some(5))), 2578);
        let mut story = Story::new(scenes(8), None);
        let mut ticks = 0;
        while story.tick() {
            ticks += 1;
            if ticks % 37 == 0 {
                story.draw(&Small(Vec::new()), &mut out);
            }
        }
        story.draw(&Small(Vec::new()), &mut out);
        assert!((2000..4000).contains(&ticks), "{ticks}");
        assert!(!Story::new(Vec::new(), None).tick());
    }
}
