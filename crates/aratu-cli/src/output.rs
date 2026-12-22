//! The lines that the tool prints, in the style of cargo.

use std::fmt::Display;
use std::io::{IsTerminal, stderr};

const GREEN: u8 = 32;
const YELLOW: u8 = 33;
const RED: u8 = 31;

pub(crate) fn status(verb: &str, detail: impl Display) {
    print(GREEN, verb, detail);
}

pub(crate) fn warn(verb: &str, detail: impl Display) {
    print(YELLOW, verb, detail);
}

pub(crate) fn error(detail: impl Display) {
    print(RED, "error", detail);
}

fn print(color: u8, verb: &str, detail: impl Display) {
    if stderr().is_terminal() {
        eprintln!("\x1b[1;{color}m{verb:>12}\x1b[0m {detail}");
    } else {
        eprintln!("{verb:>12} {detail}");
    }
}
