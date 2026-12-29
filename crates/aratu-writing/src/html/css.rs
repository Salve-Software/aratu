//! The styles that a tag has of its own, as other apps write them.

use crate::mark::{Mark, Style};

const LIGHTEST_BOLD: u16 = 600;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Looks {
    pub(super) letters: Style,
    pub(super) keeps_blanks: bool,
}

fn is_bold(weight: &str) -> bool {
    let number = weight.parse::<u16>();
    matches!(weight, "bold" | "bolder") || number.is_ok_and(|weight| weight >= LIGHTEST_BOLD)
}

impl Looks {
    // A heading is bold and a link has a line under it anywhere, so that says nothing there.
    pub(super) fn read(&mut self, css: &str, is_heading: bool) {
        for declaration in css.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            let value = value.trim().to_ascii_lowercase();
            match name.trim() {
                "font-weight" => {
                    let is_on = is_bold(&value) && !is_heading;
                    self.letters.set(&Mark::Bold, is_on);
                }
                "font-style" => {
                    let is_on = value.starts_with("italic") || value.starts_with("oblique");
                    self.letters.set(&Mark::Italic, is_on);
                }
                "text-decoration" | "text-decoration-line" => {
                    if value.contains("underline") && self.letters.link.is_none() {
                        self.letters.set(&Mark::Underline, true);
                    }
                    if value.contains("line-through") {
                        self.letters.set(&Mark::Strike, true);
                    }
                }
                "white-space" => {
                    self.keeps_blanks = value.starts_with("pre") && value != "pre-line";
                }
                _ => {}
            }
        }
    }
}
