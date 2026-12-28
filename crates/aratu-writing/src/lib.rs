//! Texts with several styles.

mod addresses;
mod html;
mod line;
mod looks;
mod mark;
mod markdown;
mod shown;
mod text;
mod view;

pub use line::LineKind;
pub use mark::Mark;
pub use text::RichText;
pub use view::{RichView, rich_text};

#[cfg(test)]
mod tests;
