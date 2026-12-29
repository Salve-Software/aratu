//! Charts of lines, areas, bars and parts of a whole. They are right as they are written: with round steps,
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
mod named;
mod names;
mod order;
mod parts;
mod places;
mod plan;
mod reading;
mod said;
mod scales;
mod shown;
mod side;
mod sight;
mod sparkline;
mod steps;
mod thin;
mod under;
mod value;
mod view;
mod way;
mod words;

pub use chart::{Chart, chart};
pub use parts::{Parts, bar_list, donut_chart, share_bar};
pub use sparkline::{Sparkline, sparkline};
pub use value::{Along, Measured};

#[cfg(test)]
mod tests;
