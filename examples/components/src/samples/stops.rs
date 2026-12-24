use aratu::components::{button, heading, list_row, sheet};
use aratu::{Element, Insets, Signal, column, list, safe_area, signal};

const BEACHES: [&str; 4] = ["Cove", "Reef", "Lagoon", "Dunes"];

pub(crate) fn sample() -> Element {
    let is_open = signal(false);
    let beach = |index: Signal<usize>| {
        let name = move || format!("{} {}", BEACHES[index.get() % 4], index.get() / 4 + 1);
        list_row(name).subtitle("Low tide at noon").into()
    };
    let content = move || {
        let title = heading("Beaches near you").padding_edges(Insets::horizontal(16.0));
        let beaches = list(60, 64.0, beach).flex(1.0).padding_edges(safe_area);
        column().gap(8.0).child(title).child(beaches)
    };
    column()
        .child(button("Open").on_tap(move || is_open.set(true)))
        .child(sheet(is_open, content).stops([0.45, 1.0]).edge_to_edge())
}
