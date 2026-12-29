//! Text input: the interface between the focused field and the rest of the crate.

use std::time::Instant;

use aratu_reactive::batch;
use aratu_shell::{Cx, EditState, FormEvent, Input, Key, Modifiers, TextInput, clipboard};

use super::fields::selection::tell_selections;
use super::fields::typing::{EditOutcome, Write};
use super::kept::hooks;
use super::{Host, keeping_rest, read, with};
use crate::clock;
use crate::headless::device::{set_test_clipboard, test_clipboard};
use crate::tape::{self, fact};

// Of one byte, so that a place in the text is the number of the letters before it.
const HIDDEN_LETTER: &str = "x";

pub(crate) fn leave_field() {
    with(Host::leave_field);
}

pub(crate) fn key(key: Key, modifiers: Modifiers) {
    if hooks().is_some_and(|hooks| (hooks.press)(key, modifiers)) {
        return;
    }
    if key == Key::Character('v') && modifiers.command {
        if let Some(pasted) = read_clipboard(clipboard::read, is_secret_written) {
            type_text(&pasted);
        }
        return;
    }
    let edited = with(|host| host.apply_key(key, modifiers));
    apply_outcome(edited);
}

pub(crate) fn read_clipboard(
    ask: fn() -> Option<String>,
    is_secret: fn() -> bool,
) -> Option<String> {
    if clock::is_of_test() {
        test_clipboard()
    } else if tape::is_on() && is_secret() {
        let read = ask().filter(|_| !tape::is_playing());
        let count = || read.as_ref().map(|text| text.chars().count());
        let count = fact(|| "letters on the clipboard".into(), count);
        read.or_else(|| Some(HIDDEN_LETTER.repeat(count?)))
    } else {
        fact(|| "clipboard".into(), ask)
    }
}

fn is_secret_written() -> bool {
    read(|host| {
        let field = host.fields.focused.map(|node| &host.fields[node]);
        field.is_some_and(|field| field.secure)
    })
}

pub(crate) fn has_secure_field() -> bool {
    read(Host::has_secure_field)
}

pub(crate) fn without_secrets(input: &Input) -> Input {
    let hidden = |text: &str| HIDDEN_LETTER.repeat(text.chars().count());
    match input {
        Input::Text(text) if is_secret_written() => Input::Text(hidden(text)),
        Input::Compose(text) if is_secret_written() => Input::Compose(hidden(text)),
        Input::Fill { field, text } if read(|host| host.is_secret_numbered(*field)) => {
            Input::Fill {
                field: *field,
                text: hidden(text),
            }
        }
        Input::Edit(state) if is_secret_written() => {
            let letters = |byte: usize| state.text[..byte].chars().count();
            let composing = state.composing.as_ref();
            Input::Edit(EditState {
                text: hidden(&state.text),
                anchor: letters(state.anchor),
                cursor: letters(state.cursor),
                composing: composing.map(|part| letters(part.start)..letters(part.end)),
            })
        }
        other => other.clone(),
    }
}

fn write_clipboard(text: &str) {
    if clock::is_overridden() {
        set_test_clipboard(text, None);
    } else {
        clipboard::write(text);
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

pub(crate) fn fill_in(field: u32, text: &str) {
    if let Some(hooks) = read(|host| host.fields.hooks) {
        let edited = with(|host| (hooks.fill_in)(host, field, text));
        apply_outcome(edited);
    }
}

pub(crate) fn take_form_events() -> Vec<FormEvent> {
    keeping_rest(Host::take_form_events)
}

pub(crate) fn focus(field: u32) {
    if let Some(hooks) = read(|host| host.fields.hooks) {
        with(|host| (hooks.focus)(host, field));
    }
}

pub(super) fn apply_outcome(edited: EditOutcome) {
    if let Some(copied) = edited.copy.filter(|copied| !copied.is_empty()) {
        write_clipboard(&copied);
    }
    match edited.write {
        Some(Write::Plain(value, text)) => batch(|| {
            value.set(text);
            tell_selections();
        }),
        Some(Write::Kept(tell)) => tell(),
        None => {}
    }
    if let Some(hooks) = hooks() {
        (hooks.tell_composing)();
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

// Only a field names it, so that an app without one does not have the editor of the system.
pub(crate) fn tell(cx: &mut Cx) {
    cx.set_text_input(text_input());
}

pub(crate) fn tell_of_field(cx: &mut Cx) {
    if let Some(tell) = read(|host| host.fields.tell) {
        tell(cx);
    }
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
