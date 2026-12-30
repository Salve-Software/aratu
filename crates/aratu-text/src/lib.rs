//! Text layout, shaping and rasterization into the atlas of a scene.

mod bitmap;
mod breaks;
mod color;
mod drawn;
mod emit;
mod fonts;
mod glance;
mod glyph_cache;
mod grounds;
mod icons;
mod known_styles;
mod lines;
mod outlined;
mod paragraph;
mod pixel_grid;
mod row_box;
mod spans;
mod style;
mod styled_lines;
mod system;
#[cfg(test)]
mod tests;
mod tones;
mod typesetter;
mod words;

pub use aratu_fonts::{
    Design, FaceId, FontFamily, FontSource, Platform, interface as interface_files,
};

pub use drawn::{DrawnText, PixelArea};
pub use emit::{EmittedGlyph, Ink};
pub use grounds::Ground;
pub use icons::Icon;
pub use paragraph::{Change, Paragraph, Position};
pub use spans::Span;
pub use style::{Align, LineBreaks, TextStyle, Weight};
pub use styled_lines::{LineGround, LineLook, LineMark, StyledLine};
pub use system::{PictureDecoder, TextSystem};
