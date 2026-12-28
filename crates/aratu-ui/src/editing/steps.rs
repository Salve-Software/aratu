//! What was written in a field, step by step, for who takes it back.

use unicode_segmentation::UnicodeSegmentation;

const MOST: usize = 200;
const MOST_BYTES: usize = 1 << 20;

// A part of the text as it was and as it is, and where the anchor and the caret were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Step {
    pub(super) at: usize,
    pub(super) was: String,
    pub(super) is: String,
    pub(super) places: [usize; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Steps {
    done: Vec<Step>,
    undone: Vec<Step>,
    is_closed: bool,
}

fn begins_a_word(before: &str, typed: &str) -> bool {
    before.ends_with(char::is_whitespace) && !typed.starts_with(char::is_whitespace)
}

impl Step {
    fn is_a_letter_after(&self, last: &Self) -> bool {
        let is_one = self.is.graphemes(true).nth(1).is_none();
        let is_only_typed = self.was.is_empty() && !last.is.is_empty() && is_one;
        is_only_typed && self.at == last.at + last.is.len() && !begins_a_word(&last.is, &self.is)
    }

    fn go_on_with(&mut self, next: &Self) -> bool {
        let is_erased = self.is.is_empty() && next.is.is_empty();
        if next.is_a_letter_after(self) {
            self.is.push_str(&next.is);
        } else if is_erased && next.at + next.was.len() == self.at {
            self.was.insert_str(0, &next.was);
            self.at = next.at;
        } else if is_erased && next.at == self.at {
            self.was.push_str(&next.was);
        } else {
            return false;
        }
        true
    }
}

impl Steps {
    pub(super) fn note(&mut self, step: Step) {
        self.undone.clear();
        let is_closed = std::mem::take(&mut self.is_closed);
        let last = self.done.last_mut().filter(|_| !is_closed);
        if last.is_some_and(|last| last.go_on_with(&step)) {
            return;
        }
        self.done.push(step);
        let bytes = |step: &Step| step.was.len() + step.is.len();
        while self.done.len() > MOST
            || self.done.len() > 1 && self.done.iter().map(bytes).sum::<usize>() > MOST_BYTES
        {
            self.done.remove(0);
        }
    }

    pub(super) fn go_back(&mut self) -> Option<&Step> {
        self.is_closed = true;
        self.undone.push(self.done.pop()?);
        self.undone.last()
    }

    pub(super) fn go_on(&mut self) -> Option<&Step> {
        self.is_closed = true;
        self.done.push(self.undone.pop()?);
        self.done.last()
    }
}
