//! A date and a time, each chosen in a sheet.

use aratu::components::{
    Date, Time, button, calendar, caption, card, heading, list_row, sheet, time_picker,
};
use aratu::{Element, Signal, column, locale, signal};

pub(crate) fn section() -> Element {
    let day: Signal<Option<Date>> = signal(None);
    let time = signal(Time::new(9, 30).unwrap_or_default());
    let (choosing_day, choosing_time) = (signal(false), signal(false));
    let months = locale().months;
    let day_text = move || match day.get() {
        Some(day) => {
            let month = &months[usize::from(day.month()) - 1];
            format!("{} {month} {}", day.day(), day.year())
        }
        None => "None".to_owned(),
    };
    let rows = [
        list_row("Date")
            .trailing(caption(day_text))
            .chevron()
            .on_tap(move || choosing_day.set(true)),
        list_row("Time")
            .trailing(caption(move || time.get().to_string()))
            .chevron()
            .on_tap(move || choosing_time.set(true)),
    ];
    let day_sheet = sheet(choosing_day, move || {
        column()
            .gap(8.0)
            .child(calendar(day))
            .child(button("Done").on_tap(move || choosing_day.set(false)))
    });
    let time_sheet = sheet(choosing_time, move || {
        column()
            .gap(14.0)
            .child(time_picker(time))
            .child(button("Done").on_tap(move || choosing_time.set(false)))
    });
    card()
        .child(heading("Dates"))
        .children(rows.map(Element::from))
        .child(day_sheet)
        .child(time_sheet)
}
