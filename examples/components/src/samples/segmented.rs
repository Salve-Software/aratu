use aratu::components::{body, segmented};
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    let range = signal(0);
    let days = [1, 7, 30];
    column()
        .gap(12.0)
        .child(segmented(range, ["Day", "Week", "Month"]))
        .child(body(move || format!("The last {} days", days[range.get()])))
}
