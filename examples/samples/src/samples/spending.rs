//! What was spent in a month: each day in a bar with what a day may cost, and the kinds in a ring.

use aratu::charts::{chart, donut_chart};
use aratu::prelude::*;

const A_DAY: f32 = 60.0;

#[derive(Clone, PartialEq)]
struct Expense {
    on: Date,
    kind: &'static str,
    amount: f32,
}

const KINDS: [(&str, f32, i32); 5] = [
    ("Food", 23.4, 1),
    ("Going out", 41.0, 4),
    ("Trains", 12.8, 3),
    ("Home", 87.5, 9),
    ("Health", 34.0, 13),
];

pub(crate) fn sample() -> Element {
    let expenses = signal(of_march());
    let euros = |amount: f64| money(amount, "EUR");
    let sum = move || expenses.with(|all| all.iter().map(|it| it.amount).sum::<f32>());
    let by_day = chart(expenses, |it| it.on)
        .bars("Spent", |it| it.amount)
        .level("A day", A_DAY)
        .written_as(euros);
    let by_kind = donut_chart(expenses, |it| (it.kind, it.amount)).written_as(euros);
    let lunch = move || {
        expenses.push(Expense {
            on: day(27),
            kind: "Food",
            amount: 14.5,
        });
    };
    page("March")
        .child(title(move || euros(sum().into())))
        .child(card().child(heading("Day by day")).child(by_day))
        .child(card().child(heading("What for")).child(by_kind))
        .child(button("Add a lunch").on_tap(lunch))
        .into()
}

fn day(at: i32) -> Date {
    let first = Date::new(2026, 3, 1).expect("a day");
    first.add_days(at)
}

fn of_march() -> Vec<Expense> {
    let of_kind = |(kind, amount, every): (&'static str, f32, i32)| {
        let days = (0..28).filter(move |at| (at + every / 2) % every == 0);
        days.map(move |at| Expense {
            on: day(at),
            kind,
            amount: amount * (0.6 + (at * 7 % 11) as f32 / 12.0),
        })
    };
    KINDS.into_iter().flat_map(of_kind).collect()
}
