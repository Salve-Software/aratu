use aratu::prelude::*;

const NIGHTS: i32 = 3;

pub(crate) fn sample() -> Element {
    let arrival = signal(Some(Date::today().add_days(1)));
    let is_booked = |day: Date| day.day().is_multiple_of(9);
    let looks = move |day: Date| {
        let nights = arrival
            .get()
            .map(|first| day.days_since_epoch() - first.days_since_epoch());
        let price = if day.weekday() >= 4 { 120 } else { 80 };
        let look = DayLook::plain().text(format!("€{price}"));
        match nights {
            Some(0..=NIGHTS) => look.band(theme::accent().with_opacity(0.2)),
            _ if is_booked(day) => look.disabled(),
            _ => look,
        }
    };
    let half_a_year = || Date::today()..=Date::today().add_months(6);
    let days = calendar(arrival).range(half_a_year);
    card().child(days.looks(looks))
}
