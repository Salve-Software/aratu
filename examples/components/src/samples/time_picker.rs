use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let time = signal(Time::new(9, 30).unwrap_or_default());
    column()
        .gap(8.0)
        .child(time_picker(time))
        .child(caption(move || format!("Wake me at {}", time.get())))
}
