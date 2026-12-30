//! A picture of an element that is not on the screen, made by an app of its own on another thread.

pub(crate) mod apart;
mod sheet;
mod studio;

use std::any::Any;
use std::fs::{self, File};
use std::future::IntoFuture;
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use aratu_scene::Rgba;
use aratu_shell::Appearance;

use super::{Format, encode};
use crate::{Background, Element, Image, background};
use sheet::Sheet;
use studio::Look;

const QUALITY: u8 = 90;

/// Puts something on the thread that makes a picture. What it returns is dropped after the picture.
#[doc(hidden)]
pub type Carried = Box<dyn FnOnce() -> Box<dyn Any> + Send>;

type Describe = Box<dyn FnOnce() -> Element + Send>;

static CARRIERS: Mutex<Vec<fn() -> Carried>> = Mutex::new(Vec::new());

/// Has pictures take along what the thread of the app keeps, as its theme. `carry` is called there.
#[doc(hidden)]
pub fn carry_to_pictures(carry: fn() -> Carried) {
    let mut carriers = CARRIERS.lock().unwrap_or_else(PoisonError::into_inner);
    carriers.push(carry);
}

fn carried() -> Vec<Carried> {
    let carriers = CARRIERS.lock();
    let carriers = carriers.unwrap_or_else(PoisonError::into_inner).clone();
    carriers.into_iter().map(|carry| carry()).collect()
}

/// A picture that is being described. It is made once it is awaited.
#[must_use = "a picture is made once it is awaited"]
pub struct Picture {
    element: Describe,
    look: Look,
}

/// Makes a picture of an element that is not on the screen, this many points wide and as high as it gets.
/// It is described on another thread, so give it values and no signals, and looks as it would in the app.
pub fn picture(width: f32, element: impl FnOnce() -> Element + Send + 'static) -> Picture {
    Picture {
        element: Box::new(element),
        look: Look::of_app(width),
    }
}

impl Picture {
    /// Sets how sharp the picture is: 3 as a phone, 1 for a small file.
    pub fn pixels_per_point(mut self, pixels: f32) -> Self {
        self.look.pixels_per_point = pixels;
        self
    }

    /// Has light or dark colors, whichever the app has now.
    pub fn appearance(mut self, appearance: Appearance) -> Self {
        self.look.appearance = appearance;
        self
    }

    /// Sets how large the letters are beside what is written. It is what the user chose otherwise.
    pub fn text_scale(mut self, scale: f32) -> Self {
        self.look.text_scale = scale;
        self
    }

    /// Sets the color behind the element, which is that of the app otherwise. It may be
    /// `Rgba::TRANSPARENT`.
    pub fn background(mut self, color: Rgba) -> Self {
        self.look.background = Some(color);
        self
    }

    /// Writes the picture to a file, for another app or the photos of the user, and makes its folder.
    /// Its name ends in `.png`, or in `.jpg` for a picture that has a photo in it.
    pub async fn save_to(self, file: impl Into<PathBuf>) -> io::Result<()> {
        let (Self { element, look }, file) = (self, file.into());
        let format = format_of(&file)?;
        background(move || {
            file.parent().map_or(Ok(()), fs::create_dir_all)?;
            look.show(element, |sheet| write(&file, sheet, format))
        })
        .await
    }
}

fn format_of(file: &Path) -> io::Result<Format> {
    let extension = file.extension().unwrap_or_default().to_ascii_lowercase();
    match extension.to_str() {
        Some("png") => Ok(Format::Png),
        Some("jpg" | "jpeg") => Ok(Format::Jpeg(QUALITY)),
        _ => {
            let problem = format!("{} does not end in .png or .jpg", file.display());
            Err(io::Error::new(io::ErrorKind::InvalidInput, problem))
        }
    }
}

// Another app may still read the file that was there, which stays as it is for that one.
fn write(file: &Path, sheet: Sheet, format: Format) -> io::Result<()> {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let written = if format == Format::Png {
        File::create(&part).and_then(|part| sheet.write_png(BufWriter::new(part)))
    } else {
        let content = encode(&sheet.image(), format).map_err(io::Error::other);
        content.and_then(|content| fs::write(&part, content))
    };
    let written = written.and_then(|()| fs::rename(&part, file));
    if written.is_err() {
        let _it_may_not_be_there = fs::remove_file(&part);
    }
    written
}

impl IntoFuture for Picture {
    type Output = Image;
    type IntoFuture = Background<Image>;

    fn into_future(self) -> Background<Image> {
        let Self { element, look } = self;
        background(move || look.show(element, Sheet::image))
    }
}

#[cfg(test)]
mod tests;
