//! Texts with several styles, and the field in which they are written.

mod addresses;
mod area;
mod bar;
mod editor;
mod history;
mod html;
mod icons;
mod line;
mod looks;
mod mark;
mod markdown;
mod shown;
mod text;
mod typing;
mod view;
mod words;

pub use area::rich_area;
pub use bar::format_bar;
pub use editor::Editor;
pub use line::LineKind;
pub use mark::Mark;
pub use text::RichText;
pub use view::{RichView, rich_text};

#[cfg(test)]
mod tests;
