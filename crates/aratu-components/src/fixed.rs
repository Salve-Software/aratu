//! Whether what a component was given can change.

use std::any::TypeId;

use aratu_ui::Fixed;

// What cannot needs no `show`, which takes more than the letters of an avatar or a badge.
pub(crate) fn is_fixed<Kind: 'static>() -> bool {
    TypeId::of::<Kind>() == TypeId::of::<Fixed>()
}
