use aratu::components::{button, progress_bar};
use aratu::{Element, animate, column, signal};

pub(crate) fn sample() -> Element {
    let done = signal(0.25);
    let go_on = move || {
        let next = if done.get() < 1.0 {
            done.get() + 0.25
        } else {
            0.0
        };
        animate(done, next, 0.3);
    };
    column()
        .gap(16.0)
        .child(progress_bar(move || done.get()))
        .child(button("Go on").small().on_tap(go_on))
}
