use aratu::components::{SheetLook, button, heading, list_row, sheet};
use aratu::{Element, Insets, Material, Signal, column, list, safe_area, signal};

pub(crate) fn sample() -> Element {
    let is_open = signal(false);
    let song = |index: Signal<usize>| list_row(move || format!("Song {}", index.get() + 1)).into();
    let content = move || {
        let edges = Insets::horizontal(16.0) + Insets::top(16.0);
        let title = heading("Up next").padding_edges(edges);
        let songs = list(60, 48.0, song).flex(1.0).content_insets(safe_area);
        column().gap(8.0).child(title).child(songs)
    };
    let queue = sheet(is_open, content)
        .look(SheetLook::FLOATING)
        .material(Material::GLASS)
        .stops([0.55, 1.0])
        .edge_to_edge();
    column()
        .child(button("Open").on_tap(move || is_open.set(true)))
        .child(queue)
}
