//! What the system keeps with a transfer that it carries, for the app that it tells of it.

use crate::record::{Id, Start};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Label {
    pub(crate) start: Start,
    pub(crate) breaks: u32,
    pub(crate) was_there: u64,
}

impl Label {
    pub(crate) fn new(start: Start) -> Self {
        Self {
            start,
            breaks: 0,
            was_there: 0,
        }
    }

    pub(crate) fn text(self) -> String {
        let Start { id, time } = self.start;
        format!("{} {time} {} {}", id.0, self.breaks, self.was_there)
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        let mut numbers = text.split(' ').map(str::parse::<u64>);
        let mut next = || numbers.next()?.ok();
        let (id, time) = (Id(next()?), u32::try_from(next()?).ok()?);
        Some(Self {
            start: Start { id, time },
            breaks: u32::try_from(next()?).ok()?,
            was_there: next()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_read_as_it_was_written() {
        let (id, time) = (Id(u64::MAX), 3);
        let label = Label {
            breaks: 2,
            was_there: 7,
            ..Label::new(Start { id, time })
        };
        assert_eq!(Label::read(&label.text()), Some(label));
        assert_eq!(Label::read("7 1 0"), None);
        assert_eq!(Label::read(""), None);
    }
}
