//! A feed: each post has an avatar, a bold name, a time and up to two lines of text.

use aratu_ui::{Element, Insets, Rgba, Signal, column, image, list, row, safe_area, text};

pub const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const PANEL: Rgba = Rgba::hex(0x1e293b);
const INK: Rgba = Rgba::hex(0xe2e8f0);
const BODY: Rgba = Rgba::hex(0xcbd5e1);
const MUTED: Rgba = Rgba::hex(0x94a3b8);

pub const ROW_HEIGHT: f32 = 96.0;
const AVATAR: f32 = 44.0;

const AVATARS: [&[u8]; 16] = [
    include_bytes!("../../../bench/assets/avatars/00.png"),
    include_bytes!("../../../bench/assets/avatars/01.png"),
    include_bytes!("../../../bench/assets/avatars/02.png"),
    include_bytes!("../../../bench/assets/avatars/03.png"),
    include_bytes!("../../../bench/assets/avatars/04.png"),
    include_bytes!("../../../bench/assets/avatars/05.png"),
    include_bytes!("../../../bench/assets/avatars/06.png"),
    include_bytes!("../../../bench/assets/avatars/07.png"),
    include_bytes!("../../../bench/assets/avatars/08.png"),
    include_bytes!("../../../bench/assets/avatars/09.png"),
    include_bytes!("../../../bench/assets/avatars/10.png"),
    include_bytes!("../../../bench/assets/avatars/11.png"),
    include_bytes!("../../../bench/assets/avatars/12.png"),
    include_bytes!("../../../bench/assets/avatars/13.png"),
    include_bytes!("../../../bench/assets/avatars/14.png"),
    include_bytes!("../../../bench/assets/avatars/15.png"),
];

const NAMES: [&str; 12] = [
    "Ana Ribeiro",
    "Bruno Costa",
    "Carla Mendes",
    "Diego Alves",
    "Elisa Nunes",
    "Felipe Souza",
    "Gabriela Lima",
    "Heitor Rocha",
    "Isabela Martins",
    "João Pereira",
    "Larissa Gomes",
    "Mateus Carvalho",
];

const TIMES: [&str; 6] = ["now", "2m", "15m", "1h", "3h", "yesterday"];

const POSTS: [&str; 10] = [
    "Shipped the new onboarding flow today.",
    "Does anyone have a good recipe for moqueca? Asking for a dinner on Saturday with a few friends who have never had it.",
    "Running club meets at 6 tomorrow by the lake, bring water.",
    "The crab scuttled sideways across the mangrove roots faster than I could follow it with the camera, so this is the only photo I have of it.",
    "Coffee first.",
    "Reading about retained scenes and dirty pages, and how a frame can cost what changed instead of what is on the screen.",
    "Three hours of rain and the street is a river again.",
    "Finally beat the last level after a week of trying. My thumbs hurt and I regret nothing at all.",
    "Who else is going to the meetup on Thursday?",
    "Long post incoming: we moved the whole build to a single workspace, cut the dependency tree by a third, and the cold build went from four minutes to under two on the same laptop.",
];

fn post(index: Signal<usize>) -> Element {
    row()
        .height(ROW_HEIGHT)
        .padding(12.0)
        .gap(12.0)
        .radius(12.0)
        .background(PANEL)
        .child(
            image(move || AVATARS[index.get() % AVATARS.len()].into())
                .size(AVATAR, AVATAR)
                .radius(AVATAR / 2.0),
        )
        .child(
            column()
                .grow(1.0)
                .shrink(1.0)
                .gap(4.0)
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            text(move || NAMES[index.get() % NAMES.len()].to_owned())
                                .font_size(15.0)
                                .bold()
                                .color(INK),
                        )
                        .child(
                            text(move || TIMES[index.get() % TIMES.len()].to_owned())
                                .font_size(13.0)
                                .color(MUTED),
                        ),
                )
                .child(
                    text(move || POSTS[index.get() % POSTS.len()].to_owned())
                        .font_size(15.0)
                        .max_lines(2)
                        .color(BODY),
                ),
        )
}

/// The screen: a header and a virtualized list of `count` posts.
pub fn screen(count: usize, position: Signal<f64>) -> Element {
    let around = |safe: Insets| safe + Insets::all(16.0);
    column()
        .fill()
        .background(BACKGROUND)
        .child(
            column()
                .padding_edges(move || {
                    around(Insets {
                        bottom: 0.0,
                        ..safe_area()
                    })
                })
                .gap(2.0)
                .child(text("Aratu").font_size(22.0).bold().color(INK))
                .child(text(format!("{count} posts")).font_size(14.0).color(MUTED)),
        )
        .child(
            list(count, ROW_HEIGHT, post)
                .position(position)
                .padding_edges(move || {
                    around(Insets {
                        top: 0.0,
                        ..safe_area()
                    })
                })
                .gap(8.0),
        )
}
