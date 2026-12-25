use std::ops::Range;

/// What is selected in a field, from `anchor` to `caret`, in bytes of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub caret: usize,
    /// What an input method may still change, which an app only reads. It is empty where the text
    /// does not have it yet, as on a computer.
    pub composing: Option<Range<usize>>,
}

impl Selection {
    /// Returns what is selected from its start to its end.
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}
