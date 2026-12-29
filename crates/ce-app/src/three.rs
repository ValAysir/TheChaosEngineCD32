//! Pictures drawn by hand after the originals: screens for three characters, and what floats over a
//! level. They are not part of this program: they lie near the game files, and it does without.

use crate::compose::{set, Frame, LOW, WIDTH};
use crate::{near, plate};
use std::path::{Path, PathBuf};

const HIRE: &str = "character-selection-right-160x200 3rd Character.png";
const SUMMARY: &str = "level-summary 3rd Character.png";
const HUD: &str = "PlayerHUD.png";

/// Of as many colours as it likes.
pub struct Picture {
    width: usize,
    pixels: Vec<u32>,
    /// Where it is not see-through: there is nothing in between, as in the originals.
    solid: Vec<bool>,
}

impl Picture {
    /// Only if it has this size.
    fn read(path: &Path, size: (usize, usize)) -> Result<Picture, Box<dyn std::error::Error>> {
        let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let info = reader.info();
        if (info.width as usize, info.height as usize) != size {
            return Err(format!("it is {}x{}, not {}x{}", info.width, info.height, size.0, size.1).into());
        }
        let mut bytes = vec![0; reader.output_buffer_size().ok_or("it is too large")?];
        let frame = reader.next_frame(&mut bytes)?;
        let samples = frame.color_type.samples();
        let grey = samples < 3;
        let bytes = &bytes[..frame.buffer_size()];
        let clear = samples % 2 == 0;
        let solid = bytes.chunks_exact(samples).map(|c| !clear || c[samples - 1] >= 128).collect();
        let pixels = bytes.chunks_exact(samples).map(|c| {
            let [r, g, b] = if grey { [c[0]; 3] } else { [c[0], c[1], c[2]] };
            u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
        });
        Ok(Picture { width: size.0, pixels: pixels.collect(), solid })
    }

    #[cfg(test)]
    pub fn of(width: usize, dots: Vec<Option<u32>>) -> Picture {
        Picture { width, solid: dots.iter().map(Option::is_some).collect(), pixels: dots.into_iter().map(Option::unwrap_or_default).collect() }
    }

    /// Whether there is anything of it at this place.
    pub fn solid(&self, (x, y): (i32, i32)) -> bool {
        (0..self.width as i32).contains(&x) && y >= 0 && self.solid.get(y as usize * self.width + x as usize) == Some(&true)
    }

    /// All of it, whether see-through or not.
    pub fn draw(&self, left: i32, out: &mut Frame) {
        for (n, &colour) in self.pixels.iter().enumerate() {
            set(out, left + (n % self.width) as i32, (n / self.width) as i32, colour);
        }
    }
}

#[derive(Default)]
pub struct Three {
    /// The right half of hiring.
    pub hire: Option<Picture>,
    /// After a level.
    pub summary: Option<Picture>,
    /// Around what a level tells about each character.
    pub hud: Option<Picture>,
}

impl Three {
    /// From anywhere under these folders.
    pub fn find(folders: &[PathBuf]) -> Three {
        let find = |name: &str, size, without: &str| {
            let all = near::files(folders, |n| n.eq_ignore_ascii_case(name));
            if all.is_empty() {
                println!("no \"{name}\" near the game files: {without}");
            }
            let read = |p: &PathBuf| match Picture::read(p, size) {
                Ok(picture) => {
                    println!("picture from {}", p.display());
                    Some(picture)
                }
                Err(e) => {
                    println!("{}: {e}", p.display());
                    None
                }
            };
            all.iter().find_map(read)
        };
        let two = "the screen for two is used for three";
        Three {
            hire: find(HIRE, (WIDTH / 2, LOW), two),
            summary: find(SUMMARY, (WIDTH, LOW), two),
            hud: find(HUD, plate::SIZE, "faces and numbers have no frame"),
        }
    }

    /// Whether the screens for three are there.
    pub fn whole(&self) -> bool {
        self.hire.is_some() && self.summary.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a picture and reads it.
    fn there_and_back(colour: png::ColorType, bytes: &[u8], asked: (usize, usize)) -> Option<Vec<u32>> {
        let path = std::env::temp_dir().join(format!("ce-three-{}-{colour:?}-{}.png", std::process::id(), asked.0));
        let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 2, 1);
        encoder.set_color(colour);
        if colour == png::ColorType::Indexed {
            encoder.set_palette(vec![1, 2, 3, 4, 5, 6]);
        }
        encoder.write_header().unwrap().write_image_data(bytes).unwrap();
        let read = Picture::read(&path, asked).ok().map(|p| p.pixels);
        std::fs::remove_file(path).unwrap();
        read
    }

    #[test]
    fn pictures_of_any_kind_are_read() {
        use png::ColorType::*;
        let known = Some(vec![0x01_0203, 0x04_0506]);
        assert_eq!(there_and_back(Rgb, &[1, 2, 3, 4, 5, 6], (2, 1)), known);
        assert_eq!(there_and_back(Rgba, &[1, 2, 3, 255, 4, 5, 6, 0], (2, 1)), known);
        assert_eq!(there_and_back(Indexed, &[0, 1], (2, 1)), known);
        assert_eq!(there_and_back(Grayscale, &[7, 9], (2, 1)), Some(vec![0x07_0707, 0x09_0909]));
        assert_eq!(there_and_back(Rgb, &[1, 2, 3, 4, 5, 6], (3, 1)), None, "another size");
    }

    #[test]
    fn what_is_mostly_see_through_is_not_there() {
        let path = std::env::temp_dir().join(format!("ce-solid-{}.png", std::process::id()));
        let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&[9, 9, 9, 255, 9, 9, 9, 127, 9, 9, 9, 128, 9, 9, 9, 0]).unwrap();
        let picture = Picture::read(&path, (2, 2)).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!([(0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (0, 2), (-1, 0), (0, -1)].map(|at| picture.solid(at)), [true, false, true, false, false, false, false, false]);
    }

    #[test]
    fn without_them_there_are_none() {
        let three = Three::find(&[PathBuf::from("/nowhere/at all")]);
        assert!(three.hire.is_none() && three.summary.is_none() && three.hud.is_none());
    }
}
