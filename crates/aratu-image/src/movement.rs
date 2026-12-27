//! Images that move: files with several frames, each of which is decoded as it is about to show.
//!
//! A frame is a part of the image. It is cut out of its file as a still file of the same format, for
//! the decoder that reads those, and is put together with the frames before it here.

mod apng;
mod canvas;
mod gif;
#[cfg(test)]
mod tests;
mod webp;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use aratu_scene::Image;

use crate::{Form, LARGEST, Made, Middle, System, read};
use canvas::{Canvas, Place};

// As in browsers: who writes 0 or 10 ms did not think of how long it is.
const SHORTEST: Duration = Duration::from_millis(20);
const INSTEAD: Duration = Duration::from_millis(100);

pub(crate) type File = Arc<dyn AsRef<[u8]> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plays {
    Forever,
    Times(u32),
}

struct Format {
    begins_with: &'static [u8],
    plays_if_it_moves: fn(&[u8]) -> Option<Plays>,
    size: fn(&[u8]) -> Option<[u32; 2]>,
    first: fn(&[u8]) -> Option<usize>,
    take_next: fn(&[u8], &mut usize) -> Option<Part>,
}

struct Part {
    place: Place,
    lasts: Duration,
    still: Vec<u8>,
}

/// An image that moves. Its next frame is decoded as it is asked for, and none comes after the last
/// one of the last time that it plays.
pub struct Movement {
    file: File,
    format: Format,
    at: usize,
    plays: Plays,
    canvas: Canvas,
    shown: [u32; 2],
    middle: Option<Middle>,
    system: Option<System>,
}

/// A frame of an image that moves, and how long it shows.
#[derive(Debug)]
pub struct Shot {
    pub made: Made,
    pub lasts: Duration,
}

impl Plays {
    fn new(times: u32) -> Self {
        match times {
            0 => Self::Forever,
            times => Self::Times(times),
        }
    }

    fn begin_another(&mut self) -> bool {
        match self {
            Self::Forever => true,
            Self::Times(left) => {
                *left = left.saturating_sub(1);
                *left > 0
            }
        }
    }
}

impl fmt::Debug for Movement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut told = formatter.debug_struct("Movement");
        let told = told.field("at", &self.at).field("plays", &self.plays);
        told.finish_non_exhaustive()
    }
}

fn part_of<const LENGTH: usize>(file: &[u8], at: usize) -> Option<[u8; LENGTH]> {
    file.get(at..)?.first_chunk().copied()
}

impl Part {
    // Its file may tell another size than the frame has, and either may be of any length.
    fn decode(&self, system: Option<System>) -> Option<Image> {
        let [width, height] = self.place.size;
        if width.max(height) > LARGEST {
            return None;
        }
        let size = |across: u32, down: u32| (across.min(width), down.min(height));
        read(&self.still, &size, system)
            .ok()
            .map(|(image, _)| image)
    }
}

impl Movement {
    pub(crate) fn open(file: &File, form: &Form, system: Option<System>) -> Option<Self> {
        let bytes = (**file).as_ref();
        let mut formats = [gif::FORMAT, webp::FORMAT, apng::FORMAT].into_iter();
        let format = formats.find(|format| bytes.starts_with(format.begins_with))?;
        let plays = (format.plays_if_it_moves)(bytes)?;
        let own = (format.size)(bytes)?;
        let canvas = Canvas::new(own)?;
        let (shown, middle) = match form {
            Form::Colors(size) => (size.of(own[0], own[1]), None),
            Form::Middle(middle) => (middle.size_to_decode(own[0], own[1]), Some(*middle)),
            Form::Coverage(_) => return None,
        };
        Some(Self {
            file: Arc::clone(file),
            at: (format.first)(bytes)?,
            format,
            plays,
            canvas,
            shown: shown.into(),
            middle,
            system,
        })
    }

    /// Returns the bytes that it keeps to go on: its file and what its frames are drawn on.
    pub fn bytes(&self) -> usize {
        let [width, height] = self.canvas.size().map(|side| side as usize);
        (*self.file).as_ref().len() + 4 * width * height
    }

    fn next_part(&mut self) -> Option<Part> {
        let file = (*self.file).as_ref();
        (self.format.take_next)(file, &mut self.at).or_else(|| {
            self.plays.begin_another().then_some(())?;
            self.at = (self.format.first)(file)?;
            self.canvas.clear();
            (self.format.take_next)(file, &mut self.at)
        })
    }
}

impl Iterator for Movement {
    type Item = Shot;

    fn next(&mut self) -> Option<Shot> {
        let part = self.next_part()?;
        let still = part.decode(self.system)?;
        self.canvas.draw(part.place, &still);
        let image = self.canvas.image(self.shown)?;
        let made = match &self.middle {
            None => Made::Colors(image),
            Some(middle) => {
                let (image, points) = middle.cut_of(image, self.canvas.size());
                Made::Middle(image, points)
            }
        };
        let is_told = part.lasts >= SHORTEST;
        let lasts = if is_told { part.lasts } else { INSTEAD };
        Some(Shot { made, lasts })
    }
}
