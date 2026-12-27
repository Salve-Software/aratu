use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    column()
        .child(
            list_row("Backup")
                .subtitle("Every night, on Wi-Fi")
                .switch(signal(true)),
        )
        .child(separator())
        .child(
            list_row("Language")
                .value("English")
                .chevron()
                .on_tap(|| {}),
        )
        .child(separator())
        .child(list_row("Invite a friend").icon(icons::SHARE).on_tap(|| {}))
        .child(separator())
        .child(list_row("Delete account").danger().on_tap(|| {}))
}
