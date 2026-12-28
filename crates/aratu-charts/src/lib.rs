//! Charts of lines, areas and bars. They are right as they are written: with round steps,
//! days and numbers as the user writes them, and colors that everybody can tell from each other.

mod bars;
mod bubble;
mod calendar;
mod chart;
mod colors;
mod data;
mod draw;
mod hand;
mod layout;
mod look;
mod marks;
mod names;
mod order;
mod places;
mod plan;
mod reading;
mod said;
mod scales;
mod shown;
mod side;
mod sight;
mod steps;
mod thin;
mod under;
mod value;
mod view;
mod way;
mod words;

pub use chart::{Chart, chart};
pub use value::{Along, Measured};

#[cfg(test)]
mod tests;
