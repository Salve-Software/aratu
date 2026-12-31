use aratu::prelude::*;

// How many of the four habits were done on a day.
fn done_on(day: Date) -> u8 {
    [4, 2, 3, 0, 4, 1][usize::from(day.day()) % 6]
}

pub(crate) fn sample() -> Element {
    let looks = |day| {
        let done = done_on(day);
        DayLook::ring(f32::from(done) / 4.0).label(format!("{done} of 4 done"))
    };
    let last_year = || Date::today().add_months(-12)..=Date::today();
    card().child(calendar_view(looks).range(last_year))
}
