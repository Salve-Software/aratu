//! Says what is wrong with a screen, for the tests of an app.

mod finding;
mod look;
mod phone;
mod rules;
mod screen;
mod snippet;

pub use finding::{Finding, Place, Rule};
pub use look::{check, look};
pub use phone::Phone;
