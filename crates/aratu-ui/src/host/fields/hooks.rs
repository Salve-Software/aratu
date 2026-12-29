//! What only a field needs that a phone fills in, or whose keyboard may have no return key. `secure`,
//! `autofill` and `keyboard` put these functions there, so that an app that uses none of them does not have them.

use aratu_shell::{Autofill, Cx, ReturnKey};

use super::return_words::word_for;
use super::typing::EditOutcome;
use crate::clock;
use crate::headless::filling;
use crate::host::Host;
use crate::host::text_input::take_form_events;

pub(crate) struct FormHooks {
    pub(crate) purpose: fn(&Host) -> Autofill,
    pub(crate) word_for: fn(ReturnKey) -> &'static str,
    pub(crate) follow: fn(&mut Host),
    pub(crate) tell: fn(&mut Cx),
    pub(crate) fill_in: fn(&mut Host, u32, &str) -> EditOutcome,
    pub(crate) focus: fn(&mut Host, u32),
}

pub(crate) const ALL: &FormHooks = &FormHooks {
    purpose: Host::purpose_of_focused,
    word_for,
    follow: Host::follow_form,
    tell,
    fill_in: Host::fill_in,
    focus: Host::focus_numbered,
};

fn tell(cx: &mut Cx) {
    let events = take_form_events();
    if clock::is_overridden() {
        filling::hear(events);
    } else {
        cx.follow_form(events);
    }
}
