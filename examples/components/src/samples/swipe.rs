use aratu::components::{list_row, swipe_action, swipeable, theme};
use aratu::{Element, Icon, Signal, Spring, Transition, column, memo, signal};

const STAR: Icon = Icon::new(include_str!("../../icons/star.svg"));
const ARCHIVE: Icon = Icon::new(include_str!("../../icons/archive.svg"));
const DELETE: Icon = Icon::new(include_str!("../../icons/delete.svg"));
const SPRING: Spring = Spring::new(3.0, 1.0);

pub(crate) fn sample() -> Element {
    let boats = signal(vec!["Albatross", "Barnacle", "Curlew", "Dipper"]);
    let row = move |name| boat(boats, name);
    column()
        .min_height(232.0)
        .each(move || boats.get(), |name| *name, row)
}

fn boat(boats: Signal<Vec<&'static str>>, name: &'static str) -> Element {
    let is_starred = signal(false);
    let star = move || is_starred.update(|is_starred| *is_starred = !*is_starred);
    let leave = move || boats.update(|boats| boats.retain(|boat| *boat != name));
    let note = memo(move || is_starred.get().then_some("With a star"));
    let note = move || note.get().unwrap_or("Back with the tide").to_owned();
    let content = list_row(name).subtitle(note);
    let row = swipeable(content)
        .leading(swipe_action("Star", star).icon(STAR))
        .trailing(swipe_action("Delete", leave).icon(DELETE).destructive())
        .trailing(
            swipe_action("Archive", leave)
                .icon(ARCHIVE)
                .color(theme::muted_text),
        );
    let fold = Transition::still().height_fraction(0.0).spring(SPRING);
    Element::from(row).animate_layout(SPRING).transition(fold)
}
