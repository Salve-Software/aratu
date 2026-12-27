//! A time of the day, chosen with wheels. In Arabic too, the hours are at the left of the minutes.

use aratu_ui::{
    Element, Phrase, Signal, Time, column, effect, is_right_to_left, locale, localized, row,
    signal, untrack,
};

use crate::wheel::wheel;

/// Wheels with the hours and minutes, and AM and PM where the user has them.
#[track_caller]
pub fn time_picker(selected: Signal<Time>) -> Element {
    time_wheels(selected, locale().uses_24_hours)
}

fn time_wheels(selected: Signal<Time>, uses_24_hours: bool) -> Element {
    let per_turn = if uses_24_hours { 24 } else { 12 };
    let now = selected.get_untracked();
    let hour = signal(usize::from(now.hour()) % per_turn);
    let half = signal(usize::from(now.hour()) / per_turn);
    let minute = signal(usize::from(now.minute()));
    effect(move || {
        let hour = half.get() * per_turn + hour.get();
        let chosen = Time::new(hour as u8, minute.get() as u8);
        if let Some(chosen) = chosen.filter(|chosen| *chosen != selected.get_untracked()) {
            selected.set(chosen);
        }
    });
    effect(move || {
        let time = selected.get();
        hour.set(usize::from(time.hour()) % per_turn);
        half.set(usize::from(time.hour()) / per_turn);
        minute.set(usize::from(time.minute()));
    });
    let name_of_hour = move |hour: usize| {
        if uses_24_hours {
            two_digits(hour)
        } else {
            localized(&(if hour == 0 { 12 } else { hour }).to_string())
        }
    };
    let hours = wheel(hour, per_turn, name_of_hour).label(Phrase::Hour.text());
    let minutes = wheel(minute, 60, two_digits).label(Phrase::Minute.text());
    let halves = (!uses_24_hours).then(|| {
        let names = |half: usize| [Phrase::Am, Phrase::Pm][half].text().to_owned();
        column()
            .flex(1.0)
            .child(wheel(half, 2, names).label(Phrase::AmOrPm.text()))
    });
    let time = [hours, minutes].map(|wheel| column().flex(1.0).child(wheel));
    let wheels = row().shrink(0.0).gap(8.0);
    if untrack(is_right_to_left) {
        wheels.left_to_right().children(halves).children(time)
    } else {
        wheels.children(time).children(halves)
    }
}

fn two_digits(number: usize) -> String {
    localized(&format!("{number:02}"))
}

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    fn time(hour: u8, minute: u8) -> Time {
        Time::new(hour, minute).expect("a time of the day")
    }

    fn app(selected: Signal<Time>, uses_24_hours: bool) -> Headless {
        Headless::new(300.0, 300.0, 1.0, move || {
            column().fill().child(time_wheels(selected, uses_24_hours))
        })
    }

    #[test]
    fn the_wheels_turn_with_a_clock_of_12_hours() {
        let selected = signal(time(0, 30));
        let mut app = app(selected, false);
        let value = |app: &Headless, name: &str| app.find(name).expect("a wheel").value;
        assert_eq!(value(&app, "Hour"), "12");
        assert_eq!(value(&app, "AM or PM"), "AM");

        let [x, y, w, h] = app.find("AM or PM").expect("a wheel").frame;
        app.tap_at(x + w / 2.0, y + h / 2.0 + 38.0);
        app.settle();
        assert_eq!(selected.get(), time(12, 30));
        selected.set(time(23, 5));
        app.settle();
        assert_eq!(value(&app, "Hour"), "11");
        assert_eq!(value(&app, "Minute"), "05");
        assert_eq!(selected.get(), time(23, 5));
    }

    #[test]
    fn the_minutes_are_at_the_right_of_the_hours_in_each_language() {
        for (is_mirrored, places) in [(false, [0, 1, 2]), (true, [1, 2, 0])] {
            Headless::set_right_to_left(is_mirrored);
            let app = app(signal(time(8, 30)), false);
            let phrases = [Phrase::Hour, Phrase::Minute, Phrase::AmOrPm];
            let lefts = phrases.map(|phrase| app.find(phrase.text()).expect("a wheel").frame[0]);
            let place = |left: f32| lefts.iter().filter(|other| **other < left).count();
            assert_eq!(lefts.map(place), places);
        }
    }

    #[test]
    fn a_drag_changes_only_its_own_part() {
        let selected = signal(time(8, 30));
        let mut app = app(selected, true);
        app.drag([75.0, 100.0], [75.0, 62.0], 2.0);
        app.settle();
        assert_eq!(selected.get(), time(9, 30));
    }
}
