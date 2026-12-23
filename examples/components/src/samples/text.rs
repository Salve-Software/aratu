use aratu::components::{body, caption, heading, title};
use aratu::{Element, column};

pub(crate) fn sample() -> Element {
    column()
        .gap(8.0)
        .child(title("Low tide"))
        .child(heading("Saturday, 6:12"))
        .child(body(
            "There are three hours to walk to the far bank and back.",
        ))
        .child(caption("Updated a minute ago"))
}
