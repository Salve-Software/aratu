use std::ops::Range;

use crate::{Access, Role};

#[derive(Debug, PartialEq)]
pub(crate) enum Told<'a> {
    Element(&'a Access),
    TabBar(&'a [Access]),
}

pub(crate) fn sides_around(read: &[Access]) -> [f32; 4] {
    let sides = read.iter().map(|access| {
        let [x, y, width, height] = access.frame;
        [x, y, x + width, y + height]
    });
    let around = |[a, b, c, d]: [f32; 4], [left, top, right, bottom]: [f32; 4]| {
        [a.min(left), b.min(top), c.max(right), d.max(bottom)]
    };
    sides.reduce(around).unwrap_or_default()
}

fn bars_in(read: &[Access]) -> Vec<Range<usize>> {
    let mut bars: Vec<Range<usize>> = Vec::new();
    for (at, access) in read.iter().enumerate() {
        if access.role != Role::Tab {
            continue;
        }
        match bars.last_mut() {
            Some(bar) if bar.end == at && read[bar.start].scroller == access.scroller => {
                bar.end += 1;
            }
            _ => bars.push(at..at + 1),
        }
    }
    bars
}

// Tabs that follow each other are in a bar, which a screen reader counts them by.
pub(crate) fn with_tab_bars(read: &[Access]) -> Vec<(Told<'_>, Option<usize>)> {
    let bars = bars_in(read);
    let mut told = Vec::with_capacity(read.len() + bars.len());
    let place = |at: usize| at + bars.iter().take_while(|bar| bar.start <= at).count();
    for (at, access) in read.iter().enumerate() {
        let around = access.scroller.map(place);
        let bar = bars.iter().find(|bar| bar.contains(&at));
        if let Some(bar) = bar.filter(|bar| bar.start == at) {
            told.push((Told::TabBar(&read[bar.clone()]), around));
        }
        let bar = bar.map(|bar| place(bar.start) - 1);
        told.push((Told::Element(access), bar.or(around)));
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AccessState;

    fn element(id: u64, role: Role, scroller: Option<usize>) -> Access {
        Access {
            id,
            row: 0,
            frame: [0.0; 4],
            role,
            role_name: "",
            label: String::new(),
            value: String::new(),
            hint: String::new(),
            field: None,
            scroll: None,
            scroller,
            state: AccessState::default(),
            actions: Vec::new(),
            index: None,
            column: None,
        }
    }

    fn shown(read: &[Access]) -> Vec<(String, Option<usize>)> {
        let told = with_tab_bars(read).into_iter();
        let name = |told: Told| match told {
            Told::Element(access) => access.id.to_string(),
            Told::TabBar(tabs) => format!("bar of {}", tabs.len()),
        };
        told.map(|(told, around)| (name(told), around)).collect()
    }

    #[test]
    fn tabs_that_follow_each_other_are_in_a_bar() {
        let read = [
            element(1, Role::Text, None),
            element(2, Role::Tab, None),
            element(3, Role::Tab, None),
            element(4, Role::Scroll, None),
            element(5, Role::Tab, Some(3)),
            element(6, Role::Button, Some(3)),
        ];
        let expected = [
            ("1", None),
            ("bar of 2", None),
            ("2", Some(1)),
            ("3", Some(1)),
            ("4", None),
            ("bar of 1", Some(4)),
            ("5", Some(5)),
            ("6", Some(4)),
        ];
        assert_eq!(shown(&read), expected.map(|(name, at)| (name.into(), at)));
    }

    #[test]
    fn two_bars_right_after_each_other_are_two_if_they_are_in_different_scrolls() {
        let read = [
            element(1, Role::Scroll, None),
            element(2, Role::Tab, Some(0)),
            element(3, Role::Tab, None),
        ];
        let bars = shown(&read);
        let bars = bars.iter().filter(|(name, _)| name.starts_with("bar"));
        assert_eq!(bars.count(), 2);
    }

    #[test]
    fn a_screen_without_tabs_is_told_as_it_was_read() {
        let read = [
            element(1, Role::Scroll, None),
            element(2, Role::Text, Some(0)),
        ];
        assert_eq!(shown(&read), [("1".into(), None), ("2".into(), Some(0))]);
    }
}
