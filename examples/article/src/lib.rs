//! A long article: titles and paragraphs, each a text of its own or all of them in one.

use aratu_ui::{Element, Insets, Rgba, Signal, safe_area, scroll, text, text_area};

pub const BACKGROUND: Rgba = Rgba::WHITE;
const INK: Rgba = Rgba::hex(0x0f172a);
const BODY: Rgba = Rgba::hex(0x1e293b);
const THUMB: Rgba = Rgba::hex(0x94a3b8);
const ACCENT: Rgba = Rgba::hex(0x2563eb);

/// Paragraphs from one title to the next.
const SECTION: usize = 8;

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

/// A paragraph of four to nine sentences, always the same for its number.
pub fn paragraph(index: usize) -> String {
    let count = 4 + index * 7 % 6;
    let sentences = (0..count).map(|at| SENTENCES[(index * 5 + at * 3) % SENTENCES.len()]);
    sentences.collect::<Vec<_>>().join(" ")
}

fn title(section: usize) -> Element {
    text(format!("{}. The tide", section + 1))
        .font_size(24.0)
        .bold()
        .color(INK)
}

fn body(content: String) -> Element {
    text(content).font_size(17.0).line_height(26.0).color(BODY)
}

/// All of the paragraphs in one string.
pub fn all(paragraphs: usize) -> String {
    let all: Vec<_> = (0..paragraphs).map(paragraph).collect();
    all.join("\n\n")
}

fn page(position: Signal<f64>) -> Element {
    scroll()
        .fill()
        .background(BACKGROUND)
        .scroll_indicator(THUMB)
        .position(position)
        .padding_edges(|| Insets::all(20.0) + safe_area())
        .gap(16.0)
}

/// A page to write in, which holds what `content` does.
pub fn draft(content: Signal<String>, position: Signal<f64>) -> Element {
    let area = text_area(content).font_size(17.0).line_height(26.0);
    page(position).child(area.color(BODY).tint(ACCENT))
}

/// The article, in `paragraphs` elements, or all in one when it is `whole`.
pub fn article(paragraphs: usize, whole: bool, position: Signal<f64>) -> Element {
    let page = page(position);
    if whole {
        return page.child(body(all(paragraphs)));
    }
    let parts = (0..paragraphs).flat_map(|index| {
        let title = (index % SECTION == 0).then(|| title(index / SECTION));
        title.into_iter().chain([body(paragraph(index))])
    });
    page.children(parts)
}
