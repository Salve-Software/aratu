//! A virtualized feed: each post has an avatar, a name, a time and up to two lines of text.

use aratu_ui::{
    Config, Element, Error, Insets, Rgba, Signal, Tick, column, effect, image, list, row,
    safe_area, signal, text,
};
use support::{Arguments, script};

const USAGE: &str = "\
  --count N        posts in the feed (default 10000)
  --speed N        with --auto, points scrolled per frame (default 12)
  --fling N        with --auto, fling at N points per second instead
  --watch          with --fling, read the scroll position in every frame";

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const POST_COLOR: Rgba = Rgba::hex(0x1e293b);
const NAME_COLOR: Rgba = Rgba::hex(0xe2e8f0);
const TEXT_COLOR: Rgba = Rgba::hex(0xcbd5e1);
const MUTED_COLOR: Rgba = Rgba::hex(0x94a3b8);

const POST_HEIGHT: f32 = 96.0;
const AVATAR_SIZE: f32 = 44.0;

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

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(10_000);
    let speed = arguments.option("--speed").unwrap_or(12.0);
    let fling = arguments.option("--fling");
    let is_watched = arguments.flag("--watch");
    let options = arguments.finish(USAGE);

    let position = signal(0.0);
    let auto_fling = fling.filter(|_| options.auto);
    let root = move || {
        if let Some(speed) = auto_fling {
            script::fling_repeatedly(position, speed);
        }
        if is_watched {
            effect(move || {
                position.get();
            });
        }
        screen(count, position)
    };
    let on_frame: Box<dyn FnMut(Tick) -> bool> = if options.auto && auto_fling.is_none() {
        Box::new(script::scroll(position, speed))
    } else {
        Box::new(|_| false)
    };
    let config = Config {
        title: format!("Aratu: {count} posts"),
        size: (432.0, 900.0),
        background: BACKGROUND,
        ..Config::default()
    };
    options.run_with(config, root, on_frame)
}

fn post(index: Signal<usize>) -> Element {
    let avatar = image(move || AVATARS[index.get() % AVATARS.len()].into())
        .size(AVATAR_SIZE, AVATAR_SIZE)
        .radius(AVATAR_SIZE / 2.0);
    let name = text(move || NAMES[index.get() % NAMES.len()].to_owned())
        .font_size(15.0)
        .bold()
        .color(NAME_COLOR);
    let time = text(move || TIMES[index.get() % TIMES.len()].to_owned())
        .font_size(13.0)
        .color(MUTED_COLOR);
    let body = text(move || POSTS[index.get() % POSTS.len()].to_owned())
        .font_size(15.0)
        .max_lines(2)
        .color(TEXT_COLOR);
    let content = column()
        .grow(1.0)
        .shrink(1.0)
        .gap(4.0)
        .child(row().gap(8.0).child(name).child(time))
        .child(body);
    row()
        .height(POST_HEIGHT)
        .padding(12.0)
        .gap(12.0)
        .radius(12.0)
        .background(POST_COLOR)
        .child(avatar)
        .child(content)
}

fn screen(count: usize, position: Signal<f64>) -> Element {
    let header = column()
        .padding_edges(|| {
            let covered = Insets {
                bottom: 0.0,
                ..safe_area()
            };
            covered + Insets::all(16.0)
        })
        .gap(2.0)
        .child(text("Aratu").font_size(22.0).bold().color(NAME_COLOR))
        .child(
            text(format!("{count} posts"))
                .font_size(14.0)
                .color(MUTED_COLOR),
        );
    let posts = list(count, POST_HEIGHT, post)
        .position(position)
        .padding_edges(|| {
            let covered = Insets {
                top: 0.0,
                ..safe_area()
            };
            covered + Insets::all(16.0)
        })
        .gap(8.0);
    column()
        .fill()
        .background(BACKGROUND)
        .child(header)
        .child(posts)
}
