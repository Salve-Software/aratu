//! Text: shapes the lines and rasterizes each glyph once into the scene's atlas.

mod bitmap;
mod breaks;
mod color;
mod emitting;
mod fonts;
mod icons;
mod lines;
mod paragraph;
mod rasters;
mod spans;
mod style;
mod system;
#[cfg(test)]
mod tests;
mod words;

pub use aratu_fonts::FontFamily;

pub use emitting::{Emitted, Ink};
pub use icons::Icon;
pub use paragraph::{Change, Paragraph, Position};
pub use spans::Span;
pub use style::{Align, TextStyle, Weight};
pub use system::{PictureDecoder, TextSystem};
