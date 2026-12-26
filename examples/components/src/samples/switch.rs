use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let is_on = signal(true);
    row()
        .align(Align::Center)
        .child(body("Wi-Fi").flex(1.0))
        .child(switch(is_on).label("Wi-Fi"))
}
