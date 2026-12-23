//! A row that asks for a permission, or leads to the settings once the system does not ask again.

use aratu::components::{caption, list_row};
use aratu::system::{Permission, open_settings};
use aratu::{Element, spawn};

pub(crate) fn permission_row(
    title: &'static str,
    current: fn() -> Permission,
    request: impl AsyncFn() -> Permission + Copy + 'static,
) -> Element {
    let state = caption(move || {
        let state = match current() {
            Permission::Undecided => "Ask",
            Permission::Granted => "Allowed",
            Permission::Denied => "Open the settings",
        };
        state.to_owned()
    });
    let act = move || match current() {
        Permission::Undecided => {
            spawn(async move {
                request().await;
            });
        }
        Permission::Granted => {}
        Permission::Denied => open_settings(),
    };
    list_row(title).trailing(state).on_tap(act).into()
}
