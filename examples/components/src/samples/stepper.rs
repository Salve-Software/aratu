use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let (guests, weight) = (signal(2), signal(62.5));
    let kilos = |weight| format!("{weight:.1} kg");
    column()
        .child(list_row("Guests").trailing(stepper(guests).range(1..=8).label("Guests")))
        .child(separator())
        .child(
            list_row("Weight").trailing(
                stepper(weight)
                    .range(40.0..=150.0)
                    .step(0.5)
                    .text(kilos)
                    .label("Weight"),
            ),
        )
}
