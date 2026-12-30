//! Photos by month, as many side by side as fit. A month stays at the top while its photos go by.

use aratu::prelude::*;

const MAKE_ROOM: Spring = Spring::new(3.0, 1.0);
const SKIES: [[u32; 2]; 7] = [
    [0x1e3a5f, 0xf2a65a],
    [0x7ec8e3, 0xeaf6f6],
    [0x2f80ed, 0x9ad1ff],
    [0x2b2d42, 0x8d99ae],
    [0x5b2a86, 0xf7b2bd],
    [0x0b1026, 0x3a4a7a],
    [0x0f766e, 0xfde68a],
];

#[derive(Clone, Copy, PartialEq, Hash)]
struct Photo {
    id: usize,
    taken: Date,
}

#[derive(Clone, Copy, PartialEq, Hash)]
enum Entry {
    Month(Date),
    Photo(Photo),
}

pub(crate) fn sample() -> Element {
    let photos = signal(photos_until(Date::today()));
    let entries = memo(move || photos.with(|photos| by_month(photos)));
    let is_month = move |at: usize| entries.with(|all| matches!(all[at], Entry::Month(_)));
    let album = list_of(entries, |entry| *entry, entry_view)
        .columns_at_least(100.0)
        .gap(3.0)
        .headers(is_month)
        .sticky_headers();
    let take = move || {
        photos.update(|photos| {
            let (id, taken) = (photos.len(), Date::today());
            photos.insert(0, Photo { id, taken });
        });
    };
    let page = page("Album").action(icons::ADD, "Take a photo", take);
    page.filled_by(album).into()
}

fn by_month(photos: &[Photo]) -> Vec<Entry> {
    let month = |photo: &Photo| photo.taken.start_of_month();
    let months = photos.chunk_by(|one, next| month(one) == month(next));
    let entries = months.flat_map(|photos| {
        let name = Entry::Month(month(&photos[0]));
        std::iter::once(name).chain(photos.iter().copied().map(Entry::Photo))
    });
    entries.collect()
}

fn entry_view(entry: Signal<Entry>) -> Element {
    match entry.get_untracked() {
        Entry::Month(first) => row()
            .padding_horizontal(16.0)
            .padding_vertical(10.0)
            .background(theme::background)
            .child(heading(first.written("MMMM y"))),
        Entry::Photo(Photo { id, taken }) => row()
            .aspect_ratio(1.0)
            .gradient(Gradient::new(SKIES[id % SKIES.len()].map(Rgba::hex)))
            .animate_layout(MAKE_ROOM)
            .transition(Transition::fade().scale(0.8))
            .accessibility_role(Role::Image)
            .accessibility_label(taken.written("EEEE d MMMM")),
    }
}

fn photos_until(today: Date) -> Vec<Photo> {
    let photo = |id: usize| Photo {
        id,
        taken: today.add_days(id as i32 * 2 - 118),
    };
    (0..60).rev().map(photo).collect()
}
