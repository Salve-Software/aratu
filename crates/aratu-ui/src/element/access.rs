//! Accessibility properties.

use aratu_reactive::Ignorable;
use aratu_shell::Role;

use super::Element;
use super::props::{IntoProp, IntoText, Prop, copied};
use crate::host::gestures::handlers::NamedAction;

#[derive(Default)]
pub(crate) struct AccessSpec {
    pub(crate) label: Option<Prop<String>>,
    pub(crate) role: Option<Role>,
    pub(crate) hidden: bool,
    pub(crate) is_modal: bool,
    pub(crate) checked: Option<Box<dyn Fn() -> bool>>,
    pub(crate) disabled: Option<Box<dyn Fn() -> bool>>,
    pub(crate) selected: Option<Box<dyn Fn() -> bool>>,
    pub(crate) value: Option<Box<dyn Fn() -> String>>,
    pub(crate) takes_no_fingers: bool,
}

impl AccessSpec {
    pub(crate) fn is_disabled(&self) -> bool {
        self.disabled.as_ref().is_some_and(|disabled| disabled())
    }

    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        let tells_state = self.checked.is_some() || self.selected.is_some();
        if tells_state || self.disabled.is_some() || self.value.is_some() {
            return Err("what tells its state to screen readers");
        }
        Ok(Self {
            label: copied(self.label.as_ref())?,
            role: self.role,
            hidden: self.hidden,
            is_modal: self.is_modal,
            ..Self::default()
        })
    }
}

impl Element {
    /// Sets the name read by assistive technologies, instead of what is inside the element.
    pub fn accessibility_label<Kind>(mut self, label: impl IntoText<Kind>) -> Self {
        self.access.get_or_insert_default().label = Some(label.into_text().0);
        self
    }

    /// Sets the role reported to assistive technologies.
    pub fn accessibility_role(mut self, role: Role) -> Self {
        self.access.get_or_insert_default().role = Some(role);
        self
    }

    /// Reports the element as a switch that is on while `checked` is true.
    pub fn accessibility_checked<Kind>(mut self, checked: impl IntoProp<bool, Kind>) -> Self {
        self.access.get_or_insert_default().checked = Some(checked.into_reader());
        self
    }

    /// Reports the element and all that is inside as disabled while `off` is true, so that none of it
    /// can be activated. `disabled` does this, and also takes no fingers and fades the element.
    pub fn accessibility_disabled<Kind>(mut self, off: impl IntoProp<bool, Kind>) -> Self {
        self.access.get_or_insert_default().disabled = Some(off.into_reader());
        self
    }

    /// Reports the element as selected while `picked` is true, as a tab.
    pub fn accessibility_selected<Kind>(mut self, picked: impl IntoProp<bool, Kind>) -> Self {
        self.access.get_or_insert_default().selected = Some(picked.into_reader());
        self
    }

    /// Sets the value read by assistive technologies, such as that of a slider.
    pub fn accessibility_value<Kind>(mut self, value: impl IntoText<Kind>) -> Self {
        self.access.get_or_insert_default().value = Some(value.into_text_reader());
        self
    }

    /// Called when an assistive technology increases (`true`) or decreases the value of the
    /// element.
    pub fn on_accessibility_step<R: Ignorable>(
        mut self,
        mut step: impl FnMut(bool) -> R + 'static,
    ) -> Self {
        let step = move |is_up| {
            step(is_up);
        };
        self.handlers.get_or_insert_default().step = Some(Box::new(step));
        self
    }

    /// Adds an action that assistive technologies offer by its name, such as one that takes a swipe.
    /// What is inside of the element offers it, unless it has actions of its own.
    pub fn accessibility_action<Kind, R: Ignorable>(
        mut self,
        name: impl IntoText<Kind>,
        mut action: impl FnMut() -> R + 'static,
    ) -> Self {
        let run = move || {
            action();
        };
        let action = NamedAction {
            name: name.into_text_reader(),
            run: Box::new(run),
        };
        let handlers = self.handlers.get_or_insert_default();
        handlers.named_actions.push(action);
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
