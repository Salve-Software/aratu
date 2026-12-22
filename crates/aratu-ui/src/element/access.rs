//! Accessibility properties.

use aratu_shell::Role;

use super::Element;

#[derive(Default)]
pub(crate) struct AccessSpec {
    pub(crate) label: Option<String>,
    pub(crate) role: Option<Role>,
    pub(crate) hidden: bool,
    pub(crate) is_modal: bool,
    pub(crate) checked: Option<Box<dyn Fn() -> bool>>,
    pub(crate) disabled: Option<Box<dyn Fn() -> bool>>,
    pub(crate) selected: Option<Box<dyn Fn() -> bool>>,
    pub(crate) value: Option<Box<dyn Fn() -> String>>,
}

impl Element {
    /// Sets the name read by assistive technologies, instead of the text inside the element.
    pub fn accessibility_label(mut self, label: impl Into<String>) -> Self {
        self.access.get_or_insert_default().label = Some(label.into());
        self
    }

    /// Sets the role reported to assistive technologies.
    pub fn accessibility_role(mut self, role: Role) -> Self {
        self.access.get_or_insert_default().role = Some(role);
        self
    }

    /// Reports the element as a switch that is on while `checked` returns true.
    pub fn accessibility_checked(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().checked = Some(Box::new(checked));
        self
    }

    /// Reports the element as disabled while `off` returns true. It cannot be activated then.
    pub fn accessibility_disabled(mut self, off: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().disabled = Some(Box::new(off));
        self
    }

    /// Reports the element as selected while `picked` returns true, as a tab.
    pub fn accessibility_selected(mut self, picked: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().selected = Some(Box::new(picked));
        self
    }

    /// Sets the value read by assistive technologies, such as that of a slider.
    pub fn accessibility_value(mut self, value: impl Fn() -> String + 'static) -> Self {
        self.access.get_or_insert_default().value = Some(Box::new(value));
        self
    }

    /// Called when an assistive technology increases (`true`) or decreases the value of the
    /// element.
    pub fn on_accessibility_step(mut self, step: impl FnMut(bool) + 'static) -> Self {
        self.handlers.get_or_insert_default().step = Some(Box::new(step));
        self
    }

    /// Hides everything but this element from assistive technologies, for the content of an
    /// `overlay` that has to be closed first.
    pub fn accessibility_modal(mut self) -> Self {
        self.access.get_or_insert_default().is_modal = true;
        self
    }

    /// Hides the element and its children from assistive technologies.
    pub fn accessibility_hidden(mut self) -> Self {
        self.access.get_or_insert_default().hidden = true;
        self
    }
}
