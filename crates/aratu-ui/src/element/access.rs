//! What an element says to assistive technologies.

use aratu_shell::Role;

use super::Element;

/// What an element tells assistive technologies beyond what it is, or that it is left out.
#[derive(Default)]
pub(crate) struct AccessSpec {
    pub(crate) label: Option<String>,
    pub(crate) role: Option<Role>,
    pub(crate) hidden: bool,
    pub(crate) checked: Option<Box<dyn Fn() -> bool>>,
    pub(crate) off: Option<Box<dyn Fn() -> bool>>,
    pub(crate) picked: Option<Box<dyn Fn() -> bool>>,
    pub(crate) value: Option<Box<dyn Fn() -> String>>,
}

impl Element {
    /// What assistive technologies call the element, in place of the text inside it.
    pub fn accessibility_label(mut self, label: impl Into<String>) -> Self {
        self.access.get_or_insert_default().label = Some(label.into());
        self
    }

    /// What assistive technologies take the element for, when it is not what it looks like.
    pub fn accessibility_role(mut self, role: Role) -> Self {
        self.access.get_or_insert_default().role = Some(role);
        self
    }

    /// Has assistive technologies read the element as a switch, on while `checked` reads true.
    pub fn accessibility_checked(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().checked = Some(Box::new(checked));
        self
    }

    /// Has assistive technologies read the element as off, and not activate it, while `off` is true.
    pub fn accessibility_off(mut self, off: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().off = Some(Box::new(off));
        self
    }

    /// Has assistive technologies read the element as the one picked, as a tab, while `picked` is.
    pub fn accessibility_picked(mut self, picked: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().picked = Some(Box::new(picked));
        self
    }

    /// What assistive technologies read as the element's value, as a slider's.
    pub fn accessibility_value(mut self, value: impl Fn() -> String + 'static) -> Self {
        self.access.get_or_insert_default().value = Some(Box::new(value));
        self
    }

    /// Has assistive technologies step the element's value up, `true`, or down, as a slider's.
    pub fn on_step(mut self, step: impl FnMut(bool) + 'static) -> Self {
        self.handlers.get_or_insert_default().step = Some(Box::new(step));
        self
    }

    /// Leaves the element and everything in it out of what assistive technologies read.
    pub fn accessibility_hidden(mut self) -> Self {
        self.access.get_or_insert_default().hidden = true;
        self
    }
}
