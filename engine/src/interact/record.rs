//! Saves numbered frames, and the run as one GIF.

use std::path::{Path, PathBuf};

use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, RgbaImage, imageops};
use serde_json::{Value, json};

use super::script::Animation;

const MOVIE: &str = "animation.gif";

pub struct Recorder {
    dir: PathBuf,
    frames: Vec<Value>,
    movie: Option<Movie>,
}

struct Movie {
    step_ms: u64,
    width: u32,
    /// Each distinct picture and how long it shows.
    pictures: Vec<(RgbaImage, u64)>,
}

impl Recorder {
    pub fn new(dir: &Path, animation: Option<&Animation>) -> Self {
        let movie = animation.map(|animation| Movie {
            // GIF times count hundredths of a second.
            step_ms: (1000 / u64::from(animation.fps.clamp(1, 50))).next_multiple_of(10),
            width: animation.width,
            pictures: Vec::new(),
        });
        Self { dir: dir.to_owned(), frames: Vec::new(), movie }
    }

    /// Milliseconds between animation pictures, `None` without an animation.
    pub fn step_ms(&self) -> Option<u64> {
        self.movie.as_ref().map(|movie| movie.step_ms)
    }

    pub fn save(&mut self, picture: &RgbaImage, label: &str, at_ms: u64) -> Result<(), String> {
        let safe = |c: char| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' };
        let name = label.chars().take(40).map(safe).collect::<String>();
        let path = self.dir.join(format!("{:03}-{name}.png", self.frames.len()));
        picture.save(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.frames.push(json!({"at_ms": at_ms, "label": label, "png": path}));
        Ok(())
    }

    pub fn film(&mut self, picture: &RgbaImage) {
        let Some(movie) = &mut self.movie else { return };
        let width = movie.width.clamp(1, picture.width());
        let height = (picture.height() * width / picture.width()).max(1);
        let small = imageops::resize(picture, width, height, imageops::FilterType::Triangle);
        match movie.pictures.last_mut() {
            Some((last, shown)) if *last == small => *shown += movie.step_ms,
            _ => movie.pictures.push((small, movie.step_ms)),
        }
    }

    /// Writes the animation. Returns the saved frames and the animation's path.
    pub fn finish(self) -> Result<(Vec<Value>, Option<PathBuf>), String> {
        let Some(movie) = self.movie else { return Ok((self.frames, None)) };
        let path = self.dir.join(MOVIE);
        write(&movie, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((self.frames, Some(path)))
    }
}

fn write(movie: &Movie, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::fs::File::create(path)?;
    let mut encoder = GifEncoder::new_with_speed(std::io::BufWriter::new(file), 10);
    encoder.set_repeat(Repeat::Infinite)?;
    for (picture, shown) in &movie.pictures {
        let delay = Delay::from_numer_denom_ms(u32::try_from(*shown)?, 1);
        encoder.encode_frame(Frame::from_parts(picture.clone(), 0, 0, delay))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_pictures_become_one_longer_one() {
        let mut recorder = Recorder::new(Path::new("."), Some(&Animation { fps: 25, width: 2 }));
        let shade = |value| RgbaImage::from_pixel(4, 2, image::Rgba([value, 0, 0, 255]));
        for value in [10, 10, 10, 90] {
            recorder.film(&shade(value));
        }
        let pictures = recorder.movie.unwrap().pictures;
        assert_eq!(pictures.iter().map(|(_, shown)| *shown).collect::<Vec<_>>(), [120, 40]);
        assert_eq!(pictures[0].0.dimensions(), (2, 1));
    }
}
