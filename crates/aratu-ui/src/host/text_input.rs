//! Text input: the interface between the focused field and the rest of the crate.

use std::time::Instant;

use aratu_reactive::batch;
use aratu_shell::{EditState, Key, Modifiers, TextInput};

use super::fields::selection::tell_selections;
use super::fields::typing::EditOutcome;
use super::{Host, with};
use crate::clock;

pub(crate) fn leave_field() {
    with(Host::leave_field);
}

pub(crate) fn key(key: Key, modifiers: Modifiers) {
    if key == Key::Character('v') && modifiers.command {
        if let Some(pasted) = aratu_shell::clipboard::read() {
            type_text(&pasted);
        }
        return;
    }
    let edited = with(|host| host.apply_key(key, modifiers));
    apply_outcome(edited);
}

pub(crate) fn type_text(text: &str) {
    let edited = with(|host| host.insert_text(text));
    apply_outcome(edited);
}

pub(crate) fn compose(text: &str) {
    let edited = with(|host| host.set_composition(text));
    apply_outcome(edited);
}

pub(crate) fn restore(state: EditState) {
    let edited = with(|host| host.restore_edit_state(state));
    apply_outcome(edited);
}

pub(super) fn apply_outcome(edited: EditOutcome) {
    if let Some(copied) = edited.copy.filter(|copied| !copied.is_empty()) {
        aratu_shell::clipboard::write(&copied);
    }
    if let Some((value, text)) = edited.write {
        batch(|| {
            value.set(text);
            tell_selections();
        });
    }
    if let Some(node) = edited.submit
        && let Some((mut handler, text)) = with(|host| host.take_submit(node))
    {
        handler(&text);
        with(|host| host.restore_submit(node, handler));
    }
}

pub(crate) fn caret() -> (Option<[f32; 4]>, Option<Instant>) {
    with(|host| (host.caret_area(), host.next_blink(clock::now())))
}

pub(crate) fn take_keyboard_request() -> bool {
    with(|host| std::mem::take(&mut host.fields.summons))
}

pub(crate) fn fields_revision() -> u64 {
    with(|host| host.fields.revision)
}

pub(crate) fn text_input() -> Option<TextInput> {
    with(|host| host.text_input())
}

pub(crate) fn menu() -> Option<[f32; 4]> {
    with(|host| host.menu_area())
}

pub(crate) fn close_menu() {
    with(Host::close_menu);
}

pub(crate) fn next_autoscroll() -> Option<Instant> {
    with(|host| host.next_autoscroll())
}

pub(crate) fn autoscroll(now: Instant) {
    with(|host| host.autoscroll(now));
}
