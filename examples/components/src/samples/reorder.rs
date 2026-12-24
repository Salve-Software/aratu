use aratu::components::{list_row, theme};
use aratu::{Element, Icon, Signal, icon, list, row, signal};

const GRIP: Icon = Icon::new(include_str!("../../icons/grip.svg"));

pub(crate) fn sample() -> Element {
    let boats = signal(vec!["Albatross", "Barnacle", "Curlew", "Dipper", "Egret"]);
    let name = move |index: usize| boats.with(|boats| boats[index]);
    let put = move |from: usize, to: usize| {
        boats.update(|boats| {
            let boat = boats.remove(from);
            boats.insert(to, boat);
        });
    };
    let boat = move |index: Signal<usize>| {
        let grip = icon(GRIP).font_size(20.0).color(theme::muted_text);
        let handle = row().center().size(32.0, 32.0).child(grip).reorder_handle();
        let row = list_row(move || name(index.get()).to_owned());
        row.trailing(handle).into()
    };
    list(move || boats.with(Vec::len), 52.0, boat)
        .keys(name)
        .reorderable(put)
        .height(260.0)
}
