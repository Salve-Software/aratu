//! A long article: one text per paragraph, or a single text to read or edit.

use aratu_ui::{
    Config, Element, Error, Insets, Rgba, Signal, Tick, column, safe_area, scroll, signal, text,
    text_area,
};
use support::{Arguments, script};

const USAGE: &str = "\
  --count N        paragraphs in the article (default 200, about 100 KB)
  --whole          show them all in one text
  --edit           edit them all in one text; with --auto, type a character per frame
  --speed N        with --auto, points scrolled per frame (default 12)
  --fling N        with --auto, fling at N points per second instead";

const BACKGROUND: Rgba = Rgba::WHITE;
const TITLE_COLOR: Rgba = Rgba::hex(0x0f172a);
const TEXT_COLOR: Rgba = Rgba::hex(0x1e293b);
const INDICATOR_COLOR: Rgba = Rgba::hex(0x94a3b8);
const ACCENT: Rgba = Rgba::hex(0x2563eb);

const PARAGRAPHS_PER_SECTION: usize = 8;
const TYPED_TEXT: &str = "At noon the mud is warm and nothing moves. ";

const SENTENCES: [&str; 14] = [
    "The aratu is a small red crab that lives among the roots of the mangrove.",
    "It climbs.",
    "When the tide comes in it goes up the trunks, and when the tide leaves it comes down to eat.",
    "Nobody who has tried to catch one by hand has much good to say about their own reflexes.",
    "The roots hold the mud in place, and the mud holds everything else.",
    "At low water the channel is narrow enough to cross on foot, if you know where the holes are.",
    "Leaves fall all year, and the crabs take most of them before the water does.",
    "What they do not eat they bury, which is how the ground here came to be what it is.",
    "A single tree can feed a few hundred of them.",
    "Seen from the boat, the bank seems to move by itself.",
    "The fishermen say the noise stops a moment before rain; I have not been able to confirm it.",
    "They go sideways, of course, but on a trunk sideways is as good a way up as any.",
    "By evening the light comes in under the canopy and every wet root turns the same color.",
    "Then the tide turns, and it all begins again.",
];

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(200);
    let is_whole = arguments.flag("--whole");
    let is_editable = arguments.flag("--edit");
    let speed = arguments.option("--speed").unwrap_or(12.0);
    let fling = arguments.option("--fling");
    let options = arguments.finish(USAGE);

    let position = signal(0.0);
    let content = is_editable.then(|| signal(whole_text(count)));
    let auto_fling = fling.filter(|_| options.auto);
    let root = move || {
        if let Some(speed) = auto_fling {
            script::fling_repeatedly(position, speed);
        }
        match content {
            Some(content) => editor(content, position),
            None => article(count, is_whole, position),
        }
    };
    let on_frame: Box<dyn FnMut(Tick) -> bool> = match content {
        _ if !options.auto || auto_fling.is_some() => Box::new(|_| false),
        Some(content) => Box::new(type_repeatedly(content)),
        None => Box::new(script::scroll(position, speed)),
    };
    let config = Config {
        title: format!("Aratu: {count} paragraphs"),
        size: (432.0, 900.0),
        background: BACKGROUND,
        ..Config::default()
    };
    options.run_with(config, root, on_frame)
}

fn type_repeatedly(content: Signal<String>) -> impl FnMut(Tick) -> bool {
    let mut typed = 0;
    move |_| {
        let next = typed % TYPED_TEXT.len();
        content.update(|text| text.insert_str(typed, &TYPED_TEXT[next..=next]));
        typed += 1;
        true
    }
}

fn paragraph(index: usize) -> String {
    let count = 4 + index * 7 % 6;
    let sentences = (0..count).map(|at| SENTENCES[(index * 5 + at * 3) % SENTENCES.len()]);
    sentences.collect::<Vec<_>>().join(" ")
}

fn whole_text(paragraphs: usize) -> String {
    let paragraphs: Vec<_> = (0..paragraphs).map(paragraph).collect();
    paragraphs.join("\n\n")
}

fn title(section: usize) -> Element {
    text(format!("{}. The tide", section + 1))
        .font_size(24.0)
        .bold()
        .color(TITLE_COLOR)
}

fn body(content: String) -> Element {
    text(content)
        .font_size(17.0)
        .line_height(26.0)
        .color(TEXT_COLOR)
}

fn page(position: Signal<f64>) -> Element {
    scroll()
        .fill()
        .background(BACKGROUND)
        .scroll_indicator(INDICATOR_COLOR)
        .position(position)
        .padding_edges(|| {
            let sides = Insets {
                top: 0.0,
                ..safe_area()
            };
            sides + Insets::all(20.0)
        })
        .gap(16.0)
}

fn below_status_bar(page: Element) -> Element {
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| Insets::top(safe_area().top))
        .child(page)
}

fn editor(content: Signal<String>, position: Signal<f64>) -> Element {
    let field = text_area(content)
        .font_size(17.0)
        .line_height(26.0)
        .color(TEXT_COLOR)
        .tint(ACCENT);
    below_status_bar(page(position).child(field))
}

fn article(count: usize, is_whole: bool, position: Signal<f64>) -> Element {
    let page = page(position);
    if is_whole {
        return below_status_bar(page.child(body(whole_text(count))));
    }
    let paragraphs = (0..count).flat_map(|index| {
        let starts_section = index % PARAGRAPHS_PER_SECTION == 0;
        let title = starts_section.then(|| title(index / PARAGRAPHS_PER_SECTION));
        title.into_iter().chain([body(paragraph(index))])
    });
    below_status_bar(page.children(paragraphs))
}

aratu_ui::android_main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
