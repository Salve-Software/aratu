//! What only a field needs that a phone fills in. `secure`, `autofill` and `keyboard` put these functions
//! there, so that an app that uses none of them does not have them.

use aratu_shell::Autofill;

use crate::host::Host;

pub(crate) struct FormHooks {
    pub(crate) purpose: fn(&Host) -> Autofill,
}

pub(crate) const ALL: &FormHooks = &FormHooks {
    purpose: Host::purpose_of_focused,
};
