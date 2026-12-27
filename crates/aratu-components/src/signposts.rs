//! What a component does by the names of other kits. They end the build, and tell the name here.

use crate::{Button, ListRow};

#[diagnostic::on_unimplemented(
    message = "a tap is heard by `.on_tap(move || ..)`",
    label = "not by this name"
)]
pub trait IsOnTap {}

macro_rules! tapped {
    ($($component:ident)*) => {
        $(
            #[doc(hidden)]
            impl $component {
                pub fn on_click(self, _: impl IsOnTap) -> Self {
                    self
                }

                pub fn on_press(self, _: impl IsOnTap) -> Self {
                    self
                }
            }
        )*
    };
}

tapped! { Button ListRow }
