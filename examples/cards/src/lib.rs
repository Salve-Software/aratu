//! A grid of cards that are shuffled, sorted, added and taken, each springing to its place.

#[cfg(test)]
mod tests;

use std::time::Duration;

use aratu_shell::{Config, Error, Report};
use aratu_ui::{
    Element, Insets, Rgba, Role, Signal, Spring, Transition, after, batch, column, row, run_with,
    safe_area, scroll, signal, text,
};

pub const BACKGROUND: Rgba = Rgba::WHITE;
const BAR: Rgba = Rgba::hex(0xf8fafc);
const LINE: Rgba = Rgba::hex(0xe2e8f0);
const INK: Rgba = Rgba::hex(0x0f172a);
const MUTED: Rgba = Rgba::hex(0x64748b);
const ACCENT: Rgba = Rgba::hex(0x2563eb);
const COLORS: [Rgba; 6] = [
    Rgba::hex(0xdc2626),
    Rgba::hex(0xd97706),
    Rgba::hex(0x059669),
    Rgba::hex(0x0891b2),
    Rgba::hex(0x7c3aed),
    Rgba::hex(0xdb2777),
];

const CARD: f32 = 66.0;
const GAP: f32 = 10.0;
/// How long what the app does by itself takes from one thing to the next.
const PACE: Duration = Duration::from_millis(800);
/// How many cards come and go at a time with `auto`.
const HAND: u32 = 4;

/// What the app shows, and whether it moves by itself.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub count: u32,
    pub auto: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            count: 60,
            auto: false,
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
            "--auto" => self.auto = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Runs the app until its window closes or it drew the frames it was asked for.
    pub fn run(self, config: Config) -> Result<Report, Error> {
        let counted = config.max_frames.is_some();
        let root = move || {
            let table = Table::new(self.count);
            if self.auto {
                deal(table, 0);
            }
            screen(table)
        };
        run_with(config, root, move |_| counted)
    }
}

/// A number after an option.
pub fn number<T: std::str::FromStr>(flag: &str, value: Option<String>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{flag} needs a value"))?;
    let number = value.parse();
    number.map_err(|_| format!("{flag} expects a number, got {value:?}"))
}

/// The cards on the table, in order, the number of the next one, and what chance is at.
#[derive(Clone, Copy)]
pub struct Table {
    cards: Signal<Vec<u32>>,
    next: Signal<u32>,
    chance: Signal<u32>,
}

impl Table {
    pub fn new(count: u32) -> Self {
        Self {
            cards: signal((1..=count).collect()),
            next: signal(count + 1),
            chance: signal(7),
        }
    }

    fn below(self, limit: usize) -> usize {
        let next = self.chance.get_untracked();
        let next = next.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.chance.set(next);
        (next >> 16) as usize % limit.max(1)
    }

    pub fn shuffle(self) {
        let mut cards = self.cards.get_untracked();
        for at in (1..cards.len()).rev() {
            cards.swap(at, self.below(at + 1));
        }
        self.cards.set(cards);
    }

    pub fn sort(self) {
        self.cards.update(|cards| cards.sort_unstable());
    }

    /// Puts new cards anywhere between the others.
    pub fn add(self, count: u32) {
        let mut cards = self.cards.get_untracked();
        for _ in 0..count {
            let card = self.next.get_untracked();
            self.next.set(card + 1);
            cards.insert(self.below(cards.len() + 1), card);
        }
        self.cards.set(cards);
    }

    pub fn take(self, card: u32) {
        self.cards
            .update(|cards| cards.retain(|held| *held != card));
    }

    fn take_any(self, count: u32) {
        batch(|| {
            for _ in 0..count {
                let cards = self.cards.get_untracked();
                if let Some(card) = cards.get(self.below(cards.len())) {
                    self.take(*card);
                }
            }
        });
    }
}

/// Shuffles, takes some cards, brings others and sorts them, over and over.
fn deal(table: Table, turn: u32) {
    after(PACE, move || {
        match turn % 4 {
            0 => table.shuffle(),
            1 => table.take_any(HAND),
            2 => table.add(HAND),
            _ => table.sort(),
        }
        deal(table, turn + 1);
    });
}

fn link(label: &str, act: impl Fn() + 'static) -> Element {
    let held = signal(false);
    row()
        .padding(8.0)
        .on_press(move |down| held.set(down))
        .on_tap(act)
        .opacity(move || if held.get() { 0.4 } else { 1.0 })
        .child(text(label.to_owned()).font_size(17.0).color(ACCENT))
}

fn card(table: Table, number: u32) -> Element {
    let held = signal(false);
    column()
        .size(CARD, CARD)
        .shrink(0.0)
        .radius(14.0)
        .background(COLORS[number as usize % COLORS.len()])
        .center()
        .scale(move || if held.get() { 0.94 } else { 1.0 })
        .on_press(move |down| held.set(down))
        .on_tap(move || table.take(number))
        .animate_layout(Spring::new(2.5, 0.8))
        .transition(Transition::fade().scale(0.4))
        .child(
            text(number.to_string())
                .font_size(22.0)
                .bold()
                .color(Rgba::WHITE),
        )
}

pub fn screen(table: Table) -> Element {
    let Table { cards, .. } = table;
    column()
        .fill()
        .background(BACKGROUND)
        .child(
            row()
                .background(BAR)
                .center()
                .gap(4.0)
                .padding_edges(|| {
                    safe_area()
                        + Insets {
                            top: 8.0,
                            right: 8.0,
                            bottom: 8.0,
                            left: 16.0,
                        }
                })
                .child(
                    column()
                        .grow(1.0)
                        .child(
                            text("Cards")
                                .font_size(24.0)
                                .bold()
                                .color(INK)
                                .accessibility_role(Role::Header),
                        )
                        .child(
                            text(move || format!("{} on the table", cards.with(Vec::len)))
                                .font_size(13.0)
                                .color(MUTED),
                        ),
                )
                .child(link("Shuffle", move || table.shuffle()))
                .child(link("Sort", move || table.sort()))
                .child(link("Add", move || table.add(1))),
        )
        .child(row().height(1.0).shrink(0.0).background(LINE))
        .child(
            scroll()
                .grow(1.0)
                .shrink(1.0)
                .padding_edges(|| {
                    Insets::all(16.0)
                        + Insets {
                            bottom: safe_area().bottom,
                            ..Insets::default()
                        }
                })
                .child(row().wrap().gap(GAP).each(
                    move || cards.get(),
                    |number| *number,
                    move |number| card(table, number),
                )),
        )
}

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
            eprintln!("cards: {problem}");
        }
    }
    if let Err(error) = options.run(config) {
        eprintln!("cards: {error}");
    }
}
