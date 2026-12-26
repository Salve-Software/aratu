//! A rating that a finger sets with a tap or a drag, and a screen reader in steps.

use aratu::components::{page, theme};
use aratu::{Align, Element, Icon, Signal, icon, row, signal};

const STAR: Icon = Icon::new(
    r#"<svg viewBox="0 0 24 24"><path d="m12 2 3 7 7 1-5 5 1 7-6-4-6 4 1-7-5-5 7-1z"/></svg>"#,
);
const MOST: u32 = 5;

pub(crate) fn sample() -> Element {
    page("How was it?").child(stars(signal(3))).into()
}

fn stars(rating: Signal<u32>) -> Element {
    let star = move |number| {
        let is_on = move || number <= rating.get();
        let color = move || {
            if is_on() {
                theme::accent()
            } else {
                theme::border()
            }
        };
        icon(STAR).font_size(40.0).color(color)
    };
    row()
        .align_self(Align::Center)
        .gap(8.0)
        .on_touch(move |touch| {
            let part = touch.at[0] / touch.size[0];
            rating.set((part * MOST as f32).ceil().clamp(1.0, MOST as f32) as u32);
        })
        .accessibility_label("Rating")
        .accessibility_value(move || format!("{} of {MOST}", rating.get()))
        .on_accessibility_step(move |is_up| {
            let next = if is_up {
                rating.get() + 1
            } else {
                rating.get() - 1
            };
            rating.set(next.clamp(1, MOST));
        })
        .children((1..=MOST).map(star))
}
