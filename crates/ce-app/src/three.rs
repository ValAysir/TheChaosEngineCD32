//! Screens for three characters, drawn by hand after the originals. They are not part of this
//! program: they lie beside the game files, and without them the originals have to do.

use crate::compose::{set, Frame, LOW, WIDTH};
use std::path::Path;

/// Where they may be, from the folder that holds the game files.
const FOLDERS: [&str; 3] = ["Screens", "Screens/2-blank", "."];
const HIRE: &str = "character-selection-right-160x200 3rd Character.png";
const SUMMARY: &str = "level-summary 3rd Character.png";

/// Of as many colours as it likes.
pub struct Picture {
    width: usize,
    pixels: Vec<u32>,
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
        let pixels = bytes[..frame.buffer_size()].chunks_exact(samples).map(|c| {
            let [r, g, b] = if grey { [c[0]; 3] } else { [c[0], c[1], c[2]] };
            u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
        });
        Ok(Picture { width: size.0, pixels: pixels.collect() })
    }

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
}

impl Three {
    /// `data` is the folder of the game files.
    pub fn find(data: &Path) -> Three {
        let beside = data.canonicalize().ok().and_then(|d| d.parent().map(Path::to_owned)).unwrap_or_default();
        let find = |name: &str, size| {
            let path = FOLDERS.iter().map(|f| beside.join(f).join(name)).find(|p| p.is_file());
            if path.is_none() {
                println!("no \"{name}\" beside the data folder: the screen for two is used for three");
            }
            path.and_then(|p| Picture::read(&p, size).map_err(|e| println!("{}: {e}", p.display())).ok())
        };
        Three { hire: find(HIRE, (WIDTH / 2, LOW)), summary: find(SUMMARY, (WIDTH, LOW)) }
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
    fn without_them_there_are_none() {
        let three = Three::find(Path::new("/nowhere/at all"));
        assert!(three.hire.is_none() && three.summary.is_none());
    }
}
