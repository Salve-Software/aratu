//! Plays Lottie files. The compositor moves what only moves, and the app repaints only what changes its shape.

mod bezier;
mod gradients;
mod json;
mod lottie;
mod measure;
mod model;
mod modifiers;
mod outlines;
mod paint;
mod parts;
mod pictures;
mod play;
mod player;
mod props;
mod read;
mod ready;
mod shapes;
mod source;
mod span;
mod split;
mod sprite;
mod stage;
mod ways;

pub use lottie::{Lottie, lottie};
pub use read::Error;
pub use source::{LottieFile, LottieSource};

#[cfg(test)]
mod tests;
