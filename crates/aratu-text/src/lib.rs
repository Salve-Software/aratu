//! Text layout, shaping and rasterization into the atlas of a scene.

mod bitmap;
mod breaks;
mod color;
mod drawn;
mod emit;
mod fonts;
mod glyph_cache;
mod icons;
mod lines;
mod paragraph;
mod pixel_grid;
mod row_box;
mod spans;
mod style;
mod system;
#[cfg(test)]
mod tests;
mod tones;
mod typesetter;
mod words;

pub use aratu_fonts::FontFamily;

pub use drawn::{DrawnText, PixelArea};
pub use emit::{EmittedGlyph, Ink};
pub use icons::Icon;
pub use paragraph::{Change, Paragraph, Position};
pub use spans::Span;
pub use style::{Align, LineBreaks, TextStyle, Weight};
pub use system::{PictureDecoder, TextSystem};
