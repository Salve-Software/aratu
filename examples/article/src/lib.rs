//! A long article: titles and paragraphs, each a text of its own or all of them in one.

use std::time::Duration;

use aratu_shell::{Config, Error, Report};
use aratu_ui::{
    Element, Insets, Rgba, Signal, after, column, fling, run_with, safe_area, scroll, signal, text,
    text_area,
};

pub const BACKGROUND: Rgba = Rgba::WHITE;
const INK: Rgba = Rgba::hex(0x0f172a);
const BODY: Rgba = Rgba::hex(0x1e293b);
const THUMB: Rgba = Rgba::hex(0x94a3b8);
const ACCENT: Rgba = Rgba::hex(0x2563eb);

/// Paragraphs from one title to the next.
const SECTION: usize = 8;
/// What is written with `edit`, over and over, before the rest of the text.
const WRITTEN: &str = "At noon the mud is warm and nothing moves. ";

/// What the app shows, and what it does without input.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub count: usize,
    pub whole: bool,
    pub edit: bool,
    pub auto: bool,
    pub speed: f32,
    pub fling: Option<f32>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            count: 200,
            whole: false,
            edit: false,
            auto: false,
            speed: 12.0,
            fling: None,
        }
    }
}

impl Options {
    /// Takes an option and what comes after it, if it has a value; `false` when it is not one.
    pub fn take(
        &mut self,
        flag: &str,
        mut value: impl FnMut() -> Option<String>,
    ) -> Result<bool, String> {
        match flag {
            "--count" => self.count = number(flag, value())?,
            "--speed" => self.speed = number(flag, value())?,
            "--fling" => self.fling = Some(number(flag, value())?),
            "--whole" => self.whole = true,
            "--edit" => self.edit = true,
            "--auto" => self.auto = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Runs the app until its window closes or it drew the frames it was asked for.
    pub fn run(self, config: Config) -> Result<Report, Error> {
        let position = signal(0.0_f64);
        let content = self.edit.then(|| signal(all(self.count)));
        let thrown = self.fling.filter(|_| self.auto);
        let mut step = f64::from(self.speed);
        let (mut before, mut written) = (f64::NAN, 0);
        let on_frame = move |_| {
            if !self.auto || thrown.is_some() {
                return false;
            }
            if let Some(content) = content {
                let next = written % WRITTEN.len();
                content.update(|text| text.insert_str(written, &WRITTEN[next..=next]));
                written += 1;
                return true;
            }
            let now = position.get();
            if now == before {
                step = -step;
            }
            before = now;
            position.set(now + step);
            true
        };
        let root = move || {
            if let Some(speed) = thrown {
                after(Duration::from_millis(500), move || throw(position, speed));
            }
            match content {
                Some(content) => draft(content, position),
                None => article(self.count, self.whole, position),
            }
        };
        run_with(config, root, on_frame)
    }
}

/// A number after an option.
pub fn number<T: std::str::FromStr>(flag: &str, value: Option<String>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{flag} needs a value"))?;
    let number = value.parse();
    number.map_err(|_| format!("{flag} expects a number, got {value:?}"))
}

/// Throws the article at a speed, and back once it came to rest, over and over.
fn throw(position: Signal<f64>, speed: f32) {
    fling(position, speed);
    after(Duration::from_secs(4), move || throw(position, -speed));
}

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
fn paragraph(index: usize) -> String {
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
fn all(paragraphs: usize) -> String {
    let all: Vec<_> = (0..paragraphs).map(paragraph).collect();
    all.join("\n\n")
}

fn page(position: Signal<f64>) -> Element {
    let sides = || Insets {
        top: 0.0,
        ..safe_area()
    };
    scroll()
        .fill()
        .background(BACKGROUND)
        .scroll_indicator(THUMB)
        .position(position)
        .padding_edges(move || Insets::all(20.0) + sides())
        .gap(16.0)
}

/// A page under the system's bar at the top, which it does not scroll under.
fn below_the_bar(page: Element) -> Element {
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| Insets {
            top: safe_area().top,
            ..Insets::default()
        })
        .child(page)
}

/// A page to write in, which holds what `content` does.
fn draft(content: Signal<String>, position: Signal<f64>) -> Element {
    let area = text_area(content).font_size(17.0).line_height(26.0);
    below_the_bar(page(position).child(area.color(BODY).tint(ACCENT)))
}

/// The article, in `paragraphs` elements, or all in one when it is `whole`.
fn article(paragraphs: usize, whole: bool, position: Signal<f64>) -> Element {
    let page = page(position);
    if whole {
        return below_the_bar(page.child(body(all(paragraphs))));
    }
    let parts = (0..paragraphs).flat_map(|index| {
        let title = (index % SECTION == 0).then(|| title(index / SECTION));
        title.into_iter().chain([body(paragraph(index))])
    });
    below_the_bar(page.children(parts))
}

/// The entry point the `NativeActivity` glue calls, on a thread of its own.
#[cfg(target_os = "android")]
#[expect(
    unsafe_code,
    reason = "the glue finds the entry point by its exported name"
)]
#[unsafe(no_mangle)]
fn android_main(activity: aratu_shell::AndroidApp) {
    aratu_shell::set_activity(activity);
    let config = Config {
        background: BACKGROUND,
        ..Config::default()
    };
    let mut options = Options::default();
    let words = option_env!("ARATU_SCRIPT").unwrap_or_default();
    let mut words = words.split_whitespace().map(str::to_owned);
    while let Some(word) = words.next() {
        if let Err(problem) = options.take(&word, || words.next()) {
            eprintln!("article: {problem}");
        }
    }
    if let Err(error) = options.run(config) {
        eprintln!("article: {error}");
    }
}
