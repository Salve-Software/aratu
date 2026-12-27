//! What a control is called, for assistive technologies.

use aratu_ui::{Element, Phrase};

pub(crate) fn name(control: Element, label: Option<String>, otherwise: Phrase) -> Element {
    match label {
        Some(label) => control.accessibility_label(label),
        None => control.accessibility_label(move || otherwise.text()),
    }
}
