use aratu::components::{list_row, separator};
use aratu::{Element, Icon, column, signal};

const SHARE: Icon = Icon::new(include_str!("../../icons/share.svg"));

pub(crate) fn sample() -> Element {
    column()
        .child(
            list_row("Backup")
                .subtitle("Every night, on Wi-Fi")
                .switch(signal(true)),
        )
        .child(separator())
        .child(list_row("Invite a friend").icon(SHARE).on_tap(|| {}))
        .child(separator())
        .child(list_row("Licenses").chevron().on_tap(|| {}))
}
