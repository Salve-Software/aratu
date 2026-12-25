use aratu::components::{Sheet, SheetLook, body, button, heading, list_row, sheet};
use aratu::{Element, Insets, Material, Signal, column, list, safe_area, signal};

fn floating(is_open: Signal<bool>, content: impl Fn() -> Element + 'static) -> Sheet {
    sheet(is_open, content)
        .look(SheetLook::FLOATING)
        .material(Material::GLASS)
        .edge_to_edge()
}

pub(crate) fn sample() -> Element {
    let [is_open, is_song_open] = [signal(false), signal(false)];
    let playing = signal(1);
    let edges = Insets::horizontal(16.0) + Insets::top(16.0);
    let song = move |index: Signal<usize>| {
        let play = move || {
            playing.set(index.get() + 1);
            is_song_open.set(true);
        };
        list_row(move || format!("Song {}", index.get() + 1))
            .on_tap(play)
            .into()
    };
    let songs = move || {
        let title = heading("Up next").padding_edges(edges);
        let songs = list(60, 52.0, song).flex(1.0).content_insets(safe_area);
        column().gap(8.0).child(title).child(songs)
    };
    let words = move || {
        let title = heading(move || format!("Song {}", playing.get()));
        let first = body("Under the pier the crabs go sideways, and nobody asks them why.");
        column()
            .padding_edges(edges)
            .gap(8.0)
            .child(title)
            .child(first)
    };
    column()
        .child(button("Open").on_tap(move || is_open.set(true)))
        .child(floating(is_open, songs).stops([0.55, 1.0]))
        .child(floating(is_song_open, words).stops([1.0]))
}
