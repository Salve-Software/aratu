//! Text input: the interface between the focused field and the rest of the crate.

use std::time::Instant;

use aratu_shell::{EditState, Key, Modifiers, TextInput};

use super::fields::typing::Edited;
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

pub(crate) fn restore(state: EditState) {
    let edited = with(|host| host.restore_field(state));
    finish(edited);
}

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

pub(crate) fn caret() -> (Option<[f32; 4]>, Option<Instant>) {
    with(|host| (host.caret_area(), host.next_blink(clock::now())))
}

pub(crate) fn take_summons() -> bool {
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

pub(crate) fn pull_due() -> Option<Instant> {
    with(|host| host.pull_due())
}

pub(crate) fn pull_on(now: Instant) {
    with(|host| host.pull_on(now));
}
