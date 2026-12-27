use aratu::components::{list_row, segmented, text_field};
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    let has_backup = signal(false);
    let is_off = move || !has_backup.get();
    let account = signal("ana@example.com".to_owned());
    column()
        .gap(12.0)
        .child(list_row("Backup").switch(has_backup))
        .child(
            list_row("Also on mobile data")
                .switch(signal(true))
                .disabled(is_off),
        )
        .child(segmented(signal(1), ["Day", "Week", "Month"]).disabled(is_off))
        .child(text_field(account).label("Account").disabled(is_off))
}
