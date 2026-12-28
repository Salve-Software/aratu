//! Text input: the interface between the focused field and the rest of the crate.

use std::time::Instant;

use aratu_reactive::batch;
use aratu_shell::{EditState, Key, Modifiers, TextInput};

use super::fields::selection::tell_selections;
use super::fields::typing::EditOutcome;
use super::{Host, read, with};
use crate::clock;
use crate::headless::device::{set_test_clipboard, test_clipboard};

pub(crate) fn leave_field() {
    with(Host::leave_field);
}

pub(crate) fn key(key: Key, modifiers: Modifiers) {
    if key == Key::Character('v') && modifiers.command {
        if let Some(pasted) = read_clipboard() {
            type_text(&pasted);
        }
        return;
    }
    let edited = with(|host| host.apply_key(key, modifiers));
    apply_outcome(edited);
}

fn read_clipboard() -> Option<String> {
    if clock::is_overridden() {
        test_clipboard()
    } else {
        aratu_shell::clipboard::read()
    }
}

fn write_clipboard(text: &str) {
    if clock::is_overridden() {
        set_test_clipboard(text, None);
    } else {
        aratu_shell::clipboard::write(text);
    }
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
        write_clipboard(&copied);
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

pub(super) fn tell_blurs() -> bool {
    let blurs = with(Host::take_blurs);
    let has_any = !blurs.is_empty();
    for (node, mut handler, text) in blurs {
        handler(&text);
        node.inspect(|node| with(|host| host.restore_blur(*node, handler)));
    }
    has_any
}

pub(crate) fn text_input() -> Option<TextInput> {
    read(Host::text_input)
}

pub(crate) fn has_focus() -> bool {
    read(|host| host.fields.focused.is_some())
}

pub(crate) fn close_menu() {
    with(Host::close_menu);
}

pub(crate) fn autoscroll(now: Instant) {
    let next = read(Host::next_autoscroll);
    if next.is_some_and(|next| now >= next) {
        with(|host| host.autoscroll(now));
    }
}
