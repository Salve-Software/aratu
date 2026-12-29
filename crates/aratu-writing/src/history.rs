//! What was written before, for who wants it back.

use crate::RichText;

const MOST: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Letters { until: usize },
    Deleted { until: usize },
    Whole,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Moment {
    pub(crate) text: RichText,
    pub(crate) selection: [usize; 2],
}

#[derive(Default)]
pub(crate) struct History {
    undone: Vec<Moment>,
    done: Vec<Moment>,
    now: Option<RichText>,
    last: Option<Step>,
}

impl History {
    fn is_of(&self, text: &RichText) -> bool {
        self.now
            .as_ref()
            .is_some_and(|now| now.is_shared_with(text))
    }

    // A text that the app put there is another one, whose past is not that of the one before.
    pub(crate) fn note(&mut self, before: Moment, after: &RichText, step: Step, goes_on: bool) {
        if !self.is_of(&before.text) {
            *self = Self::default();
        }
        self.undone.clear();
        let is_more = goes_on
            && match (self.last, step) {
                (Some(Step::Letters { until }), Step::Letters { .. })
                | (Some(Step::Deleted { until }), Step::Deleted { .. }) => {
                    before.selection == [until; 2]
                }
                _ => false,
            };
        if !is_more {
            self.done.push(before);
            if self.done.len() > MOST {
                self.done.remove(0);
            }
        }
        (self.now, self.last) = (Some(after.clone()), Some(step));
    }

    pub(crate) fn has_past(&self, now: &RichText) -> bool {
        self.is_of(now) && !self.done.is_empty()
    }

    pub(crate) fn has_undone(&self, now: &RichText) -> bool {
        self.is_of(now) && !self.undone.is_empty()
    }

    pub(crate) fn undo(&mut self, now: Moment) -> Option<Moment> {
        let before = self.done.pop().filter(|_| self.is_of(&now.text))?;
        self.undone.push(now);
        (self.now, self.last) = (Some(before.text.clone()), None);
        Some(before)
    }

    pub(crate) fn redo(&mut self, now: Moment) -> Option<Moment> {
        let after = self.undone.pop().filter(|_| self.is_of(&now.text))?;
        self.done.push(now);
        (self.now, self.last) = (Some(after.text.clone()), None);
        Some(after)
    }
}
