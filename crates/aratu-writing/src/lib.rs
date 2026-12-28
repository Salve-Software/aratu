//! Texts with several styles, and the field in which they are written.

mod addresses;
mod area;
mod editor;
mod history;
mod html;
mod line;
mod looks;
mod mark;
mod markdown;
mod shown;
mod text;
mod typing;
mod view;

pub use area::rich_area;
pub use editor::Editor;
pub use line::LineKind;
pub use mark::Mark;
pub use text::RichText;
pub use view::{RichView, rich_text};

#[cfg(test)]
mod tests;
