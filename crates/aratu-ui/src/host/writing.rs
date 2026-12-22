//! What the rest of the crate does to the field that is written in, and asks of it.

use std::time::Instant;

use aratu_shell::{EditState, Key, Modifiers, TextInput};

use super::fields::typing::Edited;
use super::{Host, with};
use crate::clock;

/// Takes the focus away from the field that has it.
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
    let edited = with(|host| host.key_field(key, modifiers));
    finish(edited);
}

pub(crate) fn type_text(text: &str) {
    let edited = with(|host| host.type_field(text));
    finish(edited);
}

pub(crate) fn compose(text: &str) {
    let edited = with(|host| host.compose_field(text));
    finish(edited);
}

/// Takes the whole state of the focused field from an input method that keeps it itself.
pub(crate) fn restore(state: EditState) {
    let edited = with(|host| host.restore_field(state));
    finish(edited);
}

/// Writes what an edit changed and runs its submit, outside the host, as both run the app's code.
pub(super) fn finish(edited: Edited) {
    if let Some(copied) = edited.copy.filter(|copied| !copied.is_empty()) {
        aratu_shell::clipboard::write(&copied);
    }
    if let Some((value, text)) = edited.write {
        value.set(text);
    }
    if let Some(node) = edited.submit
        && let Some((mut handler, text)) = with(|host| host.take_submit(node))
    {
        handler(&text);
        with(|host| host.give_back_submit(node, handler));
    }
}

/// The caret of the focused field, in the window, and when it next blinks.
pub(crate) fn caret() -> (Option<[f32; 4]>, Option<Instant>) {
    with(|host| (host.caret_area(), host.next_blink(clock::now())))
}

/// Whether a field was focused by other than a touch, which wants the keyboard then.
pub(crate) fn take_summons() -> bool {
    with(|host| std::mem::take(&mut host.fields.summons))
}

/// RegionMoves on whenever a field, or which one has the focus, may have changed.
pub(crate) fn fields_revision() -> u64 {
    with(|host| host.fields.revision)
}

pub(crate) fn text_input() -> Option<TextInput> {
    with(|host| host.text_input())
}

/// Where the platform's menu for the text goes, while one is wanted.
pub(crate) fn menu() -> Option<[f32; 4]> {
    with(|host| host.menu_area())
}

pub(crate) fn close_menu() {
    with(Host::close_menu);
}

/// When what a pointer selects goes on by itself, as it rests at an edge.
pub(crate) fn pull_due() -> Option<Instant> {
    with(|host| host.pull_due())
}

pub(crate) fn pull_on(now: Instant) {
    with(|host| host.pull_on(now));
}
