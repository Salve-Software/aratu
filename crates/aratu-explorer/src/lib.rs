//! Uses an app by itself, on phones of several sizes, and says what is wrong with it.

mod choices;
mod conditions;
mod drawings;
mod early;
mod exploration;
mod finding;
mod kept;
mod loading;
mod look;
mod map;
mod old;
mod phone;
mod random;
mod report;
mod rules;
mod run;
mod screen;
mod scrolling;
mod servers;
mod session;
mod shape;
mod sheet;
mod shorten;
mod snippet;
mod step;
mod steps;
mod visits;
mod watchdog;

pub use finding::{Finding, Place, Rule};
pub use look::{check, is_drawn, look};
pub use phone::Phone;
pub use report::{Found, Report};
pub use run::{Explorer, explore};
