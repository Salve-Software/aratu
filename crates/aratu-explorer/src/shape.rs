//! What makes a screen another one than those that were seen: the lines of code that it is made by, and
//! the kind of data in them, but not the data.

use std::collections::BTreeSet;

use aratu_ui::Role;

use crate::screen::Screen;

const LONG_TEXT: usize = 60;
const HUGE_NUMBER: usize = 9;

pub(crate) type Line = (&'static str, u32, u32);

pub(crate) type Shape = BTreeSet<(Line, Part)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Part {
    Text,
    LongText,
    HugeNumber,
    OddText,
    Image,
    Control,
    DisabledControl,
    CheckedControl,
    EmptyField,
    FocusedField,
    Several,
    Scrolls,
    Keyboard,
}

pub(crate) const NOWHERE: Line = ("", 0, 0);

pub(crate) fn line_of(screen: &Screen, at: usize) -> Line {
    let source = screen.source(at);
    source.map_or(NOWHERE, |line| (line.file(), line.line(), line.column()))
}

fn part_of(text: &str) -> Part {
    let mut digits = text.split(|letter: char| !letter.is_ascii_digit());
    let is_odd = |letter: char| !letter.is_ascii() && !letter.is_alphanumeric();
    if text.len() >= LONG_TEXT {
        Part::LongText
    } else if digits.any(|digits| digits.len() >= HUGE_NUMBER) {
        Part::HugeNumber
    } else if text.trim_start().chars().next().is_some_and(is_odd) {
        Part::OddText
    } else {
        Part::Text
    }
}

pub(crate) fn shape_of(screen: &Screen) -> Shape {
    let mut shape = Shape::new();
    for (at, element, _) in screen.seen() {
        let line = line_of(screen, at);
        if !element.looks.lines.is_empty() {
            shape.insert((line, part_of(&element.text)));
        } else if matches!(element.kind, "image" | "canvas") {
            shape.insert((line, Part::Image));
        }
        let ways = element.scroll.as_ref().map(|scroll| &scroll.ways);
        if ways.is_some_and(|ways| ways.iter().any(|way| way.extent > 0.0)) {
            shape.insert((line, Part::Scrolls));
        }
    }
    for (at, access, _) in screen.controls() {
        let line = line_of(screen, at);
        let is_focused = access.field.is_some_and(|field| field.selection.is_some());
        let part = if access.state.disabled {
            Part::DisabledControl
        } else if is_focused {
            Part::FocusedField
        } else if access.role == Role::TextField && access.value.is_empty() {
            Part::EmptyField
        } else if access.state.checked == Some(true) {
            Part::CheckedControl
        } else {
            Part::Control
        };
        if !shape.insert((line, part)) {
            shape.insert((line, Part::Several));
        }
    }
    shape.extend(screen.keyboard.map(|_| (NOWHERE, Part::Keyboard)));
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_data_is_told_and_not_the_data() {
        assert_eq!(part_of("Milk"), part_of("Bread"));
        assert_eq!(part_of("Page 3 of 99"), Part::Text);
        assert_eq!(part_of("Page 3 of 2147483647"), Part::HugeNumber);
        assert_eq!(part_of("🦀 and others"), Part::OddText);
        assert_eq!(part_of("Élise"), Part::Text);
        assert_eq!(part_of(&"word ".repeat(20)), Part::LongText);
    }
}
