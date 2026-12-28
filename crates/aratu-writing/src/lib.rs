//! Texts with several styles.

mod addresses;
mod html;
mod line;
mod mark;
mod markdown;
mod text;

pub use line::LineKind;
pub use mark::Mark;
pub use text::RichText;

#[cfg(test)]
mod tests;
