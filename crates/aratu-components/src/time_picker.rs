//! A time of the day, chosen with wheels.

use aratu_ui::{Element, Phrase, Signal, column, effect, locale, row, signal, untrack};

use crate::wheel::wheel;

/// A time of the day, from 00:00 to 23:59.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    hour: u8,
    minute: u8,
}

impl Time {
    /// Returns `None` past 23:59.
    pub fn new(hour: u8, minute: u8) -> Option<Self> {
        (hour < 24 && minute < 60).then_some(Self { hour, minute })
    }

    pub fn hour(self) -> u8 {
        self.hour
    }

    pub fn minute(self) -> u8 {
        self.minute
    }
}

impl std::fmt::Display for Time {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// Wheels with the hours and minutes, and AM and PM where the user has them.
#[track_caller]
pub fn time_picker(selected: Signal<Time>) -> Element {
    time_wheels(selected, locale().uses_24_hours)
}

fn time_wheels(selected: Signal<Time>, uses_24_hours: bool) -> Element {
    let per_turn = if uses_24_hours { 24 } else { 12 };
    let now = selected.get_untracked();
    let hour = signal(usize::from(now.hour) % per_turn);
    let half = signal(usize::from(now.hour) / per_turn);
    let minute = signal(usize::from(now.minute));
    effect(move || {
        let chosen = Time {
            hour: (half.get() * per_turn + hour.get()) as u8,
            minute: minute.get() as u8,
        };
        if untrack(|| selected.get()) != chosen {
            selected.set(chosen);
        }
    });
    effect(move || {
        let time = selected.get();
        hour.set(usize::from(time.hour) % per_turn);
        half.set(usize::from(time.hour) / per_turn);
        minute.set(usize::from(time.minute));
    });
    let name_of_hour = move |hour: usize| {
        if uses_24_hours {
            format!("{hour:02}")
        } else {
            (if hour == 0 { 12 } else { hour }).to_string()
        }
    };
    let hours = wheel(hour, per_turn, name_of_hour).label(Phrase::Hour.text());
    let minutes = wheel(minute, 60, |minute| format!("{minute:02}")).label(Phrase::Minute.text());
    let halves = (!uses_24_hours).then(|| {
        let names = |half: usize| [Phrase::Am, Phrase::Pm][half].text().to_owned();
        column()
            .flex(1.0)
            .child(wheel(half, 2, names).label(Phrase::AmOrPm.text()))
    });
    row()
        .shrink(0.0)
        .gap(8.0)
        .child(column().flex(1.0).child(hours))
        .child(column().flex(1.0).child(minutes))
        .children(halves)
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
    fn times_past_the_day_are_refused() {
        assert_eq!(Time::new(24, 0), None);
        assert_eq!(Time::new(3, 60), None);
        assert_eq!(time(7, 5).to_string(), "07:05");
        assert!(time(9, 59) < time(10, 0));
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
    fn a_drag_changes_only_its_own_part() {
        let selected = signal(time(8, 30));
        let mut app = app(selected, true);
        app.drag([75.0, 100.0], [75.0, 62.0], 2.0);
        app.settle();
        assert_eq!(selected.get(), time(9, 30));
    }
}
