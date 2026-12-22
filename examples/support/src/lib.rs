//! The command line, scripted input and benchmark reports of the examples.

mod arguments;
pub mod script;

use std::io::Write;
use std::path::Path;

use aratu_ui::{Backend, Config, Element, Error, Report, Tick};

pub use arguments::{Arguments, fail};

/// The options that every example accepts.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub auto: bool,
    pub frames: Option<u64>,
    json: bool,
    backend: Backend,
}

impl Options {
    /// Adds the options to the config of an app.
    pub fn apply(&self, config: Config) -> Config {
        let is_measured = self.auto || self.frames.is_some();
        Config {
            max_frames: self.frames.or(config.max_frames),
            backend: self.backend,
            on_first_frame: is_measured.then_some(print_first_frame as fn()),
            ..config
        }
    }

    /// Runs an app and prints its report.
    pub fn run(
        &self,
        config: Config,
        root: impl FnOnce() -> Element + 'static,
    ) -> Result<(), Error> {
        self.run_with(config, root, |_| false)
    }

    /// Like `run`, with a function to call before each frame.
    pub fn run_with(
        &self,
        config: Config,
        root: impl FnOnce() -> Element + 'static,
        on_frame: impl FnMut(Tick) -> bool + 'static,
    ) -> Result<(), Error> {
        let report = aratu_ui::run_with(self.apply(config), root, on_frame)?;
        self.print(&report);
        Ok(())
    }

    /// Prints a report, if the run was limited to some frames.
    pub fn print(&self, report: &Report) {
        if self.frames.is_none() {
            return;
        }
        if self.json {
            println!("{}", report.to_json());
        } else {
            println!("{report}");
        }
    }
}

fn print_first_frame() {
    println!("first-frame");
    let _ = std::io::stdout().flush();
}

/// Writes RGBA pixels to a PNG file.
pub fn save_png(
    path: &Path,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<(), png::EncodingError> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(pixels)
}
