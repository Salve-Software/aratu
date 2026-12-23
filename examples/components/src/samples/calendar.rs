use aratu::components::{Date, calendar, caption};
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    let day = signal(Some(Date::today()));
    let next_two_months = Date::today()..=Date::today().add_months(2);
    let chosen = move || day.get().map_or("No day".into(), |day| day.to_string());
    column()
        .gap(8.0)
        .child(calendar(day).range(next_two_months))
        .child(caption(chosen))
}
