use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let range = signal(0);
    let ranges = ["day", "7 days", "30 days"];
    column()
        .gap(12.0)
        .child(segmented(range, ["Day", "Week", "Month"]))
        .child(body(move || format!("The last {}", ranges[range.get()])))
}
